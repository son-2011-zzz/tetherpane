package dev.tetherpane.client.v2

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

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
 * failures surface as error text and nothing is invented. [baseUrl] / [ticket] are re-read on each
 * call so a new pairing takes effect without rebuilding the hub.
 */
class MobileV2Hub(
    private val scope: CoroutineScope,
    private val baseUrl: () -> String,
    private val ticket: () -> String,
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

    fun isPaired(): Boolean = ticket().isNotBlank()

    fun refreshAll(workdir: String? = null) {
        refreshTelemetry()
        refreshCatalog()
        refreshRadar(workdir)
    }

    fun refreshTelemetry() {
        if (!isPaired()) {
            _telemetry.update { it.copy(isConnected = false) }
            return
        }
        scope.launch {
            val url = baseUrl()
            val token = ticket()
            val ping = MobileBridgeV2Client.fetchPingMs(url, token).getOrNull()
            MobileBridgeV2Client.fetchTelemetry(url, token)
                .onSuccess { snap -> _telemetry.update { snap.toUiState(it, ping) } }
                .onFailure { err ->
                    _telemetry.update {
                        it.copy(isConnected = ping != null, pingMs = ping ?: it.pingMs, lastError = err.message)
                    }
                }
        }
    }

    fun refreshCatalog() {
        if (!isPaired()) return
        scope.launch {
            val url = baseUrl()
            val token = ticket()
            val catalog = MobileBridgeV2Client.fetchCatalog(url, token)
            val templates = MobileBridgeV2Client.fetchAcpTemplates(url, token)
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
        if (!isPaired()) {
            _radar.value = RadarUiState()
            return
        }
        _radar.update { it.copy(isLoading = true, error = null) }
        scope.launch {
            MobileBridgeV2Client.fetchGitRadar(baseUrl(), ticket(), workdir)
                .onSuccess { _radar.value = it.toUiState() }
                .onFailure { err -> _radar.update { it.copy(isLoading = false, error = err.message) } }
        }
    }

    fun quickAction(action: String) {
        scope.launch {
            MobileBridgeV2Client.triggerQuickAction(baseUrl(), ticket(), action)
                .onSuccess { msg -> _telemetry.update { it.copy(lastActionStatus = msg, lastError = null) } }
                .onFailure { err -> _telemetry.update { it.copy(lastActionStatus = null, lastError = err.message) } }
            if (action == "refresh_models") refreshCatalog()
        }
    }

    fun runArena(prompt: String, contestants: List<ArenaContestantSpec>, judge: ArenaContestantSpec?) {
        if (_arena.value.arenaRunning) return
        _arena.update { it.copy(arenaRunning = true, lastError = null) }
        scope.launch {
            val result = MobileBridgeV2Client.runArena(baseUrl(), ticket(), prompt, contestants, judge)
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
        _arena.update { it.copy(acpRunning = true, lastError = null) }
        scope.launch {
            val result = MobileBridgeV2Client.runRemoteAcp(baseUrl(), ticket(), prompt, templateId, agent, model)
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
