package dev.tetherpane.client.core

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import java.io.IOException
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

enum class TransportPath {
    LAN,
    RELAY,
}

sealed interface ConnectionState {
    data object Idle : ConnectionState
    data class Connecting(val path: TransportPath, val targetLabel: String) : ConnectionState
    data class Connected(
        val path: TransportPath,
        val sessionId: String,
        val negotiated: NegotiatedStreamDto,
        val e2eeActive: Boolean,
    ) : ConnectionState
    data class Reconnecting(val path: TransportPath, val attempt: Int, val reason: String) : ConnectionState
    data class Revoked(val reason: String) : ConnectionState
    data class Error(val message: String) : ConnectionState
}

data class DiscoveredLanHost(
    val serviceName: String,
    val hostAddress: String,
    val port: Int,
    val baseHttpUrl: String,
    val wsUrl: String,
)

data class HostConnectionTarget(
    val hostId: String,
    val hostName: String,
    val lanBaseHttpUrl: String?,
    val peerTicket: String?,
    val relayWsUrl: String? = null,
    val relayTicket: String? = null,
    val cloudApiBaseUrl: String? = null,
    val cloudAuthToken: String? = null,
)

/**
 * Transport & Session Client handling:
 * - Local LAN REST + WS /local/v1/stream (X-Peer-Ticket)
 * - E2EE Cloud Relay WS /relay/v1/tunnel (X-Relay-Ticket)
 * - Automatic LAN -> Relay failover & IDR recovery
 * - Immediate HTTP 403 Device Lock / Revocation handling
 * - X25519 + AES-256-GCM frame encryption/decryption
 */
