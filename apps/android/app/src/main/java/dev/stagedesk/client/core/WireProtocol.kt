package dev.stagedesk.client.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Clean-room shared wire protocol contract for StageDesk.
 *
 * Binary Media Frame (16-byte big-endian header + payload):
 *   bytes 0..1  : magic = 0x52, 0x44 ("RD")
 *   byte  2     : frame_type (1=video_key, 2=video_delta, 3=audio, 4=e2ee_wrapped)
 *   byte  3     : flags (u8)
 *   bytes 4..7  : seq (u32 big-endian)
 *   bytes 8..15 : ts_ms (u64 big-endian)
 *   bytes 16..N : payload (for frame_type=4: 12-byte nonce + AES-256-GCM ciphertext+tag wrapping an inner RD frame)
 */
object WireProtocol {
    const val PROTOCOL_VERSION: Int = 1
    const val MAGIC_0: Byte = 0x52 // 'R'
    const val MAGIC_1: Byte = 0x44 // 'D'
    const val BINARY_HEADER_SIZE: Int = 16

    // Shared HTTP & WS endpoint paths
    const val PATH_PAIRING_INVITE = "/local/v1/pairing/invite"
    const val PATH_PAIRING_REDEEM = "/local/v1/pairing/redeem"
    const val PATH_LOCAL_DEVICES = "/local/v1/devices"
    const val PATH_LOCAL_DISPLAYS = "/local/v1/displays"
    const val PATH_LOCAL_VIRTUAL_DISPLAY = "/local/v1/displays/virtual"
    const val PATH_LOCAL_PRIVACY_CURTAIN = "/local/v1/privacy-curtain"
    const val PATH_LOCAL_STREAM_WS = "/local/v1/stream"

    const val PATH_RELAY_TUNNEL_WS = "/relay/v1/tunnel"
    const val PATH_INTERNAL_KILL_SESSION = "/internal/v1/kill-session"

    const val PATH_API_ACCOUNT_OVERVIEW = "/api/v1/account/overview"
    const val PATH_API_RELAY_SESSIONS = "/api/v1/relay/sessions"
    const val PATH_API_BILLING_GOOGLE_PLAY_VERIFY = "/api/v1/billing/google-play/verify"
    const val PATH_API_DEVICES_REGISTER = "/api/v1/devices/register"

    // Shared Auth Headers
    const val HEADER_PEER_TICKET = "X-Peer-Ticket"
    const val HEADER_RELAY_TICKET = "X-Relay-Ticket"
    const val HEADER_INTERNAL_SIGNATURE = "X-Internal-Signature"

    @OptIn(ExperimentalSerializationApi::class)
    val json: Json = Json {
        classDiscriminator = "type"
        encodeDefaults = true
        ignoreUnknownKeys = true
        explicitNulls = false
    }

    enum class FrameType(val code: Byte) {
        VIDEO_KEY(1),
        VIDEO_DELTA(2),
        AUDIO(3),
        E2EE_WRAPPED(4);

        companion object {
            fun fromCode(code: Byte): FrameType =
                entries.firstOrNull { it.code == code }
                    ?: throw IllegalArgumentException("Unknown RD frame_type: ${code.toInt() and 0xFF}")
        }
    }

    data class BinaryMediaFrame(
        val frameType: FrameType,
        val flags: Int = 0,
        val seq: Long,
        val tsMs: Long,
        val payload: ByteArray,
    ) {
        init {
            require(flags in 0..0xFF) { "flags must fit in u8 (0..255), got $flags" }
            require(seq in 0L..0xFFFFFFFFL) { "seq must fit in u32, got $seq" }
            require(tsMs >= 0L) { "tsMs must be non-negative, got $tsMs" }
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is BinaryMediaFrame) return false
            return frameType == other.frameType &&
                flags == other.flags &&
                seq == other.seq &&
                tsMs == other.tsMs &&
                payload.contentEquals(other.payload)
        }

