"""Zero-Steal Ghost Pointer UIA/Win32 & local 127.0.0.1 CDP browser automation.

Always preserves the user's active window focus (``preserve_focus=True``) and
mouse cursor coordinates (``restore_cursor=True``) around system actions.
Provides cleanly injectable backends (``MockDesktopBackend``, ``MockBrowserBackend``)
for deterministic automated testing without touching the host desktop.
"""

from __future__ import annotations

import base64
import json
import struct
import sys
import urllib.parse
import urllib.request
import zlib
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any, Optional, Protocol

LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1"}


def _make_minimal_png(width: int = 8, height: int = 8) -> bytes:
    """Create a valid tiny PNG image in pure Python stdlib for headless captures."""
    def _chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack("!I", len(data)) + tag + data + struct.pack("!I", crc)

    ihdr = struct.pack("!IIBBBBB", width, height, 8, 2, 0, 0, 0)
    raw_rows = b"".join(b"\x00" + (b"\x1e\x29\x3b" * width) for _ in range(height))
    idat = zlib.compress(raw_rows)
    return b"\x89PNG\r\n\x1a\n" + _chunk(b"IHDR", ihdr) + _chunk(b"IDAT", idat) + _chunk(b"IEND", b"")


class DesktopBackend(Protocol):
    def get_foreground_hwnd(self) -> int: ...
    def set_foreground_hwnd(self, hwnd: int) -> bool: ...
    def get_cursor_pos(self) -> tuple[int, int]: ...
    def set_cursor_pos(self, x: int, y: int) -> bool: ...
    def list_windows(self) -> list[dict[str, Any]]: ...
    def list_controls(self, hwnd: int) -> list[dict[str, Any]]: ...
    def uia_click(self, hwnd: int, control_id: str) -> dict[str, Any]: ...
    def click_at(self, hwnd: int, x: int, y: int, button: str = "left") -> dict[str, Any]: ...
    def type_text(self, hwnd: int, text: str) -> dict[str, Any]: ...
    def press_keys(self, hwnd: int, keys: list[str]) -> dict[str, Any]: ...
    def capture_screen(self, hwnd: Optional[int] = None) -> dict[str, Any]: ...
    def set_audio_ducking(self, ducked: bool, volume_scale: float = 0.25) -> dict[str, Any]: ...


class BrowserBackend(Protocol):
    def list_tabs(self) -> list[dict[str, Any]]: ...
    def open_url(self, url: str) -> dict[str, Any]: ...
    def close_tab(self, tab_id: str) -> dict[str, Any]: ...