class RemoteTransportClient(
    private val deviceId: String,
    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(0, TimeUnit.MILLISECONDS)
        .pingInterval(15, TimeUnit.SECONDS)
        .build(),
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()
    private val inputSeq = AtomicLong(0L)

    private val _connectionState = MutableStateFlow<ConnectionState>(ConnectionState.Idle)
    val connectionState: StateFlow<ConnectionState> = _connectionState.asStateFlow()

    private val _displays = MutableStateFlow<List<DisplayDescriptorDto>>(emptyList())
    val displays: StateFlow<List<DisplayDescriptorDto>> = _displays.asStateFlow()

    private val _mediaFrames = MutableSharedFlow<WireProtocol.BinaryMediaFrame>(extraBufferCapacity = 64)
    val mediaFrames: SharedFlow<WireProtocol.BinaryMediaFrame> = _mediaFrames.asSharedFlow()

    private val _lastRttMs = MutableStateFlow<Long?>(null)
    val lastRttMs: StateFlow<Long?> = _lastRttMs.asStateFlow()

    private var activeWebSocket: WebSocket? = null
    private var activeTarget: HostConnectionTarget? = null
    private var activeTier: SubscriptionTier = SubscriptionTier.FREE
    private var ephemeralKeyPair: KeyPairBytes? = null
    private var sessionCipherKey: SessionCipherKey? = null
    private var pingJob: Job? = null
    private var failoverAttempt: Int = 0
    private var manuallyDisconnected: Boolean = false

    fun connect(
        target: HostConnectionTarget,
        tier: SubscriptionTier,
        preferRelay: Boolean = false,
    ) {
        manuallyDisconnected = false
        activeTarget = target
        activeTier = tier
        failoverAttempt = 0

        val useRelay = preferRelay || target.lanBaseHttpUrl.isNullOrBlank()
        if (useRelay) {
            if (!TierCapabilities.isAllowed(tier, GatedFeature.CLOUD_RELAY_4G_5G)) {
                _connectionState.value = ConnectionState.Error(
                    "4G/5G E2EE Cloud Relay requires Pro tier or higher",
                )
                return
            }
            connectOverRelay(target)
        } else {
            connectOverLan(target)
        }
    }

    private fun connectOverLan(target: HostConnectionTarget) {
        val baseHttp = target.lanBaseHttpUrl ?: run {
            attemptFailoverOrError(target, "No LAN address available")
            return
        }
        val wsBase = httpToWsUrl(baseHttp)
        val wsUrl = "${wsBase.trimEnd('/')}${WireProtocol.PATH_LOCAL_STREAM_WS}"
        openWebSocket(
            path = TransportPath.LAN,
            wsUrl = wsUrl,
            authHeaderName = WireProtocol.HEADER_PEER_TICKET,
            authHeaderValue = target.peerTicket.orEmpty(),
            target = target,
        )
    }

    private fun connectOverRelay(target: HostConnectionTarget) {
        val relayWsUrl = target.relayWsUrl
        val relayTicket = target.relayTicket
        if (!relayWsUrl.isNullOrBlank() && !relayTicket.isNullOrBlank()) {
            val fullUrl = if (relayWsUrl.contains(WireProtocol.PATH_RELAY_TUNNEL_WS)) {
                relayWsUrl
            } else {
                "${relayWsUrl.trimEnd('/')}${WireProtocol.PATH_RELAY_TUNNEL_WS}"
            }
            openWebSocket(
                path = TransportPath.RELAY,
                wsUrl = fullUrl,
                authHeaderName = WireProtocol.HEADER_RELAY_TICKET,
                authHeaderValue = relayTicket,
                target = target,
            )
            return
        }

        // Request fresh relay session from cloud control plane if configured
        val cloudBase = target.cloudApiBaseUrl
        val cloudJwt = target.cloudAuthToken
        if (cloudBase.isNullOrBlank() || cloudJwt.isNullOrBlank()) {
            _connectionState.value = ConnectionState.Error("Relay session unavailable (sign in to cloud account)")
            return
        }

        scope.launch {
            _connectionState.value = ConnectionState.Connecting(TransportPath.RELAY, target.hostName)
            val result = requestRelaySession(cloudBase, cloudJwt, target.hostId)
            result.onSuccess { session ->
                val updated = target.copy(
                    relayWsUrl = session.relayWsUrl,
                    relayTicket = session.relayTicket,
                )
                activeTarget = updated
                openWebSocket(
                    path = TransportPath.RELAY,
                    wsUrl = session.relayWsUrl,
                    authHeaderName = WireProtocol.HEADER_RELAY_TICKET,
                    authHeaderValue = session.relayTicket,
                    target = updated,
                )
            }.onFailure { err ->
                if (err is DeviceRevokedException) {
                    handleRevoked(err.message ?: "Device revoked by account owner")
                } else {
                    _connectionState.value = ConnectionState.Error(err.message ?: "Relay allocation failed")
                }
            }
        }
    }

    private fun openWebSocket(
        path: TransportPath,
        wsUrl: String,
        authHeaderName: String,
        authHeaderValue: String,
        target: HostConnectionTarget,
    ) {
        closeActiveSocketSilently()
        _connectionState.value = ConnectionState.Connecting(path, target.hostName)

        val requestBuilder = Request.Builder().url(wsUrl)
        if (authHeaderValue.isNotBlank()) {
            requestBuilder.header(authHeaderName, authHeaderValue)
        }

        val keys = E2eeCrypto.generateX25519KeyPair()
        ephemeralKeyPair = keys
        sessionCipherKey = null

        activeWebSocket = httpClient.newWebSocket(
            requestBuilder.build(),
            object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    val hello = HelloFrame(
                        protocolVersion = WireProtocol.PROTOCOL_VERSION,
                        clientEphemeralPubB64 = keys.publicKeyBase64,
                        deviceId = deviceId,
                        capabilities = TierCapabilities.capabilitiesForHello(activeTier),
                    )
                    webSocket.send(WireProtocol.encodeTextFrame(hello))
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    handleTextMessage(path, text)
                }

                override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
                    handleBinaryMessage(bytes.toByteArray())
                }

                override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                    webSocket.close(code, reason)
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    pingJob?.cancel()
                    if (code == 4403) {
                        handleRevoked(reason.ifBlank { "Device revoked (403)" })
                    } else if (!manuallyDisconnected) {
                        attemptFailoverOrError(target, "Connection closed ($code): $reason")
                    }
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    pingJob?.cancel()
                    if (response?.code == 403) {
                        handleRevoked("Access revoked (HTTP 403). Re-pair this device via QR code.")
                        return
                    }
                    if (!manuallyDisconnected) {
                        attemptFailoverOrError(target, t.message ?: "Transport error")
                    }
                }
            },
        )
    }

    private fun handleTextMessage(path: TransportPath, rawText: String) {
        val frame = runCatching { WireProtocol.decodeTextFrame(rawText) }.getOrNull() ?: return
        when (frame) {
            is WelcomeFrame -> {
                val localKeys = ephemeralKeyPair
                if (localKeys != null && frame.hostEphemeralPubB64.isNotBlank()) {
                    sessionCipherKey = runCatching {
                        E2eeCrypto.deriveSessionKeyFromBase64(
                            localPrivateKey = localKeys.privateKey,
                            remotePublicKeyB64 = frame.hostEphemeralPubB64,
                            salt = frame.sessionId.toByteArray(Charsets.UTF_8),
                        )
                    }.getOrNull()
                }
                _displays.value = frame.displays
                failoverAttempt = 0
                _connectionState.value = ConnectionState.Connected(
                    path = path,
                    sessionId = frame.sessionId,
                    negotiated = frame.negotiated,
                    e2eeActive = sessionCipherKey != null,
                )
                sendControl(ControlFrame(action = ControlFrame.ACTION_REQUEST_IDR))
                startHeartbeatLoop()
            }
            is PingFrame -> {
                sendTextFrame(PongFrame(tsMs = frame.tsMs))
            }
            is PongFrame -> {
                val now = System.currentTimeMillis()
                _lastRttMs.value = (now - frame.tsMs).coerceAtLeast(0L)
            }
            else -> Unit
        }
    }

    private fun handleBinaryMessage(rawBytes: ByteArray) {
        val outer = runCatching { WireProtocol.decodeBinaryFrame(rawBytes) }.getOrNull() ?: return
        val mediaFrame = if (outer.frameType == WireProtocol.FrameType.E2EE_WRAPPED) {
            val key = sessionCipherKey ?: return
            runCatching { E2eeCrypto.decryptFrame(key, outer) }.getOrNull() ?: return
        } else {
            outer
        }
        _mediaFrames.tryEmit(mediaFrame)
    }

    private fun attemptFailoverOrError(target: HostConnectionTarget, reason: String) {
        if (manuallyDisconnected) return
        failoverAttempt++
        val canUseRelay = TierCapabilities.isAllowed(activeTier, GatedFeature.CLOUD_RELAY_4G_5G) &&
            (!target.relayWsUrl.isNullOrBlank() || !target.cloudApiBaseUrl.isNullOrBlank())

        if (canUseRelay && failoverAttempt <= 3) {
            _connectionState.value = ConnectionState.Reconnecting(
                path = TransportPath.RELAY,
                attempt = failoverAttempt,
                reason = "Failing over to E2EE Cloud Relay ($reason)",
            )
            scope.launch {
                delay((failoverAttempt * 600L).coerceAtMost(2500L))
                if (!manuallyDisconnected) {
                    connectOverRelay(target)
                }
            }
        } else if (!target.lanBaseHttpUrl.isNullOrBlank() && failoverAttempt <= 2) {
            _connectionState.value = ConnectionState.Reconnecting(
                path = TransportPath.LAN,
                attempt = failoverAttempt,
                reason = "Reconnecting LAN ($reason)",
            )
            scope.launch {
                delay((failoverAttempt * 700L).coerceAtMost(2500L))
                if (!manuallyDisconnected) {
                    connectOverLan(target)
                }
            }
        } else {
            _connectionState.value = ConnectionState.Error(reason)
        }
    }

    private fun handleRevoked(reason: String) {
        manuallyDisconnected = true
        closeActiveSocketSilently()
        sessionCipherKey = null
        _connectionState.value = ConnectionState.Revoked(reason)
    }

    private fun startHeartbeatLoop() {
        pingJob?.cancel()
        pingJob = scope.launch {
            while (isActive && !manuallyDisconnected) {
                delay(5_000L)
                sendTextFrame(PingFrame(tsMs = System.currentTimeMillis()))
            }
        }
    }

    fun sendInput(event: InputEventDto) {
        val frame = InputFrame(seq = inputSeq.incrementAndGet(), event = event)
        sendTextFrame(frame)
    }

    fun sendControl(control: ControlFrame) {
        sendTextFrame(control)
    }

    private fun sendTextFrame(frame: WsTextFrame) {
        activeWebSocket?.send(WireProtocol.encodeTextFrame(frame))
    }

    fun disconnect() {
        manuallyDisconnected = true
        pingJob?.cancel()
        closeActiveSocketSilently()
        sessionCipherKey = null
        _connectionState.value = ConnectionState.Idle
    }

    private fun closeActiveSocketSilently() {
        val ws = activeWebSocket
        activeWebSocket = null
        ws?.close(1000, "Client disconnect")
    }

    // --- REST API Calls ---

    suspend fun redeemPairingInvite(
        lanBaseHttpUrl: String,
        inviteId: String,
        nonce: String,
        deviceName: String,
        ed25519PublicKeyB64: String,
    ): Result<PairingRedeemResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = PairingRedeemRequest(
                inviteId = inviteId,
                nonce = nonce,
                deviceName = deviceName,
                pubkeyEd25519 = ed25519PublicKeyB64,
            )
            val body = WireProtocol.json.encodeToString(PairingRedeemRequest.serializer(), payload)
                .toRequestBody(jsonMediaType)
            val req = Request.Builder()
                .url("${lanBaseHttpUrl.trimEnd('/')}${WireProtocol.PATH_PAIRING_REDEEM}")
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (resp.code == 403) throw DeviceRevokedException("Pairing rejected (HTTP 403)")
                if (!resp.isSuccessful) throw IOException("Pairing failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty pairing response")
                WireProtocol.json.decodeFromString(PairingRedeemResponse.serializer(), raw)
            }
        }
    }

    suspend fun fetchDisplays(
        lanBaseHttpUrl: String,
        peerTicket: String,
    ): Result<DisplaysResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder()
                .url("${lanBaseHttpUrl.trimEnd('/')}${WireProtocol.PATH_LOCAL_DISPLAYS}")
                .header(WireProtocol.HEADER_PEER_TICKET, peerTicket)
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (resp.code == 403) throw DeviceRevokedException("Device revoked (HTTP 403)")
                if (!resp.isSuccessful) throw IOException("Displays query failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty displays response")
                val parsed = WireProtocol.json.decodeFromString(DisplaysResponse.serializer(), raw)
                _displays.value = parsed.displays
                parsed
            }
        }
    }

    suspend fun setVirtualDisplay(
        lanBaseHttpUrl: String,
        peerTicket: String,
        request: VirtualDisplayRequest,
    ): Result<VirtualDisplayResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(VirtualDisplayRequest.serializer(), request)
                .toRequestBody(jsonMediaType)
            val req = Request.Builder()
                .url("${lanBaseHttpUrl.trimEnd('/')}${WireProtocol.PATH_LOCAL_VIRTUAL_DISPLAY}")
                .header(WireProtocol.HEADER_PEER_TICKET, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (resp.code == 403) throw DeviceRevokedException("Device revoked (HTTP 403)")
                if (!resp.isSuccessful) throw IOException("Virtual display update failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty virtual display response")
                WireProtocol.json.decodeFromString(VirtualDisplayResponse.serializer(), raw)
            }
        }
    }

    suspend fun setPrivacyCurtain(
        lanBaseHttpUrl: String,
        peerTicket: String,
        enabled: Boolean,
    ): Result<PrivacyCurtainResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(
                PrivacyCurtainRequest.serializer(),
                PrivacyCurtainRequest(enabled = enabled),
            ).toRequestBody(jsonMediaType)
            val req = Request.Builder()
                .url("${lanBaseHttpUrl.trimEnd('/')}${WireProtocol.PATH_LOCAL_PRIVACY_CURTAIN}")
                .header(WireProtocol.HEADER_PEER_TICKET, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (resp.code == 403) throw DeviceRevokedException("Device revoked (HTTP 403)")
                if (!resp.isSuccessful) throw IOException("Privacy curtain toggle failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty privacy curtain response")
                WireProtocol.json.decodeFromString(PrivacyCurtainResponse.serializer(), raw)
            }
        }
    }

    suspend fun revokeLocalDevice(
        lanBaseHttpUrl: String,
        peerTicket: String,
        targetDeviceId: String,
    ): Result<Boolean> = withContext(Dispatchers.IO) {
        runCatching {
            val req = Request.Builder()
                .url("${lanBaseHttpUrl.trimEnd('/')}${WireProtocol.PATH_LOCAL_DEVICES}/$targetDeviceId")
                .header(WireProtocol.HEADER_PEER_TICKET, peerTicket)
                .delete()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                resp.isSuccessful
            }
        }
    }

    suspend fun requestRelaySession(
        cloudApiBaseUrl: String,
        bearerJwt: String,
        hostId: String,
        preferredRegion: String = "sin",
    ): Result<RelaySessionResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(
                RelaySessionRequest.serializer(),
                RelaySessionRequest(
                    hostId = hostId,
                    clientDeviceId = deviceId,
                    preferredRegion = preferredRegion,
                ),
            ).toRequestBody(jsonMediaType)
            val req = Request.Builder()
                .url("${cloudApiBaseUrl.trimEnd('/')}${WireProtocol.PATH_API_RELAY_SESSIONS}")
                .header("Authorization", "Bearer $bearerJwt")
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (resp.code == 403) throw DeviceRevokedException("Device revoked on cloud control plane (HTTP 403)")
                if (!resp.isSuccessful) throw IOException("Relay session error: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty relay session response")
                WireProtocol.json.decodeFromString(RelaySessionResponse.serializer(), raw)
            }
        }
    }

    private fun httpToWsUrl(url: String): String = when {
        url.startsWith("https://", ignoreCase = true) -> "wss://" + url.substring(8)
        url.startsWith("http://", ignoreCase = true) -> "ws://" + url.substring(7)
        url.startsWith("ws://", ignoreCase = true) || url.startsWith("wss://", ignoreCase = true) -> url
        else -> "ws://$url"
    }
}

