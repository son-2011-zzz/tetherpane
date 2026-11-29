"""13-Tool Local MCP Server over JSON-RPC 2.0 (Stdio & HTTP).

Exposes strictly clean-room ``bridge_*`` tools:
  1. bridge_speak
  2. bridge_stop_speaking
  3. bridge_get_status
  4. bridge_capture_screen
  5. bridge_get_interaction_playbook
  6. bridge_list_playbooks
  7. bridge_get_web_playbook
  8. bridge_get_app_playbook
  9. bridge_contribute_playbook
 10. bridge_browser_action
 11. bridge_system_action
 12. bridge_send_media
 13. bridge_setup_agent
"""

from __future__ import annotations

import base64
import hashlib
import json
import sys
from pathlib import Path
from typing import Any, Optional, TextIO

from .brain import DualBrainRouter
from .conversations import ConversationStore
from .ide_linker import detect_ides, link_ides
from .media_sync import ChunkedMediaManager
from .playbooks import PlaybookRegistry
from .stt import SUPPORTED_LANGUAGES, LocalSTTEngine
from .tts import VOICE_CATALOG, LocalTTSEngine
from .uia_ghost import GhostAutomationController
from .voice_cloning import VoiceCloningManager
from .workflow_graph import WorkflowEngine

PROTOCOL_VERSION = "2024-11-05"
SERVER_NAME = "tetherpane-bridge"
SERVER_VERSION = "0.1.0"


class BridgeContext:
    """Shared service container wiring all TetherPane voice, chat, media, playbook,
    automation, brain, IDE linker, and workflow subsystems.
    """

    def __init__(
        self,
        data_dir: Path,
        *,
        stt: Optional[LocalSTTEngine] = None,
        tts: Optional[LocalTTSEngine] = None,
        cloning: Optional[VoiceCloningManager] = None,
        conversations: Optional[ConversationStore] = None,
        media: Optional[ChunkedMediaManager] = None,
        playbooks: Optional[PlaybookRegistry] = None,
        ghost: Optional[GhostAutomationController] = None,
        brain: Optional[DualBrainRouter] = None,
        workflows: Optional[WorkflowEngine] = None,
    ) -> None:
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.ghost = ghost or GhostAutomationController()
        self.stt = stt or LocalSTTEngine()
        self.tts = tts or LocalTTSEngine(
            cache_dir=self.data_dir / "tts_cache",
            duck_callback=lambda duck: self.ghost.desktop.set_audio_ducking(duck),
        )
        self.cloning = cloning or VoiceCloningManager(self.data_dir)
        self.conversations = conversations or ConversationStore(self.data_dir)
        self.media = media or ChunkedMediaManager(self.data_dir)
        self.playbooks = playbooks or PlaybookRegistry(self.data_dir)
        self.brain = brain or DualBrainRouter()
        self.workflows = workflows or WorkflowEngine(self.data_dir)

    def get_status(self) -> dict[str, Any]:
        return {
            "service": SERVER_NAME,
            "version": SERVER_VERSION,
            "languages": list(SUPPORTED_LANGUAGES),
            "voice_count": len(VOICE_CATALOG),
            "personal_voice_slots": len(self.cloning.list_slots()),
            "conversations_count": len(self.conversations.list_conversations(include_archived=True)),
            "verified_playbooks_count": len(self.playbooks.list_playbooks()),
            "staged_playbooks_count": len(self.playbooks.list_staged()),
            "workflows_count": len(self.workflows.list_graphs()),
            "audio_state": self.tts.get_audio_state(),
            "brain": self.brain.get_status(),
            "mcp_tool_count": len(MCP_TOOL_DEFINITIONS),
        }


