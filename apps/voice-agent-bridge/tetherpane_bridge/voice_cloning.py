"""Local Personal Voice Cloning with non-reversible speaker embeddings,
immediate raw reference WAV deletion, and subscription tier slot caps.

Tier slot limits:
  - free: 1
  - pro: 2
  - premium: 5
  - ultra: unlimited (None)
"""

from __future__ import annotations

import base64
import hashlib
import io
import json
import math
import os
import struct
import tempfile
import threading
import uuid
import wave
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional

from .stt import AudioValidationError, inspect_wav_bytes, validate_language

TIER_VOICE_SLOT_CAPS: dict[str, Optional[int]] = {
    "free": 1,
    "pro": 2,
    "premium": 5,
    "ultra": None,
}

MIN_REFERENCE_DURATION_MS = 200
MAX_REFERENCE_DURATION_MS = 120_000
MAX_REFERENCE_BYTES = 25 * 1024 * 1024
EMBEDDING_DIM = 32


class PlanGatedError(PermissionError):
    """Raised when an operation exceeds the active subscription tier limit."""

    def __init__(
        self,
        message: str,
        *,
        tier: str,
        limit: Optional[int],
        current: int,
        feature: str = "voice_cloning",
    ) -> None:
        super().__init__(message)
        self.code = "plan_gated"
        self.tier = tier
        self.limit = limit
        self.current = current
        self.feature = feature

    def to_dict(self) -> dict[str, object]:
        return {
            "error": str(self),
            "code": self.code,
            "tier": self.tier,
            "limit": self.limit,
            "current": self.current,
            "feature": self.feature,
        }


@dataclass
class PersonalVoiceSlot:
    slot_id: str
    slot_name: str
    lang: str
    embedding_vector: list[float]
    embedding_sha256: str
    raw_audio_deleted: bool
    is_active: bool
    duration_ms: int
    pitch_shift_hz: float
    created_at: str

    def to_dict(self, include_vector: bool = False) -> dict[str, object]:
        data = asdict(self)
        if not include_vector:
            data.pop("embedding_vector", None)
        return data


