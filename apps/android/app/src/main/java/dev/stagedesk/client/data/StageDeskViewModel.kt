package dev.stagedesk.client.data

import android.app.Activity
import android.app.Application
import android.os.Build
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.stagedesk.client.core.AudioTrackPlayer
import dev.stagedesk.client.core.BillingManager
import dev.stagedesk.client.core.BillingUiState
import dev.stagedesk.client.core.ConnectionState
import dev.stagedesk.client.core.ControlFrame
import dev.stagedesk.client.core.DiscoveredLanHost
import dev.stagedesk.client.core.DisplayDescriptorDto
import dev.stagedesk.client.core.E2eeCrypto
import dev.stagedesk.client.core.GatedFeature
import dev.stagedesk.client.core.GestureController
import dev.stagedesk.client.core.HostConnectionTarget
import dev.stagedesk.client.core.InputEventDto
import dev.stagedesk.client.core.InputMode
import dev.stagedesk.client.core.LanDiscoveryManager
import dev.stagedesk.client.core.MediaCodecVideoDecoder
import dev.stagedesk.client.core.QrPairingPayload
import dev.stagedesk.client.core.RemoteTransportClient
import dev.stagedesk.client.core.StreamQualityConfig
import dev.stagedesk.client.core.SubscriptionTier
import dev.stagedesk.client.core.TierCapabilities
import dev.stagedesk.client.core.VirtualDisplayRequest
import dev.stagedesk.client.core.WireProtocol
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.UUID

data class CloudHostEntry(
    val hostId: String,
    val name: String,
    val relayOnline: Boolean,
    val lanBaseHttpUrl: String? = null,
    val relayWsUrl: String? = null,
    val relayTicket: String? = null,
    val peerTicket: String? = null,
    val monitorsCount: Int = 1,
    val deviceLockActive: Boolean = false,
)

data class AccountProfileState(
    val signedIn: Boolean = false,
    val email: String? = null,
    val displayName: String = "Local-Only Mode",
    val tier: SubscriptionTier = SubscriptionTier.FREE,
    val cloudApiBaseUrl: String = "https://stagedesk.app",
    val authToken: String? = null,
)

data class StreamControlsState(
    val inputMode: InputMode = InputMode.DIRECT_TOUCH,
    val quality: StreamQualityConfig = StreamQualityConfig(),
    val trackpadSensitivity: Float = 1.35f,
    val privacyCurtainEnabled: Boolean = false,
    val audioEnabled: Boolean = true,
    val activeDisplayId: String? = null,
    val virtualDisplayEnabled: Boolean = false,
    val virtualDisplayMode: String = "extend",
    val vddReady: Boolean = true,
    val displaysLoading: Boolean = false,
    val displaysError: String? = null,
    val tierGatePrompt: SubscriptionTier? = null,
)

data class PairedHostRecord(
    val hostId: String,
    val hostName: String,
    val lanBaseHttpUrl: String,
    val peerTicket: String,
    val hostPubkey: String,
    val deviceLockEnforced: Boolean = false,
)

class StageDeskViewModel(application: Application) : AndroidViewModel(application) {
    private val deviceIdentity = E2eeCrypto.generateEd25519Identity()
    val deviceId: String = "android-${UUID.randomUUID().toString().take(8)}"
    val deviceName: String = "${Build.MANUFACTURER} ${Build.MODEL}".trim()
    val deviceKeyFingerprintShort: String = E2eeCrypto.formatShortFingerprint(deviceIdentity.publicKey)
    val deviceKeyFingerprintFull: String = E2eeCrypto.computeFingerprint(deviceIdentity.publicKey)

    val transportClient = RemoteTransportClient(deviceId = deviceId)
    val lanDiscovery = LanDiscoveryManager(application)
    val videoDecoder = MediaCodecVideoDecoder()
    val audioPlayer = AudioTrackPlayer()
    val gestureController = GestureController()
    val billingManager = BillingManager(
        context = application,
        authTokenProvider = { _account.value.authToken },
    )