        override fun hashCode(): Int {
            var result = frameType.hashCode()
            result = 31 * result + flags
            result = 31 * result + seq.hashCode()
            result = 31 * result + tsMs.hashCode()
            result = 31 * result + payload.contentHashCode()
            return result
        }
    }

    fun encodeBinaryFrame(frame: BinaryMediaFrame): ByteArray {
        val buf = ByteBuffer.allocate(BINARY_HEADER_SIZE + frame.payload.size)
            .order(ByteOrder.BIG_ENDIAN)
        buf.put(MAGIC_0)
        buf.put(MAGIC_1)
        buf.put(frame.frameType.code)
        buf.put((frame.flags and 0xFF).toByte())
        buf.putInt((frame.seq and 0xFFFFFFFFL).toInt())
        buf.putLong(frame.tsMs)
        buf.put(frame.payload)
        return buf.array()
    }

    fun decodeBinaryFrame(bytes: ByteArray): BinaryMediaFrame {
        require(bytes.size >= BINARY_HEADER_SIZE) {
            "Binary frame too short: ${bytes.size} bytes (min $BINARY_HEADER_SIZE)"
        }
        require(bytes[0] == MAGIC_0 && bytes[1] == MAGIC_1) {
            "Invalid RD frame magic: 0x%02X 0x%02X".format(bytes[0], bytes[1])
        }
        val buf = ByteBuffer.wrap(bytes).order(ByteOrder.BIG_ENDIAN)
        buf.position(2)
        val frameType = FrameType.fromCode(buf.get())
        val flags = buf.get().toInt() and 0xFF
        val seq = buf.int.toLong() and 0xFFFFFFFFL
        val tsMs = buf.long
        val payload = ByteArray(bytes.size - BINARY_HEADER_SIZE)
        buf.get(payload)
        return BinaryMediaFrame(
            frameType = frameType,
            flags = flags,
            seq = seq,
            tsMs = tsMs,
            payload = payload,
        )
    }

    fun encodeTextFrame(frame: WsTextFrame): String =
        json.encodeToString(WsTextFrame.serializer(), frame)

    fun decodeTextFrame(raw: String): WsTextFrame =
        json.decodeFromString(WsTextFrame.serializer(), raw)
}

@Serializable
sealed interface WsTextFrame

@Serializable
data class ClientCapabilitiesDto(
    val codecs: List<String> = listOf("h264", "mjpeg"),
    @SerialName("max_w") val maxW: Int = 1920,
    @SerialName("max_h") val maxH: Int = 1080,
    @SerialName("max_fps") val maxFps: Int = 30,
)

@Serializable
data class NegotiatedStreamDto(
    val codec: String = "h264",
    val w: Int = 1920,
    val h: Int = 1080,
    val fps: Int = 30,
)

@Serializable
data class DisplayDescriptorDto(
    val id: String,
    val label: String,
    val width: Int,
    val height: Int,
    @SerialName("refresh_hz") val refreshHz: Int = 60,
    @SerialName("dpi_scale") val dpiScale: Int = 100,
    @SerialName("is_primary") val isPrimary: Boolean = false,
    @SerialName("is_virtual") val isVirtual: Boolean = false,
    @SerialName("is_active") val isActive: Boolean = false,
)

@Serializable
@SerialName("hello")
data class HelloFrame(
    @SerialName("protocol_version") val protocolVersion: Int = WireProtocol.PROTOCOL_VERSION,
    @SerialName("client_ephemeral_pub_b64") val clientEphemeralPubB64: String,
    @SerialName("device_id") val deviceId: String,
    val capabilities: ClientCapabilitiesDto = ClientCapabilitiesDto(),
) : WsTextFrame

@Serializable
@SerialName("welcome")
data class WelcomeFrame(
    @SerialName("protocol_version") val protocolVersion: Int = WireProtocol.PROTOCOL_VERSION,
    @SerialName("host_ephemeral_pub_b64") val hostEphemeralPubB64: String,
    @SerialName("session_id") val sessionId: String,
    val negotiated: NegotiatedStreamDto = NegotiatedStreamDto(),
    val displays: List<DisplayDescriptorDto> = emptyList(),
) : WsTextFrame

@Serializable
data class InputEventDto(
    val kind: String,
    val x: Double? = null,
    val y: Double? = null,
    val dx: Double? = null,
    val dy: Double? = null,
    val button: String? = null,
    val action: String? = null,
    val key: String? = null,
    val code: Int? = null,
    val text: String? = null,
    val modifiers: List<String>? = null,
    val pressure: Double? = null,
    val tilt: Double? = null,
    val orientation: Double? = null,
    val phase: String? = null,
    @SerialName("wheel_dx") val wheelDx: Double? = null,
    @SerialName("wheel_dy") val wheelDy: Double? = null,
) {
    companion object {
        const val KIND_MOUSE_MOVE = "mouse_move"
        const val KIND_MOUSE_BTN = "mouse_btn"
        const val KIND_WHEEL = "wheel"
        const val KIND_KEY = "key"
        const val KIND_TEXT = "text"
        const val KIND_STYLUS = "stylus"
        const val KIND_TOUCH_DRAG = "touch_drag"

        fun mouseMove(x: Double, y: Double, dx: Double? = null, dy: Double? = null) =
            InputEventDto(kind = KIND_MOUSE_MOVE, x = x, y = y, dx = dx, dy = dy)

        fun mouseBtn(button: String, action: String, x: Double? = null, y: Double? = null) =
            InputEventDto(kind = KIND_MOUSE_BTN, button = button, action = action, x = x, y = y)

        fun wheel(wheelDx: Double, wheelDy: Double, x: Double? = null, y: Double? = null) =
            InputEventDto(kind = KIND_WHEEL, wheelDx = wheelDx, wheelDy = wheelDy, x = x, y = y)

        fun key(key: String, action: String, code: Int? = null, modifiers: List<String>? = null) =
            InputEventDto(kind = KIND_KEY, key = key, action = action, code = code, modifiers = modifiers)

        fun text(text: String) =
            InputEventDto(kind = KIND_TEXT, text = text)

        fun stylus(
            x: Double,
            y: Double,
            pressure: Double,
            tilt: Double,
            orientation: Double,
            phase: String,
        ) = InputEventDto(
            kind = KIND_STYLUS,
            x = x,
            y = y,
            pressure = pressure,
            tilt = tilt,
            orientation = orientation,
            phase = phase,
        )

        fun touchDrag(
            x: Double,
            y: Double,
            dx: Double,
            dy: Double,
            button: String = "left",
            phase: String = "move",
        ) = InputEventDto(
            kind = KIND_TOUCH_DRAG,
            x = x,
            y = y,
            dx = dx,
            dy = dy,
            button = button,
            phase = phase,
        )
    }
}

