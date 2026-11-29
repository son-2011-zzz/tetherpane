"""Exercise the Windows Host, Relay, and voice bridge with the bridge's crypto extra."""

import base64
import hashlib
import hmac
import http.client
import json
import os
from contextlib import ExitStack, contextmanager
from pathlib import Path
import re
import secrets
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from uuid import uuid4

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

ROOT = Path(__file__).resolve().parents[1]
BRIDGE = ROOT / "apps" / "voice-agent-bridge"
sys.path.insert(0, str(BRIDGE))

from tetherpane_bridge.playbooks import ed25519_public_key_from_seed, ed25519_sign, ed25519_verify
from tetherpane_bridge.stt import build_pcm_wav

LOOPBACK = "127.0.0.1"
TIMEOUT = 5
WS_GUID = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
LOCAL = "/local/v1"
RELAY = "/relay/v1/tunnel"
RD_HEADER = struct.Struct("!2sBBIQ")
STREAM_HKDF_INFO = bytes.fromhex("73746167656465736b") + b"-e2ee-v1-aes256gcm"
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def json_bytes(data):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


def json_request(port, path, data=None, *, headers=None, expected=200):
    raw = None if data is None else json_bytes(data)
    request = urllib.request.Request(
        f"http://{LOOPBACK}:{port}{path}",
        raw,
        {"Content-Type": "application/json", **(headers or {})},
    )
    try:
        response = OPENER.open(request, timeout=TIMEOUT)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        body = response.read()
        assert response.code == expected, f"{path}: HTTP {response.code}, expected {expected}: {body!r}"
        return json.loads(body)


def wait_until(probe, description, timeout=TIMEOUT):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if result := probe():
            return result
        time.sleep(0.05)
    raise TimeoutError(description)


@contextmanager
def daemon(command, log_path, address_pattern, *, cwd=ROOT, env=None):
    with log_path.open("wb") as log:
        process = subprocess.Popen(command, cwd=cwd, env={**os.environ, **(env or {})},
                                   stdout=log, stderr=subprocess.STDOUT)
        try:
            def bound_port():
                return process.poll() is None and re.search(
                    address_pattern, log_path.read_text(encoding="utf-8", errors="replace")
                )

            match = wait_until(bound_port, f"waiting for {command[0]} to bind", timeout=15)
            yield int(match[1])
        except Exception as error:
            error.add_note(log_path.read_text(encoding="utf-8", errors="replace"))
            raise
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=TIMEOUT)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=TIMEOUT)


class WebSocket:
    """Minimal client for the complete, uncompressed messages used by the smoke peers."""

    def __init__(self, port, path, ticket_header, ticket, expected=101):
        self.sock = socket.create_connection((LOOPBACK, port), timeout=TIMEOUT)
        self.reader = self.sock.makefile("rb")
        try:
            key = base64.b64encode(secrets.token_bytes(16))
            request = (
                f"GET {path} HTTP/1.1\r\nHost: {LOOPBACK}:{port}\r\n"
                "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n"
                f"Sec-WebSocket-Key: {key.decode()}\r\n{ticket_header}: {ticket}\r\n\r\n"
            )
            self.sock.sendall(request.encode("ascii"))
            status = self.reader.readline().split(maxsplit=2)
            assert len(status) >= 2 and int(status[1]) == expected, f"{path}: unexpected {status!r}"
            headers = http.client.parse_headers(self.reader)
            if expected == 101:
                accept = base64.b64encode(hashlib.sha1(key + WS_GUID).digest()).decode()
                assert headers["Sec-WebSocket-Accept"] == accept
        except BaseException:
            self.close()
            raise

    def close(self):
        self.reader.close()
        self.sock.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def send(self, opcode, data=b""):
        mask = secrets.token_bytes(4)
        size = len(data)
        if size < 126:
            length = bytes([size | 0x80])
        elif size <= 0xFFFF:
            length = b"\xfe" + struct.pack("!H", size)
        else:
            length = b"\xff" + struct.pack("!Q", size)
        masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(data))
        self.sock.sendall(bytes([opcode | 0x80]) + length + mask + masked)

    def send_json(self, data):
        self.send(1, json_bytes(data))

    def read_exact(self, size):
        data = self.reader.read(size)
        assert len(data) == size, "unexpected WebSocket EOF"
        return data

    def receive(self):
        first, second = self.read_exact(2)
        assert first & 0xF0 == 0x80 and second & 0x80 == 0, "unsupported server frame"
        size = second & 0x7F
        if size in (126, 127):
            size = int.from_bytes(self.read_exact(2 if size == 126 else 8), "big")
        assert size <= 8 * 1024 * 1024, "unexpectedly large smoke frame"
        return first & 0x0F, self.read_exact(size)

    def receive_json(self, message_type):
        for _ in range(120):
            opcode, payload = self.receive()
            if opcode == 1:
                data = json.loads(payload)
                assert data["type"] != "error", data
                if data["type"] == message_type:
                    return data
        raise AssertionError(f"did not receive {message_type}")


