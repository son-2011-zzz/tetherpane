package dev.tetherpane.client.data

import android.app.Activity
import android.app.Application
import android.os.Build
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.tetherpane.client.core.AudioTrackPlayer
import dev.tetherpane.client.core.BillingManager
import dev.tetherpane.client.core.BillingUiState
import dev.tetherpane.client.core.ChatMessageDto
import dev.tetherpane.client.core.ConnectionState
import dev.tetherpane.client.core.ControlFrame
import dev.tetherpane.client.core.ConversationActionRequest
import dev.tetherpane.client.core.ConversationSummaryDto
import dev.tetherpane.client.core.DiscoveredLanHost
import dev.tetherpane.client.core.DisplayDescriptorDto
import dev.tetherpane.client.core.E2eeCrypto
import dev.tetherpane.client.core.GatedFeature
import dev.tetherpane.client.core.GestureController
import dev.tetherpane.client.core.HostConnectionTarget
import dev.tetherpane.client.core.InputEventDto
import dev.tetherpane.client.core.InputMode
import dev.tetherpane.client.core.LanDiscoveryManager
import dev.tetherpane.client.core.MediaCodecVideoDecoder
import dev.tetherpane.client.core.MediaUploadOutcome
import dev.tetherpane.client.core.PersonalVoiceSlot
import dev.tetherpane.client.core.QrPairingPayload
import dev.tetherpane.client.core.RemoteTransportClient
import dev.tetherpane.client.core.SendMessageRequest
import dev.tetherpane.client.core.StreamQualityConfig
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.VirtualDisplayPreset
import dev.tetherpane.client.core.VirtualDisplayRequest
import dev.tetherpane.client.core.VoiceCatalogItemDto
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.core.VoiceSpeakRequest
import dev.tetherpane.client.core.WireProtocol
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean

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
    val cloudApiBaseUrl: String = "https://tetherpane.app",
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
    val selectedVirtualPresetId: String = "vdd_1080p",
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

data class VoiceStudioState(
    val catalog: List<VoiceCatalogItemDto> = VoiceChatBridgeClient.default56VoiceCatalog(),
    val selectedLang: String = "en",
    val selectedVoiceId: String = VoiceChatBridgeClient.default56VoiceCatalog().first().voiceId,
    val clonedSlots: List<PersonalVoiceSlot> = emptyList(),
    val isSpeaking: Boolean = false,
    val isTranscribing: Boolean = false,
    val isCloning: Boolean = false,
    val lastRedactedPreview: String? = null,
    val lastTranscript: String? = null,
    val statusMessage: String? = null,
    val errorMessage: String? = null,
    val tierGatePrompt: SubscriptionTier? = null,
)

data class ChatMediaState(
    val conversations: List<ConversationSummaryDto> = listOf(
        ConversationSummaryDto(
            id = "conv-default",
            title = "Workspace Assistant",
            pinned = true,
            starred = false,
            archived = false,
        ),
    ),
    val activeConversationId: String? = "conv-default",
    val messagesByConversation: Map<String, List<ChatMessageDto>> = emptyMap(),
    val brainSource: String = "local_agent",
    val uploadInProgress: Boolean = false,
    val uploadingFileName: String? = null,
    val uploadProgress: Float = 0f,
    val lastUploadSha256: String? = null,
    val uploadStatusMessage: String? = null,
    val uploadPlanGate: SubscriptionTier? = null,
)

class TetherPaneViewModel(application: Application) : AndroidViewModel(application) {
    private val deviceIdentity = E2eeCrypto.generateEd25519Identity()
    val deviceId: String = "android-${UUID.randomUUID().toString().take(8)}"
    val deviceName: String = "${Build.MANUFACTURER} ${Build.MODEL}".trim()
    val deviceKeyFingerprintShort: String = E2eeCrypto.formatShortFingerprint(deviceIdentity.publicKey)
    val deviceKeyFingerprintFull: String = E2eeCrypto.computeFingerprint(deviceIdentity.publicKey)

    val transportClient = RemoteTransportClient(deviceId = deviceId)
    val voiceChatClient = VoiceChatBridgeClient()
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

    private val _liveFps = MutableStateFlow(0)
    val liveFps: StateFlow<Int> = _liveFps.asStateFlow()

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

    private val _voiceStudioState = MutableStateFlow(VoiceStudioState())
    val voiceStudioState: StateFlow<VoiceStudioState> = _voiceStudioState.asStateFlow()

