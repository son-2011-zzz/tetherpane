package dev.tetherpane.client.v2

import dev.tetherpane.client.core.InputEventDto
import dev.tetherpane.client.core.InputFrame
import dev.tetherpane.client.core.KeyModifiersDto
import dev.tetherpane.client.core.WireProtocol
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** Payloads mirror the host's `mobile.rs` v2 envelope `{ok, server_time_ms, ...}` and hook output. */
class MobileBridgeV2ClientTest {

    @Test
    fun parsesTelemetryEnvelope() {
        val root = JSONObject(
            """
            {"ok": true, "server_time_ms": 1764590000000, "telemetry": {
              "cpu_percent": 12.3, "ram_used_mb": 9000, "ram_total_mb": 16000, "ram_percent": 56.25,
              "commit_used_mb": 12000, "commit_limit_mb": 20000, "commit_free_mb": 8000, "commit_percent": 60.0,
              "disk_free_gb": 120.5, "disk_total_gb": 476.9, "uptime_secs": 93784,
              "battery_percent": null, "ac_online": null, "gpu_name": "NVIDIA RTX 4060",
              "lan_ips": ["192.168.1.20", "10.0.0.4"],
              "ai_processes": [{"name": "claude.exe", "count": 2, "memory_mb": 640}],
              "pressure": "healthy", "sampled_at_ms": 1764590000000}}
            """.trimIndent(),
        )
        val t = MobileBridgeV2Client.parseTelemetryResponse(root)
        assertEquals(12.3, t.cpuPercent, 1e-9)
        assertEquals(16000L, t.ramTotalMb)
        assertEquals(8000L, t.commitFreeMb)
        assertEquals(93784L, t.uptimeSecs)
        assertNull(t.batteryPercent)
        assertNull(t.acOnline)
        assertEquals("NVIDIA RTX 4060", t.gpuName)
        assertEquals(listOf("192.168.1.20", "10.0.0.4"), t.lanIps)
        assertEquals(TelemetryProcess("claude.exe", 2, 640), t.aiProcesses.single())
        assertEquals("healthy", t.pressure)
        assertEquals(1764590000000L, MobileBridgeV2Client.parseServerTimeMs(root))

        val ui = t.toUiState(MobileTelemetryUiState(cpuHistory = listOf(5f)), pingMs = 23)
        assertTrue(ui.isConnected)
        assertEquals(23L, ui.pingMs)
        assertEquals(listOf(5f, 12.3f), ui.cpuHistory)
    }

    @Test
    fun telemetryDefaultsMissingAndNullFields() {
        val t = MobileBridgeV2Client.parseTelemetryResponse(JSONObject("""{"ok": true, "telemetry": {"cpu_percent": null}}"""))
        assertEquals(0.0, t.cpuPercent, 0.0)
        assertEquals(0L, t.ramTotalMb)
        assertTrue(t.lanIps.isEmpty())
        assertEquals("unknown", t.pressure)
    }

    @Test
    fun parsesCatalogInstalledIdesAndModels() {
        val (targets, models) = MobileBridgeV2Client.parseCatalog(
            JSONObject(
                """
                {"ok": true, "server_time_ms": 1, "installed_ides": [
                  {"id": "claude_code", "name": "Claude Code", "kind": "cli", "detected": true, "installed": true,
                   "linked": true, "running": false, "configured_model": "sonnet", "endpoint_reachable": null},
                  {"id": "codex", "name": "Codex", "kind": "cli", "installed": false, "linked": false}],
                 "models": [
                  {"id": "sonnet", "label": "Sonnet", "provider": "anthropic", "agent": "claude_code",
                   "is_default": true, "reachable": true},
                  {"id": "sonnet", "label": "dup", "provider": "anthropic", "agent": "claude_code", "reachable": true},
                  {"id": "", "label": "blank", "agent": "codex"}]}
                """.trimIndent(),
            ),
        )
        assertEquals(listOf("claude_code", "codex"), targets.map { it.id })
        assertTrue(targets[0].installed)
        assertTrue(targets[0].linked)
        assertEquals("sonnet", targets[0].configuredModel)
        assertNull(targets[0].endpointReachable)
        assertFalse(targets[1].installed)
        assertEquals(1, models.size)
        assertEquals(RealModelItem("sonnet", "Sonnet", "anthropic", "claude_code", true), models[0])
        // Only reachable models whose agent is installed are offered in the pickers.
        assertEquals(models, eligibleRealModels(models, targets))
    }

