"""Local loopback ThreadingHTTPServer (127.0.0.1) serving TetherPane /local/v1/*
REST endpoints, /local/v1/mcp JSON-RPC, /health, and clean-room S17-S20 HTML UI.
"""

from __future__ import annotations

import json
import re
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any, Optional
from urllib.parse import parse_qs, urlparse

from .brain import BrainConfigError
from .conversations import ConversationNotFoundError
from .ide_linker import detect_ides, link_ides
from .mcp_server import BridgeContext, MCPServer, SERVER_NAME, SERVER_VERSION
from .media_sync import MediaIntegrityError, MediaUploadError
from .playbooks import PlaybookVerificationError
from .stt import AudioValidationError
from .tts import VOICE_CATALOG
from .ui import render_screen, transcript_payload
from .voice_cloning import PlanGatedError
from .workflow_graph import WorkflowError

_CONV_MESSAGES_RE = re.compile(r"^/local/v1/conversations/([^/]+)/messages$")


class TetherPaneHTTPServer(ThreadingHTTPServer):
    """ThreadingHTTPServer holding a shared BridgeContext and MCPServer."""

    allow_reuse_address = True

    def __init__(
        self,
        server_address: tuple[str, int],
        context: BridgeContext,
    ) -> None:
        self.context = context
        self.mcp = MCPServer(context)
        super().__init__(server_address, TetherPaneRequestHandler)


