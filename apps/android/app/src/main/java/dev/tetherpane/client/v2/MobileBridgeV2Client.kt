package dev.tetherpane.client.v2

import dev.tetherpane.client.core.WireProtocol
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.Base64
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// ---------------------------------------------------------------------------
// v2 data model (mirrors the snake_case JSON emitted by the Windows host)
// ---------------------------------------------------------------------------

data class RealIdeTarget(
    val id: String,
    val name: String,
    val kind: String,
    val installed: Boolean,
    val linked: Boolean,
    val configuredModel: String?,
    val endpointReachable: Boolean?,
)

data class RealModelItem(
    val id: String,
    val label: String,
    val provider: String,
    val agent: String,
    val reachable: Boolean,
)

data class TelemetryProcess(
    val name: String,
    val count: Int,
    val memoryMb: Long,
)

data class TelemetrySnapshot(
    val cpuPercent: Double,
    val ramUsedMb: Long,
    val ramTotalMb: Long,
    val ramPercent: Double,
    val commitUsedMb: Long,
    val commitLimitMb: Long,
    val commitFreeMb: Long,
    val commitPercent: Double,
    val diskFreeGb: Double,
    val diskTotalGb: Double,
    val uptimeSecs: Long,
    val batteryPercent: Int?,
    val acOnline: Boolean?,
    val gpuName: String?,
    val lanIps: List<String>,
    val aiProcesses: List<TelemetryProcess>,
    val pressure: String,
    val sampledAtMs: Long,
)

data class GitFileChange(
    val path: String,
    val status: String,
    val added: Long,
    val deleted: Long,
)

data class GitCommitItem(
    val sha: String,
    val subject: String,
    val author: String,
    val relativeTime: String,
)

data class GitRadarSnapshot(
    val isGitRepo: Boolean,
    val root: String,
    val repoName: String,
    val branch: String,
    val headSha: String,
    val headSubject: String,
    val headTime: String,
    val ahead: Long,
    val behind: Long,
    val dirtyCount: Int,
    val stagedCount: Int,
    val modifiedCount: Int,
    val untrackedCount: Int,
    val totalAdded: Long,
    val totalDeleted: Long,
    val techStack: List<String>,
    val files: List<GitFileChange>,
    val recentCommits: List<GitCommitItem>,
    val diffExcerpt: String,
    val scannedAtMs: Long,
)

data class AcpBlueprintTemplate(
    val id: String,
    val title: String,
    val category: String,
    val description: String,
    val estimatedSteps: Int,
    val graphJson: String?,
)

data class ArenaContestantSpec(
    val agent: String,
    val model: String,
)

data class ArenaContestantResult(
    val agent: String,
    val model: String,
    val ok: Boolean,
    val output: String,
    val error: String?,
    val durationMs: Long,
    val tokens: Long?,
    val tokensPerSec: Double?,
)

data class ArenaJudgeVerdict(
    val agent: String,
    val model: String,
    val output: String,
    val tokens: Long?,
    val durationMs: Long,
    val winnerModel: String?,
    val error: String?,
)

data class ArenaRunResult(
    val id: String,
    val prompt: String,
    val wallMs: Long,
    val fastestAgent: String?,
    val fastestModel: String?,
    val winnerModel: String?,
    val judge: ArenaJudgeVerdict?,
    val results: List<ArenaContestantResult>,
)

internal data class CapturedSnapshot(val mimeType: String, val bytes: ByteArray)

/** HTTP error returned by the PC bridge, with the status code preserved for the UI. */
class BridgeV2HttpException(val code: Int, message: String) : IOException(message)

/**
 * Coroutine HTTP client for the `/api/mobile/v2` routes served by the paired PC on
 * port 19420. Authenticates the same way as [dev.tetherpane.client.core.RemoteTransportClient]
 * on the LAN path (`X-Peer-Ticket`). Every call runs on [Dispatchers.IO].
 */
object MobileBridgeV2Client {
    private const val V2 = "/api/mobile/v2"
    private const val CONNECT_TIMEOUT_MS = 5_000
    private const val READ_TIMEOUT_MS = 20_000
    private const val LONG_READ_TIMEOUT_MS = 15 * 60_000

    // The live arena handler has a lower limit than the HTTP router.
    internal const val MAX_ARENA_CONTESTANTS = 4

    /** Mirrors `QUICK_ACTIONS` in the host's `mobile.rs`; anything else is rejected with HTTP 400. */
    val QUICK_ACTIONS: Set<String> = setOf(
        "focus_window", "lock_input", "unlock_input", "refresh_models", "stop_speaking", "capture_snapshot",
    )