    val connectionState: StateFlow<ConnectionState> = transportClient.connectionState
    val discoveredLanHosts: StateFlow<List<DiscoveredLanHost>> = lanDiscovery.discoveredHosts
    val isScanningLan: StateFlow<Boolean> = lanDiscovery.isScanning
    val displays: StateFlow<List<DisplayDescriptorDto>> = transportClient.displays
    val lastRttMs: StateFlow<Long?> = transportClient.lastRttMs
    val billingState: StateFlow<BillingUiState> = billingManager.state

    private val _onboardingCompleted = MutableStateFlow(false)
    val onboardingCompleted: StateFlow<Boolean> = _onboardingCompleted.asStateFlow()

    private val _account = MutableStateFlow(AccountProfileState())
    val account: StateFlow<AccountProfileState> = _account.asStateFlow()

    private val _pairedHosts = MutableStateFlow<List<PairedHostRecord>>(emptyList())
    val pairedHosts: StateFlow<List<PairedHostRecord>> = _pairedHosts.asStateFlow()

    private val _cloudHosts = MutableStateFlow<List<CloudHostEntry>>(emptyList())
    val cloudHosts: StateFlow<List<CloudHostEntry>> = _cloudHosts.asStateFlow()

    private val _streamControls = MutableStateFlow(StreamControlsState())
    val streamControls: StateFlow<StreamControlsState> = _streamControls.asStateFlow()

    private val _pairingStatus = MutableStateFlow<String?>(null)
    val pairingStatus: StateFlow<String?> = _pairingStatus.asStateFlow()

    private val _pairingError = MutableStateFlow<String?>(null)
    val pairingError: StateFlow<String?> = _pairingError.asStateFlow()

    private var activeTarget: HostConnectionTarget? = null

    init {
        viewModelScope.launch {
            transportClient.mediaFrames.collect { frame ->
                when (frame.frameType) {
                    WireProtocol.FrameType.VIDEO_KEY,
                    WireProtocol.FrameType.VIDEO_DELTA -> videoDecoder.queueFrame(frame)
                    WireProtocol.FrameType.AUDIO -> audioPlayer.enqueueAudioFrame(frame)
                    WireProtocol.FrameType.E2EE_WRAPPED -> Unit
                }
            }
        }
        viewModelScope.launch {
            transportClient.connectionState.collect { state ->
                if (state is ConnectionState.Connected) {
                    videoDecoder.reconfigure(
                        codecName = state.negotiated.codec,
                        width = state.negotiated.w,
                        height = state.negotiated.h,
                    )
                    if (_streamControls.value.audioEnabled) {
                        audioPlayer.start()
                    }
                    refreshDisplays()
                }
            }
        }
        viewModelScope.launch {
            billingManager.state.collect { billing ->
                if (billing.activeTier.rank > _account.value.tier.rank) {
                    _account.update { it.copy(tier = billing.activeTier) }
                    gestureController.tier = billing.activeTier
                }
            }
        }
    }

    fun completeOnboarding() {
        _onboardingCompleted.value = true
    }

    fun startLanDiscovery() {
        lanDiscovery.startDiscovery()
    }

    fun stopLanDiscovery() {
        lanDiscovery.stopDiscovery()
    }

    fun clearPairingMessages() {
        _pairingStatus.value = null
        _pairingError.value = null
    }

