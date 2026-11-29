"""Multi-IDE MCP & Rules Auto-Linker for 7 AI coding tools:
  1. claude_code
  2. cursor
  3. windsurf
  4. codex
  5. antigravity
  6. gemini_cli
  7. opencode

SAFETY INVARIANT: Never mutates the user's real home directory unless an
explicit ``target_root`` is supplied. When ``target_root`` is omitted,
``link_ides`` defaults to ``dry_run=True`` and raises ``ValueError`` if
``dry_run=False`` is requested without ``target_root``.
"""

from __future__ import annotations

import json
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Optional

MCP_SERVER_KEY = "tetherpane_bridge"

TETHERPANE_RULES_MARKDOWN = """# TetherPane Local Bridge Rules

1. Use the `tetherpane_bridge` MCP tools (`bridge_*`) for local voice output, screen inspection, verified playbooks, browser tabs, and desktop actions.
2. Always preserve focus and cursor (`preserve_focus=true`, `restore_cursor=true`) when invoking `bridge_system_action`.
3. Never speak secrets or credentials aloud; `bridge_speak` redacts passwords, tokens, and API keys automatically.
4. Only execute playbooks verified fail-closed via Ed25519 signatures and scrub UI anchors with `bridge_contribute_playbook`.
"""


@dataclass(frozen=True)
class IdeTargetSpec:
    ide_id: str
    display_name: str
    detect_rel_dir: str
    mcp_config_rel_path: str
    config_format: str  # "json" or "toml"
    mcp_json_root_key: str  # "mcpServers" or "mcp"
    rules_rel_path: str


IDE_TARGETS: dict[str, IdeTargetSpec] = {
    "claude_code": IdeTargetSpec(
        ide_id="claude_code",
        display_name="Claude Code",
        detect_rel_dir=".claude",
        mcp_config_rel_path=".claude/settings.json",
        config_format="json",
        mcp_json_root_key="mcpServers",
        rules_rel_path=".claude/TETHERPANE_RULES.md",
    ),
    "cursor": IdeTargetSpec(
        ide_id="cursor",
        display_name="Cursor",
        detect_rel_dir=".cursor",
        mcp_config_rel_path=".cursor/mcp.json",
        config_format="json",
        mcp_json_root_key="mcpServers",
        rules_rel_path=".cursor/rules/tetherpane-bridge.mdc",
    ),
    "windsurf": IdeTargetSpec(
        ide_id="windsurf",
        display_name="Windsurf",
        detect_rel_dir=".codeium/windsurf",
        mcp_config_rel_path=".codeium/windsurf/mcp_config.json",
        config_format="json",
        mcp_json_root_key="mcpServers",
        rules_rel_path=".codeium/windsurf/memories/tetherpane-bridge.md",
    ),
    "codex": IdeTargetSpec(
        ide_id="codex",
        display_name="Codex CLI",
        detect_rel_dir=".codex",
        mcp_config_rel_path=".codex/config.toml",
        config_format="toml",
        mcp_json_root_key="mcp_servers",
        rules_rel_path=".codex/TETHERPANE_RULES.md",
    ),
    "antigravity": IdeTargetSpec(
        ide_id="antigravity",
        display_name="Antigravity",
        detect_rel_dir=".gemini/antigravity",
        mcp_config_rel_path=".gemini/antigravity/mcp_config.json",
        config_format="json",
        mcp_json_root_key="mcpServers",
        rules_rel_path=".gemini/antigravity/rules/tetherpane-bridge.md",
    ),
    "gemini_cli": IdeTargetSpec(
        ide_id="gemini_cli",
        display_name="Gemini CLI",
        detect_rel_dir=".gemini",
        mcp_config_rel_path=".gemini/settings.json",
        config_format="json",
        mcp_json_root_key="mcpServers",
        rules_rel_path=".gemini/TETHERPANE_RULES.md",
    ),
    "opencode": IdeTargetSpec(
        ide_id="opencode",
        display_name="OpenCode",
        detect_rel_dir=".config/opencode",
        mcp_config_rel_path=".config/opencode/opencode.json",
        config_format="json",
        mcp_json_root_key="mcp",
        rules_rel_path=".config/opencode/TETHERPANE_RULES.md",
    ),
}


def detect_ides(target_root: Optional[str | Path] = None) -> list[dict[str, Any]]:
    """Read-only scan detecting which of the 7 supported AI IDEs/CLIs exist under ``target_root``."""
    root = Path(target_root) if target_root is not None else Path.home()
    results: list[dict[str, Any]] = []
    for spec in IDE_TARGETS.values():
        detect_dir = root / spec.detect_rel_dir
        mcp_file = root / spec.mcp_config_rel_path
        rules_file = root / spec.rules_rel_path
        installed = detect_dir.exists() or mcp_file.exists()
        linked = False
        if mcp_file.exists():
            try:
                linked = MCP_SERVER_KEY in mcp_file.read_text(encoding="utf-8", errors="ignore")
            except Exception:
                linked = False
        results.append(
            {
                "ide_id": spec.ide_id,
                "display_name": spec.display_name,
                "installed": installed,
                "linked": linked,
                "mcp_config_path": str(mcp_file),
                "rules_path": str(rules_file),
                "config_format": spec.config_format,
            }
        )
    return results


