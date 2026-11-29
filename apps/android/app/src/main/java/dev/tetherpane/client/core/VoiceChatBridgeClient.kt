package dev.tetherpane.client.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.security.MessageDigest
import java.util.Base64
import java.util.concurrent.TimeUnit

data class PersonalVoiceSlot(
    val slotId: String,
    val slotName: String,
    val lang: String,
    val embeddingSha256: String,
    val rawAudioDeleted: Boolean,
) {
    init {
        require(rawAudioDeleted) {
            "Privacy invariant violated: raw reference audio must be deleted immediately after embedding extraction"
        }
    }
}

/**
 * Entrepreneur Fix #4: Always-visible actionable text transcript card rendered
 * alongside every TTS reply so users in silent meetings can read and act immediately.
 */
data class ActionableTranscriptCard(
    val messageId: String,
    val verbatimText: String,
    val redactedText: String,
    val actionSummary: String,
    val ttsPlayed: Boolean,
    val credentialsRedacted: Boolean,
    val quickActions: List<String> = listOf("Copy Text", "Send to PC", "Replay Voice"),
)

sealed interface MediaUploadOutcome {
    data class Success(
        val mediaId: String,
        val fileName: String,
        val sizeBytes: Long,
        val sha256Hex: String,
        val chunksUploaded: Int,
    ) : MediaUploadOutcome

    data class PlanGated(
        val requiredTier: SubscriptionTier,
        val fileBytes: Long,
        val currentLimitLabel: String,
    ) : MediaUploadOutcome

    data class Aborted(val uploadId: String?, val reason: String) : MediaUploadOutcome
    data class Failed(val message: String) : MediaUploadOutcome
}

/**
 * Clean-room local HTTP client & pure-Kotlin helpers for:
 * - S17 Voice Studio (7 languages, 56 neural TTS voices, local Whisper/ONNX STT, Personal Voice Cloning)
 * - S18 Chat & Media Hub (synced multi-conversation CRUD, actionable transcript cards, tiered SHA-256 chunked uploads)
 */
