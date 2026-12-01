package dev.tetherpane.client.v2

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** AMOLED cyber-glass palette used by the v2 mobile surfaces. */
object ObsidianColors {
    val VoidBg = Color(0xFF070A12)
    val SurfaceGlass = Color(0xCC0F172A)
    val SurfaceElevated = Color(0xE6151E32)
    val BorderGlow = Color(0x3894A3B8)
    val AmberPrimary = Color(0xFFF59E0B)
    val CyanAccent = Color(0xFF38BDF8)
    val EmeraldOk = Color(0xFF34D399)
    val CrimsonWarn = Color(0xFFEF4444)
    val TextPrimary = Color(0xFFF8FAFC)
    val TextMuted = Color(0xFF94A3B8)
}

/** Maps a host memory-pressure string to its accent colour. Unknown or blank values are muted. */
fun obsidianPressureColor(pressure: String): Color = when (pressure.trim().lowercase()) {
    "healthy", "ok", "normal" -> ObsidianColors.EmeraldOk
    "elevated", "warning", "high" -> ObsidianColors.AmberPrimary
    "critical" -> ObsidianColors.CrimsonWarn
    else -> ObsidianColors.TextMuted
}

/** Localised label for a host memory-pressure string, or null when the value is blank. */
fun obsidianPressureLabel(pressure: String, language: String = "vi"): String? {
    val vi = !language.startsWith("en", ignoreCase = true)
    val key = pressure.trim().lowercase()
    if (key.isEmpty()) return null
    return when (key) {
        "healthy", "ok", "normal" -> if (vi) "Khỏe mạnh" else "Healthy"
        "elevated", "warning", "high" -> if (vi) "Tăng cao" else "Elevated"
        "critical" -> if (vi) "Nguy cấp" else "Critical"
        else -> pressure.trim()
    }
}

/** Full-bleed OLED backdrop with a faint radial aurora glow. */
@Composable
fun ObsidianBackground(
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(ObsidianColors.VoidBg)
            .drawBehind {
                // RadialGradientShader rejects a zero radius, so skip drawing until laid out.
                if (size.minDimension <= 0f) return@drawBehind
                val reach = size.maxDimension
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(ObsidianColors.CyanAccent.copy(alpha = 0.13f), Color.Transparent),
                        center = Offset(size.width * 0.12f, size.height * 0.04f),
                        radius = reach * 0.62f,
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(ObsidianColors.AmberPrimary.copy(alpha = 0.07f), Color.Transparent),
                        center = Offset(size.width * 0.96f, size.height * 0.42f),
                        radius = reach * 0.5f,
                    ),
                )
                drawRect(
                    brush = Brush.radialGradient(
                        colors = listOf(ObsidianColors.EmeraldOk.copy(alpha = 0.05f), Color.Transparent),
                        center = Offset(size.width * 0.3f, size.height * 0.98f),
                        radius = reach * 0.45f,
                    ),
                )
            },
        content = content,
    )
}

