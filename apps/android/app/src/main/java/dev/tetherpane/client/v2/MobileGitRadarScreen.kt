package dev.tetherpane.client.v2

import android.view.HapticFeedbackConstants
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.FolderOff
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** One dirty working-tree entry reported by the PC host (`M`, `A`, `D`, `??`, `R`, ...). */
data class RadarFileStat(val path: String, val status: String, val added: Long, val deleted: Long)

/** One commit in the recent-history timeline. */
data class RadarCommitStat(val sha: String, val subject: String, val author: String, val relativeTime: String)

/** Snapshot of the PC workspace's Git state, rendered by [MobileGitRadarScreen]. */
data class RadarUiState(
    val isLoading: Boolean = false,
    val isGitRepo: Boolean = false,
    val repoName: String = "",
    val branch: String = "",
    val headSha: String = "",
    val headSubject: String = "",
    val ahead: Int = 0,
    val behind: Int = 0,
    val dirtyCount: Int = 0,
    val totalAdded: Long = 0,
    val totalDeleted: Long = 0,
    val techStack: List<String> = emptyList(),
    val files: List<RadarFileStat> = emptyList(),
    val recentCommits: List<RadarCommitStat> = emptyList(),
    val diffExcerpt: String = "",
    val error: String? = null,
)

private object RadarPalette {
    val Background = Color(0xFF070A12)
    val Surface = Color(0xFF0F172A)
    val Code = Color(0xFF050810)
    val Cyan = Color(0xFF38BDF8)
    val Emerald = Color(0xFF34D399)
    val Amber = Color(0xFFF59E0B)
    val Rose = Color(0xFFFB7185)
    val Text = Color(0xFFE2E8F0)
    val Muted = Color(0xFF94A3B8)
    val Border = Color(0x3338BDF8)
}

private const val RadarCommitLimit = 10
private const val RadarDiffPreviewLines = 6
private const val RadarDiffLineCap = 600

private fun radarText(language: String, vi: String, en: String): String =
    if (language.lowercase().startsWith("vi")) vi else en

/**
 * Pocket Git & Diff radar for the connected PC workspace.
 *
 * Renders only what [state] reports: no placeholder repositories are invented. When the
 * workspace is not a Git repository (or the host is not connected) a clean empty state is shown.
 */
@Composable
fun MobileGitRadarScreen(
    state: RadarUiState,
    language: String = "vi",
    onRefresh: () -> Unit,
    onReviewDiffWithAi: (String) -> Unit,
    onOpenDiffInAcp: (String) -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(RadarPalette.Background),
        contentAlignment = Alignment.Center,
    ) {
        when {
            state.isGitRepo -> RadarContent(state, language, onRefresh, onReviewDiffWithAi, onOpenDiffInAcp)
            state.isLoading -> RadarLoading(language)
            else -> RadarEmptyState(language, state.error, onRefresh)
        }
    }
}

@Composable
private fun RadarContent(
    state: RadarUiState,
    language: String,
    onRefresh: () -> Unit,
    onReviewDiffWithAi: (String) -> Unit,
    onOpenDiffInAcp: (String) -> Unit,
) {
    val commits = state.recentCommits.take(RadarCommitLimit)
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item { RadarHeader(state, language, onRefresh) }
        state.error?.let { message -> item { RadarErrorBanner(message) } }
        item {
            RadarSectionTitle(
                icon = Icons.Rounded.Code,
                title = radarText(language, "Tệp thay đổi", "Changed files"),
                trailing = "${maxOf(state.dirtyCount, state.files.size)}",
                accent = RadarPalette.Amber,
            )
        }
        if (state.files.isEmpty()) {
            item {
                RadarHintCard(
                    radarText(
                        language,
                        "Cây làm việc sạch. Không có thay đổi chưa commit.",
                        "Working tree clean. No uncommitted changes.",
                    ),
                )
            }
        } else {
            items(state.files) { file -> RadarFileRow(file) }
        }
        item {
            RadarSectionTitle(
                icon = Icons.Rounded.History,
                title = radarText(language, "Commit gần đây", "Recent commits"),
                trailing = "${commits.size}",
                accent = RadarPalette.Cyan,
            )
        }
        item {
            if (commits.isEmpty()) {
                RadarHintCard(radarText(language, "Chưa có commit nào.", "No commits yet."))
            } else {
                RadarCommitTimeline(commits)
            }
        }
        item { RadarDiffPanel(state.diffExcerpt, language, onReviewDiffWithAi, onOpenDiffInAcp) }
    }
}

