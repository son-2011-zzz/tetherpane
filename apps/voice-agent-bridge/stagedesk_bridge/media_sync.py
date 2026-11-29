"""Tiered chunked file, image, and video upload manager with SHA-256 verification.

Tier size limits:
  - free: 5 MiB (5 * 1024 * 1024 bytes)
  - pro: 20 MiB (20 * 1024 * 1024 bytes)
  - premium: unlimited chunked (None)
  - ultra: unlimited chunked (None)
"""

from __future__ import annotations

import base64
import hashlib
import json
import math
import re
import shutil
import threading
import uuid
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

from .voice_cloning import PlanGatedError

TIER_MEDIA_BYTE_LIMITS: dict[str, Optional[int]] = {
    "free": 5 * 1024 * 1024,
    "pro": 20 * 1024 * 1024,
    "premium": None,
    "ultra": None,
}

DEFAULT_CHUNK_SIZE = 256 * 1024  # 256 KiB


class MediaUploadError(ValueError):
    """Base error for chunked media upload validation/lifecycle failures."""

    def __init__(self, message: str, code: str = "media_upload_error") -> None:
        super().__init__(message)
        self.code = code


class MediaIntegrityError(MediaUploadError):
    """Raised when the assembled upload SHA-256 does not match the expected digest."""

    def __init__(self, expected: str, actual: str) -> None:
        super().__init__(
            f"SHA-256 mismatch: expected {expected}, got {actual}.",
            code="sha256_mismatch",
        )
        self.expected = expected
        self.actual = actual


def _utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


def _safe_filename(name: str) -> str:
    base = Path(name or "upload.bin").name
    cleaned = re.sub(r"[^A-Za-z0-9._-]+", "_", base).strip("._")
    return cleaned or "upload.bin"


@dataclass
class UploadSession:
    upload_id: str
    file_name: str
    mime_type: str
    total_bytes: int
    chunk_size: int
    chunk_count: int
    tier: str
    conversation_id: Optional[str] = None
    expected_sha256: Optional[str] = None
    uploaded_indices: list[int] = field(default_factory=list)
    received_bytes: int = 0
    status: str = "pending"
    media_id: Optional[str] = None
    sha256_hex: Optional[str] = None
    stored_path: Optional[str] = None
    created_at: str = field(default_factory=_utc_now)
    updated_at: str = field(default_factory=_utc_now)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["uploaded_chunks"] = len(self.uploaded_indices)
        return data