    suspend fun fetchPingMs(baseUrl: String, token: String): Result<Long> = io {
        val started = System.nanoTime()
        request(baseUrl, token, "GET", "$V2/ping")
        (System.nanoTime() - started) / 1_000_000L
    }

    suspend fun fetchCatalog(
        baseUrl: String,
        token: String,
    ): Result<Pair<List<RealIdeTarget>, List<RealModelItem>>> = io {
        parseCatalog(JSONObject(request(baseUrl, token, "GET", "$V2/catalog")))
    }

    suspend fun fetchTelemetry(baseUrl: String, token: String): Result<TelemetrySnapshot> = io {
        parseTelemetryResponse(JSONObject(request(baseUrl, token, "GET", "$V2/telemetry")))
    }

    suspend fun fetchGitRadar(
        baseUrl: String,
        token: String,
        workdir: String?,
    ): Result<GitRadarSnapshot> = io {
        val query = workdir?.takeIf { it.isNotBlank() }
            ?.let { "?workdir=" + URLEncoder.encode(it, "UTF-8") }
            .orEmpty()
        parseGitRadarResponse(JSONObject(request(baseUrl, token, "GET", "$V2/git-radar$query")))
    }

    suspend fun fetchAcpTemplates(
        baseUrl: String,
        token: String,
    ): Result<List<AcpBlueprintTemplate>> = io {
        parseTemplatesResponse(request(baseUrl, token, "GET", "$V2/acp/templates"))
    }

    suspend fun runRemoteAcp(
        baseUrl: String,
        token: String,
        prompt: String,
        templateId: String?,
        agent: String,
        model: String,
    ): Result<String> = io {
        val body = JSONObject().put("prompt", prompt)
        if (templateId.isNullOrBlank()) {
            body.put("agent", agent).put("model", model)
        } else {
            body.put("template_id", templateId)
        }
        summarizeAcpRun(JSONObject(request(baseUrl, token, "POST", "$V2/acp/run", body, LONG_READ_TIMEOUT_MS)))
    }

    suspend fun runArena(
        baseUrl: String,
        token: String,
        prompt: String,
        contestants: List<ArenaContestantSpec>,
        judge: ArenaContestantSpec?,
    ): Result<ArenaRunResult> = io {
        require(contestants.size in 1..MAX_ARENA_CONTESTANTS) {
            "Arena needs 1 to $MAX_ARENA_CONTESTANTS contestants"
        }
        val list = JSONArray()
        contestants.forEach { list.put(specJson(it)) }
        val body = JSONObject().put("prompt", prompt).put("contestants", list)
        if (judge != null) body.put("judge", specJson(judge))
        parseArenaResponse(JSONObject(request(baseUrl, token, "POST", "$V2/arena/run", body, LONG_READ_TIMEOUT_MS)))
    }

    suspend fun triggerQuickAction(
        baseUrl: String,
        token: String,
        action: String,
        payload: JSONObject? = null,
    ): Result<String> = io {
        require(action in QUICK_ACTIONS) { "Unsupported quick action `$action`" }
        val body = JSONObject().put("action", action)
        if (payload != null) body.put("payload", payload)
        parseQuickActionResponse(request(baseUrl, token, "POST", "$V2/quick-action", body))
    }

    internal suspend fun captureSnapshot(baseUrl: String, token: String): Result<CapturedSnapshot> = io {
        val body = JSONObject().put("action", "capture_snapshot")
        parseSnapshotResponse(JSONObject(request(baseUrl, token, "POST", "$V2/quick-action", body)))
    }

    // -----------------------------------------------------------------------
    // Transport
    // -----------------------------------------------------------------------

    private suspend fun <T> io(block: () -> T): Result<T> =
        withContext(Dispatchers.IO) { runCatching(block) }

    private fun normalizeBase(baseUrl: String): String {
        val trimmed = baseUrl.trim().trimEnd('/')
        require(trimmed.isNotEmpty()) { "PC bridge address is empty" }
        return if (trimmed.contains("://")) trimmed else "http://$trimmed"
    }

