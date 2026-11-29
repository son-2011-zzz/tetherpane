"""Tests for offline 7-language STT, 56-voice TTS, credential redaction,
auto-ducking/wake, and local personal voice cloning with raw-audio deletion & tier caps.
"""

from __future__ import annotations

import base64
import tempfile
import unittest
from pathlib import Path

from tetherpane_bridge.stt import (
    SUPPORTED_LANGUAGES,
    AudioValidationError,
    LocalSTTEngine,
    build_pcm_wav,
)
from tetherpane_bridge.tts import (
    VOICE_CATALOG,
    LocalTTSEngine,
    redact_credentials_for_speech,
)
from tetherpane_bridge.voice_cloning import PlanGatedError, VoiceCloningManager


class TestVoiceSubsystems(unittest.TestCase):
    def test_stt_all_seven_languages_and_validation(self) -> None:
        stt = LocalSTTEngine()
        wav = build_pcm_wav(duration_ms=400, sample_rate=16000, freq_hz=440.0, amplitude=0.3)
        self.assertEqual(len(SUPPORTED_LANGUAGES), 7)
        for lang in SUPPORTED_LANGUAGES:
            res = stt.transcribe_bytes(wav, lang=lang)
            self.assertEqual(res.lang, lang)
            self.assertGreaterEqual(res.duration_ms, 390)
            self.assertTrue(len(res.text) > 0)
            self.assertEqual(res.engine, "stdlib_offline_pcm")

        # Silent audio yields empty transcript
        silent_wav = build_pcm_wav(duration_ms=300, amplitude=0.0)
        silent_res = stt.transcribe_bytes(silent_wav, lang="en")
        self.assertEqual(silent_res.text, "")

        # Invalid WAV rejected
        with self.assertRaises(AudioValidationError):
            stt.transcribe_bytes(b"not a wav file", lang="en")

        # Unsupported language rejected
        with self.assertRaises(ValueError):
            stt.transcribe_bytes(wav, lang="es")

    def test_tts_56_voices_auto_ducking_and_hotword(self) -> None:
        self.assertEqual(len(VOICE_CATALOG), 56)
        by_lang: dict[str, int] = {}
        for v in VOICE_CATALOG:
            by_lang[v.lang] = by_lang.get(v.lang, 0) + 1
        self.assertEqual(set(by_lang.keys()), set(SUPPORTED_LANGUAGES))
        for lang, count in by_lang.items():
            self.assertEqual(count, 8, f"Expected 8 voices for {lang}, got {count}")

        duck_events: list[bool] = []
        with tempfile.TemporaryDirectory() as tmp:
            tts = LocalTTSEngine(cache_dir=Path(tmp), duck_callback=duck_events.append)
            tts.set_wake_state(True, phrase="hey tetherpane")
            self.assertTrue(tts.check_hotword("Hey TetherPane open notes"))
            self.assertFalse(tts.check_hotword("just a normal sentence"))

            res = tts.speak("Hello from TetherPane", lang="vi", voice_id="vi_claire")
            self.assertEqual(res.lang, "vi")
            self.assertEqual(res.voice_id, "vi_claire")
            self.assertTrue(res.ducked)
            self.assertTrue(Path(res.wav_path).exists())
            self.assertEqual(duck_events, [True, False])

            stop_res = tts.stop()
            self.assertTrue(stop_res["stopped"])

    def test_credential_redaction_before_speech(self) -> None:
        raw = (
            "Login with password=SuperSecret99! and mat khau: BiMat2026 "
            "using sk-proj-AbCdEf1234567890, AIzaSyDummyKey123456789, "
            "ghp_1234567890abcdef123456, Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig123456 "
            "for alice.dev@example.com."
        )
        redacted = redact_credentials_for_speech(raw)
        for secret in (
            "SuperSecret99!",
            "BiMat2026",
            "sk-proj-AbCdEf1234567890",
            "AIzaSyDummyKey123456789",
            "ghp_1234567890abcdef123456",
            "eyJhbGciOiJIUzI1NiJ9",
            "alice.dev@example.com",
        ):
            self.assertNotIn(secret, redacted)
        self.assertIn("[redacted]", redacted)

        with tempfile.TemporaryDirectory() as tmp:
            tts = LocalTTSEngine(cache_dir=Path(tmp))
            res = tts.speak("Your password=TopSecret123 and key sk-testsecret999999", lang="en")
            self.assertNotIn("TopSecret123", res.redacted_text)
            self.assertNotIn("sk-testsecret999999", res.redacted_text)
            self.assertIn("password_kv", res.redacted_categories)
            self.assertIn("api_key", res.redacted_categories)

    def test_voice_cloning_raw_wav_deletion_and_tier_caps(self) -> None:
        wav_bytes = build_pcm_wav(duration_ms=600, sample_rate=16000, freq_hz=260.0, amplitude=0.35)
        wav_b64 = base64.b64encode(wav_bytes).decode("ascii")

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            cloner = VoiceCloningManager(tmp_path / "data")

            # 1. Clone via explicit file path -> raw WAV MUST be deleted immediately
            ref_file = tmp_path / "reference_sample.wav"
            ref_file.write_bytes(wav_bytes)
            self.assertTrue(ref_file.exists())

            slot1 = cloner.clone_voice(
                slot_name="My Primary Voice",
                lang="en",
                tier="free",
                reference_wav_path=ref_file,
            )
            self.assertTrue(slot1["raw_audio_deleted"])
            self.assertFalse(ref_file.exists(), "Raw reference WAV file must be unlinked immediately!")
            self.assertEqual(len(slot1["embedding_sha256"]), 64)
            self.assertEqual(slot1["embedding_dim"], 32)

            # 2. Free cap (1) blocks 2nd slot with structured plan_gated error
            with self.assertRaises(PlanGatedError) as ctx:
                cloner.clone_voice(
                    slot_name="Second Voice",
                    lang="vi",
                    tier="free",
                    reference_wav_b64=wav_b64,
                )
            self.assertEqual(ctx.exception.code, "plan_gated")
            self.assertEqual(ctx.exception.limit, 1)

            # 3. Pro cap (2) allows 2nd slot, blocks 3rd
            cloner.clone_voice(slot_name="Pro Slot 2", lang="vi", tier="pro", reference_wav_b64=wav_b64)
            with self.assertRaises(PlanGatedError) as ctx:
                cloner.clone_voice(slot_name="Pro Slot 3", lang="fr", tier="pro", reference_wav_b64=wav_b64)
            self.assertEqual(ctx.exception.limit, 2)

            # 4. Premium cap (5) allows slots 3..5, blocks 6th
            for idx in range(3, 6):
                cloner.clone_voice(
                    slot_name=f"Premium Slot {idx}",
                    lang="de",
                    tier="premium",
                    reference_wav_b64=wav_b64,
                )
            with self.assertRaises(PlanGatedError) as ctx:
                cloner.clone_voice(slot_name="Premium Slot 6", lang="ja", tier="premium", reference_wav_b64=wav_b64)
            self.assertEqual(ctx.exception.limit, 5)

            # 5. Ultra (unlimited) allows 6th and 7th slots
            slot6 = cloner.clone_voice(slot_name="Ultra Slot 6", lang="ko", tier="ultra", reference_wav_b64=wav_b64)
            slot7 = cloner.clone_voice(slot_name="Ultra Slot 7", lang="zh", tier="ultra", reference_wav_b64=wav_b64)
            self.assertTrue(slot6["raw_audio_deleted"])
            self.assertTrue(slot7["raw_audio_deleted"])
            self.assertEqual(len(cloner.list_slots()), 7)

            # Confirm zero leftover staged .wav files in data dir
            leftover_wavs = list((tmp_path / "data").glob("*.wav"))
            self.assertEqual(leftover_wavs, [])


if __name__ == "__main__":
    unittest.main()