    @Test
    fun emptyCatalogListsParseToEmpty() {
        val (targets, models) = MobileBridgeV2Client.parseCatalog(
            JSONObject("""{"ok": true, "installed_ides": [], "models": []}"""),
        )
        assertTrue(targets.isEmpty())
        assertTrue(models.isEmpty())
    }

    @Test
    fun parsesGitRadarEnvelope() {
        val root = JSONObject(
            """
            {"ok": true, "workdir": "C:\\work\\repo", "radar": {
              "is_git_repo": true, "root": "C:/work/repo", "repo_name": "repo", "branch": "main",
              "head_sha": "abc1234", "head_subject": "Fix bug", "head_time": "2 hours ago",
              "ahead": 1, "behind": 0, "dirty_count": 2, "staged_count": 0, "modified_count": 1,
              "untracked_count": 1, "total_added": 2, "total_deleted": 0, "tech_stack": ["Rust", "Node.js"],
              "files": [{"path": "README.md", "status": "M", "added": 2, "deleted": 0},
                        {"path": "notes.txt", "status": "??", "added": 0, "deleted": 0}],
              "recent_commits": [{"sha": "abc1234", "subject": "Fix bug", "author": "dev", "relative_time": "2 hours ago"}],
              "diff_excerpt": "+hello", "scanned_at_ms": 42}}
            """.trimIndent(),
        )
        val g = MobileBridgeV2Client.parseGitRadarResponse(root)
        assertTrue(g.isGitRepo)
        assertEquals("repo", g.repoName)
        assertEquals(listOf("Rust", "Node.js"), g.techStack)
        assertEquals(GitFileChange("notes.txt", "??", 0, 0), g.files[1])
        assertEquals("2 hours ago", g.recentCommits.single().relativeTime)
        assertEquals("+hello", g.diffExcerpt)

        val ui = g.toUiState()
        assertEquals(1, ui.ahead)
        assertEquals(2, ui.files.size)
        val prompt = buildDiffReviewPrompt("", ui, "en")
        assertTrue(prompt.contains("repo @ main"))
        assertTrue(prompt.contains("```diff\n+hello\n```"))
    }

    @Test
    fun parsesNonRepoGitRadar() {
        val g = MobileBridgeV2Client.parseGitRadarResponse(
            JSONObject("""{"ok": true, "workdir": null, "radar": {"is_git_repo": false, "files": [], "recent_commits": []}}"""),
        )
        assertFalse(g.isGitRepo)
        assertTrue(g.files.isEmpty())
        assertEquals("", g.branch)
    }

    @Test
    fun parsesArenaRunEnvelope() {
        val run = MobileBridgeV2Client.parseArenaResponse(
            JSONObject(
                """
                {"ok": true, "server_time_ms": 5, "arena": {
                  "id": "arena-1", "created_at_ms": 1, "prompt": "What is 2 + 2?", "wall_ms": 2400,
                  "fastest_agent": "codex", "fastest_model": "careful", "winner_model": "careful",
                  "judge": {"agent": "claude_code", "model": "referee", "output": "WINNER: careful",
                            "tokens": 12, "duration_ms": 800, "winner_model": "careful", "error": null},
                  "results": [
                    {"agent": "codex", "model": "careful", "ok": true, "output": "4", "error": null,
                     "duration_ms": 1200, "tokens": 40, "tokens_per_sec": 33.3},
                    {"agent": "agy_cli", "model": "quick", "ok": false, "output": "", "error": "boom",
                     "duration_ms": 0, "tokens": null, "tokens_per_sec": null}]}}
                """.trimIndent(),
            ),
        )
        assertEquals("arena-1", run.id)
        assertEquals(2400L, run.wallMs)
        assertEquals("careful", run.winnerModel)
        assertEquals("referee", run.judge?.model)
        assertNull(run.judge?.error)
        assertEquals(2, run.results.size)
        assertEquals(33.3, run.results[0].tokensPerSec!!, 1e-9)
        assertFalse(run.results[1].ok)
        assertEquals("boom", run.results[1].error)
        assertNull(run.results[1].tokens)
        assertNull(run.results[1].tokensPerSec)
    }

