package dev.tetherpane.client.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.Base64

enum class SubscriptionTier(val rank: Int, val displayName: String) {
    FREE(0, "Free"),
    PRO(1, "Pro"),
    PREMIUM(2, "Premium"),
    ULTRA(3, "Ultra");

    companion object {
        val DEFAULT = ULTRA

        fun fromWireName(raw: String?): SubscriptionTier = when (raw?.lowercase()?.trim()) {
            "pro" -> PRO
            "premium" -> PREMIUM
            "ultra" -> ULTRA
            "free" -> FREE
            else -> DEFAULT
        }
    }
}

enum class KvmMode(val wireName: String) {
    NONE("none"),
    SAME_OS_2("same_os_2"),
    CROSS_OS_2("cross_os_2"),
    MULTI_4EDGE("multi_4edge"),
}

enum class GatedFeature {
    LAN_STREAMING_1080P30,
    VIRTUAL_EXTENDED_DISPLAY,
    CLOUD_RELAY_4G_5G,
    RESOLUTION_2K_60FPS,
    RESOLUTION_4K_60FPS,
    DEVICE_LOCK,
    RESOLUTION_4K_120FPS,
    CHROMA_444,
    STYLUS_PRESSURE_TILT,
    KVM_2PC_SAME_OS,
    KVM_MULTI_4EDGE,
    PERSONAL_VOICE_PRO_SLOTS,
    PERSONAL_VOICE_PREMIUM_SLOTS,
    PERSONAL_VOICE_UNLIMITED,
    MEDIA_UPLOAD_20MB,
    MEDIA_UPLOAD_UNLIMITED,
}

data class VirtualDisplayPreset(
    val id: String,
    val label: String,
    val subtitle: String,
    val width: Int,
    val height: Int,
    val refreshHz: Int,
    val dpiScale: Int,
    val requiredTier: SubscriptionTier,
)

data class TierSpec(
    val tier: SubscriptionTier,
    val maxWidth: Int,
    val maxHeight: Int,
    val maxFps: Int,
    val maxBitrateKbps: Int,
    val maxLinkedPcs: Int,
    val allowCloudRelay: Boolean,
    val allowDeviceLock: Boolean,
    val allowChroma444: Boolean,
    val allowStylus: Boolean,
    val allowVirtualDisplay: Boolean,
    val kvmMode: KvmMode,
    val relayPriority: Int,
    /** Null means unlimited personal voice slots (Ultra tier). */
    val maxPersonalVoiceSlots: Int?,
    /** Null means unlimited chunked media upload size (Premium/Ultra tiers). */
    val maxMediaUploadBytes: Long?,
)

data class StreamQualityConfig(
    val width: Int = 3840,
    val height: Int = 2160,
    val fps: Int = 120,
    val codec: String = "h264",
    val bitrateKbps: Int = 8_000,
    val chroma444: Boolean = true,
    val adaptiveBitrate: Boolean = true,
)

@Serializable
data class OfflineEntitlementClaims(
    val tier: String,
    @SerialName("host_id") val hostId: String,
    @SerialName("max_pcs") val maxPcs: Int,
    @SerialName("max_res_w") val maxResW: Int,
    @SerialName("max_res_h") val maxResH: Int,
    @SerialName("max_fps") val maxFps: Int,
    @SerialName("allow_relay") val allowRelay: Boolean,
    @SerialName("allow_444_stylus") val allow444Stylus: Boolean,
    @SerialName("allow_device_lock") val allowDeviceLock: Boolean,
    @SerialName("expires_at_epoch_sec") val expiresAtEpochSec: Long,
)

/**
 * Resolves feature gates, resolution/FPS caps, and offline-grace Ed25519 entitlement tickets
 * across Free, Pro, Premium, and Ultra subscription tiers.
 */
object TierCapabilities {
    const val FREE_MAX_MEDIA_BYTES: Long = 5L * 1024L * 1024L // 5 MB
    const val PRO_MAX_MEDIA_BYTES: Long = 20L * 1024L * 1024L // 20 MB