MCP_TOOL_DEFINITIONS: tuple[dict[str, Any], ...] = (
    {
        "name": "bridge_speak",
        "description": "Synthesize local multilingual TTS across 56 voices with automatic credential redaction and audio ducking.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "Text to speak aloud (secrets/passwords are redacted automatically)."},
                "lang": {"type": "string", "enum": list(SUPPORTED_LANGUAGES), "default": "en"},
                "voice_id": {"type": "string", "description": "Optional voice ID from the 56-voice catalog."},
                "voice_slot_id": {"type": "string", "description": "Optional personal cloned voice slot ID."},
            },
            "required": ["text"],
        },
    },
    {
        "name": "bridge_stop_speaking",
        "description": "Immediately stop active local TTS playback and restore ducked system audio.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "bridge_get_status",
        "description": "Return TetherPane bridge runtime status, audio/wake state, voice catalog summary, playbooks, and Dual-Brain config.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "bridge_capture_screen",
        "description": "Capture a screenshot of the desktop or a target window HWND without stealing user focus or cursor.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "hwnd": {"type": "integer", "description": "Optional target window handle."},
            },
        },
    },
    {
        "name": "bridge_get_interaction_playbook",
        "description": "Inspect live desktop windows and automatically match an Ed25519-verified web or app playbook for a task hint.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "task_hint": {"type": "string", "description": "Natural-language task hint or app/site name."},
            },
            "required": ["task_hint"],
        },
    },
    {
        "name": "bridge_list_playbooks",
        "description": "List Ed25519-verified TetherPane web and app playbooks with optional kind/query filters.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["web", "app"]},
                "query": {"type": "string"},
            },
        },
    },
    {
        "name": "bridge_get_web_playbook",
        "description": "Look up an Ed25519-verified web playbook by domain or URL.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "domain_or_url": {"type": "string"},
            },
            "required": ["domain_or_url"],
        },
    },
    {
        "name": "bridge_get_app_playbook",
        "description": "Look up an Ed25519-verified desktop app playbook by application name.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "app_name": {"type": "string"},
            },
            "required": ["app_name"],
        },
    },
    {
        "name": "bridge_contribute_playbook",
        "description": "Scrub UI anchors via the strict zero-PII & dangerous-pattern filter and stage a playbook contribution locally.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["web", "app"]},
                "target": {"type": "string"},
                "anchors": {"type": "object"},
                "notes": {"type": "string"},
            },
            "required": ["kind", "target", "anchors"],
        },
    },
    {
        "name": "bridge_browser_action",
        "description": "Control local browser tabs via loopback CDP (list_tabs, open_url, close_tab).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "op": {"type": "string", "enum": ["list_tabs", "open_url", "close_tab"]},
                "url": {"type": "string"},
                "tab_id": {"type": "string"},
            },
            "required": ["op"],
        },
    },
    {
        "name": "bridge_system_action",
        "description": "Execute a Zero-Steal Ghost Pointer UIA/Win32 desktop action preserving focus and cursor.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "op": {
                    "type": "string",
                    "enum": [
                        "list_windows",
                        "list_controls",
                        "uia_click",
                        "click_at",
                        "type_text",
                        "press_keys",
                        "capture_screen",
                        "set_audio_ducking",
                    ],
                },
                "hwnd": {"type": "integer"},
                "control_id": {"type": "string"},
                "x": {"type": "integer"},
                "y": {"type": "integer"},
                "button": {"type": "string", "enum": ["left", "right"], "default": "left"},
                "text": {"type": "string"},
                "keys": {"type": "array", "items": {"type": "string"}},
                "ducked": {"type": "boolean"},
                "preserve_focus": {"type": "boolean", "default": True},
                "restore_cursor": {"type": "boolean", "default": True},
            },
            "required": ["op"],
        },
    },
    {
        "name": "bridge_send_media",
        "description": "Upload and attach a file/image/video payload to a TetherPane conversation using SHA-256 verified chunked sync.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "file_name": {"type": "string"},
                "mime_type": {"type": "string", "default": "application/octet-stream"},
                "content_b64": {"type": "string", "description": "Base64-encoded media payload."},
                "file_path": {"type": "string", "description": "Optional local file path instead of content_b64."},
                "tier": {"type": "string", "enum": ["free", "pro", "premium", "ultra"], "default": "free"},
                "conversation_id": {"type": "string"},
            },
            "required": ["file_name"],
        },
    },
    {
        "name": "bridge_setup_agent",
        "description": "Detect or safely configure TetherPane MCP server and rules across 7 AI IDEs/CLIs (defaults to dry_run=true when target_root is omitted).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "mode": {"type": "string", "enum": ["detect", "link"], "default": "detect"},
                "ide_ids": {"type": "array", "items": {"type": "string"}},
                "target_root": {"type": "string"},
                "dry_run": {"type": "boolean", "default": True},
            },
        },
    },
)