class TetherPaneRequestHandler(BaseHTTPRequestHandler):
    server: TetherPaneHTTPServer  # type: ignore[assignment]

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A003
        # Keep local bridge quiet during automated tests unless overridden
        return

    def _send_json(self, status: int, payload: Any) -> None:
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(raw)

    def _send_html(self, status: int, html_body: str) -> None:
        raw = html_body.encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _read_json_body(self) -> dict[str, Any]:
        length = int(self.headers.get("Content-Length") or "0")
        if length <= 0:
            return {}
        raw = self.rfile.read(length)
        if not raw.strip():
            return {}
        parsed = json.loads(raw.decode("utf-8"))
        if not isinstance(parsed, dict):
            raise ValueError("Request body must be a JSON object.")
        return parsed

    def do_GET(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        path = parsed.path
        qs = parse_qs(parsed.query)
        ctx = self.server.context

        try:
            if path == "/health":
                self._send_json(
                    HTTPStatus.OK,
                    {
                        "status": "ok",
                        "service": SERVER_NAME,
                        "version": SERVER_VERSION,
                        "tools": len(self.server.mcp.list_tools()),
                        "voices": len(VOICE_CATALOG),
                    },
                )
                return

            if path in ("/", "/voice", "/chat", "/mcp", "/playbooks", "/agents", "/workflows"):
                self._send_html(HTTPStatus.OK, render_screen(path, ctx))
                return

            if path == "/local/v1/voice/catalog":
                lang = qs.get("lang", [None])[0]
                self._send_json(
                    HTTPStatus.OK,
                    {
                        "voices": ctx.tts.list_voices(lang=lang),
                        "total_voices": len(VOICE_CATALOG),
                        "personal_slots": ctx.cloning.list_slots(),
                        "audio_state": ctx.tts.get_audio_state(),
                    },
                )
                return

            if path == "/local/v1/conversations":
                include_archived = qs.get("include_archived", ["false"])[0].lower() == "true"
                self._send_json(
                    HTTPStatus.OK,
                    {"conversations": ctx.conversations.list_conversations(include_archived=include_archived)},
                )
                return

            m = _CONV_MESSAGES_RE.match(path)
            if m:
                cid = m.group(1)
                self._send_json(
                    HTTPStatus.OK,
                    {"conversation_id": cid, "messages": ctx.conversations.list_messages(cid)},
                )
                return

            if path == "/local/v1/playbooks":
                kind = qs.get("kind", [None])[0]
                target = qs.get("target", [None])[0]
                query = qs.get("query", [None])[0] or target
                items = ctx.playbooks.list_playbooks(kind=kind, query=query)
                self._send_json(
                    HTTPStatus.OK,
                    {"verified": True, "count": len(items), "playbooks": items},
                )
                return

            if path == "/local/v1/ide/detect":
                target_root = qs.get("target_root", [None])[0]
                self._send_json(
                    HTTPStatus.OK,
                    {"ides": detect_ides(target_root=target_root)},
                )
                return

            if path == "/local/v1/workflows":
                self._send_json(
                    HTTPStatus.OK,
                    {"graphs": ctx.workflows.list_graphs()},
                )
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Route not found: {path}", "code": "not_found"})
        except Exception as exc:
            self._handle_exception(exc)

    def do_POST(self) -> None:  # noqa: N802
        parsed = urlparse(self.path)
        path = parsed.path
        ctx = self.server.context

        try:
            body = self._read_json_body()

            if path == "/local/v1/voice/transcribe":
                res = ctx.stt.transcribe_base64(
                    str(body.get("audio_wav_b64") or ""),
                    lang=str(body.get("lang") or "en"),
                )
                self._send_json(HTTPStatus.OK, res.to_dict())
                return

            if path == "/local/v1/voice/speak":
                slot_pitch = 0.0
                slot_id = body.get("voice_slot_id")
                if slot_id:
                    slot = ctx.cloning.get_slot(str(slot_id))
                    if slot is not None:
                        slot_pitch = slot.pitch_shift_hz
                res = ctx.tts.speak(
                    text=str(body.get("text") or ""),
                    lang=str(body.get("lang") or "en"),
                    voice_id=body.get("voice_id"),
                    voice_slot_id=slot_id,
                    speaker_pitch_shift=slot_pitch,
                )
                self._send_json(
                    HTTPStatus.OK,
                    {**res.to_dict(), "transcript": transcript_payload("Spoken transcript", res.redacted_text)},
                )
                return

            if path == "/local/v1/voice/stop":
                self._send_json(HTTPStatus.OK, ctx.tts.stop())
                return

            if path == "/local/v1/voice/clone":
                res = ctx.cloning.clone_voice(
                    slot_name=str(body.get("slot_name") or ""),
                    lang=str(body.get("lang") or "en"),
                    tier=str(body.get("tier") or "free"),
                    reference_wav_path=body.get("reference_wav_path"),
                    reference_wav_b64=body.get("reference_wav_b64"),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/conversations":
                self._send_json(HTTPStatus.OK, ctx.conversations.dispatch_action(body))
                return

            m = _CONV_MESSAGES_RE.match(path)
            if m:
                cid = m.group(1)
                text = str(body.get("text") or body.get("content") or "").strip()
                lang = str(body.get("lang") or "en")
                conv = ctx.conversations.get(cid)
                brain_source = str(body.get("brain_source") or conv["brain_source"])
                user_msg = ctx.conversations.add_message(
                    cid,
                    role="user",
                    content=text,
                    lang=lang,
                    audio_duration_ms=body.get("audio_duration_ms"),
                )
                history = ctx.conversations.list_messages(cid)
                reply = ctx.brain.respond(
                    text,
                    lang=lang,
                    brain_source=brain_source,
                    provider=body.get("provider"),
                    model=body.get("model"),
                    history=history,
                )
                assistant_msg = ctx.conversations.add_message(
                    cid,
                    role="assistant",
                    content=reply.reply_text,
                    lang=lang,
                    metadata={"brain_source": reply.brain_source, "provider": reply.provider, "model": reply.model},
                )
                self._send_json(
                    HTTPStatus.OK,
                    {
                        "user_msg": user_msg,
                        "assistant_msg": assistant_msg,
                        "brain": reply.to_dict(),
                        "transcript": transcript_payload("Chat response transcript", reply.reply_text),
                    },
                )
                return

            if path == "/local/v1/media/init":
                res = ctx.media.init_upload(
                    file_name=str(body.get("file_name") or ""),
                    mime_type=str(body.get("mime_type") or "application/octet-stream"),
                    total_bytes=int(body.get("total_bytes", 0)),
                    sha256_hex=body.get("sha256_hex"),
                    tier=str(body.get("tier") or "free"),
                    conversation_id=body.get("conversation_id"),
                    chunk_size=int(body.get("chunk_size", 262144)),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/media/chunk":
                res = ctx.media.upload_chunk(
                    upload_id=str(body.get("upload_id") or ""),
                    index=int(body.get("index", 0)),
                    chunk_b64=body.get("chunk_b64"),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/media/complete":
                res = ctx.media.complete_upload(
                    str(body.get("upload_id") or ""),
                    expected_sha256=body.get("expected_sha256"),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/media/abort":
                res = ctx.media.abort_upload(str(body.get("upload_id") or ""))
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/playbooks/contribute":
                res = ctx.playbooks.contribute_playbook(
                    kind=str(body.get("kind") or "web"),
                    target=str(body.get("target") or ""),
                    anchors=body.get("anchors", {}),
                    notes=str(body.get("notes") or ""),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/ide/detect":
                self._send_json(
                    HTTPStatus.OK,
                    {"ides": detect_ides(target_root=body.get("target_root"))},
                )
                return

            if path == "/local/v1/ide/link":
                res = link_ides(
                    ide_ids=body.get("ide_ids"),
                    target_root=body.get("target_root"),
                    dry_run=body.get("dry_run"),
                    bridge_command=body.get("bridge_command"),
                    bridge_args=body.get("bridge_args"),
                )
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/workflows":
                res = ctx.workflows.dispatch_action(body)
                self._send_json(HTTPStatus.OK, res)
                return

            if path == "/local/v1/mcp":
                rpc_resp = self.server.mcp.handle_jsonrpc(body)
                if rpc_resp is None:
                    self._send_json(HTTPStatus.ACCEPTED, {"accepted": True})
                else:
                    self._send_json(HTTPStatus.OK, rpc_resp)
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"error": f"Route not found: {path}", "code": "not_found"})
        except Exception as exc:
            self._handle_exception(exc)

    def _handle_exception(self, exc: Exception) -> None:
        if isinstance(exc, PlanGatedError):
            self._send_json(HTTPStatus.PAYMENT_REQUIRED, exc.to_dict())
        elif isinstance(exc, ConversationNotFoundError):
            self._send_json(HTTPStatus.NOT_FOUND, {"error": str(exc), "code": "conversation_not_found"})
        elif isinstance(exc, MediaIntegrityError):
            self._send_json(HTTPStatus.UNPROCESSABLE_ENTITY, {"error": str(exc), "code": exc.code})
        elif isinstance(exc, (MediaUploadError, AudioValidationError, PlaybookVerificationError, BrainConfigError, WorkflowError)):
            code = getattr(exc, "code", "validation_error")
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc), "code": code})
        elif isinstance(exc, (ValueError, json.JSONDecodeError)):
            self._send_json(HTTPStatus.BAD_REQUEST, {"error": str(exc), "code": "bad_request"})
        else:
            self._send_json(HTTPStatus.INTERNAL_SERVER_ERROR, {"error": str(exc), "code": "internal_error"})


def create_server(
    *,
    host: str = "127.0.0.1",
    port: int = 18790,
    data_dir: Optional[Path] = None,
    context: Optional[BridgeContext] = None,
) -> TetherPaneHTTPServer:
    """Create a loopback-only TetherPane local HTTP server."""
    if host not in ("127.0.0.1", "localhost", "::1"):
        raise ValueError("TetherPane local bridge server must bind to a loopback host (127.0.0.1).")
    ctx = context or BridgeContext(data_dir=data_dir or (Path.cwd() / ".tetherpane_data"))
    return TetherPaneHTTPServer((host, port), ctx)
