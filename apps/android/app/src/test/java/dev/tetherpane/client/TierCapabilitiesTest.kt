package dev.tetherpane.client

import dev.tetherpane.client.core.BillingUiState
import dev.tetherpane.client.core.E2eeCrypto
import dev.tetherpane.client.core.GatedFeature
import dev.tetherpane.client.core.KvmMode
import dev.tetherpane.client.core.OfflineEntitlementClaims
import dev.tetherpane.client.core.StreamQualityConfig
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.data.AccountProfileState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TierCapabilitiesTest {

    @Test
    fun freshInstallAndSignedInAccountHaveFullUltraCapabilities() {
        val state = BillingUiState()
        val spec = TierCapabilities.specFor()

        assertEquals(SubscriptionTier.ULTRA, state.activeTier)
        assertEquals(SubscriptionTier.ULTRA, AccountProfileState().tier)
        assertEquals(SubscriptionTier.ULTRA, AccountProfileState(signedIn = true).tier)
        assertEquals(SubscriptionTier.ULTRA, SubscriptionTier.fromWireName(null))
        assertEquals(spec, state.capabilities)
        assertTrue(GatedFeature.entries.all { TierCapabilities.isAllowed(state.activeTier, it) })
        assertTrue(spec.allowCloudRelay)
        assertTrue(spec.allowDeviceLock)
        assertTrue(spec.allowVirtualDisplay)
        assertTrue(spec.allowChroma444)
        assertTrue(spec.allowStylus)
        assertEquals(3, spec.relayPriority)
        assertEquals(KvmMode.MULTI_4EDGE, spec.kvmMode)
        assertEquals(4, TierCapabilities.virtualDisplayPresets().count {
            TierCapabilities.isVirtualDisplayPresetAllowed(state.activeTier, it)
        })

        val maxQuality = StreamQualityConfig()
        assertEquals(3840, maxQuality.width)
        assertEquals(2160, maxQuality.height)
        assertEquals(120, maxQuality.fps)
        assertTrue(maxQuality.chroma444)
        assertEquals(maxQuality, TierCapabilities.clampQuality(state.activeTier, maxQuality))
        assertNull(TierCapabilities.textSharp444Preset().second)
    }

    @Test
    fun tierSpecs_matchFreeProPremiumUltraCaps() {
        val free = TierCapabilities.specFor(SubscriptionTier.FREE)
        assertEquals(1920, free.maxWidth)
        assertEquals(1080, free.maxHeight)
        assertEquals(30, free.maxFps)
        assertEquals(1, free.maxLinkedPcs)
        assertFalse(free.allowCloudRelay)
        assertFalse(free.allowDeviceLock)
        assertFalse(free.allowChroma444)
        assertFalse(free.allowStylus)
        assertEquals(KvmMode.NONE, free.kvmMode)

        val pro = TierCapabilities.specFor(SubscriptionTier.PRO)
        assertEquals(2560, pro.maxWidth)
        assertEquals(1440, pro.maxHeight)
        assertEquals(60, pro.maxFps)
        assertEquals(2, pro.maxLinkedPcs)
        assertTrue(pro.allowCloudRelay)
        assertFalse(pro.allowDeviceLock)
        assertFalse(pro.allowStylus)
        assertEquals(KvmMode.SAME_OS_2, pro.kvmMode)

        val premium = TierCapabilities.specFor(SubscriptionTier.PREMIUM)
        assertEquals(3840, premium.maxWidth)
        assertEquals(2160, premium.maxHeight)
        assertEquals(60, premium.maxFps)
        assertEquals(5, premium.maxLinkedPcs)
        assertTrue(premium.allowCloudRelay)
        assertTrue(premium.allowDeviceLock)
        assertFalse(premium.allowChroma444)
        assertFalse(premium.allowStylus)
        assertEquals(KvmMode.CROSS_OS_2, premium.kvmMode)

        val ultra = TierCapabilities.specFor(SubscriptionTier.ULTRA)
        assertEquals(3840, ultra.maxWidth)
        assertEquals(2160, ultra.maxHeight)
        assertEquals(120, ultra.maxFps)
        assertEquals(10, ultra.maxLinkedPcs)
        assertTrue(ultra.allowCloudRelay)
        assertTrue(ultra.allowDeviceLock)
        assertTrue(ultra.allowChroma444)
        assertTrue(ultra.allowStylus)
        assertEquals(KvmMode.MULTI_4EDGE, ultra.kvmMode)
    }

    @Test
    fun featureGates_enforceRequiredMinimumTier() {
        assertFalse(TierCapabilities.isAllowed(SubscriptionTier.FREE, GatedFeature.CLOUD_RELAY_4G_5G))
        assertTrue(TierCapabilities.isAllowed(SubscriptionTier.PRO, GatedFeature.CLOUD_RELAY_4G_5G))

        assertFalse(TierCapabilities.isAllowed(SubscriptionTier.PRO, GatedFeature.DEVICE_LOCK))
        assertTrue(TierCapabilities.isAllowed(SubscriptionTier.PREMIUM, GatedFeature.DEVICE_LOCK))

        assertFalse(TierCapabilities.isAllowed(SubscriptionTier.PREMIUM, GatedFeature.STYLUS_PRESSURE_TILT))
        assertFalse(TierCapabilities.isAllowed(SubscriptionTier.PREMIUM, GatedFeature.CHROMA_444))
        assertTrue(TierCapabilities.isAllowed(SubscriptionTier.ULTRA, GatedFeature.STYLUS_PRESSURE_TILT))
        assertTrue(TierCapabilities.isAllowed(SubscriptionTier.ULTRA, GatedFeature.CHROMA_444))
    }

    @Test
    fun clampQuality_capsResolutionFpsBitrateAndChromaByTier() {
        val ultraRequest = StreamQualityConfig(
            width = 3840,
            height = 2160,
            fps = 120,
            codec = "hevc",
            bitrateKbps = 75_000,
            chroma444 = true,
        )

        val freeClamped = TierCapabilities.clampQuality(SubscriptionTier.FREE, ultraRequest)
        assertEquals(1920, freeClamped.width)
        assertEquals(1080, freeClamped.height)
        assertEquals(30, freeClamped.fps)
        assertEquals(12_000, freeClamped.bitrateKbps)
        assertFalse(freeClamped.chroma444)

        val proClamped = TierCapabilities.clampQuality(SubscriptionTier.PRO, ultraRequest)
        assertEquals(2560, proClamped.width)
        assertEquals(1440, proClamped.height)
        assertEquals(60, proClamped.fps)
        assertFalse(proClamped.chroma444)

        val ultraClamped = TierCapabilities.clampQuality(SubscriptionTier.ULTRA, ultraRequest)
        assertEquals(3840, ultraClamped.width)
        assertEquals(2160, ultraClamped.height)
        assertEquals(120, ultraClamped.fps)
        assertEquals(75_000, ultraClamped.bitrateKbps)
        assertTrue(ultraClamped.chroma444)
    }

    @Test
    fun offlineEntitlementTicket_verifiesEd25519SignatureAndExpiry() {
        val authority = E2eeCrypto.generateEd25519Identity()
        val claims = OfflineEntitlementClaims(
            tier = "premium",
            hostId = "host-123",
            maxPcs = 5,
            maxResW = 3840,
            maxResH = 2160,
            maxFps = 60,
            allowRelay = true,
            allow444Stylus = false,
            allowDeviceLock = true,
            expiresAtEpochSec = 1_800_000_000L,
        )

        val token = TierCapabilities.signOfflineTicket(claims, authority.privateKey)
        val valid = TierCapabilities.verifyOfflineTicket(token, authority.publicKey, nowEpochSec = 1_799_999_000L)
        assertNotNull(valid)
        assertEquals("premium", valid!!.tier)
        assertEquals(5, valid.maxPcs)

        // Expired ticket must fail
        val expired = TierCapabilities.verifyOfflineTicket(token, authority.publicKey, nowEpochSec = 1_800_000_001L)
        assertNull(expired)

        // Wrong signing authority must fail
        val otherAuthority = E2eeCrypto.generateEd25519Identity()
        val wrongKey = TierCapabilities.verifyOfflineTicket(token, otherAuthority.publicKey, nowEpochSec = 1_799_999_000L)
        assertNull(wrongKey)
    }
}