class DeviceRevokedException(message: String) : IOException(message)

/**
 * NSD / mDNS Local Network discovery helper browsing `_tetherpane._tcp.` on Android Wi-Fi/LAN.
 */
class LanDiscoveryManager(context: Context) {
    companion object {
        const val SERVICE_TYPE = "_tetherpane._tcp."
    }

    private val nsdManager = context.applicationContext.getSystemService(Context.NSD_SERVICE) as? NsdManager
    private val _discoveredHosts = MutableStateFlow<List<DiscoveredLanHost>>(emptyList())
    val discoveredHosts: StateFlow<List<DiscoveredLanHost>> = _discoveredHosts.asStateFlow()

    private val _isScanning = MutableStateFlow(false)
    val isScanning: StateFlow<Boolean> = _isScanning.asStateFlow()

    private var discoveryListener: NsdManager.DiscoveryListener? = null

    fun startDiscovery() {
        val manager = nsdManager ?: return
        if (discoveryListener != null) return

        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) {
                _isScanning.value = true
            }

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                if (!serviceInfo.serviceType.contains("_tetherpane")) return
                resolveService(manager, serviceInfo)
            }

            override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                _discoveredHosts.value = _discoveredHosts.value.filterNot {
                    it.serviceName == serviceInfo.serviceName
                }
            }

            override fun onDiscoveryStopped(serviceType: String) {
                _isScanning.value = false
            }

            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                _isScanning.value = false
                stopDiscovery()
            }

            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {
                _isScanning.value = false
            }
        }

        discoveryListener = listener
        runCatching {
            manager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        }.onFailure {
            discoveryListener = null
            _isScanning.value = false
        }
    }

    @Suppress("DEPRECATION")
    private fun resolveService(manager: NsdManager, info: NsdServiceInfo) {
        runCatching {
            manager.resolveService(
                info,
                object : NsdManager.ResolveListener {
                    override fun onResolveFailed(serviceInfo: NsdServiceInfo, errorCode: Int) = Unit

                    override fun onServiceResolved(serviceInfo: NsdServiceInfo) {
                        val hostAddr = serviceInfo.host?.hostAddress ?: return
                        val port = serviceInfo.port
                        val entry = DiscoveredLanHost(
                            serviceName = serviceInfo.serviceName,
                            hostAddress = hostAddr,
                            port = port,
                            baseHttpUrl = "http://$hostAddr:$port",
                            wsUrl = "ws://$hostAddr:$port${WireProtocol.PATH_LOCAL_STREAM_WS}",
                        )
                        val existing = _discoveredHosts.value.filterNot { it.serviceName == entry.serviceName }
                        _discoveredHosts.value = existing + entry
                    }
                },
            )
        }
    }

    fun stopDiscovery() {
        val manager = nsdManager ?: return
        val listener = discoveryListener ?: return
        discoveryListener = null
        _isScanning.value = false
        runCatching { manager.stopServiceDiscovery(listener) }
    }
}