class ChunkedMediaManager:
    """Handles init, chunk, complete, and abort for tiered media uploads."""

    def __init__(self, data_dir: Path) -> None:
        self.data_dir = Path(data_dir)
        self._staging_dir = self.data_dir / "media_staging"
        self._store_dir = self.data_dir / "media_store"
        self._index_path = self.data_dir / "media_uploads.json"
        self._staging_dir.mkdir(parents=True, exist_ok=True)
        self._store_dir.mkdir(parents=True, exist_ok=True)
        self._lock = threading.Lock()
        self._sessions: dict[str, UploadSession] = {}
        self._load()

    def _load(self) -> None:
        if not self._index_path.exists():
            return
        try:
            raw = json.loads(self._index_path.read_text(encoding="utf-8"))
            for item in raw.get("sessions", []):
                item.pop("uploaded_chunks", None)
                session = UploadSession(**item)
                self._sessions[session.upload_id] = session
        except Exception:
            self._sessions = {}

    def _save(self) -> None:
        payload = {"sessions": [s.to_dict() for s in self._sessions.values()]}
        self._index_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    @staticmethod
    def tier_limit(tier: str) -> Optional[int]:
        norm = (tier or "free").strip().lower()
        if norm not in TIER_MEDIA_BYTE_LIMITS:
            raise ValueError(f"Unknown subscription tier '{tier}'.")
        return TIER_MEDIA_BYTE_LIMITS[norm]

    def init_upload(
        self,
        *,
        file_name: str,
        mime_type: str = "application/octet-stream",
        total_bytes: int,
        sha256_hex: Optional[str] = None,
        tier: str = "free",
        conversation_id: Optional[str] = None,
        chunk_size: int = DEFAULT_CHUNK_SIZE,
    ) -> dict[str, Any]:
        if total_bytes < 0:
            raise MediaUploadError("total_bytes must be non-negative.")
        if chunk_size <= 0:
            raise MediaUploadError("chunk_size must be positive.")

        norm_tier = (tier or "free").strip().lower()
        limit = self.tier_limit(norm_tier)
        if limit is not None and total_bytes > limit:
            raise PlanGatedError(
                f"Upload size {total_bytes} bytes exceeds tier '{norm_tier}' limit of {limit} bytes.",
                tier=norm_tier,
                limit=limit,
                current=total_bytes,
                feature="chunked_media_upload",
            )

        clean_name = _safe_filename(file_name)
        chunk_count = max(1, math.ceil(total_bytes / chunk_size)) if total_bytes > 0 else 1
        upload_id = f"upl_{uuid.uuid4().hex[:12]}"
        expected = sha256_hex.strip().lower() if sha256_hex else None
        if expected is not None and not re.fullmatch(r"[0-9a-f]{64}", expected):
            raise MediaUploadError("sha256_hex must be a 64-character lowercase hex digest.")

        session = UploadSession(
            upload_id=upload_id,
            file_name=clean_name,
            mime_type=(mime_type or "application/octet-stream").strip(),
            total_bytes=total_bytes,
            chunk_size=chunk_size,
            chunk_count=chunk_count,
            tier=norm_tier,
            conversation_id=conversation_id,
            expected_sha256=expected,
        )
        (self._staging_dir / upload_id).mkdir(parents=True, exist_ok=True)
        with self._lock:
            self._sessions[upload_id] = session
            self._save()

        return {
            "upload_id": session.upload_id,
            "file_name": session.file_name,
            "mime_type": session.mime_type,
            "total_bytes": session.total_bytes,
            "chunk_size": session.chunk_size,
            "chunk_count": session.chunk_count,
            "tier": session.tier,
            "tier_byte_limit": limit,
            "status": session.status,
        }

    def upload_chunk(
        self,
        *,
        upload_id: str,
        index: int,
        chunk_bytes: Optional[bytes] = None,
        chunk_b64: Optional[str] = None,
    ) -> dict[str, Any]:
        if chunk_bytes is None:
            if chunk_b64 is None:
                raise MediaUploadError("Either chunk_bytes or chunk_b64 is required.")
            try:
                raw_chunk = base64.b64decode(chunk_b64, validate=True)
            except Exception as exc:
                raise MediaUploadError(f"Invalid base64 chunk: {exc}") from exc
        else:
            raw_chunk = bytes(chunk_bytes)

        with self._lock:
            session = self._require(upload_id)
            if session.status not in ("pending", "uploading"):
                raise MediaUploadError(
                    f"Cannot upload chunk to session in status '{session.status}'.",
                    code="invalid_session_state",
                )
            if not (0 <= index < session.chunk_count):
                raise MediaUploadError(
                    f"Chunk index {index} out of range 0..{session.chunk_count - 1}.",
                    code="chunk_index_out_of_range",
                )

            limit = self.tier_limit(session.tier)
            chunk_path = self._staging_dir / upload_id / f"chunk_{index:06d}.part"
            existing_size = chunk_path.stat().st_size if chunk_path.exists() else 0
            projected_bytes = session.received_bytes - existing_size + len(raw_chunk)
            if limit is not None and projected_bytes > limit:
                raise PlanGatedError(
                    f"Cumulative uploaded bytes ({projected_bytes}) exceed tier '{session.tier}' limit ({limit}).",
                    tier=session.tier,
                    limit=limit,
                    current=projected_bytes,
                    feature="chunked_media_upload",
                )

            chunk_path.parent.mkdir(parents=True, exist_ok=True)
            chunk_path.write_bytes(raw_chunk)
            if index not in session.uploaded_indices:
                session.uploaded_indices.append(index)
                session.uploaded_indices.sort()
            session.received_bytes = projected_bytes
            session.status = "uploading"
            session.updated_at = _utc_now()
            self._save()

            return {
                "upload_id": session.upload_id,
                "index": index,
                "chunk_bytes": len(raw_chunk),
                "uploaded_chunks": len(session.uploaded_indices),
                "chunk_count": session.chunk_count,
                "received_bytes": session.received_bytes,
                "status": session.status,
            }

    def complete_upload(
        self,
        upload_id: str,
        expected_sha256: Optional[str] = None,
    ) -> dict[str, Any]:
        with self._lock:
            session = self._require(upload_id)
            if session.status == "aborted":
                raise MediaUploadError("Cannot complete an aborted upload.", code="upload_aborted")
            if session.status == "completed":
                return {
                    "media_id": session.media_id,
                    "upload_id": session.upload_id,
                    "file_name": session.file_name,
                    "mime_type": session.mime_type,
                    "size_bytes": session.received_bytes,
                    "sha256_hex": session.sha256_hex,
                    "stored_path": session.stored_path,
                    "conversation_id": session.conversation_id,
                    "status": "completed",
                }

            missing = [
                i for i in range(session.chunk_count) if i not in session.uploaded_indices
            ]
            if missing:
                raise MediaUploadError(
                    f"Missing chunks before completion: {missing[:10]}",
                    code="missing_chunks",
                )

            media_id = f"med_{uuid.uuid4().hex[:12]}"
            dest_path = self._store_dir / f"{media_id}_{session.file_name}"
            hasher = hashlib.sha256()
            assembled_bytes = 0
            stage_dir = self._staging_dir / upload_id

            with open(dest_path, "wb") as out:
                for idx in range(session.chunk_count):
                    part_path = stage_dir / f"chunk_{idx:06d}.part"
                    data = part_path.read_bytes()
                    out.write(data)
                    hasher.update(data)
                    assembled_bytes += len(data)

            actual_sha256 = hasher.hexdigest()
            check_sha256 = (expected_sha256 or session.expected_sha256 or "").strip().lower() or None
            if check_sha256 is not None and actual_sha256 != check_sha256:
                dest_path.unlink(missing_ok=True)
                raise MediaIntegrityError(expected=check_sha256, actual=actual_sha256)

            limit = self.tier_limit(session.tier)
            if limit is not None and assembled_bytes > limit:
                dest_path.unlink(missing_ok=True)
                raise PlanGatedError(
                    f"Assembled media size {assembled_bytes} exceeds tier '{session.tier}' limit {limit}.",
                    tier=session.tier,
                    limit=limit,
                    current=assembled_bytes,
                    feature="chunked_media_upload",
                )

            shutil.rmtree(stage_dir, ignore_errors=True)
            session.media_id = media_id
            session.sha256_hex = actual_sha256
            session.stored_path = str(dest_path)
            session.received_bytes = assembled_bytes
            session.status = "completed"
            session.updated_at = _utc_now()
            self._save()

            return {
                "media_id": media_id,
                "upload_id": session.upload_id,
                "file_name": session.file_name,
                "mime_type": session.mime_type,
                "size_bytes": assembled_bytes,
                "sha256_hex": actual_sha256,
                "stored_path": str(dest_path),
                "conversation_id": session.conversation_id,
                "status": "completed",
            }

    def abort_upload(self, upload_id: str) -> dict[str, Any]:
        with self._lock:
            session = self._require(upload_id)
            stage_dir = self._staging_dir / upload_id
            shutil.rmtree(stage_dir, ignore_errors=True)
            session.status = "aborted"
            session.updated_at = _utc_now()
            self._save()
            return {
                "upload_id": session.upload_id,
                "status": "aborted",
                "aborted": True,
            }

    def get_session(self, upload_id: str) -> dict[str, Any]:
        with self._lock:
            return self._require(upload_id).to_dict()

    def list_sessions(self) -> list[dict[str, Any]]:
        with self._lock:
            return [s.to_dict() for s in self._sessions.values()]

    def _require(self, upload_id: str) -> UploadSession:
        session = self._sessions.get(upload_id)
        if session is None:
            raise MediaUploadError(f"Upload session not found: {upload_id}", code="upload_not_found")
        return session