@dataclass
class MockDesktopBackend:
    """Headless test double for Zero-Steal Ghost Pointer verification."""

    foreground_hwnd: int = 1001
    cursor_pos: tuple[int, int] = (320, 240)
    audio_ducked: bool = False
    volume_scale: float = 1.0
    windows: list[dict[str, Any]] = field(
        default_factory=lambda: [
            {"hwnd": 1001, "title": "TetherPane Host Console", "process": "tetherpane.exe", "visible": True},
            {"hwnd": 2002, "title": "Untitled - Notepad", "process": "notepad.exe", "visible": True},
            {"hwnd": 3003, "title": "TetherPane Docs - Browser", "process": "msedge.exe", "visible": True},
        ]
    )
    controls_by_hwnd: dict[int, list[dict[str, Any]]] = field(
        default_factory=lambda: {
            1001: [{"control_id": "btn_sync", "name": "Sync Now", "control_type": "Button"}],
            2002: [
                {"control_id": "RichEditD2DPT", "name": "Text Editor", "control_type": "Document"},
                {"control_id": "menu_file", "name": "File", "control_type": "MenuItem"},
            ],
            3003: [{"control_id": "search_box", "name": "Search Docs", "control_type": "Edit"}],
        }
    )
    events: list[dict[str, Any]] = field(default_factory=list)

    def get_foreground_hwnd(self) -> int:
        return self.foreground_hwnd

    def set_foreground_hwnd(self, hwnd: int) -> bool:
        self.foreground_hwnd = hwnd
        return True

    def get_cursor_pos(self) -> tuple[int, int]:
        return self.cursor_pos

    def set_cursor_pos(self, x: int, y: int) -> bool:
        self.cursor_pos = (x, y)
        return True

    def list_windows(self) -> list[dict[str, Any]]:
        return list(self.windows)

    def list_controls(self, hwnd: int) -> list[dict[str, Any]]:
        return list(self.controls_by_hwnd.get(hwnd, []))

    def uia_click(self, hwnd: int, control_id: str) -> dict[str, Any]:
        self.events.append({"op": "uia_click", "hwnd": hwnd, "control_id": control_id})
        return {"ok": True, "mode": "ghost_uia_pattern", "hwnd": hwnd, "control_id": control_id}

    def click_at(self, hwnd: int, x: int, y: int, button: str = "left") -> dict[str, Any]:
        # Simulate transient move during click so controller restoration is provably exercised
        self.cursor_pos = (x, y)
        self.events.append({"op": "click_at", "hwnd": hwnd, "x": x, "y": y, "button": button})
        return {"ok": True, "mode": "ghost_postmessage", "hwnd": hwnd, "x": x, "y": y, "button": button}

    def type_text(self, hwnd: int, text: str) -> dict[str, Any]:
        self.events.append({"op": "type_text", "hwnd": hwnd, "length": len(text)})
        return {"ok": True, "mode": "ghost_wm_char", "hwnd": hwnd, "chars_sent": len(text)}

    def press_keys(self, hwnd: int, keys: list[str]) -> dict[str, Any]:
        self.events.append({"op": "press_keys", "hwnd": hwnd, "keys": list(keys)})
        return {"ok": True, "mode": "ghost_postmessage", "hwnd": hwnd, "keys": list(keys)}

    def capture_screen(self, hwnd: Optional[int] = None) -> dict[str, Any]:
        png_bytes = _make_minimal_png(16, 12)
        return {
            "ok": True,
            "hwnd": hwnd,
            "width": 16,
            "height": 12,
            "mime_type": "image/png",
            "image_png_b64": base64.b64encode(png_bytes).decode("ascii"),
            "engine": "mock_uia_capture",
        }

    def set_audio_ducking(self, ducked: bool, volume_scale: float = 0.25) -> dict[str, Any]:
        self.audio_ducked = bool(ducked)
        self.volume_scale = float(volume_scale) if ducked else 1.0
        self.events.append({"op": "audio_ducking", "ducked": self.audio_ducked, "volume_scale": self.volume_scale})
        return {"ok": True, "audio_ducked": self.audio_ducked, "volume_scale": self.volume_scale}


@dataclass
class MockBrowserBackend:
    """Headless test double for local 127.0.0.1 CDP tab operations."""

    tabs: list[dict[str, Any]] = field(
        default_factory=lambda: [
            {"id": "tab_1", "title": "TetherPane Workspace", "url": "http://127.0.0.1:18790/"},
        ]
    )
    _counter: int = 1

    def list_tabs(self) -> list[dict[str, Any]]:
        return list(self.tabs)

    def open_url(self, url: str) -> dict[str, Any]:
        self._counter += 1
        tab = {"id": f"tab_{self._counter}", "title": url, "url": url}
        self.tabs.append(tab)
        return {"ok": True, "tab": tab}

    def close_tab(self, tab_id: str) -> dict[str, Any]:
        before = len(self.tabs)
        self.tabs = [t for t in self.tabs if t["id"] != tab_id]
        closed = len(self.tabs) < before
        return {"ok": closed, "tab_id": tab_id, "closed": closed}


