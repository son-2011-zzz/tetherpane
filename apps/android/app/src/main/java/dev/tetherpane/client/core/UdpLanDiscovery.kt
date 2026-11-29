package dev.tetherpane.client.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.SocketTimeoutException
import java.util.concurrent.TimeUnit

internal object UdpLanDiscovery {
    private const val PORT = 38444
    private const val TIMEOUT_MS = 1_500
    private const val SERVICE = "_tetherpane._tcp.local"
    private val probe = "TETHERPANE_DISCOVER_V1".toByteArray(Charsets.US_ASCII)

    @Serializable
    private data class Reply(
        val service: String,
        @SerialName("host_id") val hostId: String,
        @SerialName("host_name") val hostName: String,
        val port: Int,
        @SerialName("protocol_version") val protocolVersion: Int,
    )

    suspend fun scan(
        addresses: List<InetAddress>? = null,
        port: Int = PORT,
    ): List<DiscoveredLanHost> = withContext(Dispatchers.IO) {
        val hosts = linkedMapOf<String?, DiscoveredLanHost>()
        val deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(TIMEOUT_MS.toLong())
        try {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                for (address in addresses ?: broadcastAddresses()) {
                    ensureActive()
                    try {
                        socket.send(DatagramPacket(probe, probe.size, address, port))
                    } catch (_: IOException) {
                        // A missing route on one interface must not skip the other destinations.
                    } catch (_: SecurityException) {
                        // Other destinations may still be permitted.
                    }
                }
                val buffer = ByteArray(4096)
                val packet = DatagramPacket(buffer, buffer.size)
                while (true) {
                    ensureActive()
                    val remaining = deadline - System.nanoTime()
                    if (remaining <= 0) break
                    socket.soTimeout = TimeUnit.NANOSECONDS.toMillis(remaining).coerceAtLeast(1).toInt()
                    packet.length = buffer.size
                    socket.receive(packet)
                    if (packet.port != port) continue
                    val host = parseReply(packet) ?: continue
                    hosts.putIfAbsent(host.hostId, host)
                }
            }
        } catch (_: SocketTimeoutException) {
            // The probe window has ended.
        } catch (_: IOException) {
            // Keep any results already received if the interface or socket goes away.
        } catch (_: SecurityException) {
            // NSD and manual pairing remain available when UDP is restricted.
        }
        hosts.values.toList()
    }

    private fun broadcastAddresses(): Set<InetAddress> = buildSet {
        add(InetAddress.getByName("255.255.255.255"))
        add(InetAddress.getByName("127.0.0.1"))
        try {
            val interfaces = NetworkInterface.getNetworkInterfaces()
            while (interfaces != null && interfaces.hasMoreElements()) {
                val network = interfaces.nextElement()
                if (network.isUp && !network.isLoopback) {
                    network.interfaceAddresses.mapNotNullTo(this) { it.broadcast }
                }
            }
        } catch (_: IOException) {
            // The limited broadcast and loopback probes are still available.
        } catch (_: SecurityException) {
            // Access to interface information is optional.
        }
    }

    private fun parseReply(packet: DatagramPacket): DiscoveredLanHost? {
        val reply = try {
            val json = String(packet.data, packet.offset, packet.length, Charsets.UTF_8)
            WireProtocol.json.decodeFromString(Reply.serializer(), json)
        } catch (_: IllegalArgumentException) {
            return null
        }
        if (reply.service != SERVICE || reply.protocolVersion != WireProtocol.PROTOCOL_VERSION ||
            reply.hostId.isBlank() || reply.hostName.isBlank() || reply.port !in 1..65535
        ) return null
        return discoveredLanHost(reply.hostName, packet.address, reply.port, reply.hostId)
    }
}
