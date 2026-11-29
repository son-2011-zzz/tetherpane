package dev.tetherpane.client.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

object TetherPaneColors {
    val Background = Color(0xFFF8FAF9)
    val Surface = Color(0xFFEFF4F1)
    val SurfaceVariant = Color(0xFFE4EEE8)
    val Primary = Color(0xFF0F766E)
    val OnPrimary = Color.White
    val Secondary = Color(0xFF397155)
    val OnSecondary = Color.White
    val Tertiary = Color(0xFF5E597C)
    val TextPrimary = Color(0xFF0F1F18)
    val TextSecondary = Color(0xFF4A5D54)
    val Outline = Color(0xFF6A7871)
    val Success = Color(0xFF15803D)
    val Warning = Color(0xFFB45309)
    val Error = Color(0xFFB91C1C)
    val TierPro = Primary
    val TierPremium = Tertiary
    val TierUltra = Warning
}

private val TetherPaneScheme = lightColorScheme(
    primary = TetherPaneColors.Primary,
    onPrimary = TetherPaneColors.OnPrimary,
    secondary = TetherPaneColors.Secondary,
    onSecondary = TetherPaneColors.OnSecondary,
    tertiary = TetherPaneColors.Tertiary,
    background = TetherPaneColors.Background,
    onBackground = TetherPaneColors.TextPrimary,
    surface = TetherPaneColors.Surface,
    onSurface = TetherPaneColors.TextPrimary,
    surfaceVariant = TetherPaneColors.SurfaceVariant,
    onSurfaceVariant = TetherPaneColors.TextSecondary,
    outline = TetherPaneColors.Outline,
    error = TetherPaneColors.Error,
    onError = Color.White,
)

@Composable
fun TetherPaneTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = TetherPaneScheme,
        typography = TetherPaneTypography,
        content = content,
    )
}