class MCPServer:
    """JSON-RPC 2.0 MCP handler supporting both stdio and HTTP transports."""

    def __init__(self, context: BridgeContext) -> None:
        self.context = context

    def list_tools(self) -> list[dict[str, Any]]:
        return list(MCP_TOOL_DEFINITIONS)

    def call_tool(self, name: str, arguments: Optional[dict[str, Any]] = None) -> dict[str, Any]:
        args = dict(arguments or {})
        if name == "bridge_speak":
            slot_pitch = 0.0
            slot_id = args.get("voice_slot_id")
            if slot_id:
                slot = self.context.cloning.get_slot(str(slot_id))
                if slot is not None:
                    slot_pitch = slot.pitch_shift_hz
            res = self.context.tts.speak(
                text=str(args.get("text", "")),
                lang=str(args.get("lang", "en")),
                voice_id=args.get("voice_id"),
                voice_slot_id=slot_id,
                speaker_pitch_shift=slot_pitch,
            )
            return res.to_dict()

        if name == "bridge_stop_speaking":
            return self.context.tts.stop()

        if name == "bridge_get_status":
            return self.context.get_status()

        if name == "bridge_capture_screen":
            hwnd = args.get("hwnd")
            return self.context.ghost.capture_screen(hwnd=int(hwnd) if hwnd is not None else None)

        if name == "bridge_get_interaction_playbook":
            hint = str(args.get("task_hint", ""))
            matched = self.context.playbooks.match_interaction_playbook(hint)
            return {
                "task_hint": hint,
                "windows": self.context.ghost.desktop.list_windows(),
                "matched_playbook": matched,
                "verified": bool(matched and matched.get("verified")),
            }

        if name == "bridge_list_playbooks":
            items = self.context.playbooks.list_playbooks(
                kind=args.get("kind"),
                query=args.get("query"),
            )
            return {"verified": True, "count": len(items), "playbooks": items}

        if name == "bridge_get_web_playbook":
            pb = self.context.playbooks.get_web_playbook(str(args.get("domain_or_url", "")))
            return {"found": pb is not None, "verified": bool(pb), "playbook": pb}

        if name == "bridge_get_app_playbook":
            pb = self.context.playbooks.get_app_playbook(str(args.get("app_name", "")))
            return {"found": pb is not None, "verified": bool(pb), "playbook": pb}

        if name == "bridge_contribute_playbook":
            return self.context.playbooks.contribute_playbook(
                kind=str(args.get("kind", "web")),
                target=str(args.get("target", "")),
                anchors=args.get("anchors", {}),
                notes=str(args.get("notes", "")),
            )

        if name == "bridge_browser_action":
            return self.context.ghost.browser_action(
                op=str(args.get("op", "")),
                url=str(args.get("url", "")),
                tab_id=str(args.get("tab_id", "")),
            )

        if name == "bridge_system_action":
            return self.context.ghost.system_action(
                op=str(args.get("op", "")),
                hwnd=args.get("hwnd"),
                control_id=str(args.get("control_id", "")),
                x=int(args.get("x", 0)),
                y=int(args.get("y", 0)),
                button=str(args.get("button", "left")),
                text=str(args.get("text", "")),
                keys=args.get("keys"),
                ducked=args.get("ducked"),
                preserve_focus=bool(args.get("preserve_focus", True)),
                restore_cursor=bool(args.get("restore_cursor", True)),
            )

        if name == "bridge_send_media":
            file_name = str(args.get("file_name", "attachment.bin"))
            mime_type = str(args.get("mime_type", "application/octet-stream"))
            tier = str(args.get("tier", "free"))
            cid = args.get("conversation_id")
            if args.get("content_b64"):
                raw = base64.b64decode(str(args["content_b64"]), validate=True)
            elif args.get("file_path"):
                raw = Path(str(args["file_path"])).read_bytes()
            else:
                raise ValueError("bridge_send_media requires content_b64 or file_path.")
            digest = hashlib.sha256(raw).hexdigest()
            init_res = self.context.media.init_upload(
                file_name=file_name,
                mime_type=mime_type,
                total_bytes=len(raw),
                sha256_hex=digest,
                tier=tier,
                conversation_id=cid,
            )
            self.context.media.upload_chunk(
                upload_id=init_res["upload_id"],
                index=0,
                chunk_bytes=raw,
            )
            return self.context.media.complete_upload(init_res["upload_id"])

        if name == "bridge_setup_agent":
            mode = str(args.get("mode", "detect")).strip().lower()
            target_root = args.get("target_root")
            if mode == "detect":
                return {"ides": detect_ides(target_root=target_root)}
            return link_ides(
                ide_ids=args.get("ide_ids"),
                target_root=target_root,
                dry_run=args.get("dry_run"),
            )

        raise KeyError(f"Unknown MCP tool: '{name}'.")

    def handle_jsonrpc(self, request: dict[str, Any]) -> Optional[dict[str, Any]]:
        if not isinstance(request, dict) or request.get("jsonrpc") != "2.0":
            return {
                "jsonrpc": "2.0",
                "id": request.get("id") if isinstance(request, dict) else None,
                "error": {"code": -32600, "message": "Invalid JSON-RPC 2.0 request."},
            }

        req_id = request.get("id")
        method = str(request.get("method") or "")
        params = request.get("params") or {}

        # Notifications do not produce a response
        if method.startswith("notifications/"):
            return None

        try:
            if method == "initialize":
                result: Any = {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {"listChanged": False}},
                    "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION},
                }
            elif method == "ping":
                result = {}
            elif method == "tools/list":
                result = {"tools": self.list_tools()}
            elif method == "tools/call":
                tool_name = str(params.get("name") or "")
                tool_args = params.get("arguments") or {}
                tool_result = self.call_tool(tool_name, tool_args)
                result = {
                    "content": [{"type": "text", "text": json.dumps(tool_result)}],
                    "structuredContent": tool_result,
                    "isError": False,
                }
            else:
                return {
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {"code": -32601, "message": f"Method not found: {method}"},
                }
            return {"jsonrpc": "2.0", "id": req_id, "result": result}
        except KeyError as exc:
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {"code": -32602, "message": str(exc)},
            }
        except Exception as exc:
            return {
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "content": [{"type": "text", "text": json.dumps({"error": str(exc)})}],
                    "isError": True,
                },
            }

    def run_stdio(
        self,
        stdin: Optional[TextIO] = None,
        stdout: Optional[TextIO] = None,
    ) -> None:
        in_stream = stdin or sys.stdin
        out_stream = stdout or sys.stdout
        for raw_line in in_stream:
            line = raw_line.strip()
            if not line:
                continue
            try:
                payload = json.loads(line)
            except json.JSONDecodeError as exc:
                err = {
                    "jsonrpc": "2.0",
                    "id": None,
                    "error": {"code": -32700, "message": f"Parse error: {exc}"},
                }
                out_stream.write(json.dumps(err) + "\n")
                out_stream.flush()
                continue

            response = self.handle_jsonrpc(payload)
            if response is not None:
                out_stream.write(json.dumps(response) + "\n")
                out_stream.flush()
