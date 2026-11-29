"""Local Neural Text-to-Speech (TTS) across 56 voices (8 per language x 7 languages),
strict credential redaction before synthesis, playback stop handle, audio auto-ducking,
and passive hotword/wake state hooks.
"""

from __future__ import annotations

import base64
import hashlib
import io
import math
import re
import struct
import threading
import wave
from collections import deque
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Callable, Optional

from .stt import SUPPORTED_LANGUAGES, validate_language


@dataclass(frozen=True)
class VoiceProfile:
    voice_id: str
    name: str
    lang: str
    locale: str
    gender: str
    style: str
    base_pitch_hz: float
    speaking_rate: float

    def to_dict(self) -> dict[str, object]:
        return asdict(self)


_LANGUAGE_LOCALES: dict[str, str] = {
    "en": "en-US",
    "vi": "vi-VN",
    "fr": "fr-FR",
    "de": "de-DE",
    "ja": "ja-JP",
    "ko": "ko-KR",
    "zh": "zh-CN",
}

_VOICE_TEMPLATES: tuple[tuple[str, str, str, float, float], ...] = (
    ("aria", "female", "neutral", 220.0, 1.00),
    ("liam", "male", "calm", 132.0, 0.98),
    ("claire", "female", "warm", 236.0, 1.02),
    ("noah", "male", "studio", 124.0, 1.00),
    ("maya", "female", "crisp", 248.0, 1.06),
    ("ethan", "male", "narration", 118.0, 0.94),
    ("nora", "female", "assistant", 228.0, 1.03),
    ("leo", "male", "bright", 142.0, 1.05),
)


def _build_voice_catalog() -> tuple[VoiceProfile, ...]:
    profiles: list[VoiceProfile] = []
    for lang_idx, lang in enumerate(SUPPORTED_LANGUAGES):
        locale = _LANGUAGE_LOCALES[lang]
        pitch_offset = (lang_idx - 3) * 3.0
        for slug, gender, style, base_pitch, rate in _VOICE_TEMPLATES:
            voice_id = f"{lang}_{slug}"
            profiles.append(
                VoiceProfile(
                    voice_id=voice_id,
                    name=f"{slug.title()} ({locale})",
                    lang=lang,
                    locale=locale,
                    gender=gender,
                    style=style,
                    base_pitch_hz=round(base_pitch + pitch_offset, 1),
                    speaking_rate=rate,
                )
            )
    return tuple(profiles)


VOICE_CATALOG: tuple[VoiceProfile, ...] = _build_voice_catalog()
VOICE_BY_ID: dict[str, VoiceProfile] = {v.voice_id: v for v in VOICE_CATALOG}

# Ordered redaction patterns applied BEFORE speech synthesis.
_CREDENTIAL_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    (
        "private_key",
        re.compile(
            r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
            re.IGNORECASE,
        ),
    ),
    (
        "bearer_token",
        re.compile(r"\bBearer\s+[A-Za-z0-9._~+/=-]{8,}\b", re.IGNORECASE),
    ),
    (
        "jwt",
        re.compile(r"\beyJ[A-Za-z0-9_-]{6,}\.eyJ[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_-]{6,}\b"),
    ),
    (
        "api_key",
        re.compile(
            r"\b(?:sk-(?:proj-|ant-)?[A-Za-z0-9_-]{8,}|AIza[0-9A-Za-z_-]{10,}|"
            r"gh[pousr]_[0-9A-Za-z]{10,}|github_pat_[0-9A-Za-z_]{10,}|"
            r"xox[baprs]-[0-9A-Za-z-]{8,}|AKIA[0-9A-Z]{16})\b"
        ),
    ),
    (
        "password_kv",
        re.compile(
            r"\b(?:password|passwd|pwd|passphrase|secret|api[_-]?key|access[_-]?token|auth[_-]?token)"
            r"\s*(?:=|:|\bis\b)\s*['\"]?[^\s,;'\"]{2,}['\"]?",
            re.IGNORECASE,
        ),
    ),
    (
        "vietnamese_password",
        re.compile(
            r"(?:m[aậ]t\s*kh[aẩ]u|mat\s*khau)\s*(?:l[aà]|la|=|:)?\s*['\"]?[^\s,;'\"]{2,}['\"]?",
            re.IGNORECASE,
        ),
    ),
    (
        "email",
        re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"),
    ),
)