def b64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def unb64url(data):
    return base64.urlsafe_b64decode(data + "=" * (-len(data) % 4))


def sign_ticket(seed, claims):
    payload = json_bytes(claims)
    return f"{b64url(payload)}.{b64url(ed25519_sign(seed, payload))}"


def check_host(port, seed):
    status = json_request(port, f"{LOCAL}/status")
    assert status["bind_addr"] == f"{LOOPBACK}:{port}"
    assert status["tier"] == "free"
    invite = json_request(port, f"{LOCAL}/pairing/invite", {"ttl_sec": 300})
    assert "<svg" in invite["qr_svg"]
    device = json_request(port, f"{LOCAL}/pairing/redeem", {
        "invite_id": invite["invite_id"], "nonce": invite["nonce"], "device_name": "Smoke tablet",
        "pubkey_ed25519": base64.b64encode(ed25519_public_key_from_seed(secrets.token_bytes(32))).decode(),
    })
    ticket = device["peer_ticket"]
    encoded, signature = ticket.split(".")
    claims = unb64url(encoded)
    assert ed25519_verify(base64.b64decode(device["host_pubkey"]), claims, unb64url(signature))
    assert json.loads(claims)["device_id"] == device["device_id"]
    print("PASS host QR invite, redeem, and signed peer ticket")

    portrait = {"enabled": True, "preset": "portrait-tablet"}
    baseline = json_request(port, f"{LOCAL}/displays")
    assert baseline["displays"] and any(preset["id"] == portrait["preset"] for preset in baseline["presets"])
    json_request(port, f"{LOCAL}/displays/virtual", portrait, expected=403)
    now = int(time.time())
    entitlement = sign_ticket(seed, {
        "ticket_id": str(uuid4()), "user_id": "smoke-user", "host_id": status["host_id"],
        "hardware_fp_hash": status["hardware_fp_hash"], "tier": "ultra", "max_pcs": 10,
        "max_res_w": 3840, "max_res_h": 2160, "max_fps": 120, "allow_relay": True,
        "allow_444_stylus": True, "allow_device_lock": True, "kvm_mode": "multi4_edge",
        "issued_at_unix": now - 1, "expires_at_unix": now + 120,
    })
    json_request(port, f"{LOCAL}/entitlement", {"entitlement_ticket": entitlement})
    privacy = json_request(port, f"{LOCAL}/privacy-curtain", {"enabled": True})
    assert privacy["privacy_active"] is True

    with WebSocket(port, f"{LOCAL}/stream", "X-Peer-Ticket", ticket) as stream:
        # Valid X25519 public value from RFC 7748. This smoke inspects only outer ciphertext framing.
        public_key = bytes.fromhex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
        stream.send_json({
            "type": "hello", "protocol_version": 1,
            "client_ephemeral_pub_b64": base64.b64encode(public_key).decode(), "device_id": device["device_id"],
            "capabilities": {"codecs": ["mjpeg"], "max_w": 640, "max_h": 480, "max_fps": 30, "audio": False},
        })
        welcome = stream.receive_json("welcome")
        assert welcome["protocol_version"] == 1 and welcome["session_id"] and welcome["displays"]
        opcode, encrypted_frame = stream.receive()
        magic, frame_type, flags, sequence, timestamp = RD_HEADER.unpack_from(encrypted_frame)
        assert opcode == 2 and magic == b"RD" and frame_type == 4 and flags == 0
        assert sequence > 0 and timestamp > 0 and len(encrypted_frame) > 44
        stream.send_json({
            "type": "input", "seq": 1, "event": {"kind": "text", "text": "Xin chào Thế giới 你好"},
        })
        stream.send_json({"type": "ping", "ts_ms": 529})
        assert stream.receive_json("pong")["ts_ms"] == 529
        profile = json_request(port, f"{LOCAL}/displays/virtual", portrait)["profile"]
        assert (profile["preset"], profile["width"], profile["height"]) == ("portrait-tablet", 1600, 2560)
        stream.send_json({"type": "control", "action": "switch_monitor", "display_id": profile["id"]})
        stream.send_json({"type": "ping", "ts_ms": 530})
        assert stream.receive_json("pong")["ts_ms"] == 530
        active = json_request(port, f"{LOCAL}/displays")
        assert active["rollback_guard_armed"] and active["active_display_id"] == profile["id"]
        print("PASS host portrait preset, Free gate, and software privacy curtain")
        stream.send(8)

    def restored():
        inventory = json_request(port, f"{LOCAL}/displays")
        return inventory if inventory["topology_rollbacks"] > baseline["topology_rollbacks"] else None

    inventory = wait_until(restored, "host display topology did not roll back")
    assert not inventory["rollback_guard_armed"]
    assert inventory["active_display_id"] == baseline["active_display_id"]
    assert inventory["displays"] == baseline["displays"]
    print("PASS host WebSocket hello/welcome, UTF-8 input, pong, RD frame, and disconnect rollback")
    return status, device