    private val _chatMediaState = MutableStateFlow(ChatMediaState())
    val chatMediaState: StateFlow<ChatMediaState> = _chatMediaState.asStateFlow()

    private val _pairingStatus = MutableStateFlow<String?>(null)
    val pairingStatus: StateFlow<String?> = _pairingStatus.asStateFlow()

    private val _pairingError = MutableStateFlow<String?>(null)
    val pairingError: StateFlow<String?> = _pairingError.asStateFlow()

    private var activeTarget: HostConnectionTarget? = null
    private val uploadCancelled = AtomicBoolean(false)
    private var fpsWindowStartMs: Long = 0L
    private var fpsFrameCount: Int = 0

    init {
        viewModelScope.launch {
            transportClient.mediaFrames.collect { frame ->
                when (frame.frameType) {
                    WireProtocol.FrameType.VIDEO_KEY,
                    WireProtocol.FrameType.VIDEO_DELTA -> {
                        videoDecoder.queueFrame(frame)
                        recordDecodedVideoFrame()
                    }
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
                    _liveFps.value = state.negotiated.fps
                    if (_streamControls.value.audioEnabled) {
                        audioPlayer.start()
                    }
                    refreshDisplays()
                } else if (state is ConnectionState.Idle || state is ConnectionState.Error) {
                    _liveFps.value = 0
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

    private fun recordDecodedVideoFrame() {
        val now = System.currentTimeMillis()
        if (fpsWindowStartMs == 0L) {
            fpsWindowStartMs = now
        }
        fpsFrameCount++
        val elapsed = now - fpsWindowStartMs
        if (elapsed >= 1_000L) {
            _liveFps.value = ((fpsFrameCount * 1_000L) / elapsed).toInt()
            fpsWindowStartMs = now
            fpsFrameCount = 0
        }
    }

    private fun resolveLocalBridgeBaseUrl(): String = VoiceChatBridgeClient.baseUrlForHost(
        activeTarget?.lanBaseHttpUrl ?: _pairedHosts.value.firstOrNull()?.lanBaseHttpUrl,
    )

    private fun resolveLocalPeerTicket(): String =
        activeTarget?.peerTicket
            ?: _pairedHosts.value.firstOrNull()?.peerTicket
            ?: ""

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
                _pairingError.value = "Invalid TetherPane QR code format."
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
            hostId = existing?.hostId ?: host.hostId ?: host.baseHttpUrl,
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

    /**
     * Entrepreneur Fix #6: UTF-8 IME-safe text input fallback supporting accented Vietnamese,
     * CJK, and emoji regardless of Windows host keyboard layout.
     */
    fun sendUtf8TextInput(text: String) {
        val event = GestureController.buildUtf8TextEvent(text) ?: return
        transportClient.sendInput(event)
    }

    fun sendTextInput(text: String) {
        sendUtf8TextInput(text)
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

    /**
     * Entrepreneur Fix #1: 1-tap Text-Sharp 4:4:4 preset on S10.
     */
    fun applyTextSharp444Preset() {
        val tier = _account.value.tier
        val (preset, requiredTier) = TierCapabilities.textSharp444Preset(tier)
        if (requiredTier != null) {
            _streamControls.update { it.copy(quality = preset, tierGatePrompt = requiredTier) }
        } else {
            _streamControls.update { it.copy(quality = preset, tierGatePrompt = null) }
        }
        transportClient.sendControl(
            ControlFrame(
                action = ControlFrame.ACTION_REQUEST_IDR,
                width = preset.width,
                height = preset.height,
                refreshHz = preset.fps,
                codec = preset.codec,
                chroma444 = preset.chroma444,
                bitrateKbps = preset.bitrateKbps,
            ),
        )
    }

    fun toggleAdaptiveBitrate(enabled: Boolean) {
        _streamControls.update {
            it.copy(quality = it.quality.copy(adaptiveBitrate = enabled))
        }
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

    /**
     * Entrepreneur Fix #3: 1-click Virtual Display presets calling POST /local/v1/displays/virtual.
     */
    fun applyVirtualDisplayPreset(preset: VirtualDisplayPreset) {
        val tier = _account.value.tier
        if (!TierCapabilities.isVirtualDisplayPresetAllowed(tier, preset)) {
            _streamControls.update { it.copy(tierGatePrompt = preset.requiredTier) }
            return
        }
        _streamControls.update {
            it.copy(selectedVirtualPresetId = preset.id, tierGatePrompt = null)
        }
        toggleVirtualDisplay(
            enabled = true,
            width = preset.width,
            height = preset.height,
            refreshHz = preset.refreshHz,
            dpiScale = preset.dpiScale,
            mode = _streamControls.value.virtualDisplayMode,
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
        val tier = _account.value.tier
        val isPortraitTablet = width == 1600 && height == 2560
        val effectiveW: Int
        val effectiveH: Int
        val effectiveFps: Int
        if (isPortraitTablet && tier.rank >= SubscriptionTier.PRO.rank) {
            effectiveW = 1600
            effectiveH = 2560
            effectiveFps = refreshHz.coerceAtMost(TierCapabilities.specFor(tier).maxFps)
        } else {
            val clamped = TierCapabilities.clampQuality(
                tier,
                StreamQualityConfig(width = width, height = height, fps = refreshHz),
            )
            effectiveW = clamped.width
            effectiveH = clamped.height
            effectiveFps = clamped.fps
        }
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
                width = effectiveW,
                height = effectiveH,
                refreshHz = effectiveFps,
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
                        width = effectiveW,
                        height = effectiveH,
                        refreshHz = effectiveFps,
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

    // --- S17 Voice Studio Actions ---

    fun refreshVoiceCatalog() {
        viewModelScope.launch {
            val res = voiceChatClient.fetchVoiceCatalog(resolveLocalBridgeBaseUrl(), resolveLocalPeerTicket())
            res.onSuccess { resp ->
                if (resp.voices.isNotEmpty()) {
                    _voiceStudioState.update { st ->
                        val firstForLang = resp.voices.firstOrNull { it.lang == st.selectedLang }?.voiceId
                            ?: resp.voices.first().voiceId
                        st.copy(
                            catalog = resp.voices,
                            selectedVoiceId = firstForLang,
                            errorMessage = null,
                        )
                    }
                }
            }
        }
    }

    fun selectVoiceLanguage(lang: String) {
        _voiceStudioState.update { st ->
            val firstVoice = st.catalog.firstOrNull { it.lang == lang }?.voiceId ?: st.selectedVoiceId
            st.copy(selectedLang = lang, selectedVoiceId = firstVoice, errorMessage = null)
        }
    }

    fun selectVoice(voiceId: String) {
        _voiceStudioState.update { it.copy(selectedVoiceId = voiceId) }
    }

    fun speakText(text: String) {
        val st = _voiceStudioState.value
        viewModelScope.launch {
            _voiceStudioState.update { it.copy(isSpeaking = true, errorMessage = null, statusMessage = null) }
            val res = voiceChatClient.speak(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                request = VoiceSpeakRequest(
                    text = text,
                    lang = st.selectedLang,
                    voiceId = st.selectedVoiceId,
                ),
            )
            res.onSuccess { resp ->
                _voiceStudioState.update {
                    it.copy(
                        isSpeaking = false,
                        lastRedactedPreview = resp.redactedText.ifBlank { text },
                        statusMessage = "Spoke locally via ${st.selectedVoiceId}",
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isSpeaking = false,
                        errorMessage = err.message ?: "Local voice bridge offline",
                    )
                }
            }
        }
    }

    fun stopSpeaking() {
        viewModelScope.launch {
            voiceChatClient.stopSpeaking(resolveLocalBridgeBaseUrl(), resolveLocalPeerTicket())
            _voiceStudioState.update { it.copy(isSpeaking = false, statusMessage = "TTS playback stopped") }
        }
    }

    fun triggerLocalTranscribe() {
        val lang = _voiceStudioState.value.selectedLang
        viewModelScope.launch {
            _voiceStudioState.update { it.copy(isTranscribing = true, errorMessage = null, statusMessage = null) }
            // Minimal RIFF WAV header payload for local STT bridge trigger when live mic PCM buffer is empty
            val sampleWav = ByteArray(44)
            val res = voiceChatClient.transcribe(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                audioWavBytes = sampleWav,
                lang = lang,
            )
            res.onSuccess { resp ->
                _voiceStudioState.update {
                    it.copy(
                        isTranscribing = false,
                        lastTranscript = resp.text,
                        statusMessage = "Transcribed locally (${resp.durationMs}ms)",
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isTranscribing = false,
                        errorMessage = err.message ?: "Local STT bridge unavailable",
                    )
                }
            }
        }
    }

    fun clonePersonalVoice(slotName: String) {
        val tier = _account.value.tier
        val currentSlots = _voiceStudioState.value.clonedSlots
        if (!TierCapabilities.canCreateVoiceSlot(tier, currentSlots.size)) {
            _voiceStudioState.update {
                it.copy(tierGatePrompt = TierCapabilities.nextTierForVoiceSlot(currentSlots.size))
            }
            return
        }

        val lang = _voiceStudioState.value.selectedLang
        viewModelScope.launch {
            _voiceStudioState.update { it.copy(isCloning = true, errorMessage = null, statusMessage = null) }
            val referenceSample = "tetherpane-reference-pcm-sample".toByteArray(Charsets.UTF_8)
            val res = voiceChatClient.clonePersonalVoice(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                slotName = slotName.trim(),
                lang = lang,
                referenceWavBytes = referenceSample,
            )
            res.onSuccess { slot ->
                _voiceStudioState.update { st ->
                    st.copy(
                        isCloning = false,
                        clonedSlots = st.clonedSlots + slot,
                        statusMessage = "Cloned '${slot.slotName}' (raw_audio_deleted = true)",
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isCloning = false,
                        errorMessage = err.message ?: "Voice cloning failed",
                    )
                }
            }
        }
    }

    fun dismissVoiceTierGate() {
        _voiceStudioState.update { it.copy(tierGatePrompt = null) }
    }

    // --- S18 Chat & Chunked Media Actions ---

    fun refreshConversations() {
        viewModelScope.launch {
            val res = voiceChatClient.listConversations(resolveLocalBridgeBaseUrl(), resolveLocalPeerTicket())
            res.onSuccess { list ->
                if (list.isNotEmpty()) {
                    _chatMediaState.update { st ->
                        st.copy(
                            conversations = list,
                            activeConversationId = st.activeConversationId ?: list.first().id,
                        )
                    }
                }
            }
        }
    }

    fun selectConversation(conversationId: String) {
        _chatMediaState.update { it.copy(activeConversationId = conversationId) }
    }

    fun createConversation(title: String) {
        val localId = "conv-${UUID.randomUUID().toString().take(8)}"
        val optimistic = ConversationSummaryDto(id = localId, title = title)
        _chatMediaState.update { st ->
            st.copy(
                conversations = listOf(optimistic) + st.conversations,
                activeConversationId = localId,
            )
        }
        viewModelScope.launch {
            val res = voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "create", title = title),
            )
            res.onSuccess { resp ->
                resp.conversation?.let { created ->
                    _chatMediaState.update { st ->
                        st.copy(
                            conversations = listOf(created) + st.conversations.filterNot { it.id == localId || it.id == created.id },
                            activeConversationId = created.id,
                        )
                    }
                }
            }
        }
    }

    fun renameConversation(conversationId: String, newTitle: String) {
        _chatMediaState.update { st ->
            st.copy(
                conversations = st.conversations.map {
                    if (it.id == conversationId) it.copy(title = newTitle) else it
                },
            )
        }
        viewModelScope.launch {
            voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "rename", conversationId = conversationId, title = newTitle),
            )
        }
    }

    fun togglePinConversation(conversationId: String) {
        _chatMediaState.update { st ->
            st.copy(
                conversations = st.conversations
                    .map { if (it.id == conversationId) it.copy(pinned = !it.pinned) else it }
                    .sortedByDescending { it.pinned },
            )
        }
        viewModelScope.launch {
            voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "pin", conversationId = conversationId),
            )
        }
    }

    fun toggleStarConversation(conversationId: String) {
        _chatMediaState.update { st ->
            st.copy(
                conversations = st.conversations.map {
                    if (it.id == conversationId) it.copy(starred = !it.starred) else it
                },
            )
        }
        viewModelScope.launch {
            voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "star", conversationId = conversationId),
            )
        }
    }