    @Test
    fun parsesAcpTemplates() {
        val templates = MobileBridgeV2Client.parseTemplatesResponse(
            """
            {"ok": true, "server_time_ms": 1, "templates": [
              {"id": "review", "title": "Code review", "category": "quality", "description": "Review a diff",
               "graph": {"nodes": [{"id": "a"}, {"id": "b"}, {"id": "c"}]}},
              {"id": "plan", "name": "Planner", "estimated_steps": 4, "graph_json": "{\"nodes\":[]}"},
              {"title": "missing id"}],
             "history": []}
            """.trimIndent(),
        )
        assertEquals(listOf("review", "plan"), templates.map { it.id })
        assertEquals(3, templates[0].estimatedSteps)
        assertTrue(templates[0].graphJson!!.contains("nodes"))
        assertEquals("Planner", templates[1].title)
        assertEquals(4, templates[1].estimatedSteps)
        assertTrue(MobileBridgeV2Client.parseTemplatesResponse("""{"ok": true, "templates": [], "history": []}""").isEmpty())
    }

    @Test
    fun summarizesAcpRunAndQuickActionResults() {
        assertEquals("done", MobileBridgeV2Client.summarizeAcpRun(JSONObject("""{"ok": true, "result": {"summary": "done"}}""")))
        assertEquals("OK", MobileBridgeV2Client.summarizeAcpRun(JSONObject("""{"ok": true, "result": null}""")))
        assertEquals(
            "Focused",
            MobileBridgeV2Client.parseQuickActionResponse("""{"ok": true, "action": "focus_window", "result": {"message": "Focused"}}"""),
        )
        assertEquals(
            "stop_speaking: OK",
            MobileBridgeV2Client.parseQuickActionResponse("""{"ok": true, "action": "stop_speaking", "result": {}}"""),
        )
        assertTrue("refresh_models" in MobileBridgeV2Client.QUICK_ACTIONS)
        assertFalse("shutdown" in MobileBridgeV2Client.QUICK_ACTIONS)
    }

    @Test
    fun summarizesWorkflowNodeOutputsInExecutionOrder() {
        val root = JSONObject(
            """{"ok":true,"result":{"status":"failed","executed_nodes":["draft","review"],
                "node_outputs":{"review":"partial output","draft":"draft output"},
                "node_meta":{"review":{"error":"Model unavailable"}}}}""",
        )
        assertEquals("failed\n\ndraft output\n\nModel unavailable", MobileBridgeV2Client.summarizeAcpRun(root))
    }

