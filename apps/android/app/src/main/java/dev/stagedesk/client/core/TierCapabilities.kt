package dev.stagedesk.client.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.util.Base64

enum class SubscriptionTier(val rank: Int, val displayName: String, val monthlyPriceLabel: String) {
    FREE(0, "Free", "$0/mo"),
    PRO(1, "Pro", "$4.99/mo"),
    PREMIUM(2, "Premium", "$9.99/mo"),
    ULTRA(3, "Ultra", "$19.90/mo");

    companion object {
        fun fromWireName(raw: String?): SubscriptionTier = when (raw?.lowercase()?.trim()) {
            "pro" -> PRO
            "premium" -> PREMIUM
            "ultra" -> ULTRA
            else -> FREE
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
}

data class TierSpec(
    val tier: SubscriptionTier,
    val maxWidth: Int,
    val maxHeight: Int,
    val maxFps: Int,
    val maxLinkedPcs: Int,
    val allowCloudRelay: Boolean,
    val allowDeviceLock: Boolean,
    val allowChroma444: Boolean,
    val allowStylus: Boolean,
    val allowVirtualDisplay: Boolean,
    val kvmMode: KvmMode,
    val relayPriority: Int,
)

data class StreamQualityConfig(
    val width: Int = 1920,
    val height: Int = 1080,
    val fps: Int = 30,
    val codec: String = "h264",
    val bitrateKbps: Int = 8_000,
    val chroma444: Boolean = false,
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
    private val specs: Map<SubscriptionTier, TierSpec> = mapOf(
        SubscriptionTier.FREE to TierSpec(
            tier = SubscriptionTier.FREE,
            maxWidth = 1920,
            maxHeight = 1080,
            maxFps = 30,
            maxLinkedPcs = 1,
            allowCloudRelay = false,
            allowDeviceLock = false,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.NONE,
            relayPriority = 0,
        ),
        SubscriptionTier.PRO to TierSpec(
            tier = SubscriptionTier.PRO,
            maxWidth = 2560,
            maxHeight = 1440,
            maxFps = 60,
            maxLinkedPcs = 2,
            allowCloudRelay = true,
            allowDeviceLock = false,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.SAME_OS_2,
            relayPriority = 1,
        ),
        SubscriptionTier.PREMIUM to TierSpec(
            tier = SubscriptionTier.PREMIUM,
            maxWidth = 3840,
            maxHeight = 2160,
            maxFps = 60,
            maxLinkedPcs = 5,
            allowCloudRelay = true,
            allowDeviceLock = true,
            allowChroma444 = false,
            allowStylus = false,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.CROSS_OS_2,
            relayPriority = 2,
        ),
        SubscriptionTier.ULTRA to TierSpec(
            tier = SubscriptionTier.ULTRA,
            maxWidth = 3840,
            maxHeight = 2160,
            maxFps = 120,
            maxLinkedPcs = 10,
            allowCloudRelay = true,
            allowDeviceLock = true,
            allowChroma444 = true,
            allowStylus = true,
            allowVirtualDisplay = true,
            kvmMode = KvmMode.MULTI_4EDGE,
            relayPriority = 3,
        ),
    )

    fun specFor(tier: SubscriptionTier): TierSpec = specs.getValue(tier)

    fun requiredTierFor(feature: GatedFeature): SubscriptionTier = when (feature) {
        GatedFeature.LAN_STREAMING_1080P30,
        GatedFeature.VIRTUAL_EXTENDED_DISPLAY -> SubscriptionTier.FREE
        GatedFeature.CLOUD_RELAY_4G_5G,
        GatedFeature.RESOLUTION_2K_60FPS,
        GatedFeature.KVM_2PC_SAME_OS -> SubscriptionTier.PRO
        GatedFeature.RESOLUTION_4K_60FPS,
        GatedFeature.DEVICE_LOCK -> SubscriptionTier.PREMIUM
        GatedFeature.RESOLUTION_4K_120FPS,
        GatedFeature.CHROMA_444,
        GatedFeature.STYLUS_PRESSURE_TILT,
        GatedFeature.KVM_MULTI_4EDGE -> SubscriptionTier.ULTRA
    }

    fun isAllowed(tier: SubscriptionTier, feature: GatedFeature): Boolean =
        tier.rank >= requiredTierFor(feature).rank

    fun clampQuality(tier: SubscriptionTier, requested: StreamQualityConfig): StreamQualityConfig {
        val spec = specFor(tier)
        val clampedWidth = requested.width.coerceIn(1280, spec.maxWidth)
        val clampedHeight = requested.height.coerceIn(720, spec.maxHeight)
        val clampedFps = requested.fps.coerceIn(15, spec.maxFps)
        val clampedChroma = requested.chroma444 && spec.allowChroma444
        val maxBitrate = when (tier) {
            SubscriptionTier.FREE -> 12_000
            SubscriptionTier.PRO -> 25_000
            SubscriptionTier.PREMIUM -> 45_000
            SubscriptionTier.ULTRA -> 80_000
        }
        return requested.copy(
            width = clampedWidth,
            height = clampedHeight,
            fps = clampedFps,
            bitrateKbps = requested.bitrateKbps.coerceIn(1_000, maxBitrate),
            chroma444 = clampedChroma,
        )
    }

    fun capabilitiesForHello(tier: SubscriptionTier, codecs: List<String> = listOf("h264", "hevc", "mjpeg")): ClientCapabilitiesDto {
        val spec = specFor(tier)
        return ClientCapabilitiesDto(
            codecs = codecs,
            maxW = spec.maxWidth,
            maxH = spec.maxHeight,
            maxFps = spec.maxFps,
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
