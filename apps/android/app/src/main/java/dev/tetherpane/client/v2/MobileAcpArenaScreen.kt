@file:OptIn(ExperimentalLayoutApi::class, ExperimentalMaterial3Api::class)

package dev.tetherpane.client.v2

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AccountTree
import androidx.compose.material.icons.filled.Bolt
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.EmojiEvents
import androidx.compose.material.icons.filled.ErrorOutline
import androidx.compose.material.icons.filled.Gavel
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Locale

// Obsidian AMOLED palette, local to this screen so it has no dependency on the app theme.
private val Obsidian = Color(0xFF070A12)
private val Glass = Color(0xFF0F172A)
private val GlassBorder = Color(0xFF1E293B)
private val Amber = Color(0xFFF59E0B)
private val Cyan = Color(0xFF38BDF8)
private val Emerald = Color(0xFF34D399)
private val Rose = Color(0xFFF87171)
private val TextHi = Color(0xFFE2E8F0)
private val TextLo = Color(0xFF94A3B8)
private val PanelShape = RoundedCornerShape(16.dp)

/** Bilingual string picker: Vietnamese by default, English when `language` starts with "en". */
private class Tr(language: String) {
    private val en = language.startsWith("en", ignoreCase = true)
    fun s(vi: String, english: String): String = if (en) english else vi
}

private fun RealModelItem.key(): String = "$agent::$id"

private fun ArenaContestantSpec.matches(model: RealModelItem): Boolean =
    agent == model.agent && this.model == model.id

/**
 * Models the arena and ACP pickers may offer: reachable on the PC, bound to an agent, and
 * that agent's IDE target installed. When the host sent no targets at all, reachability
 * alone decides.
 */
internal fun eligibleRealModels(
    models: List<RealModelItem>,
    targets: List<RealIdeTarget>,
): List<RealModelItem> {
    val installed = targets.filter { it.installed }.map { it.id.lowercase(Locale.ROOT) }.toSet()
    return models.filter { m ->
        m.reachable && m.agent.isNotBlank() &&
            (targets.isEmpty() || m.agent.lowercase(Locale.ROOT) in installed)
    }
}

private fun formatMs(ms: Long): String =
    if (ms >= 1_000) String.format(Locale.US, "%.2fs", ms / 1000.0) else "${ms}ms"

private fun formatRate(rate: Double?): String =
    rate?.let { String.format(Locale.US, "%.1f tok/s", it) } ?: "— tok/s"

@Composable
fun MobileAcpArenaScreen(
    catalogModels: List<RealModelItem>,
    installedTargets: List<RealIdeTarget>,
    templates: List<AcpBlueprintTemplate>,
    arenaRunning: Boolean,
    acpRunning: Boolean,
    lastArenaRun: ArenaRunResult?,
    lastAcpSummary: String?,
    lastError: String?,
    initialMode: String = "arena",
    language: String = "vi",
    preloadPrompt: String? = null,
    preloadKey: Int = 0,
    onRefreshCatalog: () -> Unit,
    onRunArena: (prompt: String, contestants: List<ArenaContestantSpec>, judge: ArenaContestantSpec?) -> Unit,
    onRunAcp: (prompt: String, templateId: String?, agent: String, model: String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tr = remember(language) { Tr(language) }
    var mode by rememberSaveable { mutableStateOf(if (initialMode == "acp") "acp" else "arena") }
    // A new preloadKey (e.g. a Git radar diff handed over) opens the ACP pipeline with that prompt.
    LaunchedEffect(preloadKey) {
        if (preloadKey != 0 && !preloadPrompt.isNullOrBlank()) mode = "acp"
    }
    val liveModels = remember(catalogModels, installedTargets) {
        eligibleRealModels(catalogModels, installedTargets)
    }

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(Obsidian)
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp, vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(tr.s("Trung tâm AI từ xa", "Remote AI hub"), color = TextHi, fontSize = 20.sp, fontWeight = FontWeight.Bold)
                Text(
                    tr.s("${liveModels.size} model thật sẵn sàng trên PC", "${liveModels.size} real models ready on the PC"),
                    color = TextLo,
                    fontSize = 12.sp,
                )
            }
            IconButton(onClick = onRefreshCatalog) {
                Icon(Icons.Filled.Refresh, contentDescription = tr.s("Làm mới", "Refresh"), tint = Cyan)
            }
        }
        ModeSwitcher(mode = mode, tr = tr, onSelect = { mode = it })
        if (!lastError.isNullOrBlank()) ErrorBanner(lastError)
        if (mode == "arena") {
            ArenaPanel(liveModels, arenaRunning, lastArenaRun, tr, onRefreshCatalog, onRunArena)
        } else {
            AcpPanel(liveModels, installedTargets, templates, acpRunning, lastAcpSummary, tr, onRefreshCatalog, onRunAcp, preloadPrompt, preloadKey)
        }
    }
}