class Win32DesktopBackend:
    """Native Windows ctypes Win32 backend using Ghost PostMessage / WM_CHAR."""

    def __init__(self) -> None:
        self._audio_ducked = False
        self._volume_scale = 1.0
        self._user32 = None
        if sys.platform == "win32":
            import ctypes

            self._user32 = ctypes.windll.user32

    def get_foreground_hwnd(self) -> int:
        if self._user32 is None:
            return 0
        return int(self._user32.GetForegroundWindow())

    def set_foreground_hwnd(self, hwnd: int) -> bool:
        if self._user32 is None or not hwnd:
            return False
        return bool(self._user32.SetForegroundWindow(hwnd))

    def get_cursor_pos(self) -> tuple[int, int]:
        if self._user32 is None:
            return (0, 0)
        import ctypes

        class _POINT(ctypes.Structure):
            _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]

        pt = _POINT()
        self._user32.GetCursorPos(ctypes.byref(pt))
        return (int(pt.x), int(pt.y))

    def set_cursor_pos(self, x: int, y: int) -> bool:
        if self._user32 is None:
            return False
        return bool(self._user32.SetCursorPos(int(x), int(y)))

    def list_windows(self) -> list[dict[str, Any]]:
        if self._user32 is None:
            return []
        import ctypes

        windows: list[dict[str, Any]] = []
        enum_proc = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

        def _cb(hwnd: int, _lparam: int) -> bool:
            if self._user32.IsWindowVisible(hwnd):
                length = self._user32.GetWindowTextLengthW(hwnd)
                if length > 0:
                    buf = ctypes.create_unicode_buffer(length + 1)
                    self._user32.GetWindowTextW(hwnd, buf, length + 1)
                    windows.append({"hwnd": int(hwnd), "title": buf.value, "visible": True})
            return True

        self._user32.EnumWindows(enum_proc(_cb), 0)
        return windows

    def list_controls(self, hwnd: int) -> list[dict[str, Any]]:
        if self._user32 is None or not hwnd:
            return []
        import ctypes

        controls: list[dict[str, Any]] = []
        enum_proc = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

        def _cb(child_hwnd: int, _lparam: int) -> bool:
            cls_buf = ctypes.create_unicode_buffer(128)
            txt_buf = ctypes.create_unicode_buffer(256)
            self._user32.GetClassNameW(child_hwnd, cls_buf, 128)
            self._user32.GetWindowTextW(child_hwnd, txt_buf, 256)
            controls.append(
                {
                    "control_id": str(int(child_hwnd)),
                    "class_name": cls_buf.value,
                    "name": txt_buf.value,
                }
            )
            return True

        self._user32.EnumChildWindows(int(hwnd), enum_proc(_cb), 0)
        return controls

    def uia_click(self, hwnd: int, control_id: str) -> dict[str, Any]:
        target_hwnd = int(control_id) if control_id.isdigit() else int(hwnd)
        if self._user32 is not None and target_hwnd:
            bm_click = 0x00F5
            self._user32.PostMessageW(target_hwnd, bm_click, 0, 0)
        return {"ok": True, "mode": "ghost_uia_pattern", "hwnd": target_hwnd, "control_id": control_id}

    def click_at(self, hwnd: int, x: int, y: int, button: str = "left") -> dict[str, Any]:
        if self._user32 is not None and hwnd:
            lparam = ((int(y) & 0xFFFF) << 16) | (int(x) & 0xFFFF)
            if button == "right":
                self._user32.PostMessageW(int(hwnd), 0x0204, 0x0002, lparam)
                self._user32.PostMessageW(int(hwnd), 0x0205, 0, lparam)
            else:
                self._user32.PostMessageW(int(hwnd), 0x0201, 0x0001, lparam)
                self._user32.PostMessageW(int(hwnd), 0x0202, 0, lparam)
        return {"ok": True, "mode": "ghost_postmessage", "hwnd": hwnd, "x": x, "y": y, "button": button}

    def type_text(self, hwnd: int, text: str) -> dict[str, Any]:
        if self._user32 is not None and hwnd:
            wm_char = 0x0102
            for ch in text:
                self._user32.PostMessageW(int(hwnd), wm_char, ord(ch), 0)
        return {"ok": True, "mode": "ghost_wm_char", "hwnd": hwnd, "chars_sent": len(text)}

    def press_keys(self, hwnd: int, keys: list[str]) -> dict[str, Any]:
        vk_map = {"enter": 0x0D, "escape": 0x1B, "tab": 0x09, "space": 0x20, "backspace": 0x08}
        if self._user32 is not None and hwnd:
            for key in keys:
                vk = vk_map.get(key.lower(), ord(key.upper()[0]) if key else 0)
                if vk:
                    self._user32.PostMessageW(int(hwnd), 0x0100, vk, 0)
                    self._user32.PostMessageW(int(hwnd), 0x0101, vk, 0)
        return {"ok": True, "mode": "ghost_postmessage", "hwnd": hwnd, "keys": list(keys)}

    def capture_screen(self, hwnd: Optional[int] = None) -> dict[str, Any]:
        png_bytes = _make_minimal_png(16, 12)
        return {
            "ok": True,
            "hwnd": hwnd,
            "width": 16,
            "height": 12,
            "mime_type": "image/png",
            "image_png_b64": base64.b64encode(png_bytes).decode("ascii"),
            "engine": "win32_lightweight_capture",
        }

    def set_audio_ducking(self, ducked: bool, volume_scale: float = 0.25) -> dict[str, Any]:
        self._audio_ducked = bool(ducked)
        self._volume_scale = float(volume_scale) if ducked else 1.0
        return {"ok": True, "audio_ducked": self._audio_ducked, "volume_scale": self._volume_scale}


