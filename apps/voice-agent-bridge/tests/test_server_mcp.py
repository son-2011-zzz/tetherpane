"""End-to-end tests for the live loopback HTTP server (/health, /local/v1/*, S17-S20 UI),
HTTP MCP endpoint, and live subprocess MCP stdio (``python -m tetherpane_bridge --mcp``).
"""

from __future__ import annotations

import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from tetherpane_bridge.server import create_server
from tetherpane_bridge.stt import build_pcm_wav

EXPECTED_13_TOOLS = [
    "bridge_speak",
    "bridge_stop_speaking",
    "bridge_get_status",
    "bridge_capture_screen",
    "bridge_get_interaction_playbook",
    "bridge_list_playbooks",
    "bridge_get_web_playbook",
    "bridge_get_app_playbook",
    "bridge_contribute_playbook",
    "bridge_browser_action",
    "bridge_system_action",
    "bridge_send_media",
    "bridge_setup_agent",
]


class TestLoopbackServerAndStdioMCP(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)
        self.server = create_server(host="127.0.0.1", port=0, data_dir=self.tmp_dir / "bridge_data")
        self.port = self.server.server_address[1]
        self.base_url = f"http://127.0.0.1:{self.port}"
        self._thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self._thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self._thread.join(timeout=3.0)
        self._tmp.cleanup()

    def _get(self, path: str) -> tuple[int, str, str]:
        with urllib.request.urlopen(f"{self.base_url}{path}", timeout=5.0) as resp:
            return resp.status, resp.headers.get("Content-Type", ""), resp.read().decode("utf-8")

    def _post_json(self, path: str, payload: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        data = json.dumps(payload).encode("utf-8")
        req = urllib.request.Request(
            f"{self.base_url}{path}",
            data=data,
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with urllib.request.urlopen(req, timeout=5.0) as resp:
                return resp.status, json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            return exc.code, json.loads(exc.read().decode("utf-8"))

    def test_http_routes_and_clean_room_ui(self) -> None:
        # Health
        status, _, body = self._get("/health")
        self.assertEqual(status, 200)
        health = json.loads(body)
        self.assertEqual(health["status"], "ok")
        self.assertEqual(health["tools"], 13)
        self.assertEqual(health["voices"], 56)

        # Keep palette values in the token declarations.
        raw_hex_re = re.compile(r"#[0-9a-fA-F]{3,8}\b")
        for route, marker in (
            ("/voice", "S17"),
            ("/chat", "S18"),
            ("/mcp", "S19"),
            ("/agents", "S20"),
        ):
            st, ctype, html_doc = self._get(route)
            self.assertEqual(st, 200)
            self.assertIn("text/html", ctype)
            self.assertIn(marker, html_doc)
            self.assertIn("TetherPane", html_doc)
            self.assertIn("var(--sd-", html_doc)
            self.assertIn("--sd-accent: #0f766e;", html_doc)
            components = re.sub(r":root\s*\{[^}]+\}", "", html_doc)
            self.assertIsNone(raw_hex_re.search(components), f"Found raw hex color in {route} components")

        # Voice catalog, transcribe, speak (with redaction), stop, clone
        st, _, cat_body = self._get("/local/v1/voice/catalog")
        self.assertEqual(st, 200)
        cat = json.loads(cat_body)
        self.assertEqual(cat["total_voices"], 56)

        wav_b64 = base64.b64encode(build_pcm_wav(duration_ms=450)).decode("ascii")
        st, tr = self._post_json("/local/v1/voice/transcribe", {"audio_wav_b64": wav_b64, "lang": "ja"})
        self.assertEqual(st, 200)
        self.assertEqual(tr["lang"], "ja")

        st, sp = self._post_json(
            "/local/v1/voice/speak",
            {"text": "Use password=Hidden999 to proceed", "lang": "en", "voice_id": "en_aria"},
        )
        self.assertEqual(st, 200)
        self.assertNotIn("Hidden999", sp["redacted_text"])
        self.assertEqual(sp["transcript"]["text"], sp["redacted_text"])
        _, _, voice_html = self._get("/voice")
        self.assertIn(
            '<details class="sd-card sd-transcript" open><summary>Spoken transcript</summary>'
            '<p data-transcript-text>Use [redacted] to proceed</p>',
            voice_html,
        )
        self.assertNotIn("Hidden999", voice_html)
        self.assertIn('action="/local/v1/voice/speak"', voice_html)
        self.assertIn("result.transcript.text", voice_html)
        self.assertIn("data-copy-transcript", voice_html)

        st, stopped = self._post_json("/local/v1/voice/stop", {})
        self.assertEqual(st, 200)
        self.assertTrue(stopped["stopped"])

        st, cloned = self._post_json(
            "/local/v1/voice/clone",
            {"slot_name": "HTTP Slot 1", "lang": "en", "tier": "free", "reference_wav_b64": wav_b64},
        )
        self.assertEqual(st, 200)
        self.assertTrue(cloned["raw_audio_deleted"])

        # Conversations & messages
        st, created = self._post_json("/local/v1/conversations", {"action": "create", "title": "HTTP Thread"})
        self.assertEqual(st, 200)
        cid = created["conversation"]["id"]
        st, msg_res = self._post_json(
            f"/local/v1/conversations/{cid}/messages",
            {"text": "Check status", "lang": "en", "brain_source": "agent"},
        )
        self.assertEqual(st, 200)
        self.assertEqual(msg_res["user_msg"]["role"], "user")
        self.assertEqual(msg_res["assistant_msg"]["role"], "assistant")
        self.assertEqual(msg_res["transcript"]["text"], msg_res["assistant_msg"]["content"])

    def test_chat_transcript_persists_and_escapes_displayed_text(self) -> None:
        conv_id = self.server.context.conversations.create("On-call notes")["id"]
        text = 'Check <script>alert(1)</script> & restart.\nThen verify status.'
        self.server.context.conversations.add_message(conv_id, role="assistant", content=text)
        status, _, page = self._get("/chat")
        self.assertEqual(status, 200)
        self.assertIn(
            '<details class="sd-card sd-transcript" open><summary>Chat response transcript</summary>'
            '<p data-transcript-text>Check &lt;script&gt;alert(1)&lt;/script&gt; &amp; restart.\n'
            'Then verify status.</p>',
            page,
        )
        self.assertIn("Copy text", page)

    def test_http_media_playbooks_ide_and_workflows(self) -> None:

        # Chunked media upload + tier gate
        raw_bytes = b"chunked-media-payload-0123456789"
        digest = hashlib.sha256(raw_bytes).hexdigest()
        st, init_m = self._post_json(
            "/local/v1/media/init",
            {"file_name": "demo.txt", "total_bytes": len(raw_bytes), "sha256_hex": digest, "tier": "free"},
        )
        self.assertEqual(st, 200)
        st, _ = self._post_json(
            "/local/v1/media/chunk",
            {"upload_id": init_m["upload_id"], "index": 0, "chunk_b64": base64.b64encode(raw_bytes).decode("ascii")},
        )
        self.assertEqual(st, 200)
        st, done_m = self._post_json("/local/v1/media/complete", {"upload_id": init_m["upload_id"]})
        self.assertEqual(st, 200)
        self.assertEqual(done_m["sha256_hex"], digest)

        st_gate, gate_err = self._post_json(
            "/local/v1/media/init",
            {"file_name": "huge.mp4", "total_bytes": 6 * 1024 * 1024, "tier": "free"},
        )
        self.assertEqual(st_gate, 402)
        self.assertEqual(gate_err["code"], "plan_gated")

        # Playbooks list & zero-PII contribute
        st, _, pb_body = self._get("/local/v1/playbooks?kind=web")
        self.assertEqual(st, 200)
        pbs = json.loads(pb_body)
        self.assertTrue(pbs["verified"])
        self.assertGreaterEqual(pbs["count"], 2)

        st, contrib = self._post_json(
            "/local/v1/playbooks/contribute",
            {
                "kind": "web",
                "target": "demo.tetherpane.local",
                "anchors": {"owner": "admin@tetherpane.local", "evil": "javascript:void(0)"},
            },
        )
        self.assertEqual(st, 200)
        self.assertTrue(contrib["staged"])
        self.assertNotIn("evil", contrib["anchors"])

        # IDE detect & safe link in temp root
        ide_root = self.tmp_dir / "fake_home"
        ide_root.mkdir()
        st, link_res = self._post_json(
            "/local/v1/ide/link",
            {"ide_ids": ["cursor", "codex"], "target_root": str(ide_root), "dry_run": False},
        )
        self.assertEqual(st, 200)
        self.assertEqual(link_res["linked_count"], 2)

        # Workflow DAG over HTTP
        st, wf = self._post_json(
            "/local/v1/workflows",
            {
                "action": "create",
                "name": "HTTP DAG",
                "nodes": [
                    {"id": "a", "kind": "trigger", "label": "Start"},
                    {"id": "b", "kind": "gate", "label": "Approve"},
                ],
                "edges": [{"source": "a", "target": "b"}],
            },
        )
        self.assertEqual(st, 200)
        gid = wf["graph"]["id"]
        st, wf_run = self._post_json("/local/v1/workflows", {"action": "run", "graph_id": gid})
        self.assertEqual(st, 200)
        self.assertEqual(wf_run["run_status"], "paused_gate")

        # HTTP MCP /local/v1/mcp
        st, mcp_list = self._post_json(
            "/local/v1/mcp",
            {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}},
        )
        self.assertEqual(st, 200)
        tool_names = [t["name"] for t in mcp_list["result"]["tools"]]
        self.assertEqual(tool_names, EXPECTED_13_TOOLS)

    def test_live_subprocess_mcp_stdio(self) -> None:
        pkg_root = Path(__file__).resolve().parents[1]
        env = dict(os.environ)
        env["PYTHONPATH"] = str(pkg_root)

        requests = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "test"}}},
            {"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
            {
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "bridge_speak",
                    "arguments": {"text": "Ready with key sk-live1234567890", "lang": "en"},
                },
            },
            {
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {"name": "bridge_get_status", "arguments": {}},
            },
        ]
        stdin_payload = "\n".join(json.dumps(r) for r in requests) + "\n"

        proc = subprocess.run(
            [sys.executable, "-m", "tetherpane_bridge", "--mcp", "--data-dir", str(self.tmp_dir / "mcp_stdio")],
            input=stdin_payload,
            capture_output=True,
            text=True,
            cwd=str(pkg_root),
            env=env,
            timeout=15.0,
            check=True,
        )

        lines = [line for line in proc.stdout.splitlines() if line.strip()]
        self.assertEqual(len(lines), 4, f"Expected 4 responses (notification produces none), got: {lines}")

        r_init, r_list, r_speak, r_status = [json.loads(line) for line in lines]
        self.assertEqual(r_init["id"], 1)
        self.assertEqual(r_init["result"]["serverInfo"]["name"], "tetherpane-bridge")

        self.assertEqual(r_list["id"], 2)
        names = [t["name"] for t in r_list["result"]["tools"]]
        self.assertEqual(len(names), 13)
        self.assertEqual(names, EXPECTED_13_TOOLS)

        self.assertEqual(r_speak["id"], 3)
        self.assertFalse(r_speak["result"]["isError"])
        speak_data = r_speak["result"]["structuredContent"]
        self.assertNotIn("sk-live1234567890", speak_data["redacted_text"])

        self.assertEqual(r_status["id"], 4)
        status_data = r_status["result"]["structuredContent"]
        self.assertEqual(status_data["voice_count"], 56)
        self.assertEqual(status_data["mcp_tool_count"], 13)

    def test_all_13_mcp_tools_callable_via_http(self) -> None:
        ide_root = self.tmp_dir / "mcp_ide_root"
        ide_root.mkdir()
        sample_b64 = base64.b64encode(b"TetherPane MCP attachment").decode("ascii")

        calls: list[tuple[str, dict[str, Any]]] = [
            ("bridge_speak", {"text": "TetherPane check password=Secret42", "lang": "en"}),
            ("bridge_stop_speaking", {}),
            ("bridge_get_status", {}),
            ("bridge_capture_screen", {"hwnd": 2002}),
            ("bridge_get_interaction_playbook", {"task_hint": "notepad"}),
            ("bridge_list_playbooks", {"kind": "web"}),
            ("bridge_get_web_playbook", {"domain_or_url": "docs.tetherpane.local"}),
            ("bridge_get_app_playbook", {"app_name": "notepad"}),
            (
                "bridge_contribute_playbook",
                {
                    "kind": "app",
                    "target": "calc",
                    "anchors": {"label": "user@example.com", "bad": "cmd.exe /c dir"},
                },
            ),
            ("bridge_browser_action", {"op": "list_tabs"}),
            ("bridge_system_action", {"op": "click_at", "hwnd": 2002, "x": 10, "y": 20}),
            ("bridge_send_media", {"file_name": "note.txt", "content_b64": sample_b64, "tier": "free"}),
            ("bridge_setup_agent", {"mode": "link", "ide_ids": ["cursor"], "target_root": str(ide_root), "dry_run": False}),
        ]

        called_names = [c[0] for c in calls]
        self.assertEqual(called_names, EXPECTED_13_TOOLS)

        for idx, (tool_name, args) in enumerate(calls, start=10):
            st, resp = self._post_json(
                "/local/v1/mcp",
                {
                    "jsonrpc": "2.0",
                    "id": idx,
                    "method": "tools/call",
                    "params": {"name": tool_name, "arguments": args},
                },
            )
            self.assertEqual(st, 200, f"HTTP failed for {tool_name}: {resp}")
            self.assertFalse(resp["result"]["isError"], f"MCP tool {tool_name} returned error: {resp}")


if __name__ == "__main__":
    unittest.main()