def _build_mcp_entry(spec: IdeTargetSpec, command: str, args: list[str]) -> dict[str, Any]:
    if spec.ide_id == "opencode":
        return {"type": "local", "command": [command, *args], "enabled": True}
    return {"command": command, "args": list(args)}


def _merge_json_config(existing_text: str, spec: IdeTargetSpec, command: str, args: list[str]) -> str:
    data: dict[str, Any] = {}
    if existing_text.strip():
        try:
            loaded = json.loads(existing_text)
            if isinstance(loaded, dict):
                data = loaded
        except json.JSONDecodeError:
            data = {}
    root_key = spec.mcp_json_root_key
    section = data.get(root_key)
    if not isinstance(section, dict):
        section = {}
    section[MCP_SERVER_KEY] = _build_mcp_entry(spec, command, args)
    data[root_key] = section
    return json.dumps(data, indent=2) + "\n"


def _merge_toml_config(existing_text: str, command: str, args: list[str]) -> str:
    section_header = f"[mcp_servers.{MCP_SERVER_KEY}]"
    escaped_cmd = command.replace("\\", "\\\\")
    args_toml = ", ".join(f'"{a}"' for a in args)
    block = (
        f"{section_header}\n"
        f'command = "{escaped_cmd}"\n'
        f"args = [{args_toml}]\n"
    )
    if section_header in existing_text:
        # Replace existing section up to next [section] header
        lines = existing_text.splitlines()
        out: list[str] = []
        skipping = False
        for line in lines:
            stripped = line.strip()
            if stripped == section_header:
                skipping = True
                continue
            if skipping and stripped.startswith("[") and stripped.endswith("]"):
                skipping = False
            if not skipping:
                out.append(line)
        prefix = "\n".join(out).rstrip()
        return (prefix + "\n\n" + block) if prefix else block
    prefix = existing_text.rstrip()
    return (prefix + "\n\n" + block) if prefix else block


def link_ides(
    *,
    ide_ids: Optional[list[str]] = None,
    target_root: Optional[str | Path] = None,
    dry_run: Optional[bool] = None,
    bridge_command: Optional[str] = None,
    bridge_args: Optional[list[str]] = None,
) -> dict[str, Any]:
    """Install/merge TetherPane MCP server and rules config into selected AI IDEs.

    When ``target_root`` is omitted, ``dry_run`` defaults to ``True``. Requesting
    ``dry_run=False`` without an explicit ``target_root`` raises ``ValueError`` so
    user home configs are never mutated accidentally.
    """
    if target_root is None:
        if dry_run is False:
            raise ValueError(
                "Refusing to write IDE configs to real home directory without an explicit target_root."
            )
        effective_dry_run = True
        root = Path.home()
    else:
        effective_dry_run = bool(False if dry_run is None else dry_run)
        root = Path(target_root)

    selected = list(ide_ids) if ide_ids else list(IDE_TARGETS.keys())
    unknown = [i for i in selected if i not in IDE_TARGETS]
    if unknown:
        raise ValueError(f"Unknown ide_ids: {unknown}. Supported: {list(IDE_TARGETS.keys())}")

    cmd = bridge_command or sys.executable
    args = list(bridge_args) if bridge_args is not None else ["-m", "tetherpane_bridge", "--mcp"]

    linked: list[dict[str, Any]] = []
    for ide_id in selected:
        spec = IDE_TARGETS[ide_id]
        mcp_path = root / spec.mcp_config_rel_path
        rules_path = root / spec.rules_rel_path
        existing_text = mcp_path.read_text(encoding="utf-8") if mcp_path.exists() else ""

        if spec.config_format == "toml":
            new_config_text = _merge_toml_config(existing_text, cmd, args)
        else:
            new_config_text = _merge_json_config(existing_text, spec, cmd, args)

        if not effective_dry_run:
            mcp_path.parent.mkdir(parents=True, exist_ok=True)
            mcp_path.write_text(new_config_text, encoding="utf-8")
            rules_path.parent.mkdir(parents=True, exist_ok=True)
            rules_path.write_text(TETHERPANE_RULES_MARKDOWN, encoding="utf-8")

        linked.append(
            {
                "ide_id": spec.ide_id,
                "display_name": spec.display_name,
                "dry_run": effective_dry_run,
                "written": not effective_dry_run,
                "mcp_config_path": str(mcp_path),
                "rules_path": str(rules_path),
                "config_format": spec.config_format,
            }
        )

    return {
        "dry_run": effective_dry_run,
        "target_root": str(root),
        "linked_count": len(linked),
        "linked": linked,
    }
