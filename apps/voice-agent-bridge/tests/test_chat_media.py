"""Tests for multi-conversation chat sync and tiered chunked media uploads."""

from __future__ import annotations

import base64
import hashlib
import tempfile
import unittest
from pathlib import Path

from tetherpane_bridge.conversations import ConversationNotFoundError, ConversationStore
from tetherpane_bridge.media_sync import ChunkedMediaManager, MediaIntegrityError
from tetherpane_bridge.voice_cloning import PlanGatedError


class TestChatAndMediaSync(unittest.TestCase):
    def test_conversation_crud_pin_star_archive_and_persistence(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            data_dir = Path(tmp)
            store = ConversationStore(data_dir)

            c1 = store.create("Alpha Notes", brain_source="agent")
            c2 = store.create("Beta Research", brain_source="api_byok")

            # Pin c1 and verify it sorts first
            store.pin(c1["id"], True)
            store.star(c1["id"], True)
            store.rename(c1["id"], "Alpha Renamed")
            store.add_message(c1["id"], role="user", content="Hello bridge", lang="en")
            store.add_message(c1["id"], role="assistant", content="Hi there", lang="en")

            listed = store.list_conversations()
            self.assertEqual(listed[0]["id"], c1["id"])
            self.assertEqual(listed[0]["title"], "Alpha Renamed")
            self.assertTrue(listed[0]["is_pinned"])
            self.assertTrue(listed[0]["is_starred"])
            self.assertEqual(listed[0]["message_count"], 2)

            # Archive c2 -> hidden from default list, shown with include_archived=True
            store.archive(c2["id"], True)
            self.assertEqual(len(store.list_conversations(include_archived=False)), 1)
            self.assertEqual(len(store.list_conversations(include_archived=True)), 2)

            # Reload from disk to confirm JSON persistence
            reloaded = ConversationStore(data_dir)
            msgs = reloaded.list_messages(c1["id"])
            self.assertEqual(len(msgs), 2)
            self.assertEqual(msgs[0]["content"], "Hello bridge")

            # Delete c2
            del_res = reloaded.delete(c2["id"])
            self.assertTrue(del_res["deleted"])
            with self.assertRaises(ConversationNotFoundError):
                reloaded.get(c2["id"])

    def test_chunked_media_sha256_abort_and_tier_limits(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            mgr = ChunkedMediaManager(Path(tmp))

            # 1. Valid multi-chunk upload with SHA-256 verification
            payload = b"TetherPane-Video-Frame-" * 1500  # ~33 KB
            digest = hashlib.sha256(payload).hexdigest()
            chunk_size = 10_000
            init = mgr.init_upload(
                file_name="clip.mp4",
                mime_type="video/mp4",
                total_bytes=len(payload),
                sha256_hex=digest,
                tier="free",
                chunk_size=chunk_size,
            )
            self.assertEqual(init["chunk_count"], 4)

            for idx in range(init["chunk_count"]):
                part = payload[idx * chunk_size : (idx + 1) * chunk_size]
                mgr.upload_chunk(
                    upload_id=init["upload_id"],
                    index=idx,
                    chunk_b64=base64.b64encode(part).decode("ascii"),
                )

            done = mgr.complete_upload(init["upload_id"])
            self.assertEqual(done["status"], "completed")
            self.assertEqual(done["sha256_hex"], digest)
            self.assertEqual(done["size_bytes"], len(payload))
            self.assertEqual(Path(done["stored_path"]).read_bytes(), payload)

            # 2. SHA-256 mismatch rejected
            bad_init = mgr.init_upload(
                file_name="corrupt.bin",
                total_bytes=12,
                sha256_hex="0" * 64,
                tier="free",
                chunk_size=12,
            )
            mgr.upload_chunk(upload_id=bad_init["upload_id"], index=0, chunk_bytes=b"hello world!")
            with self.assertRaises(MediaIntegrityError):
                mgr.complete_upload(bad_init["upload_id"])

            # 3. Abort cleans up staging
            abort_init = mgr.init_upload(file_name="cancel.mp4", total_bytes=100, tier="free", chunk_size=50)
            mgr.upload_chunk(upload_id=abort_init["upload_id"], index=0, chunk_bytes=b"x" * 50)
            aborted = mgr.abort_upload(abort_init["upload_id"])
            self.assertTrue(aborted["aborted"])
            self.assertEqual(aborted["status"], "aborted")

            # 4. Tier limits: Free=5MB, Pro=20MB, Premium/Ultra=unlimited
            five_mb = 5 * 1024 * 1024
            twenty_mb = 20 * 1024 * 1024

            # Free allows exactly 5MB, rejects 5MB + 1
            free_ok = mgr.init_upload(file_name="f.bin", total_bytes=five_mb, tier="free")
            mgr.abort_upload(free_ok["upload_id"])
            with self.assertRaises(PlanGatedError) as ctx_free:
                mgr.init_upload(file_name="big_free.mp4", total_bytes=five_mb + 1, tier="free")
            self.assertEqual(ctx_free.exception.code, "plan_gated")
            self.assertEqual(ctx_free.exception.limit, five_mb)

            # Pro allows 20MB, rejects 20MB + 1
            pro_ok = mgr.init_upload(file_name="p.bin", total_bytes=twenty_mb, tier="pro")
            mgr.abort_upload(pro_ok["upload_id"])
            with self.assertRaises(PlanGatedError) as ctx_pro:
                mgr.init_upload(file_name="big_pro.mp4", total_bytes=twenty_mb + 1, tier="pro")
            self.assertEqual(ctx_pro.exception.code, "plan_gated")
            self.assertEqual(ctx_pro.exception.limit, twenty_mb)

            # Premium & Ultra allow 500 MB chunked
            prem_ok = mgr.init_upload(file_name="4k.mp4", total_bytes=500 * 1024 * 1024, tier="premium")
            self.assertIsNone(prem_ok["tier_byte_limit"])
            mgr.abort_upload(prem_ok["upload_id"])

            ultra_ok = mgr.init_upload(file_name="8k.mp4", total_bytes=2 * 1024 * 1024 * 1024, tier="ultra")
            self.assertIsNone(ultra_ok["tier_byte_limit"])
            mgr.abort_upload(ultra_ok["upload_id"])


if __name__ == "__main__":
    unittest.main()
