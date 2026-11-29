"""TetherPane local voice, voice cloning, synced chat, chunked media, 13-tool MCP,
Zero-Steal UIA/CDP, Ed25519 playbooks, Multi-IDE linker, and DAG workflow bridge.
"""

from .brain import DualBrainRouter
from .conversations import ConversationStore
from .ide_linker import IDE_TARGETS, detect_ides, link_ides
from .mcp_server import BridgeContext, MCP_TOOL_DEFINITIONS, MCPServer
from .media_sync import TIER_MEDIA_BYTE_LIMITS, ChunkedMediaManager
from .playbooks import (
    PlaybookRegistry,
    ed25519_public_key_from_seed,
    ed25519_sign,
    ed25519_verify,
    sanitize_anchor_map,
    sign_playbook_manifest,
    verify_playbook_manifest,
)
from .server import TetherPaneHTTPServer, create_server
from .stt import SUPPORTED_LANGUAGES, LocalSTTEngine, build_pcm_wav
from .tts import VOICE_CATALOG, LocalTTSEngine, redact_credentials_for_speech
from .uia_ghost import GhostAutomationController, MockBrowserBackend, MockDesktopBackend
from .voice_cloning import TIER_VOICE_SLOT_CAPS, PlanGatedError, VoiceCloningManager
from .workflow_graph import WorkflowEngine

__all__ = [
    "BridgeContext",
    "ChunkedMediaManager",
    "ConversationStore",
    "DualBrainRouter",
    "GhostAutomationController",
    "IDE_TARGETS",
    "LocalSTTEngine",
    "LocalTTSEngine",
    "MCPServer",
    "MCP_TOOL_DEFINITIONS",
    "MockBrowserBackend",
    "MockDesktopBackend",
    "PlanGatedError",
    "PlaybookRegistry",
    "SUPPORTED_LANGUAGES",
    "TetherPaneHTTPServer",
    "TIER_MEDIA_BYTE_LIMITS",
    "TIER_VOICE_SLOT_CAPS",
    "VOICE_CATALOG",
    "VoiceCloningManager",
    "WorkflowEngine",
    "build_pcm_wav",
    "create_server",
    "detect_ides",
    "ed25519_public_key_from_seed",
    "ed25519_sign",
    "ed25519_verify",
    "link_ides",
    "redact_credentials_for_speech",
    "sanitize_anchor_map",
    "sign_playbook_manifest",
    "verify_playbook_manifest",
]