    fun redeemQrPayload(rawQrText: String, onPaired: (HostConnectionTarget) -> Unit) {
        viewModelScope.launch {
            _pairingError.value = null
            _pairingStatus.value = "Redeeming QR invite..."
            val parsed = runCatching {
                WireProtocol.json.decodeFromString(QrPairingPayload.serializer(), rawQrText)
            }.getOrNull()

            if (parsed == null) {
                _pairingStatus.value = null
                _pairingError.value = "Invalid StageDesk QR code format."
                return@launch
            }

            val result = transportClient.redeemPairingInvite(
                lanBaseHttpUrl = parsed.hostUrl,
                inviteId = parsed.inviteId,
                nonce = parsed.nonce,
                deviceName = deviceName,
                ed25519PublicKeyB64 = deviceIdentity.publicKeyBase64,
            )

            result.onSuccess { resp ->
                val resolvedName = resp.hostName ?: parsed.hostName ?: "Windows Host"
                val record = PairedHostRecord(
                    hostId = resp.hostId,
                    hostName = resolvedName,
                    lanBaseHttpUrl = parsed.hostUrl,
                    peerTicket = resp.sessionToken,
                    hostPubkey = resp.hostPubkey,
                )
                _pairedHosts.update { list -> list.filterNot { it.hostId == record.hostId } + record }
                _pairingStatus.value = "Paired with $resolvedName"
                val target = HostConnectionTarget(
                    hostId = record.hostId,
                    hostName = record.hostName,
                    lanBaseHttpUrl = record.lanBaseHttpUrl,
                    peerTicket = record.peerTicket,
                )
                onPaired(target)
            }.onFailure { err ->
                _pairingStatus.value = null
                _pairingError.value = err.message ?: "Failed to pair over LAN"
            }
        }
    }

    fun connectManualLan(
        ipAddress: String,
        port: Int,
        peerTicket: String,
        hostName: String = "Manual LAN Host",
    ): HostConnectionTarget {
        val cleanIp = ipAddress.trim().removePrefix("http://").removePrefix("https://")
        val baseUrl = "http://$cleanIp:$port"
        val target = HostConnectionTarget(
            hostId = "lan-$cleanIp-$port",
            hostName = hostName.ifBlank { cleanIp },
            lanBaseHttpUrl = baseUrl,
            peerTicket = peerTicket.trim(),
        )
        connectToHost(target, preferRelay = false)
        return target
    }

    fun connectDiscoveredLanHost(host: DiscoveredLanHost): HostConnectionTarget {
        val existing = _pairedHosts.value.firstOrNull { it.lanBaseHttpUrl == host.baseHttpUrl }
        val target = HostConnectionTarget(
            hostId = existing?.hostId ?: host.serviceName,
            hostName = existing?.hostName ?: host.serviceName,
            lanBaseHttpUrl = host.baseHttpUrl,
            peerTicket = existing?.peerTicket.orEmpty(),
        )
        connectToHost(target, preferRelay = false)
        return target
    }

    fun connectCloudHost(entry: CloudHostEntry): Boolean {
        val currentTier = _account.value.tier
        if (!TierCapabilities.isAllowed(currentTier, GatedFeature.CLOUD_RELAY_4G_5G) &&
            entry.lanBaseHttpUrl.isNullOrBlank()
        ) {
            _streamControls.update { it.copy(tierGatePrompt = SubscriptionTier.PRO) }
            return false
        }
        val target = HostConnectionTarget(
            hostId = entry.hostId,
            hostName = entry.name,
            lanBaseHttpUrl = entry.lanBaseHttpUrl,
            peerTicket = entry.peerTicket,
            relayWsUrl = entry.relayWsUrl,
            relayTicket = entry.relayTicket,
            cloudApiBaseUrl = _account.value.cloudApiBaseUrl,
            cloudAuthToken = _account.value.authToken,
        )
        connectToHost(target, preferRelay = entry.lanBaseHttpUrl.isNullOrBlank())
        return true
    }

    fun connectToHost(target: HostConnectionTarget, preferRelay: Boolean = false) {
        activeTarget = target
        val tier = _account.value.tier
        gestureController.tier = tier
        transportClient.connect(target = target, tier = tier, preferRelay = preferRelay)
    }

    fun disconnectStream() {
        audioPlayer.stopAndRelease()
        transportClient.disconnect()
    }

    fun sendInputEvent(event: InputEventDto) {
        transportClient.sendInput(event)
    }

