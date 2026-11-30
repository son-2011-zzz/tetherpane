package dev.tetherpane.client.core

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.security.DigestInputStream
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

    data class Aborted(val uploadId: String?, val reason: String) : MediaUploadOutcome
    data class Failed(val message: String) : MediaUploadOutcome
}

/**
 * Clean-room local HTTP client & pure-Kotlin helpers for:
 * - Voice Studio (transcription, 56 TTS voices across seven languages, and Personal Voice)
 * - S18 Chat & Media Hub (synced multi-conversation CRUD, actionable transcript cards, SHA-256 chunked uploads)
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
        const val DEFAULT_PORT = WireProtocol.DEFAULT_HOST_PORT
        private val explicitPort = Regex("""^https?://[^/?#]*:\d+(?:[/?#]|$)""", RegexOption.IGNORE_CASE)

        fun baseUrlForHost(hostUrl: String?): String {
            val url = hostUrl.orEmpty().trim()
            val host = url.toHttpUrlOrNull() ?: return "http://127.0.0.1:$DEFAULT_PORT"
            val address = if (':' in host.host) "[${host.host}]" else host.host
            // HttpUrl fills in the scheme's default port even when the input omits it.
            val port = if (explicitPort.containsMatchIn(url)) host.port else DEFAULT_PORT
            return "${host.scheme}://$address:$port"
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
        openReference: () -> InputStream,
    ): Result<PersonalVoiceSlot> = withContext(Dispatchers.IO) {
        runCatching {
            // The bridge accepts up to 25 MiB per reference WAV.
            val maxReferenceBytes = 25 * 1024 * 1024
            val referenceWavBytes = openReference().buffered().use { input ->
                val sample = ByteArrayOutputStream()
                val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                while (true) {
                    val count = input.read(buffer)
                    if (count == -1) break
                    if (sample.size() + count > maxReferenceBytes) {
                        throw IOException("The reference WAV exceeds 25 MiB")
                    }
                    sample.write(buffer, 0, count)
                }
                sample.toByteArray()
            }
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

    // --- S18 Chunked Media Upload ---

    suspend fun uploadMediaChunked(
        baseHttpUrl: String,
        peerTicket: String,
        conversationId: String?,
        fileName: String,
        mimeType: String,
        cacheDir: File,
        openSource: () -> InputStream,
        isCancelled: () -> Boolean = { false },
        onPrepared: (String) -> Unit = {},
        onProgress: (Float) -> Unit = {},
    ): MediaUploadOutcome = withContext(Dispatchers.IO) {
        var stagedFile: File? = null
        var uploadId: String? = null
        try {
            // Media init requires the length and hash before sending the first chunk.
            val file = File.createTempFile("attachment-", ".tmp", cacheDir)
            stagedFile = file
            val digest = MessageDigest.getInstance("SHA-256")
            DigestInputStream(openSource().buffered(), digest).use { source ->
                file.outputStream().buffered().use { destination ->
                    val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                    while (true) {
                        ensureActive()
                        if (isCancelled()) {
                            return@withContext MediaUploadOutcome.Aborted(null, "Cancelled by user")
                        }
                        val count = source.read(buffer)
                        if (count == -1) break
                        destination.write(buffer, 0, count)
                    }
                }
            }
            val totalBytes = file.length()
            val sha256Hex = digest.digest().joinToString(separator = "") { "%02x".format(it) }
            onPrepared(sha256Hex)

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
                if (!resp.isSuccessful) throw IOException("Media init failed: HTTP ${resp.code}")
                val raw = resp.body?.string() ?: throw IOException("Empty media init response")
                WireProtocol.json.decodeFromString(MediaInitResponse.serializer(), raw)
            }
            uploadId = initResp.uploadId

            val chunkSize = initResp.chunkSize
            if (chunkSize <= 0) throw IOException("Invalid media chunk size: $chunkSize")
            val encoder = Base64.getEncoder()
            var chunksUploaded = 0
            var remaining = totalBytes
            DataInputStream(file.inputStream().buffered()).use { input ->
                do {
                    ensureActive()
                    if (isCancelled()) {
                        abortMediaUpload(baseHttpUrl, peerTicket, initResp.uploadId)
                        return@withContext MediaUploadOutcome.Aborted(initResp.uploadId, "Cancelled by user")
                    }
                    val chunkBytes = ByteArray(minOf(remaining, chunkSize.toLong()).toInt())
                    input.readFully(chunkBytes)
                    val chunkPayload = MediaChunkRequest(
                        uploadId = initResp.uploadId,
                        index = chunksUploaded,
                        chunkB64 = encoder.encodeToString(chunkBytes),
                    )
                    val chunkReq = buildRequest(baseHttpUrl, WireProtocol.PATH_LOCAL_MEDIA_CHUNK, peerTicket)
                        .post(
                            WireProtocol.json.encodeToString(MediaChunkRequest.serializer(), chunkPayload)
                                .toRequestBody(jsonMediaType),
                        )
                        .build()
                    httpClient.newCall(chunkReq).execute().use { resp ->
                        val status = resp.code
                        if (!resp.isSuccessful) throw IOException("Chunk $chunksUploaded failed: HTTP $status")
                    }
                    chunksUploaded++
                    remaining -= chunkBytes.size
                    val sentFraction = if (totalBytes == 0L) 1f else (totalBytes - remaining).toFloat() / totalBytes
                    onProgress(sentFraction)
                } while (remaining > 0)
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
                chunksUploaded = chunksUploaded,
            )
        } catch (ex: Exception) {
            uploadId?.let { id ->
                runCatching { abortMediaUpload(baseHttpUrl, peerTicket, id) }
            }
            if (ex is CancellationException) throw ex
            MediaUploadOutcome.Failed(ex.message ?: "Chunked media upload failed")
        } finally {
            stagedFile?.delete()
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