def check_relay(host, relay, seed, secret, host_status, device):
    assert json_request(relay, "/health")["status"] == "ok"
    json_request(host, f"{LOCAL}/privacy-curtain", {"enabled": False})
    baseline = json_request(host, f"{LOCAL}/displays")
    session = str(uuid4())
    now = int(time.time())
    claims = {
        "session_id": session, "user_id": "smoke-user", "host_id": host_status["host_id"],
        "tier": "ultra", "priority": 3, "region": "smoke",
        "issued_at_unix": now - 1, "expires_at_unix": now + 120,
    }
    host_ticket = sign_ticket(seed, {**claims, "role": "host", "device_id": host_status["host_id"]})
    client_ticket = sign_ticket(seed, {**claims, "role": "client", "device_id": device["device_id"]})
    status_path = f"{LOCAL}/relay/status"
    attachment = json_request(host, f"{LOCAL}/relay/attach", {
        "relay_url": f"ws://{LOOPBACK}:{relay}{RELAY}", "relay_ticket": host_ticket,
    }, expected=202)
    assert attachment["session_id"] == session and "relay_ticket" not in attachment
    wait_until(lambda: json_request(host, status_path)["attached"], "Host did not attach to Relay")

    with WebSocket(relay, RELAY, "X-Relay-Ticket", client_ticket) as client:
        ephemeral = X25519PrivateKey.generate()
        client.send_json({
            "type": "hello", "protocol_version": 1, "device_id": device["device_id"],
            "client_ephemeral_pub_b64": base64.b64encode(ephemeral.public_key().public_bytes_raw()).decode(),
            "capabilities": {"codecs": ["mjpeg"], "max_w": 320, "max_h": 180, "max_fps": 10, "audio": True},
        })
        welcome = client.receive_json("welcome")
        assert welcome["session_id"] == session and welcome["negotiated"]["codec"] == "mjpeg"
        public = X25519PublicKey.from_public_bytes(base64.b64decode(welcome["host_ephemeral_pub_b64"]))
        cipher = AESGCM(HKDF(hashes.SHA256(), 32, session.encode(), STREAM_HKDF_INFO)
                        .derive(ephemeral.exchange(public)))
        media = {}
        for _ in range(60):
            opcode, payload = client.receive()
            assert opcode == 2 and RD_HEADER.unpack_from(payload)[:3] == (b"RD", 4, 0)
            offset = RD_HEADER.size
            inner = cipher.decrypt(payload[offset:offset + 12], payload[offset + 12:], None)
            magic, frame_type, flags, seq, timestamp = RD_HEADER.unpack_from(inner)
            assert magic == b"RD" and seq > 0 and timestamp > 0
            media[frame_type] = flags, inner[offset:]
            if 1 in media and 3 in media:
                break
        assert media[1][0] & 2 and media[1][1].startswith(b"\xff\xd8"), "missing decrypted MJPEG"
        assert media[3][0] & 8 and media[3][1], "missing decrypted PCM audio"
        client.send_json({"type": "input", "seq": 1, "event": {"kind": "text", "text": "Xin chào 世界"}})
        client.send_json({"type": "control", "action": "toggle_privacy", "enabled": True})
        client.send_json({
            "type": "control", "action": "virtual_display", "enabled": True,
            "width": 1600, "height": 2560, "refresh_hz": 60, "dpi_scale": 200,
        })
        client.send_json({"type": "control", "action": "switch_monitor", "display_id": "vdd-1"})
        client.send_json({"type": "ping", "ts_ms": 531})
        assert client.receive_json("pong")["ts_ms"] == 531
        active = json_request(host, f"{LOCAL}/displays")
        assert active["rollback_guard_armed"] and active["active_display_id"] == "vdd-1"
        assert any(d["id"] == "vdd-1" and (d["width"], d["height"]) == (1600, 2560) for d in active["displays"])
        assert json_request(host, f"{LOCAL}/status")["privacy_active"]
        assert json_request(host, status_path)["frames_forwarded"] >= 2
        print("PASS outbound Host and Relay stream, decrypted MJPEG/PCM, UTF-8 input, and display controls")

        kill = {"session_ids": [session], "reason": "gdpr_account_deleted"}
        signature = hmac.new(secret.encode(), json_bytes(kill), hashlib.sha256).hexdigest()
        result = json_request(relay, "/internal/v1/kill-session", kill,
                              headers={"X-Internal-Signature": signature})
        assert result["killed"] and result["terminated_sessions"] == 1
        deadline = time.monotonic() + TIMEOUT
        while time.monotonic() < deadline:
            opcode, payload = client.receive()
            if opcode == 8:
                assert payload[2:] == b"revoked"
                break
        else:
            raise AssertionError("Relay did not close client after kill")
    wait_until(lambda: not json_request(host, status_path)["attached"], "Relay did not close Host after kill")
    stopped = json_request(host, status_path)
    assert stopped["last_close_reason"] == "revoked" and stopped["last_error"] is None
    restored = json_request(host, f"{LOCAL}/displays")
    assert restored["topology_rollbacks"] > baseline["topology_rollbacks"]
    assert not restored["rollback_guard_armed"] and restored["displays"] == baseline["displays"]
    with WebSocket(relay, RELAY, "X-Relay-Ticket", client_ticket, expected=403):
        assert json_request(relay, "/health")["active_sessions"] == 0
    print("PASS signed Relay kill closes both sides, rolls back Host topology, and rejects reconnect with 403")