    private val specs: Map<SubscriptionTier, TierSpec> = mapOf(
        SubscriptionTier.FREE to TierSpec(
            tier = SubscriptionTier.FREE,
            maxWidth = 1920,
            maxHeight = 1080,
            maxFps = 30,
            maxBitrateKbps = 12_000,
            maxLinkedPcs = 1,
            allowCloudRelay = false,
            allowDeviceLock = false,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.NONE,
            relayPriority = 0,
            maxPersonalVoiceSlots = 1,
            maxMediaUploadBytes = FREE_MAX_MEDIA_BYTES,
        ),
        SubscriptionTier.PRO to TierSpec(
            tier = SubscriptionTier.PRO,
            maxWidth = 2560,
            maxHeight = 1440,
            maxFps = 60,
            maxBitrateKbps = 25_000,
            maxLinkedPcs = 2,
            allowCloudRelay = true,
            allowDeviceLock = false,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.SAME_OS_2,
            relayPriority = 1,
            maxPersonalVoiceSlots = 2,
            maxMediaUploadBytes = PRO_MAX_MEDIA_BYTES,
        ),
        SubscriptionTier.PREMIUM to TierSpec(
            tier = SubscriptionTier.PREMIUM,
            maxWidth = 3840,
            maxHeight = 2160,
            maxFps = 60,
            maxBitrateKbps = 45_000,
            maxLinkedPcs = 5,
            allowCloudRelay = true,
            allowDeviceLock = true,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.CROSS_OS_2,
            relayPriority = 2,
            maxPersonalVoiceSlots = 5,
            maxMediaUploadBytes = null,
        ),
        SubscriptionTier.ULTRA to TierSpec(
            tier = SubscriptionTier.ULTRA,
            maxWidth = 3840,
            maxHeight = 2160,
            maxFps = 120,
            maxBitrateKbps = 80_000,
            maxLinkedPcs = 10,
            allowCloudRelay = true,
            allowDeviceLock = true,
            allowChroma444 = true,
            allowStylus = true,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.MULTI_4EDGE,
            relayPriority = 3,
            maxPersonalVoiceSlots = null,
            maxMediaUploadBytes = null,
        ),
    )

    fun specFor(tier: SubscriptionTier = SubscriptionTier.DEFAULT): TierSpec = specs.getValue(tier)

    fun requiredTierFor(feature: GatedFeature): SubscriptionTier = when (feature) {
        GatedFeature.LAN_STREAMING_1080P30,
        GatedFeature.VIRTUAL_EXTENDED_DISPLAY -> SubscriptionTier.FREE
        GatedFeature.CLOUD_RELAY_4G_5G,
        GatedFeature.RESOLUTION_2K_60FPS,
        GatedFeature.KVM_2PC_SAME_OS,
        GatedFeature.PERSONAL_VOICE_PRO_SLOTS,
        GatedFeature.MEDIA_UPLOAD_20MB -> SubscriptionTier.PRO
        GatedFeature.RESOLUTION_4K_60FPS,
        GatedFeature.DEVICE_LOCK,
        GatedFeature.PERSONAL_VOICE_PREMIUM_SLOTS,
        GatedFeature.MEDIA_UPLOAD_UNLIMITED -> SubscriptionTier.PREMIUM
        GatedFeature.RESOLUTION_4K_120FPS,
        GatedFeature.CHROMA_444,
        GatedFeature.STYLUS_PRESSURE_TILT,
        GatedFeature.KVM_MULTI_4EDGE,
        GatedFeature.PERSONAL_VOICE_UNLIMITED -> SubscriptionTier.ULTRA
    }

    fun isAllowed(tier: SubscriptionTier, feature: GatedFeature): Boolean =
        tier.rank >= requiredTierFor(feature).rank

    fun canCreateVoiceSlot(tier: SubscriptionTier, existingSlotsCount: Int): Boolean {
        val cap = specFor(tier).maxPersonalVoiceSlots ?: return true
        return existingSlotsCount < cap
    }

    fun nextTierForVoiceSlot(existingSlotsCount: Int): SubscriptionTier = when {
        existingSlotsCount < 1 -> SubscriptionTier.FREE
        existingSlotsCount < 2 -> SubscriptionTier.PRO
        existingSlotsCount < 5 -> SubscriptionTier.PREMIUM
        else -> SubscriptionTier.ULTRA
    }

    fun voiceSlotCapLabel(tier: SubscriptionTier): String =
        specFor(tier).maxPersonalVoiceSlots?.toString() ?: "Unlimited"

    fun isMediaUploadAllowed(tier: SubscriptionTier, totalBytes: Long): Boolean {
        if (totalBytes < 0L) return false
        val limit = specFor(tier).maxMediaUploadBytes ?: return true
        return totalBytes <= limit
    }

    fun requiredTierForMediaUpload(totalBytes: Long): SubscriptionTier = when {
        totalBytes <= FREE_MAX_MEDIA_BYTES -> SubscriptionTier.FREE
        totalBytes <= PRO_MAX_MEDIA_BYTES -> SubscriptionTier.PRO
        else -> SubscriptionTier.PREMIUM
    }

    fun mediaLimitLabel(tier: SubscriptionTier): String = when (val max = specFor(tier).maxMediaUploadBytes) {
        null -> "Unlimited (chunked)"
        else -> "${max / (1024 * 1024)} MB"
    }

    /**
     * Entrepreneur Fix #1: 1-tap Text-Sharp 4:4:4 preset for crisp IDE/code readability.
     * Returns (presetConfig, requiredTierIfGated). On Ultra, chroma444=true at crisp high bitrate.
     */
    fun textSharp444Preset(tier: SubscriptionTier = SubscriptionTier.DEFAULT): Pair<StreamQualityConfig, SubscriptionTier?> {
        val spec = specFor(tier)
        if (!spec.allowChroma444) {
            val fallback = clampQuality(
                tier,
                StreamQualityConfig(
                    width = spec.maxWidth,
                    height = spec.maxHeight,
                    fps = spec.maxFps.coerceAtMost(60),
                    codec = "h264",
                    bitrateKbps = 25_000,
                    chroma444 = false,
                    adaptiveBitrate = false,
                ),
            )
            return Pair(fallback, SubscriptionTier.ULTRA)
        }
        val ultraSharp = StreamQualityConfig(
            width = 3840,
            height = 2160,
            fps = 60,
            codec = "hevc",
            bitrateKbps = 45_000,
            chroma444 = true,
            adaptiveBitrate = false,
        )
        return Pair(ultraSharp, null)
    }

