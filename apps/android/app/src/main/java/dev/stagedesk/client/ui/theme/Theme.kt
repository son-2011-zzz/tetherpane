package dev.stagedesk.client.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object StageDeskColors {
    val Background = Color(0xFF0F172A)
    val Surface = Color(0xFF1E293B)
    val SurfaceVariant = Color(0xFF283548)
    val Primary = Color(0xFF38BDF8)
    val OnPrimary = Color(0xFF082F49)
    val Secondary = Color(0xFF14B8A6)
    val OnSecondary = Color(0xFF042F2E)
    val Tertiary = Color(0xFF818CF8)
    val TextPrimary = Color(0xFFF8FAFC)
    val TextSecondary = Color(0xFF94A3B8)
    val Outline = Color(0xFF334155)
    val Success = Color(0xFF22C55E)
    val Warning = Color(0xFFF59E0B)
    val Error = Color(0xFFEF4444)
    val TierPro = Color(0xFF38BDF8)
    val TierPremium = Color(0xFFA78BFA)
    val TierUltra = Color(0xFFF59E0B)
}

private val StageDeskDarkScheme = darkColorScheme(
    primary = StageDeskColors.Primary,
    onPrimary = StageDeskColors.OnPrimary,
    secondary = StageDeskColors.Secondary,
    onSecondary = StageDeskColors.OnSecondary,
    tertiary = StageDeskColors.Tertiary,
    background = StageDeskColors.Background,
    onBackground = StageDeskColors.TextPrimary,
    surface = StageDeskColors.Surface,
    onSurface = StageDeskColors.TextPrimary,
    surfaceVariant = StageDeskColors.SurfaceVariant,
    onSurfaceVariant = StageDeskColors.TextSecondary,
    outline = StageDeskColors.Outline,
    error = StageDeskColors.Error,
    onError = Color.White,
)

private val StageDeskLightScheme = lightColorScheme(
    primary = Color(0xFF0284C7),
    onPrimary = Color.White,
    secondary = Color(0xFF0D9488),
    onSecondary = Color.White,
    tertiary = Color(0xFF4F46E5),
    background = Color(0xFFF8FAFC),
    onBackground = Color(0xFF0F172A),
    surface = Color.White,
    onSurface = Color(0xFF0F172A),
    surfaceVariant = Color(0xFFE2E8F0),
    onSurfaceVariant = Color(0xFF475569),
    outline = Color(0xFFCBD5E1),
    error = Color(0xFFDC2626),
    onError = Color.White,
)

@Composable
fun StageDeskTheme(
    darkTheme: Boolean = true,
    content: @Composable () -> Unit,
) {
    val colorScheme = if (darkTheme) StageDeskDarkScheme else StageDeskLightScheme
    MaterialTheme(
        colorScheme = colorScheme,
        typography = StageDeskTypography,
        content = content,
    )
}
