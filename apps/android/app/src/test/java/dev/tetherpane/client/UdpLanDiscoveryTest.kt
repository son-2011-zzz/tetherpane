package dev.tetherpane.client

import dev.tetherpane.client.core.UdpLanDiscovery
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import org.junit.Assert.assertEquals
import org.junit.Test
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress

class UdpLanDiscoveryTest {
    @Test
    fun sendsExactProbeAndReadsValidHostReply() = runBlocking {
        val loopback = InetAddress.getByName("127.0.0.1")
        DatagramSocket(0, loopback).use { responder ->
            responder.soTimeout = 3_000
            val scan = async { UdpLanDiscovery.scan(listOf(loopback), responder.localPort) }
            withContext(Dispatchers.IO) {
                val packet = DatagramPacket(ByteArray(256), 256)
                responder.receive(packet)
                assertEquals(
                    "TETHERPANE_DISCOVER_V1",
                    String(packet.data, packet.offset, packet.length, Charsets.US_ASCII),
                )

                val reply = """
                    {"service":"_tetherpane._tcp.local","host_id":"host-1","host_name":"Office PC",
                     "port":19420,"protocol_version":1}
                """.trimIndent()
                for (message in listOf("invalid JSON", reply.replace("19420", "65536"), reply, reply)) {
                    val data = message.toByteArray(Charsets.UTF_8)
                    responder.send(DatagramPacket(data, data.size, packet.socketAddress))
                }
            }
            val host = scan.await().single()
            assertEquals("host-1", host.hostId)
            assertEquals("Office PC", host.serviceName)
            assertEquals("127.0.0.1", host.hostAddress)
            assertEquals(19420, host.port)
            assertEquals("http://127.0.0.1:19420", host.baseHttpUrl)
            assertEquals("ws://127.0.0.1:19420/local/v1/stream", host.wsUrl)
        }
    }
}