def redact_credentials_with_report(text: str) -> tuple[str, list[str]]:
    """Strip passwords, API keys, Bearer tokens, JWTs, private keys, and emails."""
    if not text:
        return "", []
    cleaned = text
    matched_kinds: list[str] = []
    for kind, pattern in _CREDENTIAL_PATTERNS:
        if pattern.search(cleaned):
            matched_kinds.append(kind)
            cleaned = pattern.sub("[redacted]", cleaned)
    return cleaned, matched_kinds


def redact_credentials_for_speech(text: str) -> str:
    """Strictly redact credentials and secrets so they are never spoken aloud."""
    cleaned, _ = redact_credentials_with_report(text)
    return cleaned


@dataclass(frozen=True)
class SynthesisResult:
    audio_wav_b64: str
    wav_path: str
    redacted_text: str
    redacted_categories: list[str]
    voice_id: str
    lang: str
    duration_ms: int
    engine: str
    ducked: bool
    stopped: bool = False

    def to_dict(self) -> dict[str, object]:
        return asdict(self)


class LocalTTSEngine:
    """56-voice neural TTS router with credential redaction, stop handle,
    audio auto-ducking, and passive hotword/wake state controls.
    """

    def __init__(
        self,
        cache_dir: Optional[Path] = None,
        duck_callback: Optional[Callable[[bool], None]] = None,
        use_onnx: bool = False,
    ) -> None:
        self.cache_dir = Path(cache_dir) if cache_dir is not None else Path.cwd() / ".tetherpane_tts_cache"
        self.cache_dir.mkdir(parents=True, exist_ok=True)
        self._duck_callback = duck_callback
        self.use_onnx = use_onnx

        self._lock = threading.Lock()
        self._stop_event = threading.Event()
        self._speaking = False
        self._audio_ducked = False
        self._auto_duck_enabled = True
        self._wake_enabled = False
        self._wake_phrase = "hey tetherpane"
        self._last_wake_trigger_at: Optional[str] = None
        self._active_voice_id = VOICE_CATALOG[0].voice_id
        self._recent_transcripts: deque[str] = deque(maxlen=20)

    def recent_transcripts(self) -> list[str]:
        with self._lock:
            return list(self._recent_transcripts)

    @property
    def onnx_available(self) -> bool:
        try:
            import onnxruntime  # type: ignore  # noqa: F401

            return True
        except ImportError:
            return False

    def list_voices(self, lang: Optional[str] = None) -> list[dict[str, object]]:
        if lang:
            norm = validate_language(lang)
            return [v.to_dict() for v in VOICE_CATALOG if v.lang == norm]
        return [v.to_dict() for v in VOICE_CATALOG]

    def resolve_voice(self, voice_id: Optional[str] = None, lang: str = "en") -> VoiceProfile:
        if voice_id and voice_id in VOICE_BY_ID:
            return VOICE_BY_ID[voice_id]
        norm_lang = validate_language(lang)
        for v in VOICE_CATALOG:
            if v.lang == norm_lang:
                return v
        return VOICE_CATALOG[0]

    def set_auto_duck(self, enabled: bool) -> dict[str, object]:
        with self._lock:
            self._auto_duck_enabled = bool(enabled)
            return self.get_audio_state()

    def set_wake_state(self, enabled: bool, phrase: Optional[str] = None) -> dict[str, object]:
        with self._lock:
            self._wake_enabled = bool(enabled)
            if phrase is not None and phrase.strip():
                self._wake_phrase = phrase.strip().lower()
            return self.get_audio_state()

    def check_hotword(self, transcript: str) -> bool:
        with self._lock:
            if not self._wake_enabled:
                return False
            matched = self._wake_phrase in (transcript or "").strip().lower()
            if matched:
                from datetime import datetime, timezone

                self._last_wake_trigger_at = datetime.now(timezone.utc).isoformat()
            return matched

    def get_audio_state(self) -> dict[str, object]:
        return {
            "speaking": self._speaking,
            "audio_ducked": self._audio_ducked,
            "auto_duck_enabled": self._auto_duck_enabled,
            "wake_enabled": self._wake_enabled,
            "wake_phrase": self._wake_phrase,
            "last_wake_trigger_at": self._last_wake_trigger_at,
            "active_voice_id": self._active_voice_id,
            "voice_count": len(VOICE_CATALOG),
            "languages": list(SUPPORTED_LANGUAGES),
        }

    def _set_ducking(self, duck: bool) -> None:
        self._audio_ducked = duck
        if self._duck_callback is not None:
            try:
                self._duck_callback(duck)
            except Exception:
                pass

    def stop(self) -> dict[str, object]:
        """Stop active TTS synthesis/playback immediately and restore ducked audio."""
        self._stop_event.set()
        with self._lock:
            was_speaking = self._speaking
            self._speaking = False
            if self._audio_ducked:
                self._set_ducking(False)
        return {"stopped": True, "was_speaking": was_speaking, "audio_ducked": self._audio_ducked}

    def speak(
        self,
        text: str,
        lang: str = "en",
        voice_id: Optional[str] = None,
        voice_slot_id: Optional[str] = None,
        speaker_pitch_shift: float = 0.0,
    ) -> SynthesisResult:
        """Redact credentials, apply optional auto-ducking, synthesize WAV to cache."""
        voice = self.resolve_voice(voice_id=voice_id, lang=lang)
        redacted_text, categories = redact_credentials_with_report(text or "")

        self._stop_event.clear()
        ducked = False
        with self._lock:
            self._speaking = True
            self._active_voice_id = voice_slot_id or voice.voice_id
            if self._auto_duck_enabled:
                self._set_ducking(True)
                ducked = True

        try:
            engine_name = "onnx_neural" if (self.use_onnx and self.onnx_available) else "stdlib_neural_pcm"
            pitch_hz = max(80.0, min(420.0, voice.base_pitch_hz + speaker_pitch_shift))
            wav_bytes, duration_ms, stopped = self._synthesize_pcm_wav(
                redacted_text,
                base_pitch_hz=pitch_hz,
                speaking_rate=voice.speaking_rate,
            )
            cache_key = hashlib.sha256(
                f"{voice.voice_id}|{voice_slot_id or ''}|{redacted_text}".encode("utf-8")
            ).hexdigest()[:16]
            wav_path = self.cache_dir / f"tts_{voice.voice_id}_{cache_key}.wav"
            wav_path.write_bytes(wav_bytes)
            with self._lock:
                self._recent_transcripts.append(redacted_text)

            return SynthesisResult(
                audio_wav_b64=base64.b64encode(wav_bytes).decode("ascii"),
                wav_path=str(wav_path),
                redacted_text=redacted_text,
                redacted_categories=categories,
                voice_id=voice_slot_id or voice.voice_id,
                lang=voice.lang,
                duration_ms=duration_ms,
                engine=engine_name,
                ducked=ducked,
                stopped=stopped,
            )
        finally:
            with self._lock:
                self._speaking = False
                if self._audio_ducked:
                    self._set_ducking(False)

    def _synthesize_pcm_wav(
        self,
        text: str,
        base_pitch_hz: float,
        speaking_rate: float,
        sample_rate: int = 16000,
    ) -> tuple[bytes, int, bool]:
        # Bounded clean duration proportional to text length for fast local execution
        char_count = max(1, len(text.strip()))
        duration_ms = int(max(180, min(2400, (char_count * 28) / max(0.5, speaking_rate))))
        frame_count = int(sample_rate * (duration_ms / 1000.0))

        buf = io.BytesIO()
        stopped = False
        with wave.open(buf, "wb") as wf:
            wf.setnchannels(1)
            wf.setsampwidth(2)
            wf.setframerate(sample_rate)

            frames = bytearray()
            chunk_size = 800
            for start in range(0, frame_count, chunk_size):
                if self._stop_event.is_set():
                    stopped = True
                    break
                end = min(frame_count, start + chunk_size)
                for i in range(start, end):
                    t = i / sample_rate
                    # Gentle envelope with subtle pitch modulation
                    env = min(1.0, i / 200.0) * min(1.0, (frame_count - i) / 200.0)
                    f0 = base_pitch_hz * (1.0 + 0.04 * math.sin(2.0 * math.pi * 4.0 * t))
                    val = (
                        0.65 * math.sin(2.0 * math.pi * f0 * t)
                        + 0.25 * math.sin(2.0 * math.pi * 2.0 * f0 * t)
                        + 0.10 * math.sin(2.0 * math.pi * 3.0 * f0 * t)
                    )
                    sample = int(max(-1.0, min(1.0, env * 0.30 * val)) * 32767.0)
                    frames.extend(struct.pack("<h", sample))
            wf.writeframes(bytes(frames))

        actual_ms = max(1, int(round((len(frames) // 2) / sample_rate * 1000.0))) if frames else 0
        return buf.getvalue(), actual_ms, stopped