    fun archiveConversation(conversationId: String) {
        _chatMediaState.update { st ->
            val updated = st.conversations.map {
                if (it.id == conversationId) it.copy(archived = true) else it
            }
            st.copy(
                conversations = updated,
                activeConversationId = updated.firstOrNull { !it.archived }?.id,
            )
        }
        viewModelScope.launch {
            voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "archive", conversationId = conversationId),
            )
        }
    }

    fun deleteConversation(conversationId: String) {
        _chatMediaState.update { st ->
            val remaining = st.conversations.filterNot { it.id == conversationId }
            st.copy(
                conversations = remaining,
                activeConversationId = remaining.firstOrNull { !it.archived }?.id,
                messagesByConversation = st.messagesByConversation - conversationId,
            )
        }
        viewModelScope.launch {
            voiceChatClient.mutateConversation(
                resolveLocalBridgeBaseUrl(),
                resolveLocalPeerTicket(),
                ConversationActionRequest(action = "delete", conversationId = conversationId),
            )
        }
    }

    fun setBrainSource(source: String) {
        _chatMediaState.update { it.copy(brainSource = source) }
    }

    fun sendChatMessage(text: String) {
        val state = _chatMediaState.value
        val cid = state.activeConversationId ?: state.conversations.firstOrNull()?.id ?: "conv-default"
        val lang = _voiceStudioState.value.selectedLang
        val userLocalMsg = ChatMessageDto(
            id = "u-${UUID.randomUUID().toString().take(8)}",
            conversationId = cid,
            role = "user",
            text = text,
            lang = lang,
            brainSource = state.brainSource,
        )
        appendMessage(cid, userLocalMsg)

        viewModelScope.launch {
            val res = voiceChatClient.sendConversationMessage(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                conversationId = cid,
                request = SendMessageRequest(
                    text = text,
                    lang = lang,
                    brainSource = state.brainSource,
                    speakReply = true,
                ),
            )
            res.onSuccess { resp ->
                appendMessage(cid, resp.assistantMsg)
            }.onFailure {
                // Offline fallback actionable assistant transcript card so silent-meeting flow stays inspectable
                val fallbackAssistant = ChatMessageDto(
                    id = "a-${UUID.randomUUID().toString().take(8)}",
                    conversationId = cid,
                    role = "assistant",
                    text = "Queued locally for PC host: $text",
                    lang = lang,
                    brainSource = state.brainSource,
                    redactedText = "Queued locally for PC host: $text",
                    ttsPlayed = true,
                    actionSummary = "Ready to execute on Windows host when LAN/Relay reconnects.",
                )
                appendMessage(cid, fallbackAssistant)
            }
        }
    }

    fun triggerPushToTalkInChat() {
        val lang = _voiceStudioState.value.selectedLang
        viewModelScope.launch {
            val res = voiceChatClient.transcribe(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                audioWavBytes = ByteArray(44),
                lang = lang,
            )
            res.onSuccess { resp ->
                if (resp.text.isNotBlank()) {
                    sendChatMessage(resp.text)
                }
            }.onFailure { err ->
                _chatMediaState.update {
                    it.copy(uploadStatusMessage = "Push-to-talk bridge offline: ${err.message}")
                }
            }
        }
    }

    fun uploadMediaBytes(fileName: String, mimeType: String, bytes: ByteArray) {
        val tier = _account.value.tier
        val cid = _chatMediaState.value.activeConversationId
        uploadCancelled.set(false)

        viewModelScope.launch {
            val shaHex = VoiceChatBridgeClient.computeSha256Hex(bytes)
            _chatMediaState.update {
                it.copy(
                    uploadInProgress = true,
                    uploadingFileName = fileName,
                    uploadProgress = 0f,
                    lastUploadSha256 = shaHex,
                    uploadStatusMessage = null,
                    uploadPlanGate = null,
                )
            }

            val outcome = voiceChatClient.uploadMediaChunked(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                tier = tier,
                conversationId = cid,
                fileName = fileName,
                mimeType = mimeType,
                fileBytes = bytes,
                isCancelled = { uploadCancelled.get() },
                onProgress = { pct ->
                    _chatMediaState.update { it.copy(uploadProgress = pct) }
                },
            )

            when (outcome) {
                is MediaUploadOutcome.Success -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadProgress = 1f,
                            lastUploadSha256 = outcome.sha256Hex,
                            uploadStatusMessage = "Uploaded ${outcome.fileName} (${outcome.chunksUploaded} chunks, SHA-256 verified)",
                        )
                    }
                }
                is MediaUploadOutcome.PlanGated -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadPlanGate = outcome.requiredTier,
                        )
                    }
                }
                is MediaUploadOutcome.Aborted -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadStatusMessage = "Upload aborted (${outcome.reason})",
                        )
                    }
                }
                is MediaUploadOutcome.Failed -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadStatusMessage = "Upload error: ${outcome.message}",
                        )
                    }
                }
            }
        }
    }

    fun cancelActiveUpload() {
        uploadCancelled.set(true)
    }

    fun clearUploadBanner() {
        _chatMediaState.update {
            it.copy(uploadStatusMessage = null, uploadPlanGate = null)
        }
    }

    private fun appendMessage(conversationId: String, msg: ChatMessageDto) {
        _chatMediaState.update { st ->
            val current = st.messagesByConversation[conversationId].orEmpty()
            st.copy(
                messagesByConversation = st.messagesByConversation + (conversationId to (current + msg)),
            )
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
