package dev.tetherpane.client

import dev.tetherpane.client.core.ChatMessageDto
import dev.tetherpane.client.core.GestureController
import dev.tetherpane.client.core.InputEventDto
import dev.tetherpane.client.core.InputFrame
import dev.tetherpane.client.core.PersonalVoiceSlot
import dev.tetherpane.client.core.MediaChunkRequest
import dev.tetherpane.client.core.MediaInitRequest
import dev.tetherpane.client.core.MediaUploadOutcome
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.core.VoiceCloneResponse
import dev.tetherpane.client.core.WireProtocol
import kotlinx.coroutines.runBlocking
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.security.MessageDigest
import java.util.Base64

class VoiceChatClientTest {

    @get:Rule
    val temporaryFolder = TemporaryFolder()

    @Test
    fun mediaUploadStreamsPastFormerFreeLimitAndCleansUp() = runBlocking {
        val payload = ByteArray(6 * 1024 * 1024 + 17) { it.toByte() }
        val sha256 = VoiceChatBridgeClient.computeSha256Hex(payload)
        val received = MessageDigest.getInstance("SHA-256")
        var chunkCount = 0
        var bytesReceived = 0L
        val http = OkHttpClient.Builder().addInterceptor { chain ->
            val request = chain.request()
            val body = Buffer().apply { request.body!!.writeTo(this) }.readUtf8()
            val json = when (request.url.encodedPath) {
                WireProtocol.PATH_LOCAL_MEDIA_INIT -> {
                    val init = WireProtocol.json.decodeFromString(MediaInitRequest.serializer(), body)
                    assertEquals("ultra", init.tier)
                    assertEquals(payload.size.toLong(), init.totalBytes)
                    assertEquals(sha256, init.sha256Hex)
                    """{"upload_id":"upload-1","chunk_size":262144}"""
                }
                WireProtocol.PATH_LOCAL_MEDIA_CHUNK -> {
                    val chunk = WireProtocol.json.decodeFromString(MediaChunkRequest.serializer(), body)
                    assertEquals("upload-1", chunk.uploadId)
                    assertEquals(chunkCount++, chunk.index)
                    val data = Base64.getDecoder().decode(chunk.chunkB64)
                    received.update(data)
                    bytesReceived += data.size
                    "{}"
                }
                WireProtocol.PATH_LOCAL_MEDIA_COMPLETE -> {
                    assertEquals(payload.size.toLong(), bytesReceived)
                    assertEquals(sha256, received.digest().joinToString("") { "%02x".format(it) })
                    """{"media_id":"media-1","size_bytes":$bytesReceived,"sha256_hex":"$sha256"}"""
                }
                else -> error("Unexpected request to " + request.url.encodedPath)
            }
            Response.Builder()
                .request(request)
                .protocol(Protocol.HTTP_1_1)
                .code(200)
                .message("OK")
                .body(json.toResponseBody("application/json".toMediaType()))
                .build()
        }.build()

        val cacheDir = temporaryFolder.newFolder()
        val result = VoiceChatBridgeClient(http).uploadMediaChunked(
            baseHttpUrl = "http://localhost:19422",
            peerTicket = "test-ticket",
            conversationId = null,
            fileName = "large.mp4",
            mimeType = "video/mp4",
            cacheDir = cacheDir,
            openSource = { payload.inputStream() },
            isCancelled = { false },
            onPrepared = { assertEquals(sha256, it) },
            onProgress = {},
        )
        assertTrue(result is MediaUploadOutcome.Success)
        assertEquals(25, (result as MediaUploadOutcome.Success).chunksUploaded)
        assertTrue(cacheDir.listFiles()!!.isEmpty())
    }

    @Test
    fun bridgeUsesUnifiedPortWhenNoPortIsSpecified() {
        assertEquals(19420, VoiceChatBridgeClient.DEFAULT_PORT)
        assertEquals("http://192.168.1.25:19420", VoiceChatBridgeClient.baseUrlForHost("http://192.168.1.25"))
        assertEquals("http://[::1]:19420", VoiceChatBridgeClient.baseUrlForHost("http://[::1]"))
        for (invalid in listOf(null, " ", "not-a-url")) {
            assertEquals("http://127.0.0.1:19420", VoiceChatBridgeClient.baseUrlForHost(invalid))
        }
    }

