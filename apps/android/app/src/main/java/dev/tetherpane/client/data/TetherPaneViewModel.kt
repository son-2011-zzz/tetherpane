package dev.tetherpane.client.data

import android.app.Application
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.OpenableColumns
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import dev.tetherpane.client.R
import dev.tetherpane.client.core.AudioTrackPlayer
import dev.tetherpane.client.core.BillingUiState
import dev.tetherpane.client.core.ChatMessageDto
import dev.tetherpane.client.core.ConnectionState
import dev.tetherpane.client.core.ControlFrame
import dev.tetherpane.client.core.ConversationActionRequest
import dev.tetherpane.client.core.ConversationSummaryDto
import dev.tetherpane.client.core.DiscoveredLanHost
import dev.tetherpane.client.core.DisplayDescriptorDto
import dev.tetherpane.client.core.E2eeCrypto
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
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.VirtualDisplayPreset
import dev.tetherpane.client.core.VirtualDisplayRequest
import dev.tetherpane.client.core.VoiceCatalogItemDto
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.core.VoiceSpeakRequest
import dev.tetherpane.client.core.WireProtocol
import dev.tetherpane.client.v2.MobileBridgePeer
import dev.tetherpane.client.v2.MobileV2Hub
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.roundToInt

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

data class StreamControlsState(
    val inputMode: InputMode = InputMode.DIRECT_TOUCH,
    val quality: StreamQualityConfig = StreamQualityConfig(codec = WireProtocol.WINDOWS_STREAM_CODEC),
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
)

data class ChatMediaState(
    val conversations: List<ConversationSummaryDto>,
    val activeConversationId: String? = "conv-default",
    val messagesByConversation: Map<String, List<ChatMessageDto>> = emptyMap(),
    val brainSource: String = "local_agent",
    val uploadInProgress: Boolean = false,
    val uploadingFileName: String? = null,
    val uploadProgress: Float = 0f,
    val lastUploadSha256: String? = null,
    val uploadStatusMessage: String? = null,
)

