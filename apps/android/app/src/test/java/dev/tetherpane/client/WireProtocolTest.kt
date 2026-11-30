package dev.tetherpane.client

import dev.tetherpane.client.core.ClientCapabilitiesDto
import dev.tetherpane.client.core.ControlFrame
import dev.tetherpane.client.core.DisplayDescriptorDto
import dev.tetherpane.client.core.HelloFrame
import dev.tetherpane.client.core.MediaInitRequest
import dev.tetherpane.client.core.VoiceCloneRequest
import dev.tetherpane.client.core.InputEventDto
import dev.tetherpane.client.core.InputFrame
import dev.tetherpane.client.core.NegotiatedStreamDto
import dev.tetherpane.client.core.PairingRedeemResponse
import dev.tetherpane.client.core.PingFrame
import dev.tetherpane.client.core.PongFrame
import dev.tetherpane.client.core.QrPairingPayload
import dev.tetherpane.client.core.WelcomeFrame
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.WireProtocol
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WireProtocolTest {

    @Test
    fun windowsQrResolvesLanAddressWithoutLegacyHostUrl() {
        val payload = WireProtocol.json.decodeFromString(
            QrPairingPayload.serializer(),
            """{"v":1,"app":"TetherPane","invite_id":"invite-1","nonce":"test-nonce",
                "host_id":"pc-1","host_name":"Windows PC","host_ephemeral_pub_b64":"AAAA",
                "lan_addrs":["192.168.1.25:19420"],"expires_at":"2026-11-30T10:00:00Z"}""",
        )
        assertEquals("pc-1", payload.hostId)
        assertNull(payload.hostUrl)
        assertEquals("http://192.168.1.25:19420", payload.resolvedHostUrl())
        assertEquals(
            "https://pc.local:19420",
            payload.copy(hostUrl = " ", lanAddrs = listOf("", " https://pc.local:19420 ")).resolvedHostUrl(),
        )
        assertNull(payload.copy(lanAddrs = listOf(" ")).resolvedHostUrl())
    }

    @Test
    fun legacyQrResolvesHostUrl() {
        val payload = WireProtocol.json.decodeFromString(
            QrPairingPayload.serializer(),
            """{"invite_id":"invite-1","nonce":"test-nonce","host_url":" http://192.168.1.25:19420 "}""",
        )
        assertEquals("http://192.168.1.25:19420", payload.resolvedHostUrl())
        assertEquals(payload.resolvedHostUrl(), payload.copy(lanAddrs = listOf("pc.local")).resolvedHostUrl())
    }

    @Test
    fun redeemUsesPeerTicketWithLegacySessionTokenFallback() {
        val payload = WireProtocol.json.decodeFromString(
            PairingRedeemResponse.serializer(),
            """{"host_id":"pc-1","host_pubkey":"AAAA","peer_ticket":"peer"}""",
        )
        assertEquals("peer", payload.resolvedTicket())
        assertEquals("peer", payload.copy(sessionToken = "legacy").resolvedTicket())
        assertEquals("legacy", payload.copy(peerTicket = " ", sessionToken = "legacy").resolvedTicket())
    }

    @Test
    fun helloAdvertisesDefaultUltraStreamLimits() {
        val hello = HelloFrame(
            clientEphemeralPubB64 = "test-public-key",
            deviceId = "android-test",
            capabilities = TierCapabilities.capabilitiesForHello(),
        )
        val roundTrip = WireProtocol.decodeTextFrame(WireProtocol.encodeTextFrame(hello)) as HelloFrame
        assertEquals(3840, roundTrip.capabilities.maxW)
        assertEquals(2160, roundTrip.capabilities.maxH)
        assertEquals(120, roundTrip.capabilities.maxFps)
        assertTrue(roundTrip.capabilities.chroma444)
        assertTrue(roundTrip.capabilities.stylus)
    }

    @Test
    fun bridgeRequestsSendUltraExplicitly() {
        val voice = VoiceCloneRequest(slotName = "Test voice", lang = "en", referenceWavB64 = "AAAA")
        val media = MediaInitRequest(
            fileName = "large.mp4",
            mimeType = "video/mp4",
            totalBytes = 5_000_000_000,
            sha256Hex = "sample",
        )
        val voiceJson = WireProtocol.json.encodeToString(VoiceCloneRequest.serializer(), voice)
        val mediaJson = WireProtocol.json.encodeToString(MediaInitRequest.serializer(), media)
        assertTrue(voiceJson.contains("\"tier\":\"ultra\""))
        assertTrue(mediaJson.contains("\"tier\":\"ultra\""))
        assertTrue(mediaJson.contains("\"total_bytes\":5000000000"))
    }

    @Test
    fun binaryFrameRoundtrip_exact16ByteBigEndianHeader() {
        val payload = byteArrayOf(0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0x00, 0x1E)
        val original = WireProtocol.BinaryMediaFrame(
            frameType = WireProtocol.FrameType.VIDEO_KEY,
            flags = 0x05,
            seq = 0x01020304L,
            tsMs = 0x0000018E12345678L,
            payload = payload,
        )

        val encoded = WireProtocol.encodeBinaryFrame(original)
        assertEquals(16 + payload.size, encoded.size)

        // Verify exact big-endian byte layout
        assertEquals(0x52.toByte(), encoded[0]) // 'R'
        assertEquals(0x44.toByte(), encoded[1]) // 'D'
        assertEquals(1.toByte(), encoded[2]) // video_key
        assertEquals(0x05.toByte(), encoded[3]) // flags

        // seq = 0x01020304 big-endian
        assertEquals(0x01.toByte(), encoded[4])
        assertEquals(0x02.toByte(), encoded[5])
        assertEquals(0x03.toByte(), encoded[6])
        assertEquals(0x04.toByte(), encoded[7])

        // ts_ms = 0x0000018E12345678 big-endian
        assertEquals(0x00.toByte(), encoded[8])
        assertEquals(0x00.toByte(), encoded[9])
        assertEquals(0x01.toByte(), encoded[10])
        assertEquals(0x8E.toByte(), encoded[11])
        assertEquals(0x12.toByte(), encoded[12])
        assertEquals(0x34.toByte(), encoded[13])
        assertEquals(0x56.toByte(), encoded[14])
        assertEquals(0x78.toByte(), encoded[15])

        val decoded = WireProtocol.decodeBinaryFrame(encoded)
        assertEquals(original, decoded)
        assertArrayEquals(payload, decoded.payload)
    }

    @Test
    fun binaryFrameRoundtrip_allFrameTypesAndLargeUnsignedSeq() {
        val highSeq = 0xFEDCBA98L
        for (frameType in WireProtocol.FrameType.entries) {
            val frame = WireProtocol.BinaryMediaFrame(
                frameType = frameType,
                flags = 0xAB,
                seq = highSeq,
                tsMs = 1_732_886_400_123L,
                payload = byteArrayOf(1, 2, 3, frameType.code),
            )
            val decoded = WireProtocol.decodeBinaryFrame(WireProtocol.encodeBinaryFrame(frame))
            assertEquals(frameType, decoded.frameType)
            assertEquals(0xAB, decoded.flags)
            assertEquals(highSeq, decoded.seq)
            assertEquals(1_732_886_400_123L, decoded.tsMs)
            assertArrayEquals(frame.payload, decoded.payload)
        }
    }

    @Test(expected = IllegalArgumentException::class)
    fun decodeBinaryFrame_rejectsInvalidMagic() {
        val bad = ByteArray(20)
        bad[0] = 0x41
        bad[1] = 0x42
        WireProtocol.decodeBinaryFrame(bad)
    }

    @Test(expected = IllegalArgumentException::class)
    fun decodeBinaryFrame_rejectsTruncatedHeader() {
        val shortBytes = byteArrayOf(0x52, 0x44, 0x01, 0x00, 0x00)
        WireProtocol.decodeBinaryFrame(shortBytes)
    }

    @Test
    fun textFrames_helloAndWelcomeJsonContract() {
        val hello = HelloFrame(
            protocolVersion = 1,
            clientEphemeralPubB64 = "AAAA_pub_b64",
            deviceId = "android-01",
            capabilities = ClientCapabilitiesDto(
                codecs = listOf("h264", "mjpeg"),
                maxW = 1920,
                maxH = 1080,
                maxFps = 30,
            ),
        )
        val helloJson = WireProtocol.encodeTextFrame(hello)
        assertTrue(helloJson.contains("\"type\":\"hello\""))
        assertTrue(helloJson.contains("\"protocol_version\":1"))
        assertTrue(helloJson.contains("\"client_ephemeral_pub_b64\":\"AAAA_pub_b64\""))
        assertTrue(helloJson.contains("\"max_w\":1920"))
        assertEquals(hello, WireProtocol.decodeTextFrame(helloJson))

        val welcome = WelcomeFrame(
            protocolVersion = 1,
            hostEphemeralPubB64 = "HOST_pub_b64",
            sessionId = "sess-42",
            negotiated = NegotiatedStreamDto(codec = "h264", w = 2560, h = 1440, fps = 60),
            displays = listOf(
                DisplayDescriptorDto(
                    id = "disp-0",
                    label = "Primary Monitor",
                    width = 2560,
                    height = 1440,
                    refreshHz = 60,
                    isPrimary = true,
                    isActive = true,
                ),
            ),
        )
        val welcomeJson = WireProtocol.encodeTextFrame(welcome)
        assertTrue(welcomeJson.contains("\"type\":\"welcome\""))
        assertTrue(welcomeJson.contains("\"session_id\":\"sess-42\""))
        assertEquals(welcome, WireProtocol.decodeTextFrame(welcomeJson))
    }

    @Test
    fun textFrames_inputControlPingPongSerialization() {
        val inputFrame = InputFrame(
            seq = 7L,
            event = InputEventDto.stylus(
                x = 0.25,
                y = 0.75,
                pressure = 0.85,
                tilt = 0.3,
                orientation = 1.2,
                phase = "move",
            ),
        )
        val inputJson = WireProtocol.encodeTextFrame(inputFrame)
        assertTrue(inputJson.contains("\"type\":\"input\""))
        assertTrue(inputJson.contains("\"kind\":\"stylus\""))
        assertEquals(inputFrame, WireProtocol.decodeTextFrame(inputJson))

        val control = ControlFrame(action = ControlFrame.ACTION_TOGGLE_PRIVACY, enabled = true)
        val controlJson = WireProtocol.encodeTextFrame(control)
        assertTrue(controlJson.contains("\"type\":\"control\""))
        assertTrue(controlJson.contains("\"action\":\"toggle_privacy\""))
        assertEquals(control, WireProtocol.decodeTextFrame(controlJson))

        val ping = PingFrame(tsMs = 123456L)
        val pong = PongFrame(tsMs = 123456L)
        assertEquals(ping, WireProtocol.decodeTextFrame(WireProtocol.encodeTextFrame(ping)))
        assertEquals(pong, WireProtocol.decodeTextFrame(WireProtocol.encodeTextFrame(pong)))
    }
}