@Composable
private fun RadarHeader(state: RadarUiState, language: String, onRefresh: () -> Unit) {
    RadarGlassCard {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(RadarPalette.Cyan.copy(alpha = 0.14f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.AccountTree, contentDescription = null, tint = RadarPalette.Cyan)
            }
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = state.repoName.ifBlank { radarText(language, "Kho Git", "Git repository") },
                    color = RadarPalette.Text,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = radarText(language, "Radar Git & Diff", "Git & Diff Radar"),
                    color = RadarPalette.Muted,
                    fontSize = 12.sp,
                )
            }
            IconButton(onClick = onRefresh, enabled = !state.isLoading) {
                Icon(
                    imageVector = Icons.Rounded.Refresh,
                    contentDescription = radarText(language, "Làm mới", "Refresh"),
                    tint = if (state.isLoading) RadarPalette.Muted else RadarPalette.Cyan,
                )
            }
        }
        Spacer(Modifier.height(12.dp))
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            RadarBadge(
                text = "⎇ " + state.branch.ifBlank { radarText(language, "HEAD tách rời", "detached HEAD") },
                color = RadarPalette.Cyan,
            )
            if (state.headSha.isNotBlank()) RadarBadge(state.headSha.take(7), RadarPalette.Muted)
            RadarBadge(
                text = "↑${state.ahead} ↓${state.behind}",
                color = if (state.behind > 0) RadarPalette.Amber else RadarPalette.Emerald,
            )
            RadarBadge("+${state.totalAdded}", RadarPalette.Emerald)
            RadarBadge("-${state.totalDeleted}", RadarPalette.Rose)
            RadarBadge(
                text = radarText(language, "${state.dirtyCount} thay đổi", "${state.dirtyCount} dirty"),
                color = if (state.dirtyCount > 0) RadarPalette.Amber else RadarPalette.Muted,
            )
        }
        if (state.headSubject.isNotBlank()) {
            Spacer(Modifier.height(10.dp))
            Text(
                text = state.headSubject,
                color = RadarPalette.Text,
                fontSize = 14.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (state.techStack.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                state.techStack.forEach { tech -> RadarPill(tech) }
            }
        }
        if (state.isLoading) {
            Spacer(Modifier.height(12.dp))
            LinearProgressIndicator(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(CircleShape),
                color = RadarPalette.Cyan,
                trackColor = RadarPalette.Cyan.copy(alpha = 0.12f),
            )
        }
    }
}