@Composable
private fun ArenaPanel(
    liveModels: List<RealModelItem>,
    running: Boolean,
    lastRun: ArenaRunResult?,
    tr: Tr,
    onRefresh: () -> Unit,
    onRunArena: (String, List<ArenaContestantSpec>, ArenaContestantSpec?) -> Unit,
) {
    var selected by remember { mutableStateOf(emptySet<String>()) }
    var judgeKey by remember { mutableStateOf<String?>(null) }
    var prompt by rememberSaveable { mutableStateOf("") }
    // Drop selections whose model disappeared from the live catalog.
    val contestants = liveModels.filter { it.key() in selected }
    val judge = liveModels.firstOrNull { it.key() == judgeKey }
    val limit = MobileBridgeV2Client.MAX_ARENA_CONTESTANTS

    GlassPanel {
        SectionTitle(tr.s("Thí sinh", "Contestants"), tr.s("${contestants.size}/$limit đã chọn", "${contestants.size}/$limit selected"))
        if (liveModels.isEmpty()) {
            EmptyState(tr, onRefresh)
        } else {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                liveModels.forEach { m ->
                    val key = m.key()
                    ModelChip(m, key in selected, Cyan, enabled = key in selected || contestants.size < limit) {
                        val available = contestants.map { it.key() }.toSet()
                        selected = if (key in available) available - key else available + key
                    }
                }
            }
            Spacer(Modifier.height(14.dp))
            SectionTitle(tr.s("Giám khảo (tuỳ chọn)", "Judge (optional)"), judge?.label ?: tr.s("Không", "None"))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                liveModels.forEach { m ->
                    val key = m.key()
                    ModelChip(m, key == judgeKey, Amber) { judgeKey = if (key == judgeKey) null else key }
                }
            }
        }
        Spacer(Modifier.height(14.dp))
        PromptField(prompt, { prompt = it }, tr.s("Đề bài cho các model", "Prompt for the models"), !running)
        Spacer(Modifier.height(12.dp))
        LaunchButton(
            label = if (running) tr.s("Đang thi đấu…", "Battle running…") else tr.s("Bắt đầu thi đấu", "Start battle"),
            enabled = !running && prompt.isNotBlank() && contestants.isNotEmpty(),
            running = running,
            accent = Amber,
        ) {
            onRunArena(prompt.trim(), contestants.map { ArenaContestantSpec(it.agent, it.id) }, judge?.let { ArenaContestantSpec(it.agent, it.id) })
        }
    }
    if (lastRun != null) ArenaResults(lastRun, liveModels, tr)
}

@Composable
private fun ArenaResults(run: ArenaRunResult, liveModels: List<RealModelItem>, tr: Tr) {
    fun labelOf(agent: String, model: String): String =
        liveModels.firstOrNull { ArenaContestantSpec(agent, model).matches(it) }?.label ?: model

    GlassPanel {
        SectionTitle(tr.s("Kết quả trận đấu", "Battle results"), formatMs(run.wallMs))
        run.winnerModel?.let { InfoLine(Icons.Filled.EmojiEvents, Amber, tr.s("Thắng: $it", "Winner: $it")) }
        run.fastestModel?.let { InfoLine(Icons.Filled.Bolt, Cyan, tr.s("Nhanh nhất: $it", "Fastest: $it")) }
    }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = if (maxWidth >= 600.dp) 2 else 1
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            run.results.chunked(columns).forEach { row ->
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    row.forEach { result ->
                        BattleCard(
                            result = result,
                            label = labelOf(result.agent, result.model),
                            isWinner = run.winnerModel.equals(result.model, ignoreCase = true),
                            isFastest = run.fastestModel == result.model && run.fastestAgent == result.agent,
                            tr = tr,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    if (row.size < columns) Spacer(Modifier.weight(1f))
                }
            }
        }
    }
    run.judge?.let { j ->
        GlassPanel(border = Amber.copy(alpha = 0.5f)) {
            SectionTitle(tr.s("Tổng hợp của giám khảo", "Judge synthesis"), labelOf(j.agent, j.model))
            InfoLine(Icons.Filled.Gavel, Amber, "${formatMs(j.durationMs)} · ${j.tokens ?: "—"} tokens")
            j.error?.let { Text(it, color = Rose, fontSize = 12.sp) }
            if (j.output.isNotBlank()) OutputBox(j.output, tr)
        }
    }
}

