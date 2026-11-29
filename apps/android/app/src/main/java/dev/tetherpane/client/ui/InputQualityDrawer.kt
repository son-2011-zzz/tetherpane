package dev.tetherpane.client.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Mouse
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.core.GatedFeature
import dev.tetherpane.client.core.InputMode
import dev.tetherpane.client.core.StreamQualityConfig
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.data.StreamControlsState
import dev.tetherpane.client.ui.components.TierGateBanner
import dev.tetherpane.client.ui.components.TierLockChip
import dev.tetherpane.client.ui.theme.TetherPaneColors
import kotlin.math.roundToInt

private data class ResolutionPreset(
    val label: String,
    val width: Int,
    val height: Int,
    val requiredTier: SubscriptionTier,
)

private data class FpsPreset(
    val fps: Int,
    val requiredTier: SubscriptionTier,
)

/**
 * S10 — Input Mode & Stream Quality Drawer
 * Segmented Touch/Trackpad/Stylus selector + Resolution/FPS/Codec/Bitrate/4:4:4 controls with tier lock badges.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InputQualityDrawer(
    currentTier: SubscriptionTier,
    controls: StreamControlsState,
    onSelectInputMode: (InputMode) -> Unit,
    onSensitivityChange: (Float) -> Unit,
    onQualityChange: (StreamQualityConfig) -> Unit,
    onApplyTextSharp444Preset: () -> Unit = {},
    onToggleAdaptiveBitrate: (Boolean) -> Unit = {},
    onUpgradeClick: () -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val resPresets = listOf(
        ResolutionPreset("1080p", 1920, 1080, SubscriptionTier.FREE),
        ResolutionPreset("2K", 2560, 1440, SubscriptionTier.PRO),
        ResolutionPreset("4K", 3840, 2160, SubscriptionTier.PREMIUM),
    )
    val fpsPresets = listOf(
        FpsPreset(30, SubscriptionTier.FREE),
        FpsPreset(60, SubscriptionTier.PRO),
        FpsPreset(120, SubscriptionTier.ULTRA),
    )
    val codecs = listOf("h264", "hevc", "mjpeg")
    val stylusAllowed = TierCapabilities.isAllowed(currentTier, GatedFeature.STYLUS_PRESSURE_TILT)
    val chroma444Allowed = TierCapabilities.isAllowed(currentTier, GatedFeature.CHROMA_444)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = TetherPaneColors.Surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = "Input & Stream Quality",
                style = MaterialTheme.typography.headlineMedium,
                color = TetherPaneColors.TextPrimary,
            )

            // Entrepreneur Fix #1: 1-Tap Text-Sharp 4:4:4 Preset + Adaptive Bitrate Toggle
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                border = BorderStroke(1.dp, TetherPaneColors.Primary.copy(alpha = 0.55f)),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.AutoAwesome,
                                contentDescription = null,
                                tint = TetherPaneColors.Primary,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = "Text-Sharp 4:4:4 IDE Preset",
                                style = MaterialTheme.typography.titleMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                        }
                        if (!chroma444Allowed) {
                            TierLockChip(requiredTier = SubscriptionTier.ULTRA)
                        }
                    }
                    Text(
                        text = "Eliminates blurry code/IDE subpixel text by switching to crisp 4:4:4 chroma and locked high bitrate.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                    Button(
                        onClick = onApplyTextSharp444Preset,
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Text(
                            if (controls.quality.chroma444) {
                                "Text-Sharp 4:4:4 Active"
                            } else {
                                "Apply 1-Tap Text-Sharp 4:4:4 Preset"
                            },
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Adaptive Bitrate (smooth Wi-Fi/5G handoff)",
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.TextPrimary,
                            modifier = Modifier.weight(1f),
                        )
                        Switch(
                            checked = controls.quality.adaptiveBitrate,
                            onCheckedChange = onToggleAdaptiveBitrate,
                        )
                    }
                }
            }

            // Segmented Input Mode selector
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "Pointer Input Mode",
                    style = MaterialTheme.typography.titleMedium,
                    color = TetherPaneColors.TextPrimary,
                )
                val modes = listOf(
                    Triple(InputMode.DIRECT_TOUCH, "Touch", Icons.Rounded.TouchApp),
                    Triple(InputMode.VIRTUAL_TRACKPAD, "Trackpad", Icons.Rounded.Mouse),
                    Triple(InputMode.STYLUS, "Stylus", Icons.Rounded.Edit),
                )
                SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                    modes.forEachIndexed { idx, (mode, label, icon) ->
                        SegmentedButton(
                            shape = SegmentedButtonDefaults.itemShape(index = idx, count = modes.size),
                            selected = controls.inputMode == mode,
                            onClick = { onSelectInputMode(mode) },
                            icon = {
                                Icon(
                                    imageVector = icon,
                                    contentDescription = label,
                                    modifier = Modifier.size(16.dp),
                                )
                            },
                            label = {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Text(label)
                                    if (mode == InputMode.STYLUS && !stylusAllowed) {
                                        TierLockChip(requiredTier = SubscriptionTier.ULTRA)
                                    }
                                }
                            },
                        )
                    }
                }

                Card(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp),
                    colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                    border = BorderStroke(1.dp, TetherPaneColors.Outline),
                ) {
                    Text(
                        text = "Gestures: Hold 320ms then drag to move windows; hold 320ms and lift for right-click; two-finger hold + drag holds left/right mouse button.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            if (controls.inputMode == InputMode.VIRTUAL_TRACKPAD) {
                Column {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text("Trackpad Sensitivity", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                        Text("${(controls.trackpadSensitivity * 100).roundToInt()}%", style = MaterialTheme.typography.labelLarge, color = TetherPaneColors.Primary)
                    }
                    Slider(
                        value = controls.trackpadSensitivity,
                        onValueChange = onSensitivityChange,
                        valueRange = 0.5f..3.0f,
                    )
                }
            }

            // Resolution selector
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Resolution Cap", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    resPresets.forEach { preset ->
                        val locked = currentTier.rank < preset.requiredTier.rank
                        val selected = controls.quality.width == preset.width && controls.quality.height == preset.height
                        FilterChip(
                            selected = selected,
                            onClick = {
                                onQualityChange(
                                    controls.quality.copy(width = preset.width, height = preset.height),
                                )
                            },
                            label = {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Text(preset.label)
                                    if (locked) {
                                        TierLockChip(requiredTier = preset.requiredTier)
                                    }
                                }
                            },
                        )
                    }
                }
            }

            // Frame rate selector
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Frame Rate (FPS)", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    fpsPresets.forEach { preset ->
                        val locked = currentTier.rank < preset.requiredTier.rank
                        FilterChip(
                            selected = controls.quality.fps == preset.fps,
                            onClick = { onQualityChange(controls.quality.copy(fps = preset.fps)) },
                            label = {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Text("${preset.fps} FPS")
                                    if (locked) {
                                        TierLockChip(requiredTier = preset.requiredTier)
                                    }
                                }
                            },
                        )
                    }
                }
            }

            // Codec selector
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Video Codec", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    codecs.forEach { codec ->
                        FilterChip(
                            selected = controls.quality.codec.equals(codec, ignoreCase = true),
                            onClick = { onQualityChange(controls.quality.copy(codec = codec)) },
                            label = { Text(codec.uppercase()) },
                        )
                    }
                }
            }

            // Bitrate slider
            Column {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text("Target Bitrate", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                    Text("${controls.quality.bitrateKbps / 1000} Mbps", style = MaterialTheme.typography.labelLarge, color = TetherPaneColors.Primary)
                }
                val maxMbps = when (currentTier) {
                    SubscriptionTier.FREE -> 12f
                    SubscriptionTier.PRO -> 25f
                    SubscriptionTier.PREMIUM -> 45f
                    SubscriptionTier.ULTRA -> 80f
                }
                Slider(
                    value = (controls.quality.bitrateKbps / 1000f).coerceIn(2f, maxMbps),
                    onValueChange = { mbps ->
                        onQualityChange(controls.quality.copy(bitrateKbps = mbps.roundToInt() * 1000))
                    },
                    valueRange = 2f..maxMbps,
                )
            }

            // 4:4:4 Chroma Toggle (Ultra gated)
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("4:4:4 Chroma Subsampling", style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                        if (!chroma444Allowed) {
                            TierLockChip(requiredTier = SubscriptionTier.ULTRA)
                        }
                    }
                    Text(
                        text = "Razor-sharp text and color accuracy for code, CAD, and grading.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                }
                Switch(
                    checked = controls.quality.chroma444,
                    onCheckedChange = { enabled ->
                        onQualityChange(controls.quality.copy(chroma444 = enabled))
                    },
                )
            }

            if (controls.tierGatePrompt != null) {
                TierGateBanner(
                    requiredTier = controls.tierGatePrompt,
                    message = "Your current plan is ${currentTier.displayName}. Upgrade to unlock ${controls.tierGatePrompt.displayName} quality and input capabilities.",
                    onUpgradeClick = onUpgradeClick,
                )
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}