@Composable
private fun RadarFileRow(file: RadarFileStat) {
    val code = radarStatusCode(file.status)
    val color = radarStatusColor(code)
    val shape = RoundedCornerShape(12.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(RadarPalette.Surface)
            .border(1.dp, RadarPalette.Border, shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .width(34.dp)
                .clip(RoundedCornerShape(6.dp))
                .background(color.copy(alpha = 0.16f))
                .padding(vertical = 3.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(code, color = color, fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.Bold)
        }
        Spacer(Modifier.width(10.dp))
        Text(
            text = file.path,
            modifier = Modifier.weight(1f),
            color = RadarPalette.Text,
            fontFamily = FontFamily.Monospace,
            fontSize = 13.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.width(8.dp))
        Text("+${file.added}", color = RadarPalette.Emerald, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
        Spacer(Modifier.width(6.dp))
        Text("-${file.deleted}", color = RadarPalette.Rose, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
    }
}

@Composable
private fun RadarCommitTimeline(commits: List<RadarCommitStat>) {
    Column(Modifier.fillMaxWidth()) {
        commits.forEachIndexed { index, commit ->
            val shape = RoundedCornerShape(14.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(IntrinsicSize.Min),
            ) {
                Column(
                    modifier = Modifier
                        .width(22.dp)
                        .fillMaxHeight(),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(
                        Modifier
                            .width(2.dp)
                            .height(14.dp)
                            .background(if (index == 0) Color.Transparent else RadarPalette.Border),
                    )
                    Box(
                        Modifier
                            .size(10.dp)
                            .clip(CircleShape)
                            .background(if (index == 0) RadarPalette.Cyan else RadarPalette.Emerald.copy(alpha = 0.8f)),
                    )
                    Box(
                        Modifier
                            .width(2.dp)
                            .weight(1f)
                            .background(if (index == commits.lastIndex) Color.Transparent else RadarPalette.Border),
                    )
                }
                Spacer(Modifier.width(8.dp))
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .padding(bottom = 8.dp)
                        .clip(shape)
                        .background(RadarPalette.Surface)
                        .border(1.dp, RadarPalette.Border, shape)
                        .padding(12.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = commit.sha.take(7),
                            color = RadarPalette.Cyan,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Spacer(Modifier.weight(1f))
                        Text(commit.relativeTime, color = RadarPalette.Muted, fontSize = 11.sp, maxLines = 1)
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = commit.subject,
                        color = RadarPalette.Text,
                        fontSize = 14.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (commit.author.isNotBlank()) {
                        Text(commit.author, color = RadarPalette.Muted, fontSize = 12.sp, maxLines = 1)
                    }
                }
            }
        }
    }
}

@Composable
private fun RadarDiffPanel(
    diffExcerpt: String,
    language: String,
    onReviewDiffWithAi: (String) -> Unit,
    onOpenDiffInAcp: (String) -> Unit,
) {
    val view = LocalView.current
    var expanded by rememberSaveable { mutableStateOf(false) }
    val hasDiff = diffExcerpt.isNotBlank()
    val allLines = remember(diffExcerpt) { if (diffExcerpt.isBlank()) emptyList() else diffExcerpt.lines() }
    val visibleLines = if (expanded) allLines.take(RadarDiffLineCap) else allLines.take(RadarDiffPreviewLines)

    RadarGlassCard {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(10.dp))
                .clickable(enabled = hasDiff) { expanded = !expanded }
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Rounded.Code, contentDescription = null, tint = RadarPalette.Cyan, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(
                text = radarText(language, "Trích đoạn Diff", "Diff excerpt"),
                modifier = Modifier.weight(1f),
                color = RadarPalette.Text,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            if (hasDiff) {
                Text(
                    text = radarText(language, "${allLines.size} dòng", "${allLines.size} lines"),
                    color = RadarPalette.Muted,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                )
                Icon(
                    imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    contentDescription = if (expanded) {
                        radarText(language, "Thu gọn", "Collapse")
                    } else {
                        radarText(language, "Mở rộng", "Expand")
                    },
                    tint = RadarPalette.Muted,
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        if (!hasDiff) {
            Text(
                text = radarText(language, "Không có diff để hiển thị.", "No diff to show."),
                color = RadarPalette.Muted,
                fontSize = 13.sp,
            )
        } else {
            val codeShape = RoundedCornerShape(12.dp)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .animateContentSize()
                    .heightIn(max = if (expanded) 380.dp else 140.dp)
                    .clip(codeShape)
                    .background(RadarPalette.Code)
                    .border(1.dp, RadarPalette.Border, codeShape)
                    .verticalScroll(rememberScrollState())
                    .horizontalScroll(rememberScrollState())
                    .padding(10.dp),
            ) {
                Column {
                    visibleLines.forEach { line ->
                        Text(
                            text = line.ifEmpty { " " },
                            color = radarDiffLineColor(line),
                            fontFamily = FontFamily.Monospace,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                            softWrap = false,
                        )
                    }
                }
            }
            val hidden = allLines.size - visibleLines.size
            if (hidden > 0) {
                Spacer(Modifier.height(6.dp))
                Text(
                    text = if (expanded) {
                        radarText(language, "… còn $hidden dòng bị ẩn", "… $hidden more lines hidden")
                    } else {
                        radarText(language, "Chạm tiêu đề để xem thêm $hidden dòng", "Tap the title to show $hidden more lines")
                    },
                    color = RadarPalette.Muted,
                    fontSize = 12.sp,
                )
            }
        }
        Spacer(Modifier.height(14.dp))
        Button(
            onClick = {
                view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                onReviewDiffWithAi(diffExcerpt)
            },
            enabled = hasDiff,
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp),
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = RadarPalette.Cyan,
                contentColor = RadarPalette.Background,
                disabledContainerColor = RadarPalette.Cyan.copy(alpha = 0.18f),
                disabledContentColor = RadarPalette.Muted,
            ),
        ) {
            Icon(Icons.Rounded.AutoAwesome, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(radarText(language, "Review Diff bằng AI PC", "Review Diff with PC AI"), fontWeight = FontWeight.SemiBold)
        }
        Spacer(Modifier.height(8.dp))
        OutlinedButton(
            onClick = {
                view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                onOpenDiffInAcp(diffExcerpt)
            },
            enabled = hasDiff,
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp),
            shape = RoundedCornerShape(14.dp),
            border = BorderStroke(1.dp, if (hasDiff) RadarPalette.Emerald else RadarPalette.Border),
            colors = ButtonDefaults.outlinedButtonColors(
                contentColor = RadarPalette.Emerald,
                disabledContentColor = RadarPalette.Muted,
            ),
        ) {
            Icon(Icons.Rounded.Hub, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(radarText(language, "Nạp vào ACP Pipeline", "Load into ACP Pipeline"), fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
private fun RadarLoading(language: String) {
    Column(
        modifier = Modifier.padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        CircularProgressIndicator(color = RadarPalette.Cyan, strokeWidth = 3.dp)
        Spacer(Modifier.height(16.dp))
        Text(
            text = radarText(language, "Đang quét kho Git…", "Scanning Git repository…"),
            color = RadarPalette.Muted,
            fontSize = 14.sp,
        )
    }
}

@Composable
private fun RadarEmptyState(language: String, error: String?, onRefresh: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .size(72.dp)
                .clip(CircleShape)
                .background(RadarPalette.Surface)
                .border(1.dp, RadarPalette.Border, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.Rounded.FolderOff,
                contentDescription = null,
                tint = if (error != null) RadarPalette.Rose else RadarPalette.Muted,
                modifier = Modifier.size(34.dp),
            )
        }
        Text(
            text = if (error != null) {
                radarText(language, "Không đọc được kho Git", "Couldn't read the Git repository")
            } else {
                radarText(language, "Chưa có workspace Git", "No Git workspace yet")
            },
            color = RadarPalette.Text,
            fontSize = 18.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        Text(
            text = error ?: radarText(
                language,
                "Kết nối với PC và mở một thư mục chứa kho Git để xem radar thay đổi.",
                "Connect to your PC and open a folder that contains a Git repository to see the change radar.",
            ),
            color = RadarPalette.Muted,
            fontSize = 14.sp,
            textAlign = TextAlign.Center,
        )
        OutlinedButton(
            onClick = onRefresh,
            border = BorderStroke(1.dp, RadarPalette.Cyan.copy(alpha = 0.5f)),
            colors = ButtonDefaults.outlinedButtonColors(contentColor = RadarPalette.Cyan),
        ) {
            Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(radarText(language, "Thử lại", "Retry"))
        }
    }
}

@Composable
private fun RadarGlassCard(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        color = RadarPalette.Surface.copy(alpha = 0.88f),
        border = BorderStroke(1.dp, RadarPalette.Border),
    ) {
        Column(Modifier.padding(16.dp), content = content)
    }
}

@Composable
private fun RadarSectionTitle(icon: ImageVector, title: String, trailing: String, accent: Color) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 8.dp, start = 2.dp, end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = accent, modifier = Modifier.size(16.dp))
        Spacer(Modifier.width(8.dp))
        Text(title, modifier = Modifier.weight(1f), color = RadarPalette.Text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
        Text(trailing, color = RadarPalette.Muted, fontFamily = FontFamily.Monospace, fontSize = 12.sp)
    }
}

@Composable
private fun RadarBadge(text: String, color: Color) {
    val shape = RoundedCornerShape(8.dp)
    Text(
        text = text,
        modifier = Modifier
            .clip(shape)
            .background(color.copy(alpha = 0.12f))
            .border(1.dp, color.copy(alpha = 0.35f), shape)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        color = color,
        fontFamily = FontFamily.Monospace,
        fontSize = 12.sp,
        fontWeight = FontWeight.Medium,
        maxLines = 1,
    )
}

@Composable
private fun RadarPill(text: String) {
    Text(
        text = text,
        modifier = Modifier
            .clip(CircleShape)
            .background(RadarPalette.Cyan.copy(alpha = 0.08f))
            .border(1.dp, RadarPalette.Cyan.copy(alpha = 0.25f), CircleShape)
            .padding(horizontal = 10.dp, vertical = 4.dp),
        color = RadarPalette.Text,
        fontSize = 12.sp,
        maxLines = 1,
    )
}

@Composable
private fun RadarHintCard(message: String) {
    val shape = RoundedCornerShape(14.dp)
    Text(
        text = message,
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(RadarPalette.Surface)
            .border(1.dp, RadarPalette.Border, shape)
            .padding(14.dp),
        color = RadarPalette.Muted,
        fontSize = 13.sp,
    )
}

@Composable
private fun RadarErrorBanner(message: String) {
    val shape = RoundedCornerShape(12.dp)
    Text(
        text = message,
        modifier = Modifier
            .fillMaxWidth()
            .clip(shape)
            .background(RadarPalette.Rose.copy(alpha = 0.10f))
            .border(1.dp, RadarPalette.Rose.copy(alpha = 0.4f), shape)
            .padding(12.dp),
        color = RadarPalette.Rose,
        fontSize = 13.sp,
    )
}

/** Normalizes porcelain codes (` M`, `AM`, `??`) and long names (`modified`) to a short badge. */
private fun radarStatusCode(raw: String): String {
    val s = raw.trim().uppercase()
    return when {
        s.isEmpty() -> "?"
        s == "??" || s == "UNTRACKED" -> "??"
        s.first() == 'A' -> "A"
        s.first() == 'D' -> "D"
        s.first() == 'R' -> "R"
        s.first() == 'M' -> "M"
        else -> s.take(2)
    }
}

private fun radarStatusColor(code: String): Color = when (code) {
    "M" -> RadarPalette.Amber
    "A" -> RadarPalette.Emerald
    "D" -> RadarPalette.Rose
    "??", "R" -> RadarPalette.Cyan
    else -> RadarPalette.Muted
}

private fun radarDiffLineColor(line: String): Color = when {
    line.startsWith("+++") || line.startsWith("---") -> RadarPalette.Muted
    line.startsWith("@@") -> RadarPalette.Cyan
    line.startsWith("diff ") || line.startsWith("index ") -> RadarPalette.Amber
    line.startsWith("+") -> RadarPalette.Emerald
    line.startsWith("-") -> RadarPalette.Rose
    else -> RadarPalette.Text.copy(alpha = 0.85f)
}