/** Frosted glass panel with a gradient hairline border; [glowActive] adds a coloured halo. */
@Composable
fun CyberGlassCard(
    modifier: Modifier = Modifier,
    highlightColor: Color = ObsidianColors.BorderGlow,
    glowActive: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(20.dp)
    val edgeAlpha = if (glowActive) 1f else highlightColor.alpha
    val borderBrush = Brush.linearGradient(
        colors = listOf(
            highlightColor.copy(alpha = edgeAlpha),
            highlightColor.copy(alpha = edgeAlpha * 0.3f),
            highlightColor.copy(alpha = edgeAlpha * 0.7f),
        ),
    )
    val glowModifier = if (glowActive) {
        Modifier.shadow(
            elevation = 16.dp,
            shape = shape,
            clip = false,
            ambientColor = highlightColor,
            spotColor = highlightColor,
        )
    } else {
        Modifier
    }
    Column(
        modifier = modifier
            .then(glowModifier)
            .clip(shape)
            .background(
                Brush.verticalGradient(
                    colors = listOf(ObsidianColors.SurfaceElevated, ObsidianColors.SurfaceGlass),
                ),
            )
            .border(width = 1.dp, brush = borderBrush, shape = shape)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
        content = content,
    )
}
/** Glowing status dot with a label. When [pulse] is true the halo breathes gently. */
@Composable
fun NeonStatusOrb(
    label: String,
    color: Color,
    pulse: Boolean = true,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(modifier = Modifier.size(18.dp), contentAlignment = Alignment.Center) {
            if (pulse) {
                PulsingHalo(color = color)
            } else {
                Box(
                    modifier = Modifier
                        .size(15.dp)
                        .clip(CircleShape)
                        .background(color.copy(alpha = 0.18f)),
                )
            }
            Box(
                modifier = Modifier
                    .size(8.dp)
                    .clip(CircleShape)
                    .background(color),
            )
        }
        Text(
            text = label,
            color = color,
            fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun PulsingHalo(color: Color) {
    val transition = rememberInfiniteTransition(label = "neonOrbPulse")
    val haloAlpha by transition.animateFloat(
        initialValue = 0.12f,
        targetValue = 0.42f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1400, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "neonOrbAlpha",
    )
    val haloScale by transition.animateFloat(
        initialValue = 0.7f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1400, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "neonOrbScale",
    )
    Box(
        modifier = Modifier
            .size(18.dp)
            .graphicsLayer {
                scaleX = haloScale
                scaleY = haloScale
                alpha = haloAlpha
            }
            .clip(CircleShape)
            .background(color),
    )
}
/**
 * Compact latency and memory-pressure pill, e.g. `24ms · Khỏe mạnh`. A null [pingMs] and a blank
 * [pressure] render as `—` so nothing is invented before real telemetry arrives.
 */
@Composable
fun LatencyPingPill(
    pingMs: Long?,
    pressure: String,
    modifier: Modifier = Modifier,
    language: String = "vi",
) {
    val pingText = pingMs?.takeIf { it >= 0 }?.let { "${it}ms" }
    val pressureText = obsidianPressureLabel(pressure, language)
    val text = listOfNotNull(pingText, pressureText).joinToString(" · ").ifEmpty { "—" }
    val tint = if (pressureText != null) obsidianPressureColor(pressure) else ObsidianColors.TextMuted
    val shape = RoundedCornerShape(999.dp)
    Row(
        modifier = modifier
            .clip(shape)
            .background(tint.copy(alpha = 0.12f))
            .border(width = 1.dp, color = tint.copy(alpha = 0.4f), shape = shape)
            .padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(tint),
        )
        Text(
            text = text,
            color = tint,
            fontSize = 12.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
        )
    }
}
/**
 * Canvas sparkline with a gradient-filled area and a glowing stroke. Values up to 100 are scaled
 * against 0–100 (percent data); larger values scale against their own maximum.
 */
@Composable
fun CyberSparkline(
    samples: List<Float>,
    lineColor: Color = ObsidianColors.CyanAccent,
    modifier: Modifier = Modifier,
) {
    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(72.dp),
    ) {
        if (size.width <= 0f || size.height <= 0f) return@Canvas
        val clean = samples.map { if (it.isFinite()) it.coerceAtLeast(0f) else 0f }
        if (clean.isEmpty()) {
            drawLine(
                color = lineColor.copy(alpha = 0.35f),
                start = Offset(0f, size.height - 1f),
                end = Offset(size.width, size.height - 1f),
                strokeWidth = 2f,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(10f, 10f)),
            )
            return@Canvas
        }
        val points = if (clean.size == 1) listOf(clean[0], clean[0]) else clean
        val peak = points.max()
        val upper = when {
            peak <= 1f -> 1f
            peak <= 100f -> 100f
            else -> peak
        }
        val inset = 4f
        val usableHeight = (size.height - inset * 2).coerceAtLeast(1f)
        val stepX = size.width / (points.size - 1)
        fun yOf(value: Float): Float = inset + usableHeight * (1f - (value / upper).coerceIn(0f, 1f))

        val line = Path()
        val area = Path()
        points.forEachIndexed { index, value ->
            val x = stepX * index
            val y = yOf(value)
            if (index == 0) {
                line.moveTo(x, y)
                area.moveTo(x, size.height)
                area.lineTo(x, y)
            } else {
                line.lineTo(x, y)
                area.lineTo(x, y)
            }
        }
        area.lineTo(size.width, size.height)
        area.close()
        drawPath(
            path = area,
            brush = Brush.verticalGradient(
                colors = listOf(lineColor.copy(alpha = 0.32f), lineColor.copy(alpha = 0.02f)),
                startY = 0f,
                endY = size.height,
            ),
        )
        drawPath(
            path = line,
            color = lineColor.copy(alpha = 0.22f),
            style = Stroke(width = 9f, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
        drawPath(
            path = line,
            color = lineColor,
            style = Stroke(width = 3f, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
        val last = Offset(size.width, yOf(points.last()))
        drawCircle(color = lineColor.copy(alpha = 0.3f), radius = 9f, center = last)
        drawCircle(color = lineColor, radius = 4.5f, center = last)
    }
}

/**
 * Tactile cyber-glass macro button. A tap fires a long-press haptic pulse, then [onClick].
 * Disabled tiles are dimmed and ignore taps.
 */
@Composable
fun HapticActionTile(
    title: String,
    subtitle: String,
    badge: String,
    accent: Color,
    enabled: Boolean = true,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val haptic = LocalHapticFeedback.current
    val shape = RoundedCornerShape(18.dp)
    Column(
        modifier = modifier
            .heightIn(min = 104.dp)
            .alpha(if (enabled) 1f else 0.45f)
            .clip(shape)
            .background(
                Brush.linearGradient(
                    colors = listOf(accent.copy(alpha = 0.18f), ObsidianColors.SurfaceGlass),
                ),
            )
            .border(width = 1.dp, color = accent.copy(alpha = 0.45f), shape = shape)
            .clickable(enabled = enabled, onClickLabel = title, role = Role.Button) {
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                onClick()
            }
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(
            text = badge,
            color = accent,
            fontSize = 10.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = FontWeight.Bold,
            letterSpacing = 1.sp,
            maxLines = 1,
            modifier = Modifier
                .clip(RoundedCornerShape(6.dp))
                .background(accent.copy(alpha = 0.14f))
                .padding(horizontal = 6.dp, vertical = 2.dp),
        )
        Text(
            text = title,
            color = ObsidianColors.TextPrimary,
            fontSize = 15.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = subtitle,
            color = ObsidianColors.TextMuted,
            fontSize = 12.sp,
            lineHeight = 16.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