    /**
     * Entrepreneur Fix #3: 1-click Virtual Display presets (no manual driver INF editing).
     */
    fun virtualDisplayPresets(): List<VirtualDisplayPreset> = listOf(
        VirtualDisplayPreset(
            id = "vdd_1080p",
            label = "1080p 16:9",
            subtitle = "1920×1080 · 60Hz · 100% DPI",
            width = 1920,
            height = 1080,
            refreshHz = 60,
            dpiScale = 100,
            requiredTier = SubscriptionTier.FREE,
        ),
        VirtualDisplayPreset(
            id = "vdd_2k",
            label = "2K 16:9",
            subtitle = "2560×1440 · 60Hz · 125% DPI",
            width = 2560,
            height = 1440,
            refreshHz = 60,
            dpiScale = 125,
            requiredTier = SubscriptionTier.PRO,
        ),
        VirtualDisplayPreset(
            id = "vdd_4k",
            label = "4K 16:9",
            subtitle = "3840×2160 · 60Hz · 150% DPI",
            width = 3840,
            height = 2160,
            refreshHz = 60,
            dpiScale = 150,
            requiredTier = SubscriptionTier.PREMIUM,
        ),
        VirtualDisplayPreset(
            id = "vdd_portrait_tablet",
            label = "Portrait Tablet",
            subtitle = "1600×2560 · 60Hz · 150% DPI",
            width = 1600,
            height = 2560,
            refreshHz = 60,
            dpiScale = 150,
            requiredTier = SubscriptionTier.PRO,
        ),
    )

    fun isVirtualDisplayPresetAllowed(tier: SubscriptionTier, preset: VirtualDisplayPreset): Boolean =
        tier.rank >= preset.requiredTier.rank

    fun clampQuality(tier: SubscriptionTier, requested: StreamQualityConfig): StreamQualityConfig {
        val spec = specFor(tier)
        val clampedWidth = requested.width.coerceIn(1280, spec.maxWidth)
        val clampedHeight = requested.height.coerceIn(720, spec.maxHeight)
        val clampedFps = requested.fps.coerceIn(15, spec.maxFps)
        val clampedChroma = requested.chroma444 && spec.allowChroma444
        return requested.copy(
            width = clampedWidth,
            height = clampedHeight,
            fps = clampedFps,
            bitrateKbps = requested.bitrateKbps.coerceIn(1_000, spec.maxBitrateKbps),
            chroma444 = clampedChroma,
        )
    }

    fun capabilitiesForHello(
        tier: SubscriptionTier = SubscriptionTier.DEFAULT,
        codecs: List<String> = listOf("h264", "hevc", "mjpeg"),
    ): ClientCapabilitiesDto {
        val spec = specFor(tier)
        return ClientCapabilitiesDto(
            codecs = codecs,
            maxW = spec.maxWidth,
            maxH = spec.maxHeight,
            maxFps = spec.maxFps,
            chroma444 = spec.allowChroma444,
            stylus = spec.allowStylus,
        )
    }

    /**
     * Verifies a compact offline-grace entitlement ticket formatted as:
     * `<base64url(claims_json)>.<base64url(ed25519_sig)>`
     */
    fun verifyOfflineTicket(
        token: String,
        authorityPublicKey: ByteArray,
        nowEpochSec: Long,
    ): OfflineEntitlementClaims? {
        val parts = token.split(".")
        if (parts.size != 2) return null
        val decoder = Base64.getUrlDecoder()
        val payloadBytes = runCatching { decoder.decode(parts[0]) }.getOrNull() ?: return null
        val signatureBytes = runCatching { decoder.decode(parts[1]) }.getOrNull() ?: return null
        if (!E2eeCrypto.verifyEd25519(authorityPublicKey, payloadBytes, signatureBytes)) {
            return null
        }
        val claims = runCatching {
            WireProtocol.json.decodeFromString(
                OfflineEntitlementClaims.serializer(),
                payloadBytes.toString(Charsets.UTF_8),
            )
        }.getOrNull() ?: return null

        if (claims.expiresAtEpochSec <= nowEpochSec) return null
        return claims
    }

    fun signOfflineTicket(
        claims: OfflineEntitlementClaims,
        authorityPrivateKey: ByteArray,
    ): String {
        val encoder = Base64.getUrlEncoder().withoutPadding()
        val payloadBytes = WireProtocol.json.encodeToString(
            OfflineEntitlementClaims.serializer(),
            claims,
        ).toByteArray(Charsets.UTF_8)
        val sigBytes = E2eeCrypto.signEd25519(authorityPrivateKey, payloadBytes)
        return "${encoder.encodeToString(payloadBytes)}.${encoder.encodeToString(sigBytes)}"
    }
}
