package dev.tetherpane.client.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.KSerializer
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonEncoder
import kotlinx.serialization.json.JsonNames
import kotlinx.serialization.json.JsonPrimitive
import kotlin.math.abs
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Clean-room shared wire protocol contract for TetherPane.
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
    const val DEFAULT_HOST_PORT = 19420
    const val WINDOWS_STREAM_CODEC = "mjpeg"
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

    // Local Voice, Chat & Chunked Media Bridge Endpoints (S17 & S18)
    const val PATH_LOCAL_VOICE_CATALOG = "/local/v1/voice/catalog"
    const val PATH_LOCAL_VOICE_SPEAK = "/local/v1/voice/speak"
    const val PATH_LOCAL_VOICE_STOP = "/local/v1/voice/stop"
    const val PATH_LOCAL_VOICE_TRANSCRIBE = "/local/v1/voice/transcribe"
    const val PATH_LOCAL_VOICE_CLONE = "/local/v1/voice/clone"
    const val PATH_LOCAL_CONVERSATIONS = "/local/v1/conversations"
    const val PATH_LOCAL_MEDIA_INIT = "/local/v1/media/init"
    const val PATH_LOCAL_MEDIA_CHUNK = "/local/v1/media/chunk"
    const val PATH_LOCAL_MEDIA_COMPLETE = "/local/v1/media/complete"
    const val PATH_LOCAL_MEDIA_ABORT = "/local/v1/media/abort"

    const val PATH_RELAY_TUNNEL_WS = "/relay/v1/tunnel"
    const val PATH_INTERNAL_KILL_SESSION = "/internal/v1/kill-session"

    const val PATH_API_ACCOUNT_OVERVIEW = "/api/v1/account/overview"
    const val PATH_API_RELAY_SESSIONS = "/api/v1/relay/sessions"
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
    @SerialName("chroma_444") val chroma444: Boolean = false,
    val stylus: Boolean = false,
)