    fun sendTextInput(text: String) {
        if (text.isNotEmpty()) {
            transportClient.sendInput(InputEventDto.text(text))
        }
    }

    fun sendShortcutKey(keyName: String, modifiers: List<String> = emptyList()) {
        transportClient.sendInput(InputEventDto.key(key = keyName, action = "down", modifiers = modifiers))
        transportClient.sendInput(InputEventDto.key(key = keyName, action = "up", modifiers = modifiers))
    }

    fun setInputMode(mode: InputMode) {
        val tier = _account.value.tier
        if (mode == InputMode.STYLUS && !TierCapabilities.isAllowed(tier, GatedFeature.STYLUS_PRESSURE_TILT)) {
            _streamControls.update { it.copy(tierGatePrompt = SubscriptionTier.ULTRA) }
            return
        }
        gestureController.mode = mode
        _streamControls.update { it.copy(inputMode = mode, tierGatePrompt = null) }
    }

    fun setTrackpadSensitivity(sensitivity: Float) {
        val clamped = sensitivity.coerceIn(0.5f, 3.0f)
        gestureController.trackpadSensitivity = clamped
        _streamControls.update { it.copy(trackpadSensitivity = clamped) }
    }

    fun updateQuality(requested: StreamQualityConfig) {
        val tier = _account.value.tier
        val requiredTier = requiredTierForQuality(requested)
        if (tier.rank < requiredTier.rank) {
            _streamControls.update { it.copy(tierGatePrompt = requiredTier) }
            return
        }
        val clamped = TierCapabilities.clampQuality(tier, requested)
        _streamControls.update { it.copy(quality = clamped, tierGatePrompt = null) }
        transportClient.sendControl(
            ControlFrame(
                action = ControlFrame.ACTION_REQUEST_IDR,
                width = clamped.width,
                height = clamped.height,
                refreshHz = clamped.fps,
                codec = clamped.codec,
                chroma444 = clamped.chroma444,
                bitrateKbps = clamped.bitrateKbps,
            ),
        )
    }

    private fun requiredTierForQuality(config: StreamQualityConfig): SubscriptionTier {
        if (config.chroma444 || config.fps > 60) return SubscriptionTier.ULTRA
        if (config.width > 2560 || config.height > 1440) return SubscriptionTier.PREMIUM
        if (config.width > 1920 || config.height > 1080 || config.fps > 30) return SubscriptionTier.PRO
        return SubscriptionTier.FREE
    }

    fun togglePrivacyCurtain() {
        val next = !_streamControls.value.privacyCurtainEnabled
        _streamControls.update { it.copy(privacyCurtainEnabled = next) }
        transportClient.sendControl(ControlFrame(action = ControlFrame.ACTION_TOGGLE_PRIVACY, enabled = next))

        val target = activeTarget
        if (target?.lanBaseHttpUrl != null && !target.peerTicket.isNullOrBlank()) {
            viewModelScope.launch {
                transportClient.setPrivacyCurtain(target.lanBaseHttpUrl, target.peerTicket, next)
            }
        }
    }

    fun toggleAudio() {
        val next = !_streamControls.value.audioEnabled
        _streamControls.update { it.copy(audioEnabled = next) }
        if (next) {
            audioPlayer.start()
            audioPlayer.setMuted(false)
        } else {
            audioPlayer.setMuted(true)
        }
        transportClient.sendControl(ControlFrame(action = ControlFrame.ACTION_TOGGLE_AUDIO, enabled = next))
    }