    @Test
    fun parsesCapturedSnapshotBytesFromQuickActionResult() {
        val root = JSONObject(
            """{"ok":true,"action":"capture_snapshot","result":
                {"mime_type":"image/png","screenshot_b64":"iVBORw==","width":320,"height":180}}""",
        )
        val snapshot = MobileBridgeV2Client.parseSnapshotResponse(root)
        assertEquals("image/png", snapshot.mimeType)
        assertArrayEquals(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47), snapshot.bytes)
        assertEquals("capture_snapshot: OK", MobileBridgeV2Client.parseQuickActionResponse(root.toString()))
    }

    @Test
    fun okFalseEnvelopeIsAnError() {
        try {
            MobileBridgeV2Client.checkOk("""{"ok": false, "server_time_ms": 1, "error": "Telemetry is not available on this PC"}""")
            fail("ok=false must throw")
        } catch (e: BridgeV2HttpException) {
            assertEquals("Telemetry is not available on this PC", e.message)
        }
        val okBody = """{"ok": true, "server_time_ms": 1}"""
        assertEquals(okBody, MobileBridgeV2Client.checkOk(okBody))
        assertEquals("[]", MobileBridgeV2Client.checkOk("[]"))
    }

    // Input events must match crates/protocol::InputEvent: `mouse_btn` -> button + pressed,
    // `wheel` -> integer dx/dy. Legacy `action` / `wheel_dx` / `wheel_dy` keys must not be sent.

    @Test
    fun mouseButtonSerializesCanonicalPressed() {
        val frame = JSONObject(
            WireProtocol.encodeTextFrame(InputFrame(seq = 3L, event = InputEventDto.mouseBtn("right", pressed = true, x = 0.25, y = 0.5))),
        )
        assertEquals("input", frame.getString("type"))
        val event = frame.getJSONObject("event")
        assertEquals("mouse_btn", event.getString("kind"))
        assertEquals("right", event.getString("button"))
        assertEquals(true, event.get("pressed"))
        assertEquals(0.25, event.getDouble("x"), 0.0)
        assertFalse(event.has("action"))

        val release = JSONObject(WireProtocol.json.encodeToString(InputEventDto.serializer(), InputEventDto.mouseBtn("left", pressed = false)))
        assertEquals(false, release.get("pressed"))
        assertFalse(release.has("x"))
    }

    @Test
    fun wheelSerializesIntegerDxDy() {
        val event = JSONObject(WireProtocol.json.encodeToString(InputEventDto.serializer(), InputEventDto.wheel(dx = 0, dy = -240)))
        assertEquals("wheel", event.getString("kind"))
        assertTrue(event.get("dx") is Int)
        assertTrue(event.get("dy") is Int)
        assertEquals(0, event.getInt("dx"))
        assertEquals(-240, event.getInt("dy"))
        assertFalse(event.has("wheel_dx"))
        assertFalse(event.has("wheel_dy"))

        val raw = WireProtocol.json.encodeToString(InputEventDto.serializer(), InputEventDto.wheel(dx = 120, dy = 360))
        assertTrue(raw, raw.contains("\"dx\":120") && raw.contains("\"dy\":360"))
        assertEquals(InputEventDto.wheel(dx = 120, dy = 360), WireProtocol.json.decodeFromString(InputEventDto.serializer(), raw))
    }

    @Test
    fun fractionalDragDeltasStayFractional() {
        val raw = WireProtocol.json.encodeToString(
            InputEventDto.serializer(),
            InputEventDto.touchDrag(0.5, 0.5, dx = 0.125, dy = -2.0),
        )
        val event = JSONObject(raw)
        assertEquals(0.125, event.getDouble("dx"), 0.0)
        assertEquals(-2, event.getInt("dy"))
    }

    // Key events must match crates/protocol::InputEvent::Key: named `code`, `pressed`, and a
    // `{ctrl, alt, shift, meta}` modifier object. Legacy `key` / `action` / list modifiers must not be sent.

    @Test
    fun keySerializesCanonicalCodePressedAndModifierObject() {
        val frame = JSONObject(
            WireProtocol.encodeTextFrame(
                InputFrame(seq = 5L, event = InputEventDto.key("KeyC", pressed = true, modifiers = KeyModifiersDto(ctrl = true))),
            ),
        )
        val event = frame.getJSONObject("event")
        assertEquals("key", event.getString("kind"))
        assertTrue(event.get("code") is String)
        assertEquals("KeyC", event.getString("code"))
        assertEquals(true, event.get("pressed"))
        val mods = event.getJSONObject("modifiers")
        assertEquals(true, mods.getBoolean("ctrl"))
        assertEquals(false, mods.getBoolean("alt"))
        assertEquals(false, mods.getBoolean("shift"))
        assertEquals(false, mods.getBoolean("meta"))
        assertFalse(event.has("key"))
        assertFalse(event.has("action"))

        val plain = JSONObject(WireProtocol.json.encodeToString(InputEventDto.serializer(), InputEventDto.key("Escape", pressed = false)))
        assertEquals("Escape", plain.getString("code"))
        assertEquals(false, plain.get("pressed"))
        assertFalse(plain.has("modifiers"))
    }

    @Test
    fun shortcutWrapsKeyInModifierPressesWithCanonicalCodes() {
        val events = InputEventDto.shortcut("c", listOf("ctrl"))
        assertEquals(listOf("ControlLeft", "KeyC", "KeyC", "ControlLeft"), events.map { it.code })
        assertEquals(listOf(true, true, false, false), events.map { it.pressed })
        assertTrue(events.all { it.kind == InputEventDto.KIND_KEY && it.modifiers == KeyModifiersDto(ctrl = true) })

        val altTab = InputEventDto.shortcut("Tab", listOf("alt"))
        assertEquals(listOf("AltLeft", "Tab", "Tab", "AltLeft"), altTab.map { it.code })

        val esc = InputEventDto.shortcut("Escape")
        assertEquals(listOf("Escape", "Escape"), esc.map { it.code })
        assertEquals(listOf(true, false), esc.map { it.pressed })
        assertNull(esc[0].modifiers)

        assertEquals("Digit7", InputEventDto.canonicalKeyCode("7"))
        assertEquals("KeyV", InputEventDto.canonicalKeyCode("V"))
        assertEquals("Space", InputEventDto.canonicalKeyCode(" "))
        assertEquals("Delete", InputEventDto.canonicalKeyCode("Delete"))
        assertEquals(KeyModifiersDto(alt = true, meta = true), KeyModifiersDto.fromNames(listOf("Alt", "win", "bogus")))
    }

    @Test
    fun textSerializesUnderTextKey() {
        val raw = WireProtocol.json.encodeToString(InputEventDto.serializer(), InputEventDto.utf8Text("Xin chào 🚀"))
        val event = JSONObject(raw)
        assertEquals("text", event.getString("kind"))
        assertEquals("Xin chào 🚀", event.getString("text"))
        assertFalse(event.has("utf8"))
    }
}