@Composable
private fun BattleCard(
    result: ArenaContestantResult,
    label: String,
    isWinner: Boolean,
    isFastest: Boolean,
    tr: Tr,
    modifier: Modifier = Modifier,
) {
    val accent = when {
        isWinner -> Amber
        !result.ok -> Rose
        else -> Emerald
    }
    GlassPanel(modifier = modifier, border = accent.copy(alpha = 0.6f)) {
        Text(label, color = TextHi, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(result.agent, color = TextLo, fontSize = 11.sp)
        Spacer(Modifier.height(6.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            if (isWinner) Badge(tr.s("Thắng", "Winner"), Amber)
            if (isFastest) Badge(tr.s("Nhanh nhất", "Fastest"), Cyan)
            if (!result.ok) Badge(tr.s("Lỗi", "Failed"), Rose)
            Badge(formatMs(result.durationMs), TextLo)
            Badge("${result.tokens ?: "—"} tokens", TextLo)
            Badge(formatRate(result.tokensPerSec), TextLo)
        }
        result.error?.let { Text(it, color = Rose, fontSize = 12.sp, modifier = Modifier.padding(top = 6.dp)) }
        if (result.output.isNotBlank()) OutputBox(result.output, tr)
    }
}

@Composable
private fun AcpPanel(
    liveModels: List<RealModelItem>,
    targets: List<RealIdeTarget>,
    templates: List<AcpBlueprintTemplate>,
    running: Boolean,
    lastSummary: String?,
    tr: Tr,
    onRefresh: () -> Unit,
    onRunAcp: (String, String?, String, String) -> Unit,
    preloadPrompt: String? = null,
    preloadKey: Int = 0,
) {
    var agentPick by rememberSaveable { mutableStateOf("") }
    var modelPick by rememberSaveable { mutableStateOf("") }
    var prompt by rememberSaveable { mutableStateOf("") }
    LaunchedEffect(preloadKey) {
        if (preloadKey != 0 && !preloadPrompt.isNullOrBlank()) prompt = preloadPrompt
    }
    val agents = liveModels.map { it.agent }.distinct()
    val agent = agentPick.takeIf { it in agents } ?: agents.firstOrNull()
    val agentModels = liveModels.filter { it.agent == agent }
    val model = agentModels.firstOrNull { it.id == modelPick } ?: agentModels.firstOrNull()
    val ready = !running && agent != null && model != null

    GlassPanel {
        SectionTitle(tr.s("Agent & model trên PC", "PC agent & model"), model?.label ?: "—")
        if (agents.isEmpty()) {
            EmptyState(tr, onRefresh)
        } else {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                agents.forEach { a ->
                    val name = targets.firstOrNull { it.id.equals(a, ignoreCase = true) }?.name ?: a
                    PickChip(name, null, a == agent, Emerald) { agentPick = a; modelPick = "" }
                }
            }
            Spacer(Modifier.height(10.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                agentModels.forEach { m -> ModelChip(m, m.id == model?.id, Cyan) { modelPick = m.id } }
            }
        }
        Spacer(Modifier.height(14.dp))
        PromptField(prompt, { prompt = it }, tr.s("Yêu cầu gửi tới PC", "Request for the PC"), !running)
        Spacer(Modifier.height(12.dp))
        LaunchButton(
            label = if (running) tr.s("PC đang chạy…", "PC is running…") else tr.s("Chạy ACP tự do", "Run free-form ACP"),
            enabled = ready && prompt.isNotBlank(),
            running = running,
            accent = Emerald,
        ) {
            if (agent != null && model != null) onRunAcp(prompt.trim(), null, agent, model.id)
        }
    }
    GlassPanel {
        SectionTitle(tr.s("Smart Blueprint", "Smart Blueprints"), tr.s("Dùng model của blueprint", "Uses blueprint models"))
        if (templates.isEmpty()) {
            Text(tr.s("PC chưa gửi blueprint nào.", "The PC has not sent any blueprints yet."), color = TextLo, fontSize = 13.sp)
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            templates.forEach { t ->
                val shape = RoundedCornerShape(12.dp)
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(shape)
                        .background(Obsidian)
                        .border(1.dp, if (!running) Emerald.copy(alpha = 0.45f) else GlassBorder, shape)
                        .clickable(enabled = !running) { onRunAcp(prompt.trim(), t.id, "", "") }
                        .padding(12.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Filled.AccountTree, contentDescription = null, tint = Emerald, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(t.title, color = TextHi, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                        Icon(Icons.Filled.PlayArrow, contentDescription = tr.s("Chạy", "Run"), tint = if (!running) Emerald else TextLo)
                    }
                    if (t.description.isNotBlank()) {
                        Text(t.description, color = TextLo, fontSize = 12.sp, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    }
                    Spacer(Modifier.height(6.dp))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        if (t.category.isNotBlank()) Badge(t.category, Cyan)
                        if (t.estimatedSteps > 0) Badge(tr.s("${t.estimatedSteps} bước", "${t.estimatedSteps} steps"), Amber)
                    }
                }
            }
        }
    }
    if (running || !lastSummary.isNullOrBlank()) {
        GlassPanel(border = Emerald.copy(alpha = 0.5f)) {
            SectionTitle(tr.s("Kết quả từ PC", "PC output"), if (running) tr.s("Đang chạy", "Running") else tr.s("Xong", "Done"))
            if (running) CircularProgressIndicator(color = Emerald, strokeWidth = 2.dp, modifier = Modifier.size(22.dp))
            if (!lastSummary.isNullOrBlank()) OutputBox(lastSummary, tr, collapsedLines = 24)
        }
    }
}

@Composable
private fun GlassPanel(
    modifier: Modifier = Modifier,
    border: Color = GlassBorder,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(PanelShape)
            .background(Brush.verticalGradient(listOf(Glass, Glass.copy(alpha = 0.82f))))
            .border(1.dp, border, PanelShape)
            .padding(14.dp),
        content = content,
    )
}

@Composable
private fun ModeSwitcher(mode: String, tr: Tr, onSelect: (String) -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(Glass).border(1.dp, GlassBorder, shape).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        listOf("arena" to tr.s("Đấu trường AI", "AI Arena"), "acp" to tr.s("Điều khiển ACP", "ACP Control")).forEach { (key, label) ->
            val active = key == mode
            val accent = if (key == "arena") Amber else Emerald
            Box(
                Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(10.dp))
                    .background(if (active) accent.copy(alpha = 0.16f) else Color.Transparent)
                    .border(1.dp, if (active) accent else Color.Transparent, RoundedCornerShape(10.dp))
                    .clickable { onSelect(key) }
                    .padding(vertical = 10.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(label, color = if (active) accent else TextLo, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
            }
        }
    }
}

@Composable
private fun SectionTitle(title: String, trailing: String) {
    Row(Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title.uppercase(), color = TextLo, fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 1.2.sp, modifier = Modifier.weight(1f))
        Text(trailing, color = Cyan, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun ErrorBanner(message: String) {
    Row(
        Modifier.fillMaxWidth().clip(PanelShape).background(Rose.copy(alpha = 0.12f)).border(1.dp, Rose.copy(alpha = 0.5f), PanelShape).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.ErrorOutline, contentDescription = null, tint = Rose, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(8.dp))
        Text(message, color = Rose, fontSize = 13.sp)
    }
}

@Composable
private fun EmptyState(tr: Tr, onRefresh: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(vertical = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(tr.s("Chưa có model thật nào trên PC", "No real models on the PC yet"), color = TextHi, fontWeight = FontWeight.SemiBold)
        Text(
            tr.s("Kết nối PC, cài/đăng nhập agent rồi bấm Làm mới.", "Connect the PC, install or sign in to an agent, then refresh."),
            color = TextLo,
            fontSize = 12.sp,
        )
        Spacer(Modifier.height(8.dp))
        Button(onClick = onRefresh, colors = ButtonDefaults.buttonColors(containerColor = Cyan.copy(alpha = 0.18f), contentColor = Cyan)) {
            Icon(Icons.Filled.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(6.dp))
            Text(tr.s("Làm mới danh mục", "Refresh catalog"))
        }
    }
}

@Composable
private fun ModelChip(model: RealModelItem, selected: Boolean, accent: Color, enabled: Boolean = true, onClick: () -> Unit) {
    val sub = listOf(model.agent, model.provider).filter { it.isNotBlank() }.distinct().joinToString(" · ")
    PickChip(model.label, sub.ifBlank { null }, selected, accent, enabled = enabled, onClick = onClick)
}

@Composable
private fun PickChip(label: String, sub: String?, selected: Boolean, accent: Color, enabled: Boolean = true, onClick: () -> Unit) {
    FilterChip(
        selected = selected,
        enabled = enabled,
        onClick = onClick,
        label = {
            Column(Modifier.padding(vertical = 4.dp)) {
                Text(label, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (sub != null) Text(sub, fontSize = 10.sp, color = TextLo, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        },
        shape = RoundedCornerShape(10.dp),
        colors = FilterChipDefaults.filterChipColors(
            containerColor = Obsidian,
            labelColor = TextHi,
            selectedContainerColor = accent.copy(alpha = 0.16f),
            selectedLabelColor = accent,
        ),
        border = BorderStroke(1.dp, if (selected) accent else GlassBorder),
    )
}

@Composable
private fun PromptField(value: String, onChange: (String) -> Unit, label: String, enabled: Boolean) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = Modifier.fillMaxWidth(),
        enabled = enabled,
        label = { Text(label) },
        minLines = 3,
        maxLines = 8,
        shape = RoundedCornerShape(12.dp),
        colors = OutlinedTextFieldDefaults.colors(
            focusedTextColor = TextHi,
            unfocusedTextColor = TextHi,
            disabledTextColor = TextLo,
            focusedBorderColor = Cyan,
            unfocusedBorderColor = GlassBorder,
            focusedLabelColor = Cyan,
            unfocusedLabelColor = TextLo,
            cursorColor = Cyan,
        ),
    )
}

@Composable
private fun LaunchButton(label: String, enabled: Boolean, running: Boolean, accent: Color, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.fillMaxWidth().height(48.dp),
        shape = RoundedCornerShape(12.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = accent,
            contentColor = Obsidian,
            disabledContainerColor = GlassBorder,
            disabledContentColor = TextLo,
        ),
    ) {
        if (running) {
            CircularProgressIndicator(color = accent, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
        } else {
            Icon(Icons.Filled.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
        }
        Spacer(Modifier.width(8.dp))
        Text(label, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun Badge(text: String, color: Color) {
    Text(
        text,
        color = color,
        fontSize = 11.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(color.copy(alpha = 0.12f))
            .padding(horizontal = 8.dp, vertical = 3.dp),
    )
}

@Composable
private fun InfoLine(icon: ImageVector, tint: Color, text: String) {
    Row(Modifier.padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(16.dp))
        Spacer(Modifier.width(6.dp))
        Text(text, color = TextHi, fontSize = 13.sp)
    }
}

@Composable
private fun OutputBox(text: String, tr: Tr, collapsedLines: Int = 8) {
    val clipboard = LocalClipboardManager.current
    var expanded by remember(text) { mutableStateOf(false) }
    val shape = RoundedCornerShape(10.dp)
    Column(Modifier.fillMaxWidth().padding(top = 8.dp).clip(shape).background(Obsidian).border(1.dp, GlassBorder, shape)) {
        Text(
            text,
            color = TextHi,
            fontSize = 12.sp,
            fontFamily = FontFamily.Monospace,
            maxLines = if (expanded) Int.MAX_VALUE else collapsedLines,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.fillMaxWidth().clickable { expanded = !expanded }.padding(10.dp),
        )
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (expanded) tr.s("Thu gọn", "Collapse") else tr.s("Chạm để xem đủ", "Tap to expand"),
                color = TextLo,
                fontSize = 11.sp,
                modifier = Modifier.weight(1f).padding(start = 6.dp),
            )
            IconButton(onClick = { clipboard.setText(AnnotatedString(text)) }) {
                Icon(Icons.Filled.ContentCopy, contentDescription = tr.s("Sao chép", "Copy"), tint = Cyan, modifier = Modifier.size(18.dp))
            }
        }
    }
}