    private fun request(
        baseUrl: String,
        token: String,
        method: String,
        path: String,
        body: JSONObject? = null,
        readTimeoutMs: Int = READ_TIMEOUT_MS,
    ): String {
        val conn = URL(normalizeBase(baseUrl) + path).openConnection() as HttpURLConnection
        try {
            conn.requestMethod = method
            conn.connectTimeout = CONNECT_TIMEOUT_MS
            conn.readTimeout = readTimeoutMs
            conn.useCaches = false
            conn.instanceFollowRedirects = false
            conn.setRequestProperty("Accept", "application/json")
            if (token.isNotBlank()) {
                conn.setRequestProperty(WireProtocol.HEADER_PEER_TICKET, token)
            }
            if (body != null) {
                val bytes = body.toString().toByteArray(Charsets.UTF_8)
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                conn.setFixedLengthStreamingMode(bytes.size)
                conn.outputStream.use { it.write(bytes) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            if (code !in 200..299) throw BridgeV2HttpException(code, errorMessage(code, text))
            return checkOk(text.ifBlank { "{}" })
        } finally {
            conn.disconnect()
        }
    }

    private fun errorMessage(code: Int, text: String): String {
        val detail = runCatching { JSONObject(text) }.getOrNull()
            ?.let { str(it, "error") ?: str(it, "message") }
            ?: text.take(240).ifBlank { null }
        val prefix = when (code) {
            401, 403 -> "PC bridge rejected the pairing token (HTTP $code)"
            404 -> "PC bridge does not expose this v2 route (HTTP 404)"
            503 -> "Feature not available on this PC (HTTP 503)"
            else -> "PC bridge error (HTTP $code)"
        }
        return if (detail == null) prefix else "$prefix: $detail"
    }

    /**
     * Every v2 reply is `{ok, server_time_ms, ...}`. A 2xx body with `ok: false` is still a failure;
     * bodies without `ok` (or non-objects) pass through unchanged.
     */
    internal fun checkOk(text: String): String {
        val obj = runCatching { JSONObject(text) }.getOrNull() ?: return text
        if (obj.has("ok") && !obj.isNull("ok") && !obj.optBoolean("ok", true)) {
            throw BridgeV2HttpException(200, str(obj, "error") ?: str(obj, "message") ?: "PC bridge reported ok=false")
        }
        return text
    }

    /** `server_time_ms` from a `/ping` (or any v2) reply; 0 when absent. */
    internal fun parseServerTimeMs(root: JSONObject): Long = long(root, "server_time_ms")

    internal fun parseTelemetryResponse(root: JSONObject): TelemetrySnapshot =
        parseTelemetry(unwrap(root, "telemetry", "snapshot"))

    internal fun parseGitRadarResponse(root: JSONObject): GitRadarSnapshot =
        parseGitRadar(unwrap(root, "radar", "git_radar"))

    internal fun parseArenaResponse(root: JSONObject): ArenaRunResult =
        parseArenaRun(unwrap(root, "arena", "run"))

    /** `/acp/templates` -> `{templates: [...], history: [...]}`; a bare array is accepted too. */
    internal fun parseTemplatesResponse(raw: String): List<AcpBlueprintTemplate> {
        val trimmed = raw.trim()
        val array = if (trimmed.startsWith("[")) JSONArray(trimmed) else {
            val root = JSONObject(trimmed)
            root.optJSONArray("templates") ?: root.optJSONArray("blueprints") ?: JSONArray()
        }
        return objects(array).map(::parseTemplate).filter { it.id.isNotBlank() }
    }

    /** `/acp/run` -> `{result: ...}`; returns the most readable text the host produced. */
    internal fun summarizeAcpRun(root: JSONObject): String {
        val result = root.opt("result")
        return when (result) {
            is JSONObject -> {
                val status = str(result, "status")
                val detail = str(result, "summary") ?: str(result, "output") ?: str(result, "message")
                val outputs = result.optJSONObject("node_outputs")
                val metadata = result.optJSONObject("node_meta")
                val steps = strings(result.optJSONArray("executed_nodes")).mapNotNull { id ->
                    metadata?.optJSONObject(id)?.let { str(it, "error") }
                        ?: outputs?.let { str(it, id) }
                }
                listOfNotNull(status, detail).plus(steps).joinToString("\n\n").ifBlank { result.toString() }
            }
            is String -> result.ifBlank { "OK" }
            null, JSONObject.NULL -> "OK"
            else -> result.toString()
        }
    }

    /** `/quick-action` -> `{action, result}` where `result` is whatever the host hook returned. */
    internal fun parseQuickActionResponse(raw: String): String {
        val root = runCatching { JSONObject(raw) }.getOrNull() ?: return raw
        val result = root.opt("result")
        val detail = when (result) {
            is JSONObject -> str(result, "message") ?: str(result, "status")
            is String -> result.takeIf { it.isNotBlank() }
            null, JSONObject.NULL -> null
            else -> result.toString()
        }
        val action = str(root, "action")
        return detail ?: str(root, "message") ?: action?.let { "$it: OK" } ?: "OK"
    }

    internal fun parseSnapshotResponse(root: JSONObject): CapturedSnapshot {
        val result = root.optJSONObject("result") ?: throw IOException("PC bridge returned no snapshot")
        val mimeType = str(result, "mime_type")
        if (mimeType != "image/png" && mimeType != "image/jpeg") {
            throw IOException("PC bridge returned an unsupported snapshot format")
        }
        val encoded = str(result, "screenshot_b64") ?: throw IOException("PC bridge returned an empty snapshot")
        return CapturedSnapshot(mimeType, Base64.getDecoder().decode(encoded))
    }

    private fun specJson(spec: ArenaContestantSpec): JSONObject =
        JSONObject().put("agent", spec.agent).put("model", spec.model)

    // -----------------------------------------------------------------------
    // Parsing (tolerant of `{ok, data}` wrappers, missing keys and JSON null)
    // -----------------------------------------------------------------------

    private fun unwrap(root: JSONObject, vararg keys: String): JSONObject {
        for (key in keys) root.optJSONObject(key)?.let { return it }
        return root.optJSONObject("data") ?: root
    }

    private fun objects(array: JSONArray?): List<JSONObject> {
        if (array == null) return emptyList()
        return (0 until array.length()).mapNotNull { array.optJSONObject(it) }
    }

    private fun strings(array: JSONArray?): List<String> {
        if (array == null) return emptyList()
        return (0 until array.length()).mapNotNull { i ->
            if (array.isNull(i)) null else array.optString(i).takeIf { it.isNotBlank() }
        }
    }

    private fun str(o: JSONObject, key: String): String? =
        if (!o.has(key) || o.isNull(key)) null else o.optString(key).takeIf { it.isNotBlank() }

    private fun text(o: JSONObject, key: String): String = str(o, key).orEmpty()

    private fun long(o: JSONObject, key: String): Long =
        if (o.isNull(key)) 0L else o.optLong(key, 0L)

    private fun longOrNull(o: JSONObject, key: String): Long? =
        if (!o.has(key) || o.isNull(key)) null else o.optLong(key)

    private fun double(o: JSONObject, key: String): Double =
        if (o.isNull(key)) 0.0 else o.optDouble(key, 0.0).takeUnless { it.isNaN() } ?: 0.0

    private fun doubleOrNull(o: JSONObject, key: String): Double? =
        if (!o.has(key) || o.isNull(key)) null else o.optDouble(key).takeUnless { it.isNaN() }

    private fun bool(o: JSONObject, key: String): Boolean =
        !o.isNull(key) && o.optBoolean(key, false)

    private fun boolOrNull(o: JSONObject, key: String): Boolean? =
        if (!o.has(key) || o.isNull(key)) null else o.optBoolean(key)

    internal fun parseCatalog(root: JSONObject): Pair<List<RealIdeTarget>, List<RealModelItem>> {
        val data = unwrap(root, "catalog")
        val targetsArray = data.optJSONArray("installed_ides") ?: data.optJSONArray("targets")
            ?: data.optJSONArray("ide_targets")
            ?: data.optJSONArray("ides") ?: data.optJSONArray("installed_targets")
        val targets = objects(targetsArray).map { t ->
            RealIdeTarget(
                id = text(t, "id"),
                name = str(t, "name") ?: text(t, "id"),
                kind = text(t, "kind"),
                installed = bool(t, "installed") || bool(t, "detected"),
                linked = bool(t, "linked"),
                configuredModel = str(t, "configured_model"),
                endpointReachable = boolOrNull(t, "endpoint_reachable"),
            )
        }.filter { it.id.isNotBlank() }

        val models = mutableListOf<RealModelItem>()
        objects(data.optJSONArray("models")).forEach { models += parseModel(it, null) }
        data.optJSONObject("groups")?.let { groups ->
            groups.keys().forEach { group ->
                val array = groups.optJSONArray(group) ?: groups.optJSONObject(group)?.optJSONArray("models")
                objects(array).forEach { models += parseModel(it, group) }
            }
        }
        return targets to models.filter { it.id.isNotBlank() }.distinctBy { it.agent + "\u0000" + it.id }
    }

    private fun parseModel(m: JSONObject, groupAgent: String?): RealModelItem = RealModelItem(
        id = text(m, "id"),
        label = str(m, "label") ?: text(m, "id"),
        provider = text(m, "provider"),
        agent = str(m, "agent") ?: groupAgent.orEmpty(),
        reachable = bool(m, "reachable"),
    )

    internal fun parseTelemetry(t: JSONObject): TelemetrySnapshot = TelemetrySnapshot(
        cpuPercent = double(t, "cpu_percent"),
        ramUsedMb = long(t, "ram_used_mb"),
        ramTotalMb = long(t, "ram_total_mb"),
        ramPercent = double(t, "ram_percent"),
        commitUsedMb = long(t, "commit_used_mb"),
        commitLimitMb = long(t, "commit_limit_mb"),
        commitFreeMb = long(t, "commit_free_mb"),
        commitPercent = double(t, "commit_percent"),
        diskFreeGb = double(t, "disk_free_gb"),
        diskTotalGb = double(t, "disk_total_gb"),
        uptimeSecs = long(t, "uptime_secs"),
        batteryPercent = longOrNull(t, "battery_percent")?.toInt(),
        acOnline = boolOrNull(t, "ac_online"),
        gpuName = str(t, "gpu_name"),
        lanIps = strings(t.optJSONArray("lan_ips")),
        aiProcesses = objects(t.optJSONArray("ai_processes")).map { p ->
            TelemetryProcess(text(p, "name"), long(p, "count").toInt(), long(p, "memory_mb"))
        },
        pressure = str(t, "pressure") ?: "unknown",
        sampledAtMs = long(t, "sampled_at_ms"),
    )

    internal fun parseGitRadar(g: JSONObject): GitRadarSnapshot = GitRadarSnapshot(
        isGitRepo = bool(g, "is_git_repo"),
        root = text(g, "root"),
        repoName = text(g, "repo_name"),
        branch = text(g, "branch"),
        headSha = text(g, "head_sha"),
        headSubject = text(g, "head_subject"),
        headTime = text(g, "head_time"),
        ahead = long(g, "ahead"),
        behind = long(g, "behind"),
        dirtyCount = long(g, "dirty_count").toInt(),
        stagedCount = long(g, "staged_count").toInt(),
        modifiedCount = long(g, "modified_count").toInt(),
        untrackedCount = long(g, "untracked_count").toInt(),
        totalAdded = long(g, "total_added"),
        totalDeleted = long(g, "total_deleted"),
        techStack = strings(g.optJSONArray("tech_stack")),
        files = objects(g.optJSONArray("files")).map { f ->
            GitFileChange(text(f, "path"), text(f, "status"), long(f, "added"), long(f, "deleted"))
        },
        recentCommits = objects(g.optJSONArray("recent_commits")).map { c ->
            GitCommitItem(text(c, "sha"), text(c, "subject"), text(c, "author"), text(c, "relative_time"))
        },
        diffExcerpt = text(g, "diff_excerpt"),
        scannedAtMs = long(g, "scanned_at_ms"),
    )

    internal fun parseTemplate(t: JSONObject): AcpBlueprintTemplate {
        val graph = t.opt("graph")
        val graphJson = when {
            graph is JSONObject || graph is JSONArray -> graph.toString()
            else -> str(t, "graph_json") ?: str(t, "graph")
        }
        val steps = longOrNull(t, "estimated_steps")
            ?: (graph as? JSONObject)?.optJSONArray("nodes")?.length()?.toLong()
            ?: 0L
        return AcpBlueprintTemplate(
            id = text(t, "id"),
            title = str(t, "title") ?: str(t, "name") ?: text(t, "id"),
            category = text(t, "category"),
            description = text(t, "description"),
            estimatedSteps = steps.toInt(),
            graphJson = graphJson,
        )
    }

    internal fun parseArenaRun(r: JSONObject): ArenaRunResult = ArenaRunResult(
        id = text(r, "id"),
        prompt = text(r, "prompt"),
        wallMs = long(r, "wall_ms"),
        fastestAgent = str(r, "fastest_agent"),
        fastestModel = str(r, "fastest_model"),
        winnerModel = str(r, "winner_model"),
        judge = r.optJSONObject("judge")?.let { j ->
            ArenaJudgeVerdict(
                agent = text(j, "agent"),
                model = text(j, "model"),
                output = text(j, "output"),
                tokens = longOrNull(j, "tokens"),
                durationMs = long(j, "duration_ms"),
                winnerModel = str(j, "winner_model"),
                error = str(j, "error"),
            )
        },
        results = objects(r.optJSONArray("results")).map { c ->
            ArenaContestantResult(
                agent = text(c, "agent"),
                model = text(c, "model"),
                ok = bool(c, "ok"),
                output = text(c, "output"),
                error = str(c, "error"),
                durationMs = long(c, "duration_ms"),
                tokens = longOrNull(c, "tokens"),
                tokensPerSec = doubleOrNull(c, "tokens_per_sec"),
            )
        },
    )
}