class VoiceChatBridgeClient(
    private val httpClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(20, TimeUnit.SECONDS)
        .build(),
) {
    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()

    companion object {
        const val DEFAULT_PORT = 18790

        fun baseUrlForHost(hostUrl: String?): String {
            val host = hostUrl?.toHttpUrlOrNull()
            return if (host != null) {
                val address = if (':' in host.host) "[${host.host}]" else host.host
                "http://$address:$DEFAULT_PORT"
            } else {
                "http://127.0.0.1:$DEFAULT_PORT"
            }
        }

        val SUPPORTED_LANGUAGES: List<Pair<String, String>> = listOf(
            "en" to "English",
            "vi" to "Tiếng Việt",
            "fr" to "Français",
            "de" to "Deutsch",
            "ja" to "日本語",
            "ko" to "한국어",
            "zh" to "中文",
        )

        private val VOICE_STYLES = listOf(
            Triple("studio_a", "Studio Clear", "female"),
            Triple("studio_b", "Studio Warm", "male"),
            Triple("calm_a", "Calm Assistant", "female"),
            Triple("calm_b", "Calm Narrator", "male"),
            Triple("crisp_a", "Crisp Technical", "female"),
            Triple("crisp_b", "Crisp Briefing", "male"),
            Triple("lively_a", "Expressive Light", "female"),
            Triple("lively_b", "Expressive Deep", "male"),
        )

        /**
         * Offline-ready 56-voice neural TTS catalog (7 languages × 8 voices per language).
         */
        fun default56VoiceCatalog(): List<VoiceCatalogItemDto> =
            SUPPORTED_LANGUAGES.flatMap { (langCode, langLabel) ->
                VOICE_STYLES.mapIndexed { idx, (slug, styleName, gender) ->
                    VoiceCatalogItemDto(
                        voiceId = "${langCode}_neural_${idx + 1}_$slug",
                        lang = langCode,
                        displayName = "$langLabel · $styleName",
                        style = styleName.lowercase(),
                        gender = gender,
                    )
                }
            }

        fun computeSha256Hex(bytes: ByteArray): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(bytes)
            return digest.joinToString(separator = "") { "%02x".format(it) }
        }

        fun splitIntoChunks(bytes: ByteArray, chunkSize: Int = 262_144): List<ByteArray> {
            require(chunkSize > 0) { "chunkSize must be positive" }
            if (bytes.isEmpty()) return listOf(ByteArray(0))
            val result = mutableListOf<ByteArray>()
            var offset = 0
            while (offset < bytes.size) {
                val end = minOf(offset + chunkSize, bytes.size)
                result += bytes.copyOfRange(offset, end)
                offset = end
            }
            return result
        }

        /**
         * Guarantees every TTS assistant turn produces an always-visible ActionableTranscriptCard
         * for users in silent meetings (Entrepreneur Fix #4).
         */
        fun buildActionableTranscriptCard(message: ChatMessageDto): ActionableTranscriptCard {
            val redacted = message.redactedText?.takeIf { it.isNotBlank() } ?: message.text
            val credentialsRedacted = redacted != message.text
            val summary = message.actionSummary?.takeIf { it.isNotBlank() }
                ?: deriveConciseActionSummary(redacted)
            return ActionableTranscriptCard(
                messageId = message.id,
                verbatimText = message.text,
                redactedText = redacted,
                actionSummary = summary,
                ttsPlayed = message.ttsPlayed,
                credentialsRedacted = credentialsRedacted,
            )
        }

        fun validateClonedVoiceResponse(resp: VoiceCloneResponse): PersonalVoiceSlot {
            require(resp.rawAudioDeleted) {
                "Host failed privacy contract: raw_audio_deleted must be true"
            }
            require(resp.embeddingSha256.isNotBlank()) {
                "Host returned empty speaker embedding hash"
            }
            return PersonalVoiceSlot(
                slotId = resp.slotId,
                slotName = resp.slotName.ifBlank { "Personal Voice" },
                lang = resp.lang,
                embeddingSha256 = resp.embeddingSha256,
                rawAudioDeleted = true,
            )
        }

        private fun deriveConciseActionSummary(text: String): String {
            val trimmed = text.trim()
            if (trimmed.isEmpty()) return "Voice reply ready to read"
            val firstSentence = trimmed.split(Regex("[.!?\n]")).firstOrNull()?.trim().orEmpty()
            val candidate = if (firstSentence.length >= 12) firstSentence else trimmed
            return if (candidate.length > 96) candidate.take(93) + "…" else candidate
        }
    }

    // --- S17 Voice Endpoints ---

    suspend fun fetchVoiceCatalog(
        baseHttpUrl: String,
        peerTicket: String,
    ): Result<VoiceCatalogResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_VOICE_CATALOG, peerTicket)
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Voice catalog failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty catalog response")
                WireProtocol.json.decodeFromString(VoiceCatalogResponse.serializer(), raw)
            }
        }
    }

    suspend fun speak(
        baseHttpUrl: String,
        peerTicket: String,
        request: VoiceSpeakRequest,
    ): Result<VoiceSpeakResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(VoiceSpeakRequest.serializer(), request)
                .toRequestBody(jsonMediaType)
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_VOICE_SPEAK, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("TTS speak failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty speak response")
                WireProtocol.json.decodeFromString(VoiceSpeakResponse.serializer(), raw)
            }
        }
    }

    suspend fun stopSpeaking(
        baseHttpUrl: String,
        peerTicket: String,
    ): Result<VoiceStopResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_VOICE_STOP, peerTicket)
                .post("{}".toRequestBody(jsonMediaType))
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("TTS stop failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: "{\"stopped\":true}"
                WireProtocol.json.decodeFromString(VoiceStopResponse.serializer(), raw)
            }
        }
    }

    suspend fun transcribe(
        baseHttpUrl: String,
        peerTicket: String,
        audioWavBytes: ByteArray,
        lang: String,
    ): Result<VoiceTranscribeResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = VoiceTranscribeRequest(
                audioWavB64 = Base64.getEncoder().encodeToString(audioWavBytes),
                lang = lang,
            )
            val body = WireProtocol.json.encodeToString(VoiceTranscribeRequest.serializer(), payload)
                .toRequestBody(jsonMediaType)
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_VOICE_TRANSCRIBE, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Local STT failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty transcribe response")
                WireProtocol.json.decodeFromString(VoiceTranscribeResponse.serializer(), raw)
            }
        }
    }

    suspend fun clonePersonalVoice(
        baseHttpUrl: String,
        peerTicket: String,
        slotName: String,
        lang: String,
        referenceWavBytes: ByteArray,
    ): Result<PersonalVoiceSlot> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = VoiceCloneRequest(
                slotName = slotName,
                lang = lang,
                referenceWavB64 = Base64.getEncoder().encodeToString(referenceWavBytes),
            )
            val body = WireProtocol.json.encodeToString(VoiceCloneRequest.serializer(), payload)
                .toRequestBody(jsonMediaType)
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_VOICE_CLONE, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Voice cloning failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty voice clone response")
                val parsed = WireProtocol.json.decodeFromString(VoiceCloneResponse.serializer(), raw)
                validateClonedVoiceResponse(parsed)
            }
        }
    }

    // --- S18 Conversations & Messages Endpoints ---

    suspend fun listConversations(
        baseHttpUrl: String,
        peerTicket: String,
    ): Result<List<ConversationSummaryDto>> = withContext(Dispatchers.IO) {
        runCatching {
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_CONVERSATIONS, peerTicket)
                .get()
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("List conversations failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty conversations response")
                WireProtocol.json.decodeFromString(ConversationsListResponse.serializer(), raw).conversations
            }
        }
    }

    suspend fun mutateConversation(
        baseHttpUrl: String,
        peerTicket: String,
        request: ConversationActionRequest,
    ): Result<ConversationActionResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(ConversationActionRequest.serializer(), request)
                .toRequestBody(jsonMediaType)
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_CONVERSATIONS, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Conversation ${request.action} failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty conversation action response")
                WireProtocol.json.decodeFromString(ConversationActionResponse.serializer(), raw)
            }
        }
    }

    suspend fun sendConversationMessage(
        baseHttpUrl: String,
        peerTicket: String,
        conversationId: String,
        request: SendMessageRequest,
    ): Result<SendMessageResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val body = WireProtocol.json.encodeToString(SendMessageRequest.serializer(), request)
                .toRequestBody(jsonMediaType)
            val path = "${WireProtocol.PATH_LOCAL_CONVERSATIONS}/$conversationId/messages"
            val req = buildRequest(baseHttpUrl, path, peerTicket)
                .post(body)
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Send message failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty message response")
                WireProtocol.json.decodeFromString(SendMessageResponse.serializer(), raw)
            }
        }
    }

    // --- S18 Tiered Chunked Media Upload ---

    suspend fun uploadMediaChunked(
        baseHttpUrl: String,
        peerTicket: String,
        tier: SubscriptionTier,
        conversationId: String?,
        fileName: String,
        mimeType: String,
        fileBytes: ByteArray,
        isCancelled: () -> Boolean = { false },
        onProgress: (Float) -> Unit = {},
    ): MediaUploadOutcome = withContext(Dispatchers.IO) {
        val totalBytes = fileBytes.size.toLong()
        if (!TierCapabilities.isMediaUploadAllowed(tier, totalBytes)) {
            return@withContext MediaUploadOutcome.PlanGated(
                requiredTier = TierCapabilities.requiredTierForMediaUpload(totalBytes),
                fileBytes = totalBytes,
                currentLimitLabel = TierCapabilities.mediaLimitLabel(tier),
            )
        }

        val sha256Hex = computeSha256Hex(fileBytes)
        var uploadId: String? = null
        try {
            val initPayload = MediaInitRequest(
                conversationId = conversationId,
                fileName = fileName,
                mimeType = mimeType,
                totalBytes = totalBytes,
                sha256Hex = sha256Hex,
            )
            val initReq = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_MEDIA_INIT, peerTicket)
                .post(
                    WireProtocol.json.encodeToString(MediaInitRequest.serializer(), initPayload)
                        .toRequestBody(jsonMediaType),
                )
                .build()
            val initResp = httpClient.newCall(initReq).execute().use { resp ->
                if (resp.code == 402 || resp.code == 413) {
                    return@withContext MediaUploadOutcome.PlanGated(
                        requiredTier = TierCapabilities.requiredTierForMediaUpload(totalBytes),
                        fileBytes = totalBytes,
                        currentLimitLabel = TierCapabilities.mediaLimitLabel(tier),
                    )
                }
                if (!resp.isSuccessful) throw IOException("Media init failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty media init response")
                WireProtocol.json.decodeFromString(MediaInitResponse.serializer(), raw)
            }
            uploadId = initResp.uploadId

            val chunks = splitIntoChunks(fileBytes, initResp.chunkSize.coerceAtLeast(16_384))
            val encoder = Base64.getEncoder()
            chunks.forEachIndexed { idx, chunkBytes ->
                if (isCancelled()) {
                    abortMediaUpload(baseHttpUrl, peerTicket, initResp.uploadId)
                    return@withContext MediaUploadOutcome.Aborted(initResp.uploadId, "Cancelled by user")
                }
                val chunkPayload = MediaChunkRequest(
                    uploadId = initResp.uploadId,
                    index = idx,
                    chunkB64 = encoder.encodeToString(chunkBytes),
                )
                val chunkReq = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_MEDIA_CHUNK, peerTicket)
                    .post(
                        WireProtocol.json.encodeToString(MediaChunkRequest.serializer(), chunkPayload)
                            .toRequestBody(jsonMediaType),
                    )
                    .build()
                httpClient.newCall(chunkReq).execute().use { resp ->
                    if (!resp.isSuccessful) throw IOException("Chunk $idx failed: HTTP ${resp.code}")
                }
                onProgress((idx + 1).toFloat() / chunks.size.toFloat())
            }

            val completePayload = MediaCompleteRequest(uploadId = initResp.uploadId)
            val completeReq = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_MEDIA_COMPLETE, peerTicket)
                .post(
                    WireProtocol.json.encodeToString(MediaCompleteRequest.serializer(), completePayload)
                        .toRequestBody(jsonMediaType),
                )
                .build()
            val completeResp = httpClient.newCall(completeReq).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Media complete failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty media complete response")
                WireProtocol.json.decodeFromString(MediaCompleteResponse.serializer(), raw)
            }

            MediaUploadOutcome.Success(
                mediaId = completeResp.mediaId,
                fileName = fileName,
                sizeBytes = completeResp.sizeBytes,
                sha256Hex = completeResp.sha256Hex,
                chunksUploaded = chunks.size,
            )
        } catch (ex: Exception) {
            uploadId?.let { id ->
                runCatching { abortMediaUpload(baseHttpUrl, peerTicket, id) }
            }
            MediaUploadOutcome.Failed(ex.message ?: "Chunked media upload failed")
        }
    }

    suspend fun abortMediaUpload(
        baseHttpUrl: String,
        peerTicket: String,
        uploadId: String,
    ): Result<MediaAbortResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = MediaAbortRequest(uploadId = uploadId)
            val req = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_MEDIA_ABORT, peerTicket)
                .post(
                    WireProtocol.json.encodeToString(MediaAbortRequest.serializer(), payload)
                        .toRequestBody(jsonMediaType),
                )
                .build()
            httpClient.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw IOException("Media abort failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: "{\"aborted\":true}"
                WireProtocol.json.decodeFromString(MediaAbortResponse.serializer(), raw)
            }
        }
    }

    private fun buildRequest(baseHttpUrl: String, path: String, peerTicket: String): Request.Builder {
        val builder = Request.Builder().url("${baseHttpUrl.trimEnd('/')}$path")
        if (peerTicket.isNotBlank()) {
            builder.header(WireProtocol.HEADER_PEER_TICKET, peerTicket)
        }
        return builder
    }
}
