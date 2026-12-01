package dev.tetherpane.client.v2

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/** Catalog, templates and run state for [MobileAcpArenaScreen]. */
data class ArenaHubState(
    val models: List<RealModelItem> = emptyList(),
    val targets: List<RealIdeTarget> = emptyList(),
    val templates: List<AcpBlueprintTemplate> = emptyList(),
    val arenaRunning: Boolean = false,
    val acpRunning: Boolean = false,
    val lastArenaRun: ArenaRunResult? = null,
    val lastAcpSummary: String? = null,
    val lastError: String? = null,
)

private const val CpuHistoryLimit = 40
private const val DiffPromptCap = 12_000

internal data class MobileBridgePeer(val baseUrl: String, val ticket: String)

internal fun TelemetrySnapshot.toUiState(previous: MobileTelemetryUiState, pingMs: Long?): MobileTelemetryUiState =
    previous.copy(
        cpuPercent = cpuPercent.toFloat(),
        ramUsedMb = ramUsedMb,
        ramTotalMb = ramTotalMb,
        commitUsedMb = commitUsedMb,
        commitLimitMb = commitLimitMb,
        commitFreeMb = commitFreeMb,
        diskFreeGb = diskFreeGb,
        diskTotalGb = diskTotalGb,
        uptimeSecs = uptimeSecs,
        gpuName = gpuName,
        batteryPercent = batteryPercent,
        acOnline = acOnline,
        lanIps = lanIps,
        aiProcesses = aiProcesses.map { MobileAiProcessStat(it.name, it.count, it.memoryMb) },
        pressure = pressure,
        pingMs = pingMs ?: previous.pingMs,
        cpuHistory = (previous.cpuHistory + cpuPercent.toFloat()).takeLast(CpuHistoryLimit),
        isConnected = true,
        lastError = null,
    )

internal fun GitRadarSnapshot.toUiState(): RadarUiState = RadarUiState(
    isLoading = false,
    isGitRepo = isGitRepo,
    repoName = repoName,
    branch = branch,
    headSha = headSha,
    headSubject = headSubject,
    ahead = ahead.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(),
    behind = behind.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(),
    dirtyCount = dirtyCount,
    totalAdded = totalAdded,
    totalDeleted = totalDeleted,
    techStack = techStack,
    files = files.map { RadarFileStat(it.path, it.status, it.added, it.deleted) },
    recentCommits = recentCommits.map { RadarCommitStat(it.sha, it.subject, it.author, it.relativeTime) },
    diffExcerpt = diffExcerpt,
    error = null,
)

/** Prompt handed to the PC AI (Chat or ACP) when the user asks for a diff review from Git radar. */
internal fun buildDiffReviewPrompt(diff: String, radar: RadarUiState, language: String): String {
    val vi = !language.startsWith("en", ignoreCase = true)
    val header = buildString {
        append(if (vi) "Hãy review diff sau" else "Please review the following diff")
        if (radar.repoName.isNotBlank()) append(" (${radar.repoName}")
        if (radar.repoName.isNotBlank() && radar.branch.isNotBlank()) append(" @ ${radar.branch}")
        if (radar.repoName.isNotBlank()) append(")")
        append(
            if (vi) ". Chỉ ra bug, rủi ro và đề xuất sửa cụ thể."
            else ". Point out bugs, risks and concrete fixes.",
        )
    }
    val body = diff.ifBlank { radar.diffExcerpt }.take(DiffPromptCap)
    return "$header\n\n```diff\n$body\n```"
}

/**
 * Loads real PC data from `/api/mobile/v2/` for the v2 tabs. Every value shown comes from the host;
 * failures surface as error text. [peer] is read on each call so the address and ticket always
 * belong to the same host.
 */