def check_discovery(host, host_status):
    path = f"{LOCAL}/discovery"
    before = json_request(host, path)
    bind_host, port = before["bind_addr"].rsplit(":", 1)
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe:
        probe.settimeout(TIMEOUT)
        probe.sendto(b"TETHERPANE_DISCOVER_V1", (bind_host, int(port)))
        payload, sender = probe.recvfrom(2048)
    assert sender == (bind_host, int(port))
    assert json.loads(payload) == {
        "service": "_tetherpane._tcp.local", "host_id": host_status["host_id"],
        "host_name": host_status["host_name"], "port": host, "protocol_version": 1,
    }
    def updated_stats():
        status = json_request(host, path)
        return status if status["replies_sent"] > before["replies_sent"] else None

    stats = wait_until(updated_stats, "UDP discovery counters did not update")
    assert stats["packets_received"] > before["packets_received"]
    print("PASS UDP LAN discovery advertises the live Host HTTP port and tracks replies")


def check_bridge(port, data_dir):
    assert json_request(port, "/health")["status"] == "ok"
    wav = base64.b64encode(build_pcm_wav(duration_ms=450)).decode("ascii")
    transcript = json_request(port, f"{LOCAL}/voice/transcribe", {"audio_wav_b64": wav, "lang": "vi"})
    assert transcript["lang"] == "vi" and transcript["text"].strip()
    speech = json_request(port, f"{LOCAL}/voice/speak", {
        "text": "Use password=SmokeSecret123 to proceed", "lang": "en", "voice_id": "en_aria",
    })
    assert speech["transcript"]["text"] == speech["redacted_text"] == "Use [redacted] to proceed"
    with OPENER.open(f"http://{LOOPBACK}:{port}/voice", timeout=TIMEOUT) as response:
        card = response.read().decode("utf-8")
    assert "Spoken transcript" in card and "data-copy-transcript" in card and "SmokeSecret123" not in card
    wav_before_clone = set(data_dir.rglob("*.wav"))
    clone = json_request(port, f"{LOCAL}/voice/clone", {
        "slot_name": "Smoke voice", "lang": "en", "tier": "free", "reference_wav_b64": wav,
    })
    assert clone["raw_audio_deleted"] is True
    assert set(data_dir.rglob("*.wav")) == wav_before_clone, "clone left a raw audio file behind"
    print("PASS bridge transcription, redacted speech/transcript card, and raw voice sample deletion")

    created = json_request(port, f"{LOCAL}/conversations", {"action": "create", "title": "Smoke thread"})
    conversation_id = created["conversation"]["id"]
    path = f"{LOCAL}/conversations/{conversation_id}/messages"
    message = json_request(port, path, {"text": "Check status", "lang": "en", "brain_source": "agent"})
    history = json_request(port, path)["messages"]
    assert message["transcript"]["text"] == message["assistant_msg"]["content"]
    assert [entry["role"] for entry in history] == ["user", "assistant"]
    rpc = json_request(port, f"{LOCAL}/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
    tools = {tool["name"] for tool in rpc["result"]["tools"]}
    assert len(tools) == 13 and all(name.startswith("bridge_") for name in tools)
    print("PASS bridge conversation history and HTTP MCP discovery of 13 tools")


def main():
    subprocess.run(["cargo", "build", "--workspace"], cwd=ROOT, check=True)
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT,
    )
    debug = Path(json.loads(metadata)["target_directory"]) / "debug"
    extension = ".exe" if os.name == "nt" else ""
    seed = secrets.token_bytes(32)
    public_key = base64.b64encode(ed25519_public_key_from_seed(seed)).decode("ascii")
    relay_secret = secrets.token_hex(32)
    with tempfile.TemporaryDirectory(prefix="tetherpane-smoke-") as directory, ExitStack() as processes:
        temp = Path(directory)
        host = processes.enter_context(daemon(
            [str(debug / f"tetherpane-host{extension}"), "--synthetic"], temp / "host.log",
            r"daemon listening addr=127\.0\.0\.1:(\d+)",
            env={"TETHERPANE_BIND": f"{LOOPBACK}:0", "TETHERPANE_DISCOVERY_ADDR": f"{LOOPBACK}:0",
                 "TETHERPANE_RELAY_URL": "", "TETHERPANE_RELAY_TICKET": "",
                 "ENTITLEMENT_ED25519_PUBLIC_KEY_B64": public_key, "RUST_LOG": "info"},
        ))
        relay = processes.enter_context(daemon(
            [str(debug / f"tetherpane-relay{extension}")], temp / "relay.log",
            r"Relay listening addr=127\.0\.0\.1:(\d+)",
            env={"RELAY_BIND": f"{LOOPBACK}:0", "RELAY_ED25519_PUBLIC_KEY_B64": public_key,
                 "RELAY_INTERNAL_HMAC_SECRET": relay_secret, "FLY_REGION": "smoke", "RUST_LOG": "info"},
        ))
        data_dir = temp / "bridge-data"
        bridge = processes.enter_context(daemon(
            [sys.executable, "-m", "tetherpane_bridge", "--port", "0", "--data-dir", str(data_dir)],
            temp / "bridge.log", r"listening on http://127\.0\.0\.1:(\d+)", cwd=BRIDGE,
        ))
        status, device = check_host(host, seed)
        check_relay(host, relay, seed, relay_secret, status, device)
        check_discovery(host, status)
        check_bridge(bridge, data_dir)
    print("Cross-stack smoke: 8/8 checks passed; all 3 loopback processes stopped")


if __name__ == "__main__":
    main()