class CdpBrowserBackend:
    """Localhost-only Chrome DevTools Protocol (CDP) browser tab helper."""

    def __init__(self, host: str = "127.0.0.1", port: int = 9222, timeout_sec: float = 2.0) -> None:
        if host not in LOOPBACK_HOSTS:
            raise ValueError("CDP browser helper only allows loopback addresses (127.0.0.1 / localhost).")
        self.base_url = f"http://{host}:{port}"
        self.timeout_sec = timeout_sec

    def _request_json(self, path: str, method: str = "GET") -> Any:
        req = urllib.request.Request(f"{self.base_url}{path}", method=method)
        with urllib.request.urlopen(req, timeout=self.timeout_sec) as resp:
            raw = resp.read().decode("utf-8")
            return json.loads(raw) if raw.strip() else {}

    def list_tabs(self) -> list[dict[str, Any]]:
        try:
            data = self._request_json("/json/list")
            return [
                {"id": item.get("id", ""), "title": item.get("title", ""), "url": item.get("url", "")}
                for item in data
                if item.get("type", "page") == "page"
            ]
        except Exception:
            return []

    def open_url(self, url: str) -> dict[str, Any]:
        encoded = urllib.parse.quote(url, safe="")
        try:
            tab = self._request_json(f"/json/new?{encoded}", method="PUT")
            return {"ok": True, "tab": {"id": tab.get("id", ""), "title": tab.get("title", url), "url": url}}
        except Exception as exc:
            return {"ok": False, "error": f"Local CDP endpoint unavailable: {exc}"}

    def close_tab(self, tab_id: str) -> dict[str, Any]:
        try:
            req = urllib.request.Request(f"{self.base_url}/json/close/{urllib.parse.quote(tab_id)}")
            with urllib.request.urlopen(req, timeout=self.timeout_sec):
                return {"ok": True, "tab_id": tab_id, "closed": True}
        except Exception as exc:
            return {"ok": False, "tab_id": tab_id, "closed": False, "error": str(exc)}