class MobileV2Hub internal constructor(
    private val scope: CoroutineScope,
    private val peer: () -> MobileBridgePeer?,
    private val snapshotsDirectory: () -> File,
) {
    private val _telemetry = MutableStateFlow(MobileTelemetryUiState())
    val telemetry: StateFlow<MobileTelemetryUiState> = _telemetry.asStateFlow()

    private val _radar = MutableStateFlow(RadarUiState())
    val radar: StateFlow<RadarUiState> = _radar.asStateFlow()

    private val _arena = MutableStateFlow(ArenaHubState())
    val arena: StateFlow<ArenaHubState> = _arena.asStateFlow()

    /** Set by Git radar's "load into ACP" action; the key changes on every hand-off. */
    private val _acpPreload = MutableStateFlow<Pair<Int, String>?>(null)
    val acpPreload: StateFlow<Pair<Int, String>?> = _acpPreload.asStateFlow()
    private var displayedPeer: MobileBridgePeer? = null
    private var telemetryRefresh: Job? = null

    fun isPaired(): Boolean = peer() != null

    fun refreshAll(workdir: String? = null) {
        val target = peer()
        if (displayedPeer != target) {
            displayedPeer = target
            telemetryRefresh?.cancel()
            _telemetry.value = MobileTelemetryUiState()
            _radar.value = RadarUiState()
            _arena.value = ArenaHubState()
            _acpPreload.value = null
        }
        refreshTelemetry()
        refreshCatalog()
        refreshRadar(workdir)
    }

    fun refreshTelemetry() {
        val target = peer()
        if (target == null) {
            _telemetry.value = MobileTelemetryUiState()
            return
        }
        if (telemetryRefresh?.isActive == true) return
        telemetryRefresh = scope.launch {
            val ping = MobileBridgeV2Client.fetchPingMs(target.baseUrl, target.ticket).getOrNull()
            val result = MobileBridgeV2Client.fetchTelemetry(target.baseUrl, target.ticket)
            if (peer() != target) return@launch
            result
                .onSuccess { snap -> _telemetry.update { snap.toUiState(it, ping) } }
                .onFailure { err ->
                    _telemetry.update {
                        it.copy(isConnected = ping != null, pingMs = ping ?: it.pingMs, lastError = err.message)
                    }
                }
        }
    }

    fun refreshCatalog() {
        val target = peer()
        if (target == null) {
            _arena.value = ArenaHubState()
            return
        }
        scope.launch {
            val catalog = MobileBridgeV2Client.fetchCatalog(target.baseUrl, target.ticket)
            val templates = MobileBridgeV2Client.fetchAcpTemplates(target.baseUrl, target.ticket)
            if (peer() != target) return@launch
            _arena.update { state ->
                val (targets, models) = catalog.getOrNull() ?: (state.targets to state.models)
                state.copy(
                    targets = targets,
                    models = models,
                    templates = templates.getOrNull() ?: state.templates,
                    lastError = catalog.exceptionOrNull()?.message ?: templates.exceptionOrNull()?.message,
                )
            }
        }
    }

    fun refreshRadar(workdir: String? = null) {
        val target = peer()
        if (target == null) {
            _radar.value = RadarUiState()
            return
        }
        _radar.update { it.copy(isLoading = true, error = null) }
        scope.launch {
            val result = MobileBridgeV2Client.fetchGitRadar(target.baseUrl, target.ticket, workdir)
            if (peer() != target) return@launch
            result
                .onSuccess { _radar.value = it.toUiState() }
                .onFailure { err -> _radar.update { it.copy(isLoading = false, error = err.message) } }
        }
    }

    fun quickAction(action: String, onResult: ((String) -> Unit)? = null) {
        val target = peer()
        scope.launch {
            val result = when {
                target == null -> Result.failure(IOException("Pair a PC on the local network first"))
                action == "capture_snapshot" -> captureSnapshot(target)
                else -> MobileBridgeV2Client.triggerQuickAction(target.baseUrl, target.ticket, action)
            }
            if (peer() != target) return@launch
            result.onSuccess { msg ->
                _telemetry.update { it.copy(lastActionStatus = msg, lastError = null) }
                onResult?.invoke(msg)
            }.onFailure { err ->
                val msg = err.message ?: "PC bridge action failed"
                _telemetry.update { it.copy(lastActionStatus = null, lastError = msg) }
                onResult?.invoke(msg)
            }
            if (action == "refresh_models") refreshCatalog()
        }
    }

    private suspend fun captureSnapshot(target: MobileBridgePeer): Result<String> {
        val result = MobileBridgeV2Client.captureSnapshot(target.baseUrl, target.ticket)
        return withContext(Dispatchers.IO) {
            result.mapCatching { snapshot ->
                val directory = snapshotsDirectory()
                if (!directory.mkdirs() && !directory.isDirectory) throw IOException("Cannot open snapshot folder")
                val extension = if (snapshot.mimeType == "image/png") ".png" else ".jpg"
                val file = File.createTempFile("tetherpane-", extension, directory)
                try {
                    file.writeBytes(snapshot.bytes)
                } catch (error: IOException) {
                    file.delete()
                    throw error
                }
                "Snapshot saved to ${file.absolutePath}"
            }
        }
    }

    fun runArena(prompt: String, contestants: List<ArenaContestantSpec>, judge: ArenaContestantSpec?) {
        if (_arena.value.arenaRunning) return
        val target = peer() ?: return
        _arena.update { it.copy(arenaRunning = true, lastError = null) }
        scope.launch {
            val result = MobileBridgeV2Client.runArena(target.baseUrl, target.ticket, prompt, contestants, judge)
            if (peer() != target) return@launch
            _arena.update {
                it.copy(
                    arenaRunning = false,
                    lastArenaRun = result.getOrNull() ?: it.lastArenaRun,
                    lastError = result.exceptionOrNull()?.message,
                )
            }
        }
    }

    fun runAcp(prompt: String, templateId: String?, agent: String, model: String) {
        if (_arena.value.acpRunning) return
        val target = peer() ?: return
        _arena.update { it.copy(acpRunning = true, lastError = null) }
        scope.launch {
            val result = MobileBridgeV2Client.runRemoteAcp(target.baseUrl, target.ticket, prompt, templateId, agent, model)
            if (peer() != target) return@launch
            _arena.update {
                it.copy(
                    acpRunning = false,
                    lastAcpSummary = result.getOrNull() ?: it.lastAcpSummary,
                    lastError = result.exceptionOrNull()?.message,
                )
            }
        }
    }

    fun preloadAcp(prompt: String) {
        _acpPreload.update { (it?.first ?: 0).plus(1) to prompt }
    }
}