    fun refreshDisplays() {
        val target = activeTarget ?: return
        val baseUrl = target.lanBaseHttpUrl ?: return
        val ticket = target.peerTicket ?: return
        viewModelScope.launch {
            _streamControls.update { it.copy(displaysLoading = true, displaysError = null) }
            val result = transportClient.fetchDisplays(baseUrl, ticket)
            result.onSuccess { resp ->
                val activeId = resp.displays.firstOrNull { it.isActive }?.id
                    ?: resp.displays.firstOrNull()?.id
                val virtualActive = resp.displays.any { it.isVirtual && it.isActive }
                _streamControls.update {
                    it.copy(
                        displaysLoading = false,
                        vddReady = resp.vddReady,
                        activeDisplayId = activeId,
                        virtualDisplayEnabled = virtualActive,
                    )
                }
            }.onFailure { err ->
                _streamControls.update {
                    it.copy(
                        displaysLoading = false,
                        displaysError = err.message ?: "Unable to fetch displays",
                    )
                }
            }
        }
    }

    fun selectDisplay(displayId: String) {
        _streamControls.update { it.copy(activeDisplayId = displayId) }
        transportClient.sendControl(
            ControlFrame(action = ControlFrame.ACTION_SWITCH_MONITOR, displayId = displayId),
        )
    }

    fun toggleVirtualDisplay(
        enabled: Boolean,
        width: Int = 1920,
        height: Int = 1080,
        refreshHz: Int = 60,
        dpiScale: Int = 125,
        mode: String = "extend",
    ) {
        val clamped = TierCapabilities.clampQuality(
            _account.value.tier,
            StreamQualityConfig(width = width, height = height, fps = refreshHz),
        )
        _streamControls.update {
            it.copy(
                virtualDisplayEnabled = enabled,
                virtualDisplayMode = mode,
                displaysLoading = true,
                displaysError = null,
            )
        }
        transportClient.sendControl(
            ControlFrame(
                action = ControlFrame.ACTION_VIRTUAL_DISPLAY,
                enabled = enabled,
                width = clamped.width,
                height = clamped.height,
                refreshHz = clamped.fps,
                dpiScale = dpiScale,
            ),
        )

        val target = activeTarget
        if (target?.lanBaseHttpUrl != null && !target.peerTicket.isNullOrBlank()) {
            viewModelScope.launch {
                val res = transportClient.setVirtualDisplay(
                    lanBaseHttpUrl = target.lanBaseHttpUrl,
                    peerTicket = target.peerTicket,
                    request = VirtualDisplayRequest(
                        enabled = enabled,
                        width = clamped.width,
                        height = clamped.height,
                        refreshHz = clamped.fps,
                        dpiScale = dpiScale,
                        mode = mode,
                    ),
                )
                res.onSuccess {
                    refreshDisplays()
                }.onFailure { err ->
                    _streamControls.update {
                        it.copy(
                            displaysLoading = false,
                            displaysError = err.message ?: "Virtual display command failed",
                        )
                    }
                }
            }
        } else {
            _streamControls.update { it.copy(displaysLoading = false) }
        }
    }

    fun revokePairedHost(record: PairedHostRecord) {
        viewModelScope.launch {
            transportClient.revokeLocalDevice(record.lanBaseHttpUrl, record.peerTicket, deviceId)
            _pairedHosts.update { list -> list.filterNot { it.hostId == record.hostId } }
        }
    }

    fun dismissTierGatePrompt() {
        _streamControls.update { it.copy(tierGatePrompt = null) }
    }

    fun reportTierGate(requiredTier: SubscriptionTier) {
        _streamControls.update { it.copy(tierGatePrompt = requiredTier) }
    }

    fun startBilling() {
        billingManager.startConnection()
    }

    fun launchPlayPurchase(activity: Activity, productId: String) {
        billingManager.launchSubscriptionPurchase(activity, productId)
    }

    fun signOut() {
        disconnectStream()
        _account.value = AccountProfileState()
        _cloudHosts.value = emptyList()
        gestureController.tier = SubscriptionTier.FREE
    }

    override fun onCleared() {
        super.onCleared()
        lanDiscovery.stopDiscovery()
        transportClient.disconnect()
        videoDecoder.release()
        audioPlayer.stopAndRelease()
        billingManager.endConnection()
    }
}