@Serializable
data class NegotiatedStreamDto(
    val codec: String = "h264",
    val w: Int = 1920,
    val h: Int = 1080,
    val fps: Int = 30,
    @SerialName("chroma_444") val chroma444: Boolean = false,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class DisplayDescriptorDto(
    val id: String,
    @JsonNames("name") val label: String,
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

/**
 * Whole-number doubles go on the wire as JSON integers (`120`, not `120.0`). The host reads
 * `wheel.dx`/`wheel.dy` as `i32` and touch/mouse deltas as `f32`; both accept integer literals.
 */
object WireNumberSerializer : KSerializer<Double> {
    private const val MAX_EXACT = 9_007_199_254_740_992.0 // 2^53

    override val descriptor: SerialDescriptor =
        PrimitiveSerialDescriptor("dev.tetherpane.client.core.WireNumber", PrimitiveKind.DOUBLE)

    override fun serialize(encoder: Encoder, value: Double) {
        val whole = value.isFinite() && value == Math.rint(value) && abs(value) <= MAX_EXACT
        if (whole && encoder is JsonEncoder) {
            encoder.encodeJsonElement(JsonPrimitive(value.toLong()))
        } else {
            encoder.encodeDouble(value)
        }
    }

    override fun deserialize(decoder: Decoder): Double = decoder.decodeDouble()
}

/** Modifier state for a key event, mirroring `crates/protocol::KeyModifiers`. */
@Serializable
data class KeyModifiersDto(
    val ctrl: Boolean = false,
    val alt: Boolean = false,
    val shift: Boolean = false,
    val meta: Boolean = false,
) {
    /** Key codes to hold down around a shortcut, in press order. */
    fun heldKeyCodes(): List<String> = buildList {
        if (ctrl) add("ControlLeft")
        if (alt) add("AltLeft")
        if (shift) add("ShiftLeft")
        if (meta) add("MetaLeft")
    }

    companion object {
        /** Builds modifiers from names like `ctrl`, `alt`, `shift`, `meta`/`win`; unknown names are ignored. */
        fun fromNames(names: List<String>): KeyModifiersDto {
            val set = names.map { it.trim().lowercase() }.toSet()
            return KeyModifiersDto(
                ctrl = "ctrl" in set || "control" in set,
                alt = "alt" in set || "option" in set,
                shift = "shift" in set,
                meta = "meta" in set || "win" in set || "super" in set || "cmd" in set,
            )
        }
    }
}

/**
 * One input event, mirroring `crates/protocol::InputEvent` (`kind`-tagged). `mouse_btn` carries
 * `button` + `pressed`; `wheel` carries integer `dx`/`dy` in Windows wheel units (120 per notch);
 * `key` carries a named `code` (`KeyC`, `Escape`, ...) + `pressed` + a [KeyModifiersDto];
 * `text` carries the string in `text`.
 */
@Serializable
data class InputEventDto(
    val kind: String,
    val x: Double? = null,
    val y: Double? = null,
    @Serializable(with = WireNumberSerializer::class) val dx: Double? = null,
    @Serializable(with = WireNumberSerializer::class) val dy: Double? = null,
    val button: String? = null,
    val pressed: Boolean? = null,
    val code: String? = null,
    val text: String? = null,
    val modifiers: KeyModifiersDto? = null,
    val pressure: Double? = null,
    val tilt: Double? = null,
    val orientation: Double? = null,
    val phase: String? = null,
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

        fun mouseBtn(button: String, pressed: Boolean, x: Double? = null, y: Double? = null) =
            InputEventDto(kind = KIND_MOUSE_BTN, button = button, pressed = pressed, x = x, y = y)

        /** Wheel deltas in Windows wheel units; positive `dy` scrolls up (Windows convention). */
        fun wheel(dx: Int, dy: Int) =
            InputEventDto(kind = KIND_WHEEL, dx = dx.toDouble(), dy = dy.toDouble())

        fun key(code: String, pressed: Boolean, modifiers: KeyModifiersDto? = null) =
            InputEventDto(kind = KIND_KEY, code = code, pressed = pressed, modifiers = modifiers)

        /**
         * Canonical key code for a shortcut key name: single letters become `KeyX`, single digits
         * `DigitN`, a space `Space`; named keys (`Escape`, `Tab`, `Meta`, ...) pass through.
         */
        fun canonicalKeyCode(name: String): String = when {
            name == " " -> "Space"
            name.length == 1 && name[0] in 'a'..'z' -> "Key" + name.uppercase()
            name.length == 1 && name[0] in 'A'..'Z' -> "Key$name"
            name.length == 1 && name[0] in '0'..'9' -> "Digit$name"
            else -> name.trim()
        }

        /**
         * Full press/release sequence for a shortcut: modifiers down, key down, key up, modifiers
         * up (reverse order). The host injects only `code`/`pressed`, so modifiers are sent as keys.
         */
        fun shortcut(keyName: String, modifierNames: List<String> = emptyList()): List<InputEventDto> {
            val mods = KeyModifiersDto.fromNames(modifierNames)
            val code = canonicalKeyCode(keyName)
            val held = mods.heldKeyCodes()
            val attached = mods.takeIf { held.isNotEmpty() }
            return buildList {
                held.forEach { add(key(it, pressed = true, modifiers = attached)) }
                add(key(code, pressed = true, modifiers = attached))
                add(key(code, pressed = false, modifiers = attached))
                held.asReversed().forEach { add(key(it, pressed = false, modifiers = attached)) }
            }
        }

        fun text(text: String) =
            InputEventDto(kind = KIND_TEXT, text = text)

        fun utf8Text(utf8: String) =
            InputEventDto(kind = KIND_TEXT, text = utf8)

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
    @SerialName("host_url") val hostUrl: String? = null,
    @SerialName("host_pubkey") val hostPubkey: String? = null,
    @SerialName("host_name") val hostName: String? = null,
    @SerialName("lan_addrs") val lanAddrs: List<String> = emptyList(),
    @SerialName("host_id") val hostId: String? = null,
) {
    fun resolvedHostUrl(): String? {
        hostUrl?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
        val address = lanAddrs.firstOrNull { it.isNotBlank() }?.trim() ?: return null
        return if (address.startsWith("http://", ignoreCase = true) ||
            address.startsWith("https://", ignoreCase = true)
        ) address else "http://$address"
    }
}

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
    @SerialName("session_token") val sessionToken: String = "",
    @SerialName("host_pubkey") val hostPubkey: String,
    @SerialName("host_name") val hostName: String? = null,
    @SerialName("peer_ticket") val peerTicket: String? = null,
) {
    fun resolvedTicket(): String = peerTicket?.takeIf { it.isNotBlank() } ?: sessionToken
}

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

// --- S17 Voice Studio (STT / 56-Voice TTS / Local Voice Cloning) DTOs ---

@Serializable
data class VoiceCatalogItemDto(
    @SerialName("voice_id") val voiceId: String,
    val lang: String,
    @SerialName("display_name") val displayName: String,
    val style: String = "neutral",
    val gender: String = "neutral",
)

@Serializable
data class VoiceCatalogResponse(
    val languages: List<String> = listOf("en", "vi", "fr", "de", "ja", "ko", "zh"),
    val voices: List<VoiceCatalogItemDto> = emptyList(),
)

@Serializable
data class VoiceSpeakRequest(
    val text: String,
    val lang: String,
    @SerialName("voice_id") val voiceId: String,
    @SerialName("voice_slot_id") val voiceSlotId: String? = null,
)

@Serializable
data class VoiceSpeakResponse(
    @SerialName("audio_wav_b64") val audioWavB64: String = "",
    @SerialName("redacted_text") val redactedText: String = "",
    @SerialName("duration_ms") val durationMs: Long = 0L,
)

@Serializable
data class VoiceStopResponse(
    val stopped: Boolean = true,
)

@Serializable
data class VoiceTranscribeRequest(
    @SerialName("audio_wav_b64") val audioWavB64: String,
    val lang: String,
)

@Serializable
data class VoiceTranscribeResponse(
    val text: String,
    val lang: String,
    @SerialName("duration_ms") val durationMs: Long = 0L,
)

@Serializable
data class VoiceCloneRequest(
    @SerialName("slot_name") val slotName: String,
    val lang: String,
    @SerialName("reference_wav_b64") val referenceWavB64: String,
    val tier: String = SubscriptionTier.DEFAULT.name.lowercase(),
)

@Serializable
data class VoiceCloneResponse(
    @SerialName("slot_id") val slotId: String,
    @SerialName("slot_name") val slotName: String = "",
    val lang: String = "en",
    @SerialName("embedding_sha256") val embeddingSha256: String,
    @SerialName("raw_audio_deleted") val rawAudioDeleted: Boolean = true,
)

// --- S18 Chat Sync & Chunked Media Upload DTOs ---

@Serializable
data class ConversationSummaryDto(
    val id: String,
    val title: String,
    val pinned: Boolean = false,
    val starred: Boolean = false,
    val archived: Boolean = false,
    @SerialName("updated_at") val updatedAt: String = "",
    @SerialName("message_count") val messageCount: Int = 0,
)

@Serializable
data class ConversationsListResponse(
    val conversations: List<ConversationSummaryDto> = emptyList(),
)

@Serializable
data class ConversationActionRequest(
    val action: String, // create | rename | pin | star | archive | delete
    @SerialName("conversation_id") val conversationId: String? = null,
    val title: String? = null,
)

@Serializable
data class ConversationActionResponse(
    val conversation: ConversationSummaryDto? = null,
    val deleted: Boolean = false,
)

@Serializable
data class ChatMessageDto(
    val id: String,
    @SerialName("conversation_id") val conversationId: String,
    val role: String, // user | assistant
    val text: String,
    val lang: String = "en",
    @SerialName("brain_source") val brainSource: String = "local_agent",
    @SerialName("redacted_text") val redactedText: String? = null,
    @SerialName("tts_played") val ttsPlayed: Boolean = false,
    @SerialName("action_summary") val actionSummary: String? = null,
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class SendMessageRequest(
    val text: String,
    val lang: String = "en",
    @SerialName("brain_source") val brainSource: String = "local_agent",
    @SerialName("speak_reply") val speakReply: Boolean = true,
)

@Serializable
data class SendMessageResponse(
    @SerialName("user_msg") val userMsg: ChatMessageDto,
    @SerialName("assistant_msg") val assistantMsg: ChatMessageDto,
)

@Serializable
data class MediaInitRequest(
    @SerialName("conversation_id") val conversationId: String? = null,
    @SerialName("file_name") val fileName: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("total_bytes") val totalBytes: Long,
    @SerialName("sha256_hex") val sha256Hex: String,
    val tier: String = SubscriptionTier.DEFAULT.name.lowercase(),
)

@Serializable
data class MediaInitResponse(
    @SerialName("upload_id") val uploadId: String,
    @SerialName("chunk_size") val chunkSize: Int = 262_144,
)

@Serializable
data class MediaChunkRequest(
    @SerialName("upload_id") val uploadId: String,
    val index: Int,
    @SerialName("chunk_b64") val chunkB64: String,
)

@Serializable
data class MediaChunkResponse(
    @SerialName("uploaded_chunks") val uploadedChunks: Int,
)

@Serializable
data class MediaCompleteRequest(
    @SerialName("upload_id") val uploadId: String,
)

@Serializable
data class MediaCompleteResponse(
    @SerialName("media_id") val mediaId: String,
    @SerialName("sha256_hex") val sha256Hex: String,
    @SerialName("size_bytes") val sizeBytes: Long,
)

@Serializable
data class MediaAbortRequest(
    @SerialName("upload_id") val uploadId: String,
)

@Serializable
data class MediaAbortResponse(
    val aborted: Boolean = true,
)
