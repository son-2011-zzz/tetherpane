"""Tests for Dual-Brain router, Multi-IDE Auto-Linker (temp dir only),
and Multi-Node Visual AI Workflow DAG engine (run, gate, rollback).
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from typing import Any

from tetherpane_bridge.brain import BrainConfigError, DualBrainRouter
from tetherpane_bridge.ide_linker import IDE_TARGETS, MCP_SERVER_KEY, detect_ides, link_ides
from tetherpane_bridge.workflow_graph import WorkflowEngine, WorkflowError


class TestBrainIdeAndWorkflows(unittest.TestCase):
    def test_dual_brain_agent_and_byok_adapters(self) -> None:
        recorded_calls: list[tuple[str, dict[str, str], dict[str, Any]]] = []

        def fake_transport(url: str, headers: dict[str, str], payload: dict[str, Any]) -> dict[str, Any]:
            recorded_calls.append((url, headers, payload))
            if "generativelanguage.googleapis.com" in url:
                return {"candidates": [{"content": {"parts": [{"text": "Gemini reply"}]}}]}
            if "api.openai.com" in url:
                return {"choices": [{"message": {"content": "OpenAI reply"}}]}
            if "api.anthropic.com" in url:
                return {"content": [{"type": "text", "text": "Anthropic reply"}]}
            raise AssertionError(f"Unexpected URL: {url}")

        router = DualBrainRouter(
            api_keys={
                "gemini": "test-gem-key",
                "openai": "test-oai-key",
                "anthropic": "test-ant-key",
            },
            http_transport=fake_transport,
        )

        # Local Agent mode
        agent_reply = router.respond("Summarize build", lang="en", brain_source="agent")
        self.assertEqual(agent_reply.brain_source, "agent")
        self.assertIn("Summarize build", agent_reply.reply_text)

        # BYOK Gemini, OpenAI, Anthropic
        gem = router.respond("Ping", brain_source="api_byok", provider="gemini")
        self.assertEqual(gem.reply_text, "Gemini reply")
        oai = router.respond("Ping", brain_source="api_byok", provider="openai")
        self.assertEqual(oai.reply_text, "OpenAI reply")
        ant = router.respond("Ping", brain_source="api_byok", provider="anthropic")
        self.assertEqual(ant.reply_text, "Anthropic reply")
        self.assertEqual(len(recorded_calls), 3)

        # Missing key raises BrainConfigError
        empty_router = DualBrainRouter(api_keys={}, http_transport=fake_transport)
        # Ensure env doesn't accidentally satisfy provider by testing missing key explicitly
        empty_router._resolve_api_key = lambda _prov: ""  # type: ignore[method-assign]
        with self.assertRaises(BrainConfigError):
            empty_router.respond("Ping", brain_source="api_byok", provider="openai")

    def test_multi_ide_auto_linker_in_temp_dir_and_safety_guards(self) -> None:
        self.assertEqual(len(IDE_TARGETS), 7)

        # Safety guard 1: default link_ides() without target_root MUST be dry_run=True
        dry = link_ides()
        self.assertTrue(dry["dry_run"])
        self.assertEqual(dry["linked_count"], 7)
        self.assertTrue(all(not item["written"] for item in dry["linked"]))

        # Safety guard 2: dry_run=False without target_root MUST raise ValueError
        with self.assertRaises(ValueError):
            link_ides(dry_run=False)

        # Full link across all 7 IDEs inside an isolated TemporaryDirectory
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Pre-seed an existing cursor mcp.json & codex config.toml to verify non-destructive merge
            cursor_cfg = root / ".cursor" / "mcp.json"
            cursor_cfg.parent.mkdir(parents=True, exist_ok=True)
            cursor_cfg.write_text(json.dumps({"mcpServers": {"other_tool": {"command": "echo"}}}), encoding="utf-8")

            codex_cfg = root / ".codex" / "config.toml"
            codex_cfg.parent.mkdir(parents=True, exist_ok=True)
            codex_cfg.write_text('model = "gpt-5"\n', encoding="utf-8")

            before = detect_ides(target_root=root)
            installed_ids = {item["ide_id"] for item in before if item["installed"]}
            self.assertEqual(installed_ids, {"cursor", "codex"})

            res = link_ides(target_root=root, dry_run=False)
            self.assertFalse(res["dry_run"])
            self.assertEqual(res["linked_count"], 7)

            # Verify existing keys preserved and tetherpane_bridge added
            merged_cursor = json.loads(cursor_cfg.read_text(encoding="utf-8"))
            self.assertIn("other_tool", merged_cursor["mcpServers"])
            self.assertIn(MCP_SERVER_KEY, merged_cursor["mcpServers"])

            merged_codex = codex_cfg.read_text(encoding="utf-8")
            self.assertIn('model = "gpt-5"', merged_codex)
            self.assertIn(f"[mcp_servers.{MCP_SERVER_KEY}]", merged_codex)

            # Idempotent second pass does not duplicate codex section
            link_ides(ide_ids=["codex"], target_root=root, dry_run=False)
            merged_codex_2 = codex_cfg.read_text(encoding="utf-8")
            self.assertEqual(merged_codex_2.count(f"[mcp_servers.{MCP_SERVER_KEY}]"), 1)

            after = detect_ides(target_root=root)
            self.assertTrue(all(item["linked"] for item in after))

    def test_workflow_dag_run_gate_approve_and_rollback(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            engine = WorkflowEngine(Path(tmp))
            g = engine.create_graph("Deploy Checklist", "Voice -> Agent -> Gate -> Action")
            gid = g["id"]

            engine.add_node(gid, node_id="n1", kind="trigger", label="Voice Trigger")
            engine.add_node(gid, node_id="n2", kind="agent", label="Plan Changes")
            engine.add_node(gid, node_id="n3", kind="gate", label="Human Approval Gate")
            engine.add_node(gid, node_id="n4", kind="action", label="Execute Playbook")

            engine.connect_edge(gid, source="n1", target="n2")
            engine.connect_edge(gid, source="n2", target="n3")
            engine.connect_edge(gid, source="n3", target="n4")

            # Cycle must be rejected
            with self.assertRaises(WorkflowError) as cycle_ctx:
                engine.connect_edge(gid, source="n4", target="n1")
            self.assertEqual(cycle_ctx.exception.code, "dag_cycle")

            # Run pauses at gate n3 after executing n1 and n2
            paused = engine.run(gid)
            self.assertEqual(paused["run_status"], "paused_gate")
            self.assertEqual(paused["paused_node_id"], "n3")
            self.assertEqual(paused["graph"]["executed_nodes"], ["n1", "n2"])

            # Approve gate -> resumes and completes n3 and n4
            completed = engine.approve_gate(gid, node_id="n3", approved=True)
            self.assertEqual(completed["run_status"], "completed")
            self.assertEqual(completed["executed_nodes"], ["n1", "n2", "n3", "n4"])

            # Rollback reverses executed nodes and sets status=rolled_back
            rb = engine.rollback(gid)
            self.assertEqual(rb["run_status"], "rolled_back")
            self.assertEqual(rb["rolled_back_nodes"], ["n4", "n3", "n2", "n1"])
            self.assertEqual(rb["graph"]["executed_nodes"], [])


if __name__ == "__main__":
    unittest.main()