def _extract_non_reversible_embedding(wav_bytes: bytes) -> tuple[list[float], float]:
    """Compute a deterministic, non-reversible 32-dim mathematical speaker vector
    from PCM statistics (band energies, zero-crossing rates, amplitude moments).
    The original waveform cannot be reconstructed from this summary vector.
    """
    with wave.open(io.BytesIO(wav_bytes), "rb") as wf:
        sample_width = wf.getsampwidth()
        channels = wf.getnchannels()
        sample_rate = wf.getframerate()
        raw = wf.readframes(wf.getnframes())

    if sample_width == 2:
        total = len(raw) // 2
        samples = struct.unpack(f"<{total}h", raw[: total * 2])
        mono = [
            samples[i] / 32768.0
            for i in range(0, len(samples), channels)
        ]
    else:
        mono = [
            (raw[i] - 128) / 128.0
            for i in range(0, len(raw), channels)
        ]

    if not mono:
        raise AudioValidationError("No PCM samples available for embedding extraction.")

    n = len(mono)
    # Partition into 32 overlapping summary windows and compute nonlinear acoustic moments
    vector: list[float] = []
    window = max(1, n // EMBEDDING_DIM)
    zcr_total = 0
    for idx in range(EMBEDDING_DIM):
        start = (idx * n) // EMBEDDING_DIM
        end = min(n, start + window)
        segment = mono[start:end] or [0.0]
        energy = math.sqrt(sum(x * x for x in segment) / len(segment))
        mean_abs = sum(abs(x) for x in segment) / len(segment)
        zcr = sum(
            1
            for a, b in zip(segment, segment[1:])
            if (a >= 0.0) != (b >= 0.0)
        ) / max(1, len(segment) - 1)
        zcr_total += zcr
        # Nonlinear projection combining energy, envelope, and crossing rate
        feature = math.tanh(energy * 3.5 + mean_abs * 1.5 + zcr * 0.8)
        vector.append(round(feature, 6))

    # L2 normalize vector
    norm = math.sqrt(sum(v * v for v in vector)) or 1.0
    normalized = [round(v / norm, 6) for v in vector]

    # Estimate subtle pitch offset in [-35, +35] Hz from average zero-crossing rate
    avg_zcr = zcr_total / EMBEDDING_DIM
    est_freq = avg_zcr * (sample_rate / 2.0)
    pitch_shift = max(-35.0, min(35.0, round((est_freq - 220.0) * 0.05, 2)))
    return normalized, pitch_shift


class VoiceCloningManager:
    """Manages local personal voice cloning slots and strict raw-audio purge."""

    def __init__(self, data_dir: Path) -> None:
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self._store_path = self.data_dir / "voice_slots.json"
        self._lock = threading.Lock()
        self._slots: dict[str, PersonalVoiceSlot] = {}
        self._load()

    def _load(self) -> None:
        if not self._store_path.exists():
            return
        try:
            raw = json.loads(self._store_path.read_text(encoding="utf-8"))
            for item in raw.get("slots", []):
                slot = PersonalVoiceSlot(**item)
                self._slots[slot.slot_id] = slot
        except Exception:
            self._slots = {}

    def _save(self) -> None:
        payload = {"slots": [asdict(s) for s in self._slots.values()]}
        self._store_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    @staticmethod
    def tier_limit(tier: str) -> Optional[int]:
        norm = (tier or "free").strip().lower()
        if norm not in TIER_VOICE_SLOT_CAPS:
            raise ValueError(f"Unknown subscription tier '{tier}'.")
        return TIER_VOICE_SLOT_CAPS[norm]

    def list_slots(self, include_vector: bool = False) -> list[dict[str, object]]:
        with self._lock:
            return [s.to_dict(include_vector=include_vector) for s in self._slots.values()]

    def get_slot(self, slot_id: str) -> Optional[PersonalVoiceSlot]:
        with self._lock:
            return self._slots.get(slot_id)

    def delete_slot(self, slot_id: str) -> bool:
        with self._lock:
            if slot_id in self._slots:
                del self._slots[slot_id]
                self._save()
                return True
            return False

    def clone_voice(
        self,
        *,
        slot_name: str,
        lang: str = "en",
        tier: str = "free",
        reference_wav_path: Optional[str | Path] = None,
        reference_wav_b64: Optional[str] = None,
    ) -> dict[str, object]:
        """Extract non-reversible speaker embedding, enforce tier cap, and
        immediately delete the raw reference WAV file.
        """
        norm_lang = validate_language(lang)
        norm_tier = (tier or "free").strip().lower()
        cap = self.tier_limit(norm_tier)
        clean_name = (slot_name or "").strip()
        if not clean_name:
            raise ValueError("slot_name must not be empty.")

        if reference_wav_path is None and not reference_wav_b64:
            raise AudioValidationError("Either reference_wav_path or reference_wav_b64 is required.")

        # Enforce tier slot cap BEFORE retaining anything
        with self._lock:
            current_count = len(self._slots)
            if cap is not None and current_count >= cap:
                # Still purge temp raw file if caller passed a path on disk
                if reference_wav_path is not None:
                    self._safe_unlink(Path(reference_wav_path))
                raise PlanGatedError(
                    f"Personal voice slot limit reached for tier '{norm_tier}' ({current_count}/{cap}).",
                    tier=norm_tier,
                    limit=cap,
                    current=current_count,
                    feature="personal_voice_cloning",
                )

        raw_path: Optional[Path] = None
        try:
            if reference_wav_path is not None:
                raw_path = Path(reference_wav_path)
                if not raw_path.exists():
                    raise AudioValidationError(f"Reference WAV file not found: {raw_path}")
                wav_bytes = raw_path.read_bytes()
            else:
                assert reference_wav_b64 is not None
                try:
                    wav_bytes = base64.b64decode(reference_wav_b64, validate=True)
                except Exception as exc:
                    raise AudioValidationError(f"Invalid base64 WAV payload: {exc}") from exc
                fd, tmp_name = tempfile.mkstemp(prefix="tetherpane_ref_", suffix=".wav", dir=str(self.data_dir))
                raw_path = Path(tmp_name)
                with os.fdopen(fd, "wb") as handle:
                    handle.write(wav_bytes)

            if len(wav_bytes) > MAX_REFERENCE_BYTES:
                raise AudioValidationError("Reference WAV exceeds maximum 25 MB size.")

            info = inspect_wav_bytes(wav_bytes)
            if info.duration_ms < MIN_REFERENCE_DURATION_MS:
                raise AudioValidationError(
                    f"Reference clip too short ({info.duration_ms}ms < {MIN_REFERENCE_DURATION_MS}ms)."
                )
            if info.duration_ms > MAX_REFERENCE_DURATION_MS:
                raise AudioValidationError(
                    f"Reference clip too long ({info.duration_ms}ms > {MAX_REFERENCE_DURATION_MS}ms)."
                )

            embedding, pitch_shift = _extract_non_reversible_embedding(wav_bytes)
            embedding_json = json.dumps(embedding, separators=(",", ":")).encode("utf-8")
            embedding_sha256 = hashlib.sha256(embedding_json).hexdigest()
        finally:
            if raw_path is not None:
                self._safe_unlink(raw_path)

        raw_deleted = raw_path is None or not raw_path.exists()
        if not raw_deleted:
            raise RuntimeError("Failed to delete raw reference WAV file.")

        slot = PersonalVoiceSlot(
            slot_id=f"pv_{uuid.uuid4().hex[:12]}",
            slot_name=clean_name,
            lang=norm_lang,
            embedding_vector=embedding,
            embedding_sha256=embedding_sha256,
            raw_audio_deleted=True,
            is_active=True,
            duration_ms=info.duration_ms,
            pitch_shift_hz=pitch_shift,
            created_at=datetime.now(timezone.utc).isoformat(),
        )

        with self._lock:
            # Re-check cap under lock to prevent race conditions
            if cap is not None and len(self._slots) >= cap:
                raise PlanGatedError(
                    f"Personal voice slot limit reached for tier '{norm_tier}' ({len(self._slots)}/{cap}).",
                    tier=norm_tier,
                    limit=cap,
                    current=len(self._slots),
                    feature="personal_voice_cloning",
                )
            self._slots[slot.slot_id] = slot
            self._save()

        return {
            "slot_id": slot.slot_id,
            "slot_name": slot.slot_name,
            "lang": slot.lang,
            "embedding_sha256": slot.embedding_sha256,
            "embedding_dim": len(slot.embedding_vector),
            "raw_audio_deleted": slot.raw_audio_deleted,
            "duration_ms": slot.duration_ms,
            "tier": norm_tier,
            "tier_limit": cap,
            "used_slots": len(self._slots),
        }

    @staticmethod
    def _safe_unlink(path: Path) -> None:
        try:
            if path.exists():
                # Overwrite before unlink for defense-in-depth
                try:
                    size = path.stat().st_size
                    if size > 0:
                        with open(path, "r+b") as f:
                            f.write(b"\x00" * min(size, 65536))
                            f.flush()
                except Exception:
                    pass
                path.unlink(missing_ok=True)
        except Exception:
            pass
