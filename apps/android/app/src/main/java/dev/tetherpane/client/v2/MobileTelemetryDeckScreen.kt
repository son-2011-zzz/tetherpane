package dev.tetherpane.client.v2

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Locale

/** One AI CLI/process family running on the PC, as reported by `system.telemetry`. */
data class MobileAiProcessStat(
    val name: String,
    val count: Int,
    val memoryMb: Long,
)

/** UI state for [MobileTelemetryDeckScreen]. Defaults mean "no telemetry received yet". */
data class MobileTelemetryUiState(
    val cpuPercent: Float = 0f,
    val ramUsedMb: Long = 0,
    val ramTotalMb: Long = 0,
    val commitUsedMb: Long = 0,
    val commitLimitMb: Long = 0,
    val commitFreeMb: Long = 0,
    val diskFreeGb: Double = 0.0,
    val diskTotalGb: Double = 0.0,
    val uptimeSecs: Long = 0,
    val gpuName: String? = null,
    val batteryPercent: Int? = null,
    val acOnline: Boolean? = null,
    val lanIps: List<String> = emptyList(),
    val aiProcesses: List<MobileAiProcessStat> = emptyList(),
    val pressure: String = "healthy",
    val pingMs: Long? = null,
    val cpuHistory: List<Float> = emptyList(),
    val isConnected: Boolean = false,
    val lastActionStatus: String? = null,
    val lastError: String? = null,
)

/** AI process families the monitor always lists, even when they are not running. */
private val TrackedAiProcesses = listOf("claude.exe", "codex.exe", "agy.exe", "TetherPane.exe")

private const val Dash = "—"

private fun pick(vi: Boolean, viText: String, enText: String): String = if (vi) viText else enText

private fun formatMb(mb: Long): String = if (mb >= 1024) {
    String.format(Locale.US, "%.1f GB", mb / 1024.0)
} else {
    "$mb MB"
}

private fun formatGb(gb: Double): String = String.format(Locale.US, "%.1f GB", gb)

private fun formatUptime(secs: Long, vi: Boolean): String {
    val days = secs / 86_400
    val hours = (secs % 86_400) / 3_600
    val minutes = (secs % 3_600) / 60
    return when {
        days > 0 -> if (vi) "$days ngày $hours giờ" else "${days}d ${hours}h"
        hours > 0 -> if (vi) "$hours giờ $minutes phút" else "${hours}h ${minutes}m"
        else -> if (vi) "$minutes phút" else "${minutes}m"
    }
}

private fun ratio(used: Double, total: Double): Float =
    if (total > 0.0) (used / total).toFloat().coerceIn(0f, 1f) else 0f

private data class DeckTile(
    val key: String,
    val title: String,
    val subtitle: String,
    val badge: String,
    val accent: Color,
    val enabled: Boolean,
    val onClick: () -> Unit,
)
/**
 * Pocket hardware telemetry and remote macro deck. Metrics show `—` until the PC is connected
 * and a real `system.telemetry` frame has populated [state].
 */