@Serializable
@SerialName("input")
data class InputFrame(
    val seq: Long,
    val event: InputEventDto,
) : WsTextFrame

@Serializable
@SerialName("control")
data class ControlFrame(
    val action: String,
    @SerialName("display_id") val displayId: String? = null,
    val enabled: Boolean? = null,
    val width: Int? = null,
    val height: Int? = null,
    @SerialName("refresh_hz") val refreshHz: Int? = null,
    @SerialName("dpi_scale") val dpiScale: Int? = null,
    val codec: String? = null,
    @SerialName("chroma_444") val chroma444: Boolean? = null,
    @SerialName("bitrate_kbps") val bitrateKbps: Int? = null,
    @SerialName("clipboard_text") val clipboardText: String? = null,
) : WsTextFrame {
    companion object {
        const val ACTION_SWITCH_MONITOR = "switch_monitor"
        const val ACTION_TOGGLE_PRIVACY = "toggle_privacy"
        const val ACTION_TOGGLE_AUDIO = "toggle_audio"
        const val ACTION_REQUEST_IDR = "request_idr"
        const val ACTION_VIRTUAL_DISPLAY = "virtual_display"
        const val ACTION_KVM_CLIPBOARD = "kvm_clipboard"
    }
}

@Serializable
@SerialName("ping")
data class PingFrame(
    @SerialName("ts_ms") val tsMs: Long,
) : WsTextFrame

@Serializable
@SerialName("pong")
data class PongFrame(
    @SerialName("ts_ms") val tsMs: Long,
) : WsTextFrame

// --- REST API DTOs matching replica/architecture.md ---

@Serializable
data class QrPairingPayload(
    @SerialName("invite_id") val inviteId: String,
    val nonce: String,
    @SerialName("host_url") val hostUrl: String,
    @SerialName("host_pubkey") val hostPubkey: String? = null,
    @SerialName("host_name") val hostName: String? = null,
)

@Serializable
data class PairingRedeemRequest(
    @SerialName("invite_id") val inviteId: String,
    val nonce: String,
    @SerialName("device_name") val deviceName: String,
    @SerialName("pubkey_ed25519") val pubkeyEd25519: String,
)

@Serializable
data class PairingRedeemResponse(
    @SerialName("host_id") val hostId: String,
    @SerialName("session_token") val sessionToken: String,
    @SerialName("host_pubkey") val hostPubkey: String,
    @SerialName("host_name") val hostName: String? = null,
)

@Serializable
data class DisplaysResponse(
    val displays: List<DisplayDescriptorDto> = emptyList(),
    @SerialName("vdd_ready") val vddReady: Boolean = false,
)

@Serializable
data class VirtualDisplayRequest(
    val enabled: Boolean,
    val width: Int = 1920,
    val height: Int = 1080,
    @SerialName("refresh_hz") val refreshHz: Int = 60,
    @SerialName("dpi_scale") val dpiScale: Int = 100,
    val mode: String = "extend",
)

@Serializable
data class VirtualDisplayResponse(
    @SerialName("display_id") val displayId: String,
    val active: Boolean = true,
)

@Serializable
data class PrivacyCurtainRequest(
    val enabled: Boolean,
)

@Serializable
data class PrivacyCurtainResponse(
    @SerialName("privacy_active") val privacyActive: Boolean,
)

@Serializable
data class RelaySessionRequest(
    @SerialName("host_id") val hostId: String,
    @SerialName("client_device_id") val clientDeviceId: String,
    @SerialName("preferred_region") val preferredRegion: String = "sin",
)

@Serializable
data class RelaySessionResponse(
    @SerialName("session_id") val sessionId: String,
    @SerialName("relay_ws_url") val relayWsUrl: String,
    @SerialName("relay_ticket") val relayTicket: String,
)

@Serializable
data class GooglePlayVerifyRequest(
    @SerialName("purchase_token") val purchaseToken: String,
    @SerialName("product_id") val productId: String,
)

@Serializable
data class SubscriptionDto(
    val tier: String = "free",
    val provider: String = "none",
    val status: String = "active",
    @SerialName("current_period_end") val currentPeriodEnd: String? = null,
)

@Serializable
data class GooglePlayVerifyResponse(
    val subscription: SubscriptionDto,
    @SerialName("entitlement_ticket") val entitlementTicket: String? = null,
)
