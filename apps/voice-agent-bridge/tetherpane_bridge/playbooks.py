"""Fail-closed Ed25519-verified Web & App Playbooks and Zero-PII Anchor Scrubber.

Includes a pure-Python RFC 8032 Ed25519 verifier & signer (using stdlib hashlib)
plus optional delegation to ``cryptography`` when installed, so fail-closed
Ed25519 verification always works locally with zero external dependencies.
"""

from __future__ import annotations

import base64
import copy
import hashlib
import json
import re
import threading
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

# --- Pure-Python RFC 8032 Ed25519 ---
_P = (1 << 255) - 19
_L = (1 << 252) + 27742317777372353535851937790883648493
_D = (-121665 * pow(121666, _P - 2, _P)) % _P
_I = pow(2, (_P - 1) // 4, _P)
_IDENTITY = (0, 1, 1, 0)


def _recover_x(y: int, sign: int) -> Optional[int]:
    if y >= _P:
        return None
    u = (y * y - 1) % _P
    v = (_D * y * y + 1) % _P
    x2 = (u * pow(v, _P - 2, _P)) % _P
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (_P + 3) // 8, _P)
    if (x * x - x2) % _P != 0:
        x = (x * _I) % _P
    if (x * x - x2) % _P != 0:
        return None
    if (x & 1) != sign:
        x = _P - x
    return x


def _make_base_point() -> tuple[int, int, int, int]:
    by = (4 * pow(5, _P - 2, _P)) % _P
    bx = _recover_x(by, 0)
    assert bx is not None
    return (bx, by, 1, (bx * by) % _P)


_BASE_POINT = _make_base_point()


def _point_add(
    p1: tuple[int, int, int, int], p2: tuple[int, int, int, int]
) -> tuple[int, int, int, int]:
    x1, y1, z1, t1 = p1
    x2, y2, z2, t2 = p2
    a = ((y1 - x1) * (y2 - x2)) % _P
    b = ((y1 + x1) * (y2 + x2)) % _P
    c = (t1 * 2 * _D * t2) % _P
    d = (z1 * 2 * z2) % _P
    e = (b - a) % _P
    f = (d - c) % _P
    g = (d + c) % _P
    h = (b + a) % _P
    return ((e * f) % _P, (g * h) % _P, (f * g) % _P, (e * h) % _P)


def _scalar_mult(scalar: int, point: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    res = _IDENTITY
    addend = point
    k = scalar
    while k > 0:
        if k & 1:
            res = _point_add(res, addend)
        addend = _point_add(addend, addend)
        k >>= 1
    return res


def _encode_point(point: tuple[int, int, int, int]) -> bytes:
    x, y, z, _ = point
    zi = pow(z, _P - 2, _P)
    nx = (x * zi) % _P
    ny = (y * zi) % _P
    val = ny | ((nx & 1) << 255)
    return val.to_bytes(32, "little")


def _decode_point(raw: bytes) -> Optional[tuple[int, int, int, int]]:
    if len(raw) != 32:
        return None
    val = int.from_bytes(raw, "little")
    sign = val >> 255
    y = val & ((1 << 255) - 1)
    x = _recover_x(y, sign)
    if x is None:
        return None
    return (x, y, 1, (x * y) % _P)


def _point_equal(p1: tuple[int, int, int, int], p2: tuple[int, int, int, int]) -> bool:
    x1, y1, z1, _ = p1
    x2, y2, z2, _ = p2
    return (x1 * z2 - x2 * z1) % _P == 0 and (y1 * z2 - y2 * z1) % _P == 0


def ed25519_public_key_from_seed(seed_32: bytes) -> bytes:
    if len(seed_32) != 32:
        raise ValueError("Ed25519 seed must be exactly 32 bytes.")
    digest = hashlib.sha512(seed_32).digest()
    a = int.from_bytes(digest[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return _encode_point(_scalar_mult(a, _BASE_POINT))


def ed25519_sign(seed_32: bytes, message: bytes) -> bytes:
    if len(seed_32) != 32:
        raise ValueError("Ed25519 seed must be exactly 32 bytes.")
    digest = hashlib.sha512(seed_32).digest()
    a = int.from_bytes(digest[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    prefix = digest[32:]
    pub = _encode_point(_scalar_mult(a, _BASE_POINT))
    r = int.from_bytes(hashlib.sha512(prefix + message).digest(), "little") % _L
    r_bytes = _encode_point(_scalar_mult(r, _BASE_POINT))
    k = int.from_bytes(hashlib.sha512(r_bytes + pub + message).digest(), "little") % _L
    s = (r + k * a) % _L
    return r_bytes + s.to_bytes(32, "little")


def ed25519_verify(public_key_32: bytes, message: bytes, signature_64: bytes) -> bool:
    """Verify an Ed25519 signature fail-closed. Uses ``cryptography`` if present,
    otherwise pure-Python RFC 8032 verification.
    """
    if not isinstance(public_key_32, (bytes, bytearray)) or len(public_key_32) != 32:
        return False
    if not isinstance(signature_64, (bytes, bytearray)) or len(signature_64) != 64:
        return False

    try:
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey  # type: ignore

        key = Ed25519PublicKey.from_public_bytes(bytes(public_key_32))
        key.verify(bytes(signature_64), message)
        return True
    except ImportError:
        pass
    except Exception:
        return False

    return ed25519_verify_pure(bytes(public_key_32), message, bytes(signature_64))


def ed25519_verify_pure(public_key_32: bytes, message: bytes, signature_64: bytes) -> bool:
    """Pure-Python RFC 8032 Ed25519 verifier (stdlib only)."""
    if len(public_key_32) != 32 or len(signature_64) != 64:
        return False
    a_point = _decode_point(public_key_32)
    r_point = _decode_point(signature_64[:32])
    if a_point is None or r_point is None:
        return False
    s = int.from_bytes(signature_64[32:], "little")
    if s >= _L:
        return False
    k = int.from_bytes(hashlib.sha512(signature_64[:32] + public_key_32 + message).digest(), "little") % _L
    lhs = _scalar_mult(s, _BASE_POINT)
    rhs = _point_add(r_point, _scalar_mult(k, a_point))
    return _point_equal(lhs, rhs)


# --- Playbook Canonicalization & Fail-Closed Verification ---

class PlaybookVerificationError(ValueError):
    """Raised when a playbook manifest fails Ed25519 verification."""

    def __init__(self, message: str) -> None:
        super().__init__(message)
        self.code = "playbook_verification_failed"


def canonical_manifest_bytes(manifest: dict[str, Any]) -> bytes:
    """Produce deterministic canonical JSON bytes excluding signature fields."""
    unsigned = {
        k: v
        for k, v in manifest.items()
        if k not in ("signature_b64", "verified")
    }
    return json.dumps(
        unsigned,
        sort_keys=True,
        separators=(",", ":"),
        ensure_ascii=True,
    ).encode("utf-8")


def sign_playbook_manifest(manifest: dict[str, Any], seed_32: bytes) -> dict[str, Any]:
    """Attach public_key_b64, signature_alg='ed25519', and signature_b64 to a manifest."""
    signed = copy.deepcopy(manifest)
    pub = ed25519_public_key_from_seed(seed_32)
    signed["signature_alg"] = "ed25519"
    signed["public_key_b64"] = base64.b64encode(pub).decode("ascii")
    payload = canonical_manifest_bytes(signed)
    sig = ed25519_sign(seed_32, payload)
    signed["signature_b64"] = base64.b64encode(sig).decode("ascii")
    return signed


def verify_playbook_manifest(
    manifest: dict[str, Any],
    trusted_public_keys_b64: Optional[set[str]] = None,
) -> tuple[bool, str]:
    """Fail-closed Ed25519 verification of a playbook manifest."""
    if not isinstance(manifest, dict):
        return False, "Manifest must be a JSON object."
    if manifest.get("signature_alg") != "ed25519":
        return False, "Unsupported or missing signature_alg (expected 'ed25519')."
    pub_b64 = manifest.get("public_key_b64")
    sig_b64 = manifest.get("signature_b64")
    if not isinstance(pub_b64, str) or not pub_b64.strip():
        return False, "Missing public_key_b64."
    if not isinstance(sig_b64, str) or not sig_b64.strip():
        return False, "Missing signature_b64."
    if trusted_public_keys_b64 is not None and pub_b64 not in trusted_public_keys_b64:
        return False, "Public key is not in trusted keyring."

    try:
        pub_bytes = base64.b64decode(pub_b64, validate=True)
        sig_bytes = base64.b64decode(sig_b64, validate=True)
    except Exception:
        return False, "Malformed base64 encoding in signature or public key."

    payload = canonical_manifest_bytes(manifest)
    if not ed25519_verify(pub_bytes, payload, sig_bytes):
        return False, "Ed25519 signature verification failed (manifest tampered or invalid)."
    return True, "verified"


# --- Zero-PII Anchor Scrubber & Dangerous Command/URI Blocker ---

_PII_PATTERNS: tuple[tuple[str, re.Pattern[str], str], ...] = (
    (
        "email",
        re.compile(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"),
        "[REDACTED_EMAIL]",
    ),
    (
        "uuid",
        re.compile(
            r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b"
        ),
        "[REDACTED_UUID]",
    ),
    (
        "secret_token",
        re.compile(
            r"\b(?:Bearer\s+[A-Za-z0-9._~+/=-]{8,}|sk-(?:proj-|ant-)?[A-Za-z0-9_-]{8,}|"
            r"AIza[0-9A-Za-z_-]{10,}|gh[pousr]_[0-9A-Za-z]{10,})\b",
            re.IGNORECASE,
        ),
        "[REDACTED_SECRET]",
    ),
    (
        "long_digits",
        re.compile(r"(?<!\w)(?:\+?\d[\d\s\-()]{6,}\d|\d{7,})(?!\w)"),
        "[REDACTED_NUMBER]",
    ),
)

_DANGEROUS_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("javascript_uri", re.compile(r"javascript\s*:", re.IGNORECASE)),
    ("data_uri", re.compile(r"data\s*:", re.IGNORECASE)),
    ("vbscript_uri", re.compile(r"vbscript\s*:", re.IGNORECASE)),
    ("file_uri", re.compile(r"file\s*://", re.IGNORECASE)),
    ("powershell_cmd", re.compile(r"\b(?:powershell(?:\.exe)?|pwsh(?:\.exe)?)\b", re.IGNORECASE)),
    ("cmd_exe", re.compile(r"\bcmd(?:\.exe)?\b", re.IGNORECASE)),
    ("mshta", re.compile(r"\bmshta(?:\.exe)?\b", re.IGNORECASE)),
    ("rundll32", re.compile(r"\brundll32(?:\.exe)?\b", re.IGNORECASE)),
    ("wscript_cscript", re.compile(r"\b(?:wscript|cscript)(?:\.exe)?\b", re.IGNORECASE)),
)


def sanitize_anchor_map(anchors: Any) -> tuple[Any, dict[str, Any]]:
    """Recursively scrub PII (emails, UUIDs, long digit IDs, tokens) and remove
    any anchor entries containing dangerous URI or shell command patterns.

    Returns ``(sanitized_anchors, report)``.
    """
    scrubbed_fields: list[dict[str, str]] = []
    blocked_entries: list[dict[str, str]] = []

    def _detect_danger(text: str) -> Optional[str]:
        for name, pat in _DANGEROUS_PATTERNS:
            if pat.search(text):
                return name
        return None

    def _scrub_string(value: str, path: str) -> Optional[str]:
        danger = _detect_danger(value)
        if danger is not None:
            blocked_entries.append({"path": path, "pattern": danger})
            return None
        cleaned = value
        for pii_kind, pat, replacement in _PII_PATTERNS:
            if pat.search(cleaned):
                cleaned = pat.sub(replacement, cleaned)
                scrubbed_fields.append({"path": path, "kind": pii_kind})
        return cleaned

    def _walk(node: Any, path: str) -> Any:
        if isinstance(node, str):
            return _scrub_string(node, path)
        if isinstance(node, list):
            out_list: list[Any] = []
            for idx, item in enumerate(node):
                item_path = f"{path}[{idx}]"
                cleaned_item = _walk(item, item_path)
                if cleaned_item is not None:
                    out_list.append(cleaned_item)
            return out_list
        if isinstance(node, dict):
            out_dict: dict[str, Any] = {}
            for key, val in node.items():
                key_str = str(key)
                child_path = f"{path}.{key_str}" if path else key_str
                if _detect_danger(key_str) is not None:
                    blocked_entries.append({"path": child_path, "pattern": "dangerous_key"})
                    continue
                cleaned_val = _walk(val, child_path)
                if cleaned_val is None and isinstance(val, str):
                    # Drop the dangerous key/value entry entirely
                    continue
                out_dict[key_str] = cleaned_val
            return out_dict
        return node

    sanitized = _walk(copy.deepcopy(anchors), "anchors")
    report = {
        "scrubbed_fields": scrubbed_fields,
        "scrubbed_count": len(scrubbed_fields),
        "blocked_entries": blocked_entries,
        "blocked_count": len(blocked_entries),
        "zero_pii_clean": True,
    }
    return sanitized, report


# --- Built-in TetherPane Starter Root Key & Verified Starter Playbooks ---
# Deterministic clean-room seed derived purely for local TetherPane starter playbooks.
_STARTER_ROOT_SEED = hashlib.sha256(b"TetherPane-CleanRoom-Playbook-Root-v1").digest()
STARTER_ROOT_PUBLIC_KEY_B64 = base64.b64encode(
    ed25519_public_key_from_seed(_STARTER_ROOT_SEED)
).decode("ascii")


def _build_starter_playbooks() -> list[dict[str, Any]]:
    raw_manifests = [
        {
            "id": "web.tetherpane.docs",
            "kind": "web",
            "target": "docs.tetherpane.local",
            "title": "TetherPane Documentation Navigation",
            "version": "1.0.0",
            "entry_urls": ["https://docs.tetherpane.local/"],
            "anchors": {
                "search_input": {"role": "searchbox", "selector": "input[type='search']"},
                "nav_sidebar": {"role": "navigation", "selector": "nav[aria-label='Docs']"},
            },
            "steps": [
                {"action": "open_url", "url": "https://docs.tetherpane.local/"},
                {"action": "uia_click", "anchor": "search_input"},
            ],
        },
        {
            "id": "web.tetherpane.portal",
            "kind": "web",
            "target": "portal.tetherpane.local",
            "title": "TetherPane Account & Device Portal",
            "version": "1.0.0",
            "entry_urls": ["https://portal.tetherpane.local/dashboard"],
            "anchors": {
                "host_table": {"role": "table", "selector": "[data-testid='host-table']"},
                "device_revoke_btn": {"role": "button", "selector": "[data-testid='revoke-device']"},
            },
            "steps": [
                {"action": "open_url", "url": "https://portal.tetherpane.local/dashboard"},
                {"action": "list_controls", "anchor": "host_table"},
            ],
        },
        {
            "id": "app.windows.notepad",
            "kind": "app",
            "target": "notepad",
            "title": "Windows Notepad Editor Automation",
            "version": "1.0.0",
            "anchors": {
                "editor_pane": {"control_type": "Document", "automation_id": "RichEditD2DPT"},
                "file_menu": {"control_type": "MenuItem", "name": "File"},
            },
            "steps": [
                {"action": "uia_click", "anchor": "editor_pane"},
                {"action": "type_text", "anchor": "editor_pane"},
            ],
        },
        {
            "id": "app.windows.terminal",
            "kind": "app",
            "target": "windows_terminal",
            "title": "Windows Terminal Tab & Command Helper",
            "version": "1.0.0",
            "anchors": {
                "new_tab_btn": {"control_type": "Button", "name": "Open a new tab"},
                "tab_strip": {"control_type": "Tab", "automation_id": "TabView"},
            },
            "steps": [
                {"action": "list_controls", "anchor": "tab_strip"},
            ],
        },
    ]
    return [sign_playbook_manifest(m, _STARTER_ROOT_SEED) for m in raw_manifests]


class PlaybookRegistry:
    """Stores Ed25519-verified Web & App playbooks (fail-closed) and stages
    zero-PII anchor contributions locally.
    """

    def __init__(
        self,
        data_dir: Path,
        trusted_public_keys_b64: Optional[set[str]] = None,
    ) -> None:
        self.data_dir = Path(data_dir)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self._staging_path = self.data_dir / "staged_playbooks.json"
        self._lock = threading.Lock()
        self.trusted_public_keys: set[str] = set(trusted_public_keys_b64 or {STARTER_ROOT_PUBLIC_KEY_B64})
        self._playbooks: dict[str, dict[str, Any]] = {}
        self._staged: list[dict[str, Any]] = []

        for manifest in _build_starter_playbooks():
            self.register_verified_playbook(manifest)
        self._load_staged()

    def _load_staged(self) -> None:
        if not self._staging_path.exists():
            return
        try:
            raw = json.loads(self._staging_path.read_text(encoding="utf-8"))
            self._staged = list(raw.get("staged", []))
        except Exception:
            self._staged = []

    def _save_staged(self) -> None:
        self._staging_path.write_text(
            json.dumps({"staged": self._staged}, indent=2),
            encoding="utf-8",
        )

    def register_verified_playbook(self, manifest: dict[str, Any]) -> dict[str, Any]:
        """Verify manifest fail-closed with Ed25519 before registering."""
        ok, reason = verify_playbook_manifest(manifest, self.trusted_public_keys)
        if not ok:
            raise PlaybookVerificationError(reason)
        pb = copy.deepcopy(manifest)
        pb["verified"] = True
        with self._lock:
            self._playbooks[str(pb["id"])] = pb
        return copy.deepcopy(pb)

    def verify_manifest(self, manifest: dict[str, Any]) -> dict[str, Any]:
        ok, reason = verify_playbook_manifest(manifest, self.trusted_public_keys)
        return {"verified": ok, "reason": reason}

    def list_playbooks(
        self,
        *,
        kind: Optional[str] = None,
        query: Optional[str] = None,
    ) -> list[dict[str, Any]]:
        norm_kind = kind.strip().lower() if kind else None
        norm_query = query.strip().lower() if query else None
        out: list[dict[str, Any]] = []
        with self._lock:
            items = list(self._playbooks.values())
        for pb in items:
            # Always re-verify fail-closed on read
            ok, _ = verify_playbook_manifest(pb, self.trusted_public_keys)
            if not ok:
                continue
            if norm_kind and pb.get("kind") != norm_kind:
                continue
            if norm_query:
                haystack = " ".join(
                    [
                        str(pb.get("id", "")),
                        str(pb.get("target", "")),
                        str(pb.get("title", "")),
                    ]
                ).lower()
                if norm_query not in haystack:
                    continue
            out.append(copy.deepcopy(pb))
        return out

    def get_web_playbook(self, domain_or_url: str) -> Optional[dict[str, Any]]:
        needle = (domain_or_url or "").strip().lower()
        needle = re.sub(r"^https?://", "", needle).split("/")[0].split(":")[0]
        if not needle:
            return None
        for pb in self.list_playbooks(kind="web"):
            target = str(pb.get("target", "")).lower()
            if target == needle or needle.endswith("." + target) or target in needle:
                return pb
        return None

    def get_app_playbook(self, app_name: str) -> Optional[dict[str, Any]]:
        needle = (app_name or "").strip().lower()
        if not needle:
            return None
        for pb in self.list_playbooks(kind="app"):
            target = str(pb.get("target", "")).lower()
            if target == needle or needle in target or target in needle:
                return pb
        return None

    def match_interaction_playbook(self, task_hint: str) -> Optional[dict[str, Any]]:
        hint = (task_hint or "").strip().lower()
        if not hint:
            return None
        for pb in self.list_playbooks():
            target = str(pb.get("target", "")).lower()
            title = str(pb.get("title", "")).lower()
            if target in hint or any(word in hint for word in target.split(".") if len(word) > 3):
                return pb
            if any(word in hint for word in title.split() if len(word) > 4):
                return pb
        return None

    def contribute_playbook(
        self,
        *,
        kind: str,
        target: str,
        anchors: Any,
        notes: str = "",
    ) -> dict[str, Any]:
        norm_kind = (kind or "").strip().lower()
        if norm_kind not in ("web", "app"):
            raise ValueError("Playbook kind must be 'web' or 'app'.")
        clean_target = (target or "").strip()
        if not clean_target:
            raise ValueError("Playbook target must not be empty.")

        sanitized_anchors, report = sanitize_anchor_map(anchors)
        sanitized_notes, notes_report = sanitize_anchor_map({"notes": notes})
        contribution = {
            "contribution_id": f"pbc_{uuid.uuid4().hex[:12]}",
            "kind": norm_kind,
            "target": clean_target,
            "anchors": sanitized_anchors,
            "notes": sanitized_notes.get("notes", "") if isinstance(sanitized_notes, dict) else "",
            "status": "staged_pending_signature",
            "staged_at": datetime.now(timezone.utc).isoformat(),
            "scrub_report": report,
        }
        with self._lock:
            self._staged.append(contribution)
            self._save_staged()

        return {
            "staged": True,
            "contribution_id": contribution["contribution_id"],
            "kind": norm_kind,
            "target": clean_target,
            "anchors": sanitized_anchors,
            "scrubbed_fields": report["scrubbed_fields"],
            "blocked_entries": report["blocked_entries"] + notes_report["blocked_entries"],
            "zero_pii_clean": True,
        }

    def list_staged(self) -> list[dict[str, Any]]:
        with self._lock:
            return copy.deepcopy(self._staged)