@Composable
fun MobileTelemetryDeckScreen(
    state: MobileTelemetryUiState,
    language: String = "vi",
    onRefresh: () -> Unit,
    onQuickAction: (String) -> Unit,
    onNavigateToArena: () -> Unit,
    onNavigateToRadar: () -> Unit,
    onNavigateToViewer: () -> Unit,
) {
    val vi = !language.startsWith("en", ignoreCase = true)
    val hasTelemetry = state.isConnected &&
        (state.ramTotalMb > 0 || state.commitLimitMb > 0 || state.cpuHistory.isNotEmpty())

    ObsidianBackground {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            HeaderCard(state, vi, language, hasTelemetry, onRefresh)
            state.lastError?.takeIf { it.isNotBlank() }?.let {
                Banner(text = it, color = ObsidianColors.CrimsonWarn)
            }
            state.lastActionStatus?.takeIf { it.isNotBlank() }?.let {
                Banner(text = it, color = ObsidianColors.EmeraldOk)
            }
            CpuCard(state, vi, hasTelemetry)
            MemoryCard(state, vi, hasTelemetry)
            DiskPowerCard(state, vi, hasTelemetry)
            AiProcessCard(state, vi, hasTelemetry)
            MacroDeckCard(
                vi = vi,
                connected = state.isConnected,
                onQuickAction = onQuickAction,
                onNavigateToArena = onNavigateToArena,
                onNavigateToRadar = onNavigateToRadar,
                onNavigateToViewer = onNavigateToViewer,
            )
            Spacer(modifier = Modifier.height(8.dp))
        }
    }
}
@Composable
private fun HeaderCard(
    state: MobileTelemetryUiState,
    vi: Boolean,
    language: String,
    hasTelemetry: Boolean,
    onRefresh: () -> Unit,
) {
    val connected = state.isConnected
    CyberGlassCard(
        modifier = Modifier.fillMaxWidth(),
        highlightColor = if (connected) ObsidianColors.CyanAccent.copy(alpha = 0.45f) else ObsidianColors.BorderGlow,
        glowActive = connected,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "Pocket Telemetry Deck",
                    color = ObsidianColors.TextPrimary,
                    fontSize = 19.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = pick(vi, "Thông số PC thời gian thực", "Live PC hardware telemetry"),
                    color = ObsidianColors.TextMuted,
                    fontSize = 12.sp,
                )
            }
            RefreshChip(label = pick(vi, "↻ Làm mới", "↻ Refresh"), onClick = onRefresh)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            NeonStatusOrb(
                label = if (connected) pick(vi, "Đã kết nối PC", "PC connected") else pick(vi, "Chưa kết nối", "Not connected"),
                color = if (connected) ObsidianColors.EmeraldOk else ObsidianColors.CrimsonWarn,
                pulse = connected,
                modifier = Modifier.weight(1f),
            )
            LatencyPingPill(
                pingMs = if (connected) state.pingMs else null,
                pressure = if (hasTelemetry) state.pressure else "",
                language = language,
            )
        }
        when {
            !connected -> HintText(pick(vi, "Kết nối PC để xem thông số thật", "Connect your PC to see real metrics"))
            !hasTelemetry -> HintText(pick(vi, "Đang chờ system.telemetry từ PC…", "Waiting for system.telemetry from the PC…"))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            StatCell(
                label = "GPU",
                value = if (hasTelemetry) state.gpuName?.takeIf { it.isNotBlank() } ?: Dash else Dash,
                modifier = Modifier.weight(1.4f),
            )
            StatCell(
                label = pick(vi, "Thời gian chạy", "Uptime"),
                value = if (hasTelemetry && state.uptimeSecs > 0) formatUptime(state.uptimeSecs, vi) else Dash,
                modifier = Modifier.weight(1f),
            )
        }
    }
}
@Composable
private fun CpuCard(state: MobileTelemetryUiState, vi: Boolean, hasTelemetry: Boolean) {
    val history = if (hasTelemetry) state.cpuHistory.takeLast(60) else emptyList()
    val cpuColor = when {
        !hasTelemetry -> ObsidianColors.TextMuted
        state.cpuPercent >= 90f -> ObsidianColors.CrimsonWarn
        state.cpuPercent >= 70f -> ObsidianColors.AmberPrimary
        else -> ObsidianColors.CyanAccent
    }
    CyberGlassCard(
        modifier = Modifier.fillMaxWidth(),
        highlightColor = ObsidianColors.CyanAccent.copy(alpha = 0.3f),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            SectionTitle(text = "CPU", modifier = Modifier.weight(1f))
            Text(
                text = if (hasTelemetry) String.format(Locale.US, "%.0f%%", state.cpuPercent) else Dash,
                color = cpuColor,
                fontSize = 26.sp,
                fontFamily = FontFamily.Monospace,
                fontWeight = FontWeight.Bold,
            )
        }
        if (history.isNotEmpty()) {
            CyberSparkline(samples = history, lineColor = ObsidianColors.CyanAccent)
            Text(
                text = pick(vi, "${history.size} mẫu gần nhất", "Last ${history.size} samples"),
                color = ObsidianColors.TextMuted,
                fontSize = 11.sp,
            )
        } else {
            CyberSparkline(samples = emptyList(), lineColor = ObsidianColors.TextMuted)
            Text(
                text = pick(vi, "Chưa có lịch sử CPU", "No CPU history yet"),
                color = ObsidianColors.TextMuted,
                fontSize = 11.sp,
            )
        }
    }
}