    @Test
    fun bridgePreservesExplicitSchemeAndPort() {
        assertEquals("http://127.0.0.1:54321", VoiceChatBridgeClient.baseUrlForHost("http://127.0.0.1:54321"))
        assertEquals("https://[::1]:443", VoiceChatBridgeClient.baseUrlForHost("https://[::1]:443/stream"))
    }

    @Test
    fun defaultVoiceCatalog_contains7LanguagesAnd56Voices() {
        val catalog = VoiceChatBridgeClient.default56VoiceCatalog()
        assertEquals(56, catalog.size)

        val expectedLanguages = setOf("en", "vi", "fr", "de", "ja", "ko", "zh")
        val grouped = catalog.groupBy { it.lang }
        assertEquals(expectedLanguages, grouped.keys)
        for (lang in expectedLanguages) {
            assertEquals("Expected 8 voices for $lang", 8, grouped[lang]?.size)
        }
    }

    @Test
    fun personalVoiceSlotCaps_enforcedAcrossAllTiers() {
        // Free: 1 slot
        assertTrue(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.FREE, 0))
        assertFalse(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.FREE, 1))
        assertEquals(SubscriptionTier.PRO, TierCapabilities.nextTierForVoiceSlot(1))

        // Pro: 2 slots
        assertTrue(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.PRO, 1))
        assertFalse(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.PRO, 2))
        assertEquals(SubscriptionTier.PREMIUM, TierCapabilities.nextTierForVoiceSlot(2))

        // Premium: 5 slots
        assertTrue(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.PREMIUM, 4))
        assertFalse(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.PREMIUM, 5))
        assertEquals(SubscriptionTier.ULTRA, TierCapabilities.nextTierForVoiceSlot(5))

        // Ultra: unlimited
        assertTrue(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.ULTRA, 0))
        assertTrue(TierCapabilities.canCreateVoiceSlot(SubscriptionTier.DEFAULT, Int.MAX_VALUE))
        assertEquals("Unlimited", TierCapabilities.voiceSlotCapLabel(SubscriptionTier.DEFAULT))
    }

    @Test
    fun personalVoiceClone_enforcesRawAudioDeletedPrivacyInvariant() {
        val validResp = VoiceCloneResponse(
            slotId = "slot-1",
            slotName = "My Voice",
            lang = "vi",
            embeddingSha256 = "abcdef0123456789",
            rawAudioDeleted = true,
        )
        val slot = VoiceChatBridgeClient.validateClonedVoiceResponse(validResp)
        assertTrue(slot.rawAudioDeleted)
        assertEquals("slot-1", slot.slotId)
    }

    @Test(expected = IllegalArgumentException::class)
    fun personalVoiceClone_rejectsWhenRawAudioNotDeleted() {
        val unsafeResp = VoiceCloneResponse(
            slotId = "slot-bad",
            slotName = "Unsafe",
            lang = "en",
            embeddingSha256 = "1234567890",
            rawAudioDeleted = false,
        )
        VoiceChatBridgeClient.validateClonedVoiceResponse(unsafeResp)
    }

    @Test(expected = IllegalArgumentException::class)
    fun personalVoiceSlotModel_rejectsRawAudioDeletedFalse() {
        PersonalVoiceSlot(
            slotId = "slot-x",
            slotName = "Invalid",
            lang = "en",
            embeddingSha256 = "abc",
            rawAudioDeleted = false,
        )
    }

    @Test
    fun mediaUploadLimits_enforce5MbFree20MbProUnlimitedPremiumPlus() {
        val fiveMb = 5L * 1024L * 1024L
        val twentyMb = 20L * 1024L * 1024L
        val oneHundredMb = 100L * 1024L * 1024L

        // Free tier: <= 5 MB
        assertTrue(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.FREE, fiveMb))
        assertFalse(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.FREE, fiveMb + 1))
        assertEquals(SubscriptionTier.PRO, TierCapabilities.requiredTierForMediaUpload(fiveMb + 1))

        // Pro tier: <= 20 MB
        assertTrue(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.PRO, twentyMb))
        assertFalse(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.PRO, twentyMb + 1))
        assertEquals(SubscriptionTier.PREMIUM, TierCapabilities.requiredTierForMediaUpload(twentyMb + 1))

        // Premium & Ultra: unlimited chunked
        assertTrue(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.PREMIUM, oneHundredMb))
        assertTrue(TierCapabilities.isMediaUploadAllowed(SubscriptionTier.DEFAULT, Long.MAX_VALUE))
    }

    @Test
    fun chunkedMediaHelpers_computeExactSha256AndReassembleChunks() {
        val payload = "TetherPane chunked upload test payload ".repeat(200).toByteArray(Charsets.UTF_8)
        val sha1 = VoiceChatBridgeClient.computeSha256Hex(payload)
        assertEquals(64, sha1.length)

        val chunks = VoiceChatBridgeClient.splitIntoChunks(payload, chunkSize = 1024)
        assertTrue(chunks.size > 1)

        val reassembled = ByteArray(chunks.sumOf { it.size })
        var cursor = 0
        for (chunk in chunks) {
            System.arraycopy(chunk, 0, reassembled, cursor, chunk.size)
            cursor += chunk.size
        }
        assertEquals(sha1, VoiceChatBridgeClient.computeSha256Hex(reassembled))
    }

    @Test
    fun actionableTranscriptCard_attachedToEveryTtsTurnWithRedactionStatus() {
        val assistantMsg = ChatMessageDto(
            id = "msg-42",
            conversationId = "conv-1",
            role = "assistant",
            text = "Deployed build #18. API token Bearer sk_secret_123 verified.",
            lang = "en",
            brainSource = "local_agent",
            redactedText = "Deployed build #18. API token [REDACTED] verified.",
            ttsPlayed = true,
            actionSummary = "Build #18 deployed and verified.",
        )

        val card = VoiceChatBridgeClient.buildActionableTranscriptCard(assistantMsg)
        assertEquals("msg-42", card.messageId)
        assertTrue(card.ttsPlayed)
        assertTrue(card.credentialsRedacted)
        assertEquals("Build #18 deployed and verified.", card.actionSummary)
        assertFalse(card.redactedText.contains("sk_secret_123"))
        assertTrue(card.quickActions.isNotEmpty())
    }

    @Test
    fun utf8ImeTextInput_preservesVietnameseDiacriticsCjkAndEmojiInWireJson() {
        val mixedUnicode = "Xin chào Việt Nam — 日本語テスト · 中文输入 🚀"
        val event = GestureController.buildUtf8TextEvent(mixedUnicode)
        assertNotNull(event)
        assertEquals(InputEventDto.KIND_TEXT, event!!.kind)
        assertEquals(mixedUnicode, event.text)

        val frame = InputFrame(seq = 42L, event = event)
        val encoded = WireProtocol.encodeTextFrame(frame)
        assertTrue(encoded.contains("\"type\":\"input\""))
        assertTrue(encoded.contains("\"kind\":\"text\""))
        assertTrue(encoded.contains("\"text\":\"$mixedUnicode\""))
        assertFalse(encoded.contains("\"utf8\""))

        val decoded = WireProtocol.decodeTextFrame(encoded) as InputFrame
        assertEquals(42L, decoded.seq)
        assertEquals(mixedUnicode, decoded.event.text)
    }

    @Test
    fun textSharp444PresetAndVirtualDisplayPresets_matchEntrepreneurFixes1And3() {
        // Fix #1: Text-Sharp 4:4:4 preset
        val (freeFallback, freeGate) = TierCapabilities.textSharp444Preset(SubscriptionTier.FREE)
        assertFalse(freeFallback.chroma444)
        assertEquals(SubscriptionTier.ULTRA, freeGate)

        val (ultraSharp, ultraGate) = TierCapabilities.textSharp444Preset(SubscriptionTier.ULTRA)
        assertTrue(ultraSharp.chroma444)
        assertNull(ultraGate)
        assertEquals(3840, ultraSharp.width)
        assertEquals(2160, ultraSharp.height)

        // Fix #3: 1-click Virtual Display presets including Portrait Tablet 1600x2560
        val presets = TierCapabilities.virtualDisplayPresets()
        assertEquals(4, presets.size)
        val portrait = presets.firstOrNull { it.width == 1600 && it.height == 2560 }
        assertNotNull(portrait)
        assertEquals("Portrait Tablet", portrait!!.label)
        assertFalse(TierCapabilities.isVirtualDisplayPresetAllowed(SubscriptionTier.FREE, portrait))
        assertTrue(TierCapabilities.isVirtualDisplayPresetAllowed(SubscriptionTier.PRO, portrait))

        val preset1080p = presets.first { it.width == 1920 && it.height == 1080 }
        assertTrue(TierCapabilities.isVirtualDisplayPresetAllowed(SubscriptionTier.FREE, preset1080p))
    }
}
