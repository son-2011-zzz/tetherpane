"""Multi-conversation chat history store with create/rename/pin/star/archive/delete
operations, Dual-Brain metadata (``agent`` vs ``api_byok``), and JSON persistence.
"""

from __future__ import annotations

import json
import threading
import uuid
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

VALID_BRAIN_SOURCES = ("agent", "api_byok")
VALID_ROLES = ("user", "assistant", "system", "tool")


def _utc_now() -> str:
    return datetime.now(timezone.utc).isoformat()


@dataclass
class ChatMessage:
    id: str
    conversation_id: str
    role: str
    content: str
    lang: str = "en"
    audio_duration_ms: Optional[int] = None
    metadata: dict[str, Any] = field(default_factory=dict)
    created_at: str = field(default_factory=_utc_now)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class Conversation:
    id: str
    title: str
    is_pinned: bool = False
    is_starred: bool = False
    is_archived: bool = False
    brain_source: str = "agent"
    host_id: str = "local-host"
    last_message_at: Optional[str] = None
    created_at: str = field(default_factory=_utc_now)
    updated_at: str = field(default_factory=_utc_now)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


class ConversationNotFoundError(KeyError):
    """Raised when a requested conversation ID does not exist."""


class ConversationStore:
    """Thread-safe multi-conversation store backed by a JSON file."""

    def __init__(self, data_dir: Path) -> None:
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self._store_path = self.data_dir / "conversations.json"
        self._lock = threading.Lock()
        self._conversations: dict[str, Conversation] = {}
        self._messages: dict[str, list[ChatMessage]] = {}
        self._load()

    def _load(self) -> None:
        if not self._store_path.exists():
            return
        try:
            raw = json.loads(self._store_path.read_text(encoding="utf-8"))
            for c_data in raw.get("conversations", []):
                conv = Conversation(**c_data)
                self._conversations[conv.id] = conv
            for cid, msgs in raw.get("messages", {}).items():
                self._messages[cid] = [ChatMessage(**m) for m in msgs]
        except Exception:
            self._conversations = {}
            self._messages = {}

    def _save(self) -> None:
        payload = {
            "conversations": [c.to_dict() for c in self._conversations.values()],
            "messages": {
                cid: [m.to_dict() for m in msgs]
                for cid, msgs in self._messages.items()
            },
        }
        self._store_path.write_text(json.dumps(payload, indent=2), encoding="utf-8")

    def create(
        self,
        title: str = "New Conversation",
        *,
        brain_source: str = "agent",
        host_id: str = "local-host",
    ) -> dict[str, Any]:
        clean_title = (title or "").strip() or "New Conversation"
        source = (brain_source or "agent").strip().lower()
        if source not in VALID_BRAIN_SOURCES:
            raise ValueError(
                f"Invalid brain_source '{brain_source}'. Expected one of {VALID_BRAIN_SOURCES}."
            )
        now = _utc_now()
        conv = Conversation(
            id=f"conv_{uuid.uuid4().hex[:12]}",
            title=clean_title,
            brain_source=source,
            host_id=host_id,
            created_at=now,
            updated_at=now,
        )
        with self._lock:
            self._conversations[conv.id] = conv
            self._messages[conv.id] = []
            self._save()
        return conv.to_dict()

    def list_conversations(self, include_archived: bool = False) -> list[dict[str, Any]]:
        with self._lock:
            items = [
                c
                for c in self._conversations.values()
                if include_archived or not c.is_archived
            ]
            items.sort(key=lambda c: (c.is_pinned, c.updated_at), reverse=True)
            result: list[dict[str, Any]] = []
            for c in items:
                entry = c.to_dict()
                entry["message_count"] = len(self._messages.get(c.id, []))
                result.append(entry)
            return result

    def get(self, conversation_id: str) -> dict[str, Any]:
        with self._lock:
            conv = self._conversations.get(conversation_id)
            if conv is None:
                raise ConversationNotFoundError(f"Conversation not found: {conversation_id}")
            entry = conv.to_dict()
            entry["message_count"] = len(self._messages.get(conv.id, []))
            return entry

    def rename(self, conversation_id: str, title: str) -> dict[str, Any]:
        clean_title = (title or "").strip()
        if not clean_title:
            raise ValueError("Conversation title must not be empty.")
        with self._lock:
            conv = self._require(conversation_id)
            conv.title = clean_title
            conv.updated_at = _utc_now()
            self._save()
            return conv.to_dict()

    def pin(self, conversation_id: str, value: bool = True) -> dict[str, Any]:
        with self._lock:
            conv = self._require(conversation_id)
            conv.is_pinned = bool(value)
            conv.updated_at = _utc_now()
            self._save()
            return conv.to_dict()

    def star(self, conversation_id: str, value: bool = True) -> dict[str, Any]:
        with self._lock:
            conv = self._require(conversation_id)
            conv.is_starred = bool(value)
            conv.updated_at = _utc_now()
            self._save()
            return conv.to_dict()

    def archive(self, conversation_id: str, value: bool = True) -> dict[str, Any]:
        with self._lock:
            conv = self._require(conversation_id)
            conv.is_archived = bool(value)
            conv.updated_at = _utc_now()
            self._save()
            return conv.to_dict()

    def set_brain_source(self, conversation_id: str, brain_source: str) -> dict[str, Any]:
        source = (brain_source or "").strip().lower()
        if source not in VALID_BRAIN_SOURCES:
            raise ValueError(f"Invalid brain_source '{brain_source}'.")
        with self._lock:
            conv = self._require(conversation_id)
            conv.brain_source = source
            conv.updated_at = _utc_now()
            self._save()
            return conv.to_dict()

    def delete(self, conversation_id: str) -> dict[str, Any]:
        with self._lock:
            self._require(conversation_id)
            del self._conversations[conversation_id]
            self._messages.pop(conversation_id, None)
            self._save()
            return {"deleted": True, "conversation_id": conversation_id}

    def add_message(
        self,
        conversation_id: str,
        *,
        role: str,
        content: str,
        lang: str = "en",
        audio_duration_ms: Optional[int] = None,
        metadata: Optional[dict[str, Any]] = None,
    ) -> dict[str, Any]:
        norm_role = (role or "").strip().lower()
        if norm_role not in VALID_ROLES:
            raise ValueError(f"Invalid message role '{role}'.")
        now = _utc_now()
        msg = ChatMessage(
            id=f"msg_{uuid.uuid4().hex[:12]}",
            conversation_id=conversation_id,
            role=norm_role,
            content=content,
            lang=lang,
            audio_duration_ms=audio_duration_ms,
            metadata=dict(metadata or {}),
            created_at=now,
        )
        with self._lock:
            conv = self._require(conversation_id)
            self._messages.setdefault(conversation_id, []).append(msg)
            conv.last_message_at = now
            conv.updated_at = now
            self._save()
        return msg.to_dict()

    def list_messages(self, conversation_id: str, *, allow_missing: bool = False) -> list[dict[str, Any]]:
        with self._lock:
            if not allow_missing:
                self._require(conversation_id)
            return [m.to_dict() for m in self._messages.get(conversation_id, [])]

    def dispatch_action(self, payload: dict[str, Any]) -> dict[str, Any]:
        """Unified dispatcher for POST /local/v1/conversations."""
        action = str(payload.get("action") or "create").strip().lower()
        cid = str(payload.get("conversation_id") or "").strip()
        if action == "create":
            return {
                "conversation": self.create(
                    title=str(payload.get("title") or "New Conversation"),
                    brain_source=str(payload.get("brain_source") or "agent"),
                    host_id=str(payload.get("host_id") or "local-host"),
                )
            }
        if action == "rename":
            return {"conversation": self.rename(cid, str(payload.get("title") or ""))}
        if action == "pin":
            return {"conversation": self.pin(cid, bool(payload.get("value", True)))}
        if action == "star":
            return {"conversation": self.star(cid, bool(payload.get("value", True)))}
        if action == "archive":
            return {"conversation": self.archive(cid, bool(payload.get("value", True)))}
        if action == "set_brain_source":
            return {
                "conversation": self.set_brain_source(
                    cid, str(payload.get("brain_source") or "agent")
                )
            }
        if action == "delete":
            return self.delete(cid)
        raise ValueError(f"Unsupported conversation action: '{action}'.")

    def _require(self, conversation_id: str) -> Conversation:
        conv = self._conversations.get(conversation_id)
        if conv is None:
            raise ConversationNotFoundError(f"Conversation not found: {conversation_id}")
        return conv
