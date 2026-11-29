# TetherPane Voice, Chat, Media, 13-Tool MCP & Workflow Bridge

Clean-room Python 3.12 local bridge for TetherPane covering:

- **Offline Speech-to-Text (`stt.py`)**: 7 languages (`en`, `vi`, `fr`, `de`, `ja`, `ko`, `zh`), WAV/PCM validation, optional `faster_whisper` hook, deterministic stdlib fallback.
- **Multilingual Neural TTS (`tts.py`)**: 56 distinct voices (8 per language x 7 languages), strict credential/secret redaction (`redact_credentials_for_speech`) before synthesis, playback stop handle, audio auto-ducking, and passive hotword/wake controls.
- **Local Personal Voice Cloning (`voice_cloning.py`)**: Extracts non-reversible 32-dim mathematical speaker embeddings, immediately unlinks raw reference WAV files (`raw_audio_deleted=True`), and enforces tier slot caps (`free=1`, `pro=2`, `premium=5`, `ultra=unlimited`).
- **Synced Multi-Conversation Chat (`conversations.py`)**: Full CRUD + `rename`, `pin`, `star`, `archive`, `delete`, Dual-Brain metadata (`agent` vs `api_byok`), persistent JSON store.
- **Text transcripts**: Voice and chat replies appear in expanded transcript cards with a copy button. The voice screen keeps the latest 20 redacted transcripts in memory.
- **Tiered Chunked Media Uploads (`media_sync.py`)**: `init` / `chunk` / `complete` / `abort` with SHA-256 verification and tier byte limits (`free=5 MiB`, `pro=20 MiB`, `premium`/`ultra`=unlimited chunked).
- **Ed25519 Playbooks & Zero-PII Scrubber (`playbooks.py`)**: Pure-Python RFC 8032 Ed25519 verifier (plus optional `cryptography`), fail-closed manifest checks, starter verified playbooks, and zero-PII + dangerous URI/command anchor scrubbing.
- **Zero-Steal Ghost Pointer UIA/CDP (`uia_ghost.py`)**: Preserves foreground window focus and mouse cursor position around Win32/UIA and loopback `127.0.0.1` CDP browser actions.
- **13-Tool MCP Server (`mcp_server.py`)**: Exposes all 13 `bridge_*` tools over JSON-RPC 2.0 stdio (`python -m tetherpane_bridge --mcp`) and HTTP (`POST /local/v1/mcp`).
- **Dual-Brain (`brain.py`), Multi-IDE Auto-Linker (`ide_linker.py`), Workflow DAG (`workflow_graph.py`)**: Local Agent vs BYOK REST LLM adapters (Gemini/OpenAI/Anthropic), safe 7-IDE MCP/rules linker (`dry_run=True` default when `target_root` is omitted), and visual DAG run/gate/rollback engine.
- **Local Loopback Server & Clean-Room UI (`server.py`, `ui.py`)**: Bound strictly to `127.0.0.1`, serving `/health`, `/local/v1/*`, and screens `S17`–`S20`.

## Running

Run these commands from `apps/voice-agent-bridge`, or install the package with `python -m pip install ./apps/voice-agent-bridge` from the repository root to use the `tetherpane-bridge` command.

```bash
# Run HTTP bridge server + S17-S20 UI on 127.0.0.1:18790
python -m tetherpane_bridge --host 127.0.0.1 --port 18790

# Run 13-tool MCP server over JSON-RPC 2.0 stdio
python -m tetherpane_bridge --mcp

# Run full test suite (zero pip install required)
python -m unittest discover -s tests -v
```