@Composable
private fun MemoryCard(state: MobileTelemetryUiState, vi: Boolean, hasTelemetry: Boolean) {
    val pressureKey = state.pressure.trim().lowercase()
    val warn = hasTelemetry && (pressureKey == "elevated" || pressureKey == "critical")
    val commitColor = if (hasTelemetry) obsidianPressureColor(state.pressure) else ObsidianColors.TextMuted
    CyberGlassCard(
        modifier = Modifier.fillMaxWidth(),
        highlightColor = if (warn) commitColor.copy(alpha = 0.5f) else ObsidianColors.BorderGlow,
        glowActive = warn,
    ) {
        SectionTitle(text = pick(vi, "Bộ nhớ", "Memory"))
        MetricBar(
            label = "RAM",
            value = if (hasTelemetry && state.ramTotalMb > 0) {
                "${formatMb(state.ramUsedMb)} / ${formatMb(state.ramTotalMb)}"
            } else {
                Dash
            },
            fraction = if (hasTelemetry) ratio(state.ramUsedMb.toDouble(), state.ramTotalMb.toDouble()) else 0f,
            color = ObsidianColors.CyanAccent,
        )
        MetricBar(
            label = pick(vi, "Commit", "Commit"),
            value = if (hasTelemetry && state.commitLimitMb > 0) {
                "${formatMb(state.commitUsedMb)} / ${formatMb(state.commitLimitMb)}"
            } else {
                Dash
            },
            fraction = if (hasTelemetry) ratio(state.commitUsedMb.toDouble(), state.commitLimitMb.toDouble()) else 0f,
            color = commitColor,
        )
        Text(
            text = pick(vi, "Commit còn trống: ", "Free commit: ") +
                if (hasTelemetry && state.commitLimitMb > 0) formatMb(state.commitFreeMb) else Dash,
            color = ObsidianColors.TextMuted,
            fontSize = 12.sp,
            fontFamily = FontFamily.Monospace,
        )
        if (warn) {
            val freeText = formatMb(state.commitFreeMb)
            Banner(
                text = if (pressureKey == "critical") {
                    pick(vi, "Bộ nhớ commit nguy cấp: chỉ còn $freeText. Đóng bớt tiến trình AI trên PC.", "Commit memory is critical: only $freeText free. Close some AI processes on the PC.")
                } else {
                    pick(vi, "Bộ nhớ commit đang tăng cao: còn $freeText trống.", "Commit memory is elevated: $freeText free.")
                },
                color = commitColor,
            )
        }
    }
}
@Composable
private fun DiskPowerCard(state: MobileTelemetryUiState, vi: Boolean, hasTelemetry: Boolean) {
    val hasDisk = hasTelemetry && state.diskTotalGb > 0.0
    val battery = if (hasTelemetry) state.batteryPercent?.takeIf { it in 0..100 } else null
    val batteryColor = when {
        battery == null -> ObsidianColors.TextMuted
        battery <= 15 -> ObsidianColors.CrimsonWarn
        battery <= 35 -> ObsidianColors.AmberPrimary
        else -> ObsidianColors.EmeraldOk
    }
    val acText = when (if (hasTelemetry) state.acOnline else null) {
        true -> pick(vi, "Đang cắm nguồn AC", "On AC power")
        false -> pick(vi, "Đang dùng pin", "On battery")
        null -> Dash
    }
    CyberGlassCard(modifier = Modifier.fillMaxWidth()) {
        SectionTitle(text = pick(vi, "Ổ đĩa & Nguồn", "Disk & Power"))
        MetricBar(
            label = pick(vi, "Ổ đĩa", "Disk"),
            value = if (hasDisk) {
                pick(vi, "${formatGb(state.diskFreeGb)} trống / ${formatGb(state.diskTotalGb)}", "${formatGb(state.diskFreeGb)} free / ${formatGb(state.diskTotalGb)}")
            } else {
                Dash
            },
            fraction = if (hasDisk) ratio(state.diskTotalGb - state.diskFreeGb, state.diskTotalGb) else 0f,
            color = ObsidianColors.AmberPrimary,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            StatCell(
                label = pick(vi, "Pin", "Battery"),
                value = battery?.let { "$it%" } ?: Dash,
                valueColor = batteryColor,
                modifier = Modifier.weight(1f),
            )
            StatCell(
                label = pick(vi, "Nguồn", "Power"),
                value = acText,
                modifier = Modifier.weight(1.4f),
            )
        }
        StatCell(
            label = "LAN IP",
            value = if (hasTelemetry && state.lanIps.isNotEmpty()) state.lanIps.joinToString(", ") else Dash,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
private fun AiProcessCard(state: MobileTelemetryUiState, vi: Boolean, hasTelemetry: Boolean) {
    val reported = if (hasTelemetry) state.aiProcesses else emptyList()
    val tracked = TrackedAiProcesses.map { name ->
        val matches = reported.filter { it.name.equals(name, ignoreCase = true) }
        MobileAiProcessStat(name = name, count = matches.sumOf { it.count }, memoryMb = matches.sumOf { it.memoryMb })
    }
    val extras = reported.filter { stat -> TrackedAiProcesses.none { it.equals(stat.name, ignoreCase = true) } }
    val all = tracked + extras
    val totalCount = all.sumOf { it.count }
    val totalMb = all.sumOf { it.memoryMb }
    CyberGlassCard(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            SectionTitle(text = pick(vi, "Giám sát tiến trình AI", "AI Process Monitor"), modifier = Modifier.weight(1f))
            Text(
                text = if (hasTelemetry) pick(vi, "$totalCount tiến trình · ${formatMb(totalMb)}", "$totalCount procs · ${formatMb(totalMb)}") else Dash,
                color = ObsidianColors.TextMuted,
                fontSize = 12.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
        all.chunked(2).forEach { row ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(IntrinsicSize.Min),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                row.forEach { stat ->
                    ProcessChip(stat = stat, vi = vi, hasTelemetry = hasTelemetry, modifier = Modifier.weight(1f).fillMaxHeight())
                }
                if (row.size == 1) Spacer(modifier = Modifier.weight(1f))
            }
        }
    }
}
@Composable
private fun ProcessChip(stat: MobileAiProcessStat, vi: Boolean, hasTelemetry: Boolean, modifier: Modifier = Modifier) {
    val running = hasTelemetry && stat.count > 0
    val color = if (running) ObsidianColors.EmeraldOk else ObsidianColors.TextMuted
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier = modifier
            .clip(shape)
            .background(color.copy(alpha = 0.08f))
            .border(width = 1.dp, color = color.copy(alpha = 0.35f), shape = shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        NeonStatusOrb(label = stat.name, color = if (running) color else ObsidianColors.TextPrimary.copy(alpha = 0.7f), pulse = running)
        Text(
            text = when {
                !hasTelemetry -> Dash
                running -> pick(vi, "${stat.count} tiến trình · ${formatMb(stat.memoryMb)}", "${stat.count} running · ${formatMb(stat.memoryMb)}")
                else -> pick(vi, "Không chạy", "Not running")
            },
            color = ObsidianColors.TextMuted,
            fontSize = 12.sp,
            fontFamily = FontFamily.Monospace,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun MacroDeckCard(
    vi: Boolean,
    connected: Boolean,
    onQuickAction: (String) -> Unit,
    onNavigateToArena: () -> Unit,
    onNavigateToRadar: () -> Unit,
    onNavigateToViewer: () -> Unit,
) {
    val tiles = listOf(
        DeckTile("refresh_models", pick(vi, "Quét lại CLI & Model", "Rescan CLIs & Models"), pick(vi, "Quét lại CLI & Model thật trên PC", "Re-detect the real CLIs and models on the PC"), "SCAN", ObsidianColors.CyanAccent, connected) { onQuickAction("refresh_models") },
        DeckTile("stop_speaking", pick(vi, "Dừng đọc giọng nói", "Stop Speaking"), pick(vi, "Ngắt giọng đọc đang phát", "Cut the voice playback now"), "VOICE", ObsidianColors.CrimsonWarn, connected) { onQuickAction("stop_speaking") },
        DeckTile("capture_snapshot", pick(vi, "Chụp màn hình PC ngay", "Capture PC Snapshot"), pick(vi, "Lưu ảnh màn hình PC hiện tại", "Grab the current PC screen"), "SNAP", ObsidianColors.AmberPrimary, connected) { onQuickAction("capture_snapshot") },
        DeckTile("focus_window", pick(vi, "Đưa TetherPane lên trước", "Focus TetherPane"), pick(vi, "Đưa cửa sổ TetherPane lên trước", "Bring the TetherPane window to front"), "FOCUS", ObsidianColors.EmeraldOk, connected) { onQuickAction("focus_window") },
        DeckTile("nav_arena", "AI Arena", pick(vi, "Mở đấu trường AI", "Open the AI Arena"), "GO →", ObsidianColors.AmberPrimary, true, onNavigateToArena),
        DeckTile("nav_radar", "Git Radar", pick(vi, "Mở Git Radar", "Open Git Radar"), "GO →", ObsidianColors.EmeraldOk, true, onNavigateToRadar),
        DeckTile("nav_viewer", "Live Screen", pick(vi, "Xem màn hình PC trực tiếp", "Watch the PC screen live"), "GO →", ObsidianColors.CyanAccent, true, onNavigateToViewer),
    )
    CyberGlassCard(
        modifier = Modifier.fillMaxWidth(),
        highlightColor = ObsidianColors.AmberPrimary.copy(alpha = 0.3f),
    ) {
        SectionTitle(text = "Pocket StreamDeck")
        if (!connected) {
            HintText(pick(vi, "Kết nối PC để dùng các phím macro", "Connect your PC to use the macro keys"))
        }
        tiles.chunked(2).forEach { row ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(IntrinsicSize.Min),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                row.forEach { tile ->
                    HapticActionTile(
                        title = tile.title,
                        subtitle = tile.subtitle,
                        badge = tile.badge,
                        accent = tile.accent,
                        enabled = tile.enabled,
                        onClick = tile.onClick,
                        modifier = Modifier.weight(1f).fillMaxHeight(),
                    )
                }
                if (row.size == 1) Spacer(modifier = Modifier.weight(1f))
            }
        }
    }
}
@Composable
private fun RefreshChip(label: String, onClick: () -> Unit) {
    val haptic = LocalHapticFeedback.current
    val shape = RoundedCornerShape(999.dp)
    Text(
        text = label,
        color = ObsidianColors.CyanAccent,
        fontSize = 13.sp,
        fontWeight = FontWeight.SemiBold,
        maxLines = 1,
        modifier = Modifier
            .clip(shape)
            .background(ObsidianColors.CyanAccent.copy(alpha = 0.12f))
            .border(width = 1.dp, color = ObsidianColors.CyanAccent.copy(alpha = 0.45f), shape = shape)
            .clickable(onClickLabel = label, role = Role.Button) {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onClick()
            }
            .padding(horizontal = 12.dp, vertical = 6.dp),
    )
}

@Composable
private fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text = text,
        color = ObsidianColors.TextPrimary,
        fontSize = 15.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = modifier,
    )
}

@Composable
private fun HintText(text: String) {
    Text(text = text, color = ObsidianColors.AmberPrimary, fontSize = 13.sp, fontWeight = FontWeight.Medium)
}

@Composable
private fun StatCell(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    valueColor: Color = ObsidianColors.TextPrimary,
) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(text = label.uppercase(), color = ObsidianColors.TextMuted, fontSize = 10.sp, letterSpacing = 1.sp)
        Text(
            text = value,
            color = if (value == Dash) ObsidianColors.TextMuted else valueColor,
            fontSize = 14.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Medium,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
@Composable
private fun MetricBar(label: String, value: String, fraction: Float, color: Color) {
    val clamped = if (fraction.isFinite()) fraction.coerceIn(0f, 1f) else 0f
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(text = label, color = ObsidianColors.TextMuted, fontSize = 12.sp, modifier = Modifier.weight(1f))
            Text(
                text = value,
                color = if (value == Dash) ObsidianColors.TextMuted else ObsidianColors.TextPrimary,
                fontSize = 12.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(8.dp)
                .clip(RoundedCornerShape(999.dp))
                .background(ObsidianColors.BorderGlow),
        ) {
            if (clamped > 0f) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(clamped)
                        .fillMaxHeight()
                        .clip(RoundedCornerShape(999.dp))
                        .background(color),
                )
            }
        }
    }
}

@Composable
private fun Banner(text: String, color: Color) {
    val shape = RoundedCornerShape(12.dp)
    Text(
        text = text,
        color = color,
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(color.copy(alpha = 0.12f))
            .border(width = 1.dp, color = color.copy(alpha = 0.4f), shape = shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    )
}