private const val MAX_WHEEL = 120 * 100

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

    val connectionState: StateFlow<ConnectionState> = transportClient.connectionState
    val discoveredLanHosts: StateFlow<List<DiscoveredLanHost>> = lanDiscovery.discoveredHosts
    val isScanningLan: StateFlow<Boolean> = lanDiscovery.isScanning
    val displays: StateFlow<List<DisplayDescriptorDto>> = transportClient.displays
    val lastRttMs: StateFlow<Long?> = transportClient.lastRttMs
    val billingState = BillingUiState()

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

    private val _chatMediaState = MutableStateFlow(
        ChatMediaState(
            conversations = listOf(
                ConversationSummaryDto(
                    id = "conv-default",
                    title = application.getString(R.string.chat_workspace_title),
                    pinned = true,
                    starred = false,
                    archived = false,
                ),
            ),
        ),
    )
    val chatMediaState: StateFlow<ChatMediaState> = _chatMediaState.asStateFlow()

    private val _pairingStatus = MutableStateFlow<String?>(null)
    val pairingStatus: StateFlow<String?> = _pairingStatus.asStateFlow()

    private val _pairingError = MutableStateFlow<String?>(null)
    val pairingError: StateFlow<String?> = _pairingError.asStateFlow()

    private var activeTarget: HostConnectionTarget? = null
    private val uploadCancelled = AtomicBoolean(false)
    private var fpsWindowStartMs: Long = 0L
    private var fpsFrameCount: Int = 0

    /** Real PC data for the v2 tabs (telemetry, catalog, templates, Git radar, arena/ACP). */
    val v2Hub = MobileV2Hub(
        scope = viewModelScope,
        peer = ::resolveMobileBridgePeer,
        snapshotsDirectory = {
            val base = application.getExternalFilesDir(Environment.DIRECTORY_PICTURES) ?: application.filesDir
            File(base, "Snapshots")
        },
    )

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

    private fun resolveMobileBridgePeer(): MobileBridgePeer? {
        val target = activeTarget
        val url = target?.lanBaseHttpUrl
        val ticket = target?.peerTicket
        if (!url.isNullOrBlank() && !ticket.isNullOrBlank()) return MobileBridgePeer(url, ticket)

        val record = _pairedHosts.value.firstOrNull { target == null || it.hostId == target.hostId }
            ?: return null
        if (record.lanBaseHttpUrl.isBlank() || record.peerTicket.isBlank()) return null
        return MobileBridgePeer(record.lanBaseHttpUrl, record.peerTicket)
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
            _pairingStatus.value = getApplication<Application>().getString(R.string.pairing_redeeming)
            val parsed = runCatching {
                WireProtocol.json.decodeFromString(QrPairingPayload.serializer(), rawQrText)
            }.getOrNull()

            val hostUrl = parsed?.resolvedHostUrl()
            if (parsed == null || hostUrl == null) {
                _pairingStatus.value = null
                _pairingError.value = getApplication<Application>().getString(R.string.pairing_invalid_qr)
                return@launch
            }

            val result = transportClient.redeemPairingInvite(
                lanBaseHttpUrl = hostUrl,
                inviteId = parsed.inviteId,
                nonce = parsed.nonce,
                deviceName = deviceName,
                ed25519PublicKeyB64 = deviceIdentity.publicKeyBase64,
            )

            result.onSuccess { resp ->
                val resolvedName = resp.hostName ?: parsed.hostName ?: getApplication<Application>().getString(R.string.pairing_windows_host)
                val record = PairedHostRecord(
                    hostId = resp.hostId,
                    hostName = resolvedName,
                    lanBaseHttpUrl = hostUrl,
                    peerTicket = resp.resolvedTicket(),
                    hostPubkey = resp.hostPubkey,
                )
                _pairedHosts.update { list -> list.filterNot { it.hostId == record.hostId } + record }
                _pairingStatus.value = getApplication<Application>().getString(R.string.pairing_success, resolvedName)
                val target = HostConnectionTarget(
                    hostId = record.hostId,
                    hostName = record.hostName,
                    lanBaseHttpUrl = record.lanBaseHttpUrl,
                    peerTicket = record.peerTicket,
                )
                onPaired(target)
            }.onFailure { err ->
                _pairingStatus.value = null
                _pairingError.value = err.message ?: getApplication<Application>().getString(R.string.pairing_failed)
            }
        }
    }

    fun connectManualLan(
        ipAddress: String,
        port: Int,
        peerTicket: String,
        hostName: String = getApplication<Application>().getString(R.string.pairing_manual_host),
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

    fun connectCloudHost(entry: CloudHostEntry) {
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
    }

    fun connectToHost(target: HostConnectionTarget, preferRelay: Boolean = false) {
        activeTarget = target
        transportClient.connect(target = target, preferRelay = preferRelay)
    }

    fun disconnectStream() {
        audioPlayer.stopAndRelease()
        transportClient.disconnect()
    }

    fun sendInputEvent(event: InputEventDto) {
        transportClient.sendInput(event)
    }

    /** Click at a viewer point normalized to the remote frame (`0..1`, origin top-left). */
    fun sendViewerClick(normX: Float, normY: Float, button: String = "left") {
        val x = normX.toDouble().takeUnless { it.isNaN() }?.coerceIn(0.0, 1.0) ?: 0.0
        val y = normY.toDouble().takeUnless { it.isNaN() }?.coerceIn(0.0, 1.0) ?: 0.0
        sendInputEvent(InputEventDto.mouseMove(x, y))
        sendInputEvent(InputEventDto.mouseBtn(button, pressed = true, x = x, y = y))
        sendInputEvent(InputEventDto.mouseBtn(button, pressed = false, x = x, y = y))
    }

    /**
     * Viewer scroll in Windows wheel units (120 per notch, positive deltaY = scroll down).
     * Windows treats a positive wheel delta as "scroll up", so Y is inverted; both axes are
     * clamped to the host's MAX_SCROLL_DELTA (120 * 100).
     */
    fun sendViewerScroll(deltaX: Float, deltaY: Float) {
        fun clamp(v: Float): Int =
            if (v.isNaN() || v.isInfinite()) 0 else v.roundToInt().coerceIn(-MAX_WHEEL, MAX_WHEEL)
        val wheelX = clamp(deltaX)
        val wheelY = clamp(-deltaY)
        if (wheelX == 0 && wheelY == 0) return
        sendInputEvent(InputEventDto.wheel(wheelX, wheelY))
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
        InputEventDto.shortcut(keyName, modifiers).forEach { transportClient.sendInput(it) }
    }

    fun setInputMode(mode: InputMode) {
        gestureController.mode = mode
        _streamControls.update { it.copy(inputMode = mode) }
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
        updateQuality(TierCapabilities.textSharp444Preset(billingState.activeTier).first)
    }

    fun toggleAdaptiveBitrate(enabled: Boolean) {
        _streamControls.update {
            it.copy(quality = it.quality.copy(adaptiveBitrate = enabled))
        }
    }

    fun updateQuality(requested: StreamQualityConfig) {
        val clamped = TierCapabilities.clampQuality(
            billingState.activeTier,
            requested.copy(codec = WireProtocol.WINDOWS_STREAM_CODEC),
        )
        _streamControls.update { it.copy(quality = clamped) }
        transportClient.updateQuality(clamped)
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
                        displaysError = err.message ?: getApplication<Application>().getString(R.string.display_fetch_error),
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
        _streamControls.update {
            it.copy(selectedVirtualPresetId = preset.id)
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
        val isPortraitTablet = width == 1600 && height == 2560
        val effectiveW: Int
        val effectiveH: Int
        val effectiveFps: Int
        if (isPortraitTablet) {
            effectiveW = 1600
            effectiveH = 2560
            effectiveFps = refreshHz.coerceAtMost(billingState.capabilities.maxFps)
        } else {
            val clamped = TierCapabilities.clampQuality(
                billingState.activeTier,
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
                            displaysError = err.message ?: getApplication<Application>().getString(R.string.display_command_error),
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
                        statusMessage = getApplication<Application>().getString(R.string.voice_played_status, st.selectedVoiceId),
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isSpeaking = false,
                        errorMessage = err.message ?: getApplication<Application>().getString(R.string.voice_offline_error),
                    )
                }
            }
        }
    }

    fun stopSpeaking() {
        viewModelScope.launch {
            voiceChatClient.stopSpeaking(resolveLocalBridgeBaseUrl(), resolveLocalPeerTicket())
            _voiceStudioState.update { it.copy(isSpeaking = false, statusMessage = getApplication<Application>().getString(R.string.voice_stopped_status)) }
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
                        statusMessage = getApplication<Application>().getString(R.string.voice_stt_status, resp.durationMs),
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isTranscribing = false,
                        errorMessage = err.message ?: getApplication<Application>().getString(R.string.voice_stt_error),
                    )
                }
            }
        }
    }

    fun clonePersonalVoice(slotName: String, reference: Uri) {
        if (_voiceStudioState.value.isCloning) return
        val lang = _voiceStudioState.value.selectedLang
        viewModelScope.launch {
            _voiceStudioState.update { it.copy(isCloning = true, errorMessage = null, statusMessage = null) }
            val res = voiceChatClient.clonePersonalVoice(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                slotName = slotName.trim(),
                lang = lang,
                openReference = {
                    getApplication<Application>().contentResolver.openInputStream(reference)
                        ?: throw IOException(getApplication<Application>().getString(R.string.voice_reference_open_error))
                },
            )
            res.onSuccess { slot ->
                _voiceStudioState.update { st ->
                    st.copy(
                        isCloning = false,
                        clonedSlots = st.clonedSlots + slot,
                        statusMessage = getApplication<Application>().getString(R.string.voice_clone_status, slot.slotName),
                    )
                }
            }.onFailure { err ->
                _voiceStudioState.update {
                    it.copy(
                        isCloning = false,
                        errorMessage = err.message ?: getApplication<Application>().getString(R.string.voice_clone_error),
                    )
                }
            }
        }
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
                val fallbackAssistant = ChatMessageDto(
                    id = "a-${UUID.randomUUID().toString().take(8)}",
                    conversationId = cid,
                    role = "assistant",
                    text = getApplication<Application>().getString(R.string.chat_message_unavailable),
                    lang = lang,
                    brainSource = state.brainSource,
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
                val app = getApplication<Application>()
                val reason = err.message ?: app.getString(R.string.voice_stt_error)
                _chatMediaState.update {
                    it.copy(uploadStatusMessage = app.getString(R.string.chat_ptt_error, reason))
                }
            }
        }
    }

    fun uploadMedia(uri: Uri) {
        if (_chatMediaState.value.uploadInProgress) return
        val app = getApplication<Application>()
        val cid = _chatMediaState.value.activeConversationId
        uploadCancelled.set(false)

        _chatMediaState.update {
            it.copy(
                uploadInProgress = true,
                uploadingFileName = null,
                uploadProgress = 0f,
                lastUploadSha256 = null,
                uploadStatusMessage = null,
            )
        }
        viewModelScope.launch {
            val resolver = app.contentResolver
            val (fileName, mimeType) = withContext(Dispatchers.IO) {
                val name = runCatching {
                    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                        ?.use { cursor -> if (cursor.moveToFirst()) cursor.getString(0) else null }
                }.getOrNull()
                val type = runCatching { resolver.getType(uri) }.getOrNull()
                (name ?: "attachment.bin") to (type ?: "application/octet-stream")
            }
            _chatMediaState.update { it.copy(uploadingFileName = fileName) }

            val outcome = voiceChatClient.uploadMediaChunked(
                baseHttpUrl = resolveLocalBridgeBaseUrl(),
                peerTicket = resolveLocalPeerTicket(),
                conversationId = cid,
                fileName = fileName,
                mimeType = mimeType,
                cacheDir = app.cacheDir,
                openSource = {
                    resolver.openInputStream(uri) ?: throw IOException("Could not open $fileName")
                },
                isCancelled = { uploadCancelled.get() },
                onPrepared = { sha -> _chatMediaState.update { it.copy(lastUploadSha256 = sha) } },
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
                            uploadStatusMessage = getApplication<Application>().getString(R.string.chat_upload_success, outcome.fileName, outcome.chunksUploaded),
                        )
                    }
                }
                is MediaUploadOutcome.Aborted -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadStatusMessage = getApplication<Application>().getString(R.string.chat_upload_aborted, outcome.reason),
                        )
                    }
                }
                is MediaUploadOutcome.Failed -> {
                    _chatMediaState.update {
                        it.copy(
                            uploadInProgress = false,
                            uploadStatusMessage = getApplication<Application>().getString(R.string.chat_upload_error, outcome.message),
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
            it.copy(uploadStatusMessage = null)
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
            if (activeTarget?.hostId == record.hostId) {
                activeTarget = null
                disconnectStream()
            }
        }
    }

    fun signOut() {
        disconnectStream()
        _account.value = AccountProfileState()
        _cloudHosts.value = emptyList()
    }

    override fun onCleared() {
        super.onCleared()
        lanDiscovery.stopDiscovery()
        transportClient.disconnect()
        videoDecoder.release()
        audioPlayer.stopAndRelease()
    }
}
