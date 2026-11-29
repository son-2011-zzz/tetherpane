package dev.tetherpane.client.core

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.net.InetAddress

data class DiscoveredLanHost(
    val serviceName: String,
    val hostAddress: String,
    val port: Int,
    val baseHttpUrl: String,
    val wsUrl: String,
    val hostId: String? = null,
)

internal fun discoveredLanHost(
    name: String,
    address: InetAddress,
    port: Int,
    hostId: String? = null,
): DiscoveredLanHost {
    val hostAddress = address.hostAddress.orEmpty()
    val urlHost = if (':' in hostAddress) "[$hostAddress]" else hostAddress
    return DiscoveredLanHost(
        serviceName = name,
        hostAddress = hostAddress,
        port = port,
        baseHttpUrl = "http://$urlHost:$port",
        wsUrl = "ws://$urlHost:$port${WireProtocol.PATH_LOCAL_STREAM_WS}",
        hostId = hostId,
    )
}

/** Browses NSD and probes the LAN using TetherPane UDP discovery. */
class LanDiscoveryManager(context: Context) {
    companion object {
        const val SERVICE_TYPE = "_tetherpane._tcp."
    }

    private val nsdManager = context.applicationContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val _discoveredHosts = MutableStateFlow<List<DiscoveredLanHost>>(emptyList())
    val discoveredHosts: StateFlow<List<DiscoveredLanHost>> = _discoveredHosts.asStateFlow()

    private val _isScanning = MutableStateFlow(false)
    val isScanning: StateFlow<Boolean> = _isScanning.asStateFlow()

    // Public calls and discovery state changes run on the main thread.
    private var discoveryListener: NsdManager.DiscoveryListener? = null
    private var udpScan: Job? = null
    private val nsdHosts = mutableMapOf<String, DiscoveredLanHost>()
    private var udpHosts = emptyList<DiscoveredLanHost>()

    fun startDiscovery() {
        if (udpScan?.isActive != true) {
            _isScanning.value = true
            udpScan = scope.launch {
                udpHosts = UdpLanDiscovery.scan()
                publishHosts()
                _isScanning.value = false
            }
        }

        val manager = nsdManager ?: return
        if (discoveryListener != null) return

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) = Unit

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                val listener = this
                scope.launch {
                    if (discoveryListener == listener &&
                        serviceInfo.serviceType.contains("_tetherpane")
                    ) {
                        resolveService(manager, listener, serviceInfo)
                    }
                }
            }

            override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                val listener = this
                scope.launch {
                    if (discoveryListener != listener) return@launch
                    nsdHosts.remove(serviceInfo.serviceName)
                    publishHosts()
                }
            }

            override fun onDiscoveryStopped(serviceType: String) = forgetListener(this)

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) = forgetListener(this)

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = forgetListener(this)
        }

        discoveryListener = listener
        runCatching {
            manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure { forgetListener(listener) }
    }

    private fun forgetListener(listener: NsdManager.DiscoveryListener) {
        scope.launch {
            if (discoveryListener != listener) return@launch
            discoveryListener = null
            nsdHosts.clear()
            publishHosts()
        }
    }

    @Suppress("DEPRECATION")
    private fun resolveService(
        manager: NsdManager,
        listener: NsdManager.DiscoveryListener,
        info: NsdServiceInfo,
    ) {
        runCatching {
            manager.resolveService(
                info,
                object : NsdManager.ResolveListener {
                    override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) = Unit

                    override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
                        val address = serviceInfo.host ?: return
                        val port = serviceInfo.port
                        if (port !in 1..65535) return
                        val entry = discoveredLanHost(serviceInfo.serviceName, address, port)
                        scope.launch {
                            if (discoveryListener != listener) return@launch
                            nsdHosts[entry.serviceName] = entry
                            publishHosts()
                        }
                    }
                },
            )
        }
    }

    private fun publishHosts() {
        // Prefer the UDP record for a shared endpoint because it includes the Host ID.
        _discoveredHosts.value = (udpHosts + nsdHosts.values).distinctBy { it.baseHttpUrl }
    }

    fun stopDiscovery() {
        udpScan?.cancel()
        udpScan = null
        _isScanning.value = false
        udpHosts = emptyList()
        nsdHosts.clear()
        publishHosts()

        val listener = discoveryListener ?: return
        discoveryListener = null
        runCatching { nsdManager?.stopServiceDiscovery(listener) }
    }
}