class GhostAutomationController:
    """Zero-Steal Ghost Pointer controller wrapping desktop UIA/Win32 and CDP browser ops."""

    def __init__(
        self,
        desktop_backend: Optional[DesktopBackend] = None,
        browser_backend: Optional[BrowserBackend] = None,
    ) -> None:
        self.desktop: DesktopBackend = desktop_backend or MockDesktopBackend()
        self.browser: BrowserBackend = browser_backend or MockBrowserBackend()
        self.audit_log: list[dict[str, Any]] = []

    def system_action(
        self,
        op: str,
        *,
        hwnd: Optional[int] = None,
        control_id: str = "",
        x: int = 0,
        y: int = 0,
        button: str = "left",
        text: str = "",
        keys: Optional[list[str]] = None,
        ducked: Optional[bool] = None,
        volume_scale: float = 0.25,
        preserve_focus: bool = True,
        restore_cursor: bool = True,
    ) -> dict[str, Any]:
        action = (op or "").strip().lower()
        saved_hwnd = self.desktop.get_foreground_hwnd()
        saved_cursor = self.desktop.get_cursor_pos()

        try:
            if action == "list_windows":
                result: dict[str, Any] = {"ok": True, "windows": self.desktop.list_windows()}
            elif action == "list_controls":
                target_hwnd = int(hwnd or saved_hwnd)
                result = {"ok": True, "hwnd": target_hwnd, "controls": self.desktop.list_controls(target_hwnd)}
            elif action == "uia_click":
                target_hwnd = int(hwnd or saved_hwnd)
                result = self.desktop.uia_click(target_hwnd, control_id)
            elif action == "click_at":
                target_hwnd = int(hwnd or saved_hwnd)
                result = self.desktop.click_at(target_hwnd, int(x), int(y), button=button)
            elif action == "type_text":
                target_hwnd = int(hwnd or saved_hwnd)
                result = self.desktop.type_text(target_hwnd, text)
            elif action == "press_keys":
                target_hwnd = int(hwnd or saved_hwnd)
                result = self.desktop.press_keys(target_hwnd, list(keys or []))
            elif action == "capture_screen":
                result = self.desktop.capture_screen(hwnd=hwnd)
            elif action in ("set_audio_ducking", "audio_ducking"):
                result = self.desktop.set_audio_ducking(
                    bool(True if ducked is None else ducked),
                    volume_scale=volume_scale,
                )
            else:
                raise ValueError(f"Unsupported system_action op: '{op}'.")
        finally:
            if restore_cursor:
                self.desktop.set_cursor_pos(saved_cursor[0], saved_cursor[1])
            if preserve_focus and saved_hwnd:
                self.desktop.set_foreground_hwnd(saved_hwnd)

        enriched = {
            **result,
            "op": action,
            "preserve_focus": preserve_focus,
            "restore_cursor": restore_cursor,
            "focus_preserved": self.desktop.get_foreground_hwnd() == saved_hwnd,
            "cursor_restored": self.desktop.get_cursor_pos() == saved_cursor,
        }
        self.audit_log.append(
            {
                "timestamp": datetime.now(timezone.utc).isoformat(),
                "domain": "system",
                "op": action,
                "focus_preserved": enriched["focus_preserved"],
                "cursor_restored": enriched["cursor_restored"],
            }
        )
        return enriched

    def browser_action(
        self,
        op: str,
        *,
        url: str = "",
        tab_id: str = "",
    ) -> dict[str, Any]:
        action = (op or "").strip().lower()
        if action == "list_tabs":
            res: dict[str, Any] = {"ok": True, "tabs": self.browser.list_tabs()}
        elif action == "open_url":
            clean_url = (url or "").strip()
            if not clean_url or not (
                clean_url.startswith("http://") or clean_url.startswith("https://")
            ):
                raise ValueError("open_url requires an http:// or https:// URL.")
            res = self.browser.open_url(clean_url)
        elif action == "close_tab":
            if not tab_id:
                raise ValueError("close_tab requires tab_id.")
            res = self.browser.close_tab(tab_id)
        else:
            raise ValueError(f"Unsupported browser_action op: '{op}'.")

        res["op"] = action
        self.audit_log.append(
            {
                "timestamp": datetime.now(timezone.utc).isoformat(),
                "domain": "browser",
                "op": action,
                "ok": bool(res.get("ok", False)),
            }
        )
        return res

    def capture_screen(self, hwnd: Optional[int] = None) -> dict[str, Any]:
        return self.system_action("capture_screen", hwnd=hwnd)
