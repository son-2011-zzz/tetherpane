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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.R
import dev.tetherpane.client.core.InputMode
import dev.tetherpane.client.core.StreamQualityConfig
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.data.StreamControlsState
import dev.tetherpane.client.ui.theme.TetherPaneColors
import kotlin.math.roundToInt

private data class ResolutionPreset(
    val label: String,
    val width: Int,
    val height: Int,
)

/**
 * S10 — Input Mode & Stream Quality Drawer
 * Touch, trackpad, and stylus modes with stream quality controls.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InputQualityDrawer(
    controls: StreamControlsState,
    onSelectInputMode: (InputMode) -> Unit,
    onSensitivityChange: (Float) -> Unit,
    onQualityChange: (StreamQualityConfig) -> Unit,
    onApplyTextSharp444Preset: () -> Unit = {},
    onToggleAdaptiveBitrate: (Boolean) -> Unit = {},
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val resPresets = listOf(
        ResolutionPreset("1080p", 1920, 1080),
        ResolutionPreset("2K", 2560, 1440),
        ResolutionPreset("4K", 3840, 2160),
    )
    val fpsPresets = listOf(30, 60, 120)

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
                text = stringResource(R.string.quality_title),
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
                                text = stringResource(R.string.quality_text_sharp),
                                style = MaterialTheme.typography.titleMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                        }
                    }
                    Text(
                        text = stringResource(R.string.quality_text_sharp_desc),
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
                                stringResource(R.string.quality_text_sharp_selected)
                            } else {
                                stringResource(R.string.quality_text_sharp_apply)
                            },
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(R.string.quality_adaptive_bitrate),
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
                    text = stringResource(R.string.quality_input_mode),
                    style = MaterialTheme.typography.titleMedium,
                    color = TetherPaneColors.TextPrimary,
                )
                val modes = listOf(
                    Triple(InputMode.DIRECT_TOUCH, stringResource(R.string.quality_touch), Icons.Rounded.TouchApp),
                    Triple(InputMode.VIRTUAL_TRACKPAD, stringResource(R.string.quality_trackpad), Icons.Rounded.Mouse),
                    Triple(InputMode.STYLUS, stringResource(R.string.quality_stylus), Icons.Rounded.Edit),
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
                            label = { Text(label) },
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
                        text = stringResource(R.string.quality_gestures),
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
                        Text(stringResource(R.string.quality_trackpad_sensitivity), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                        Text(
                            stringResource(R.string.quality_sensitivity_value, (controls.trackpadSensitivity * 100).roundToInt()),
                            style = MaterialTheme.typography.labelLarge,
                            color = TetherPaneColors.Primary,
                        )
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
                Text(stringResource(R.string.quality_resolution_cap), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    resPresets.forEach { preset ->
                        val selected = controls.quality.width == preset.width && controls.quality.height == preset.height
                        FilterChip(
                            selected = selected,
                            onClick = {
                                onQualityChange(
                                    controls.quality.copy(width = preset.width, height = preset.height),
                                )
                            },
                            label = { Text(preset.label) },
                        )
                    }
                }
            }

            // Frame rate selector
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.quality_fps), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    fpsPresets.forEach { fps ->
                        FilterChip(
                            selected = controls.quality.fps == fps,
                            onClick = { onQualityChange(controls.quality.copy(fps = fps)) },
                            label = { Text(stringResource(R.string.quality_fps_value, fps)) },
                        )
                    }
                }
            }

            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.quality_codec), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Text(stringResource(R.string.quality_codec_mjpeg), color = TetherPaneColors.TextSecondary)
            }

            // Bitrate slider
            Column {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(stringResource(R.string.quality_bitrate), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                    Text(stringResource(R.string.quality_mbps_value, controls.quality.bitrateKbps / 1000), style = MaterialTheme.typography.labelLarge, color = TetherPaneColors.Primary)
                }
                val maxMbps = TierCapabilities.specFor().maxBitrateKbps / 1000f
                Slider(
                    value = (controls.quality.bitrateKbps / 1000f).coerceIn(2f, maxMbps),
                    onValueChange = { mbps ->
                        onQualityChange(controls.quality.copy(bitrateKbps = mbps.roundToInt() * 1000))
                    },
                    valueRange = 2f..maxMbps,
                )
            }

            // 4:4:4 Chroma Toggle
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
                        Text(stringResource(R.string.quality_chroma_444), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                    }
                    Text(
                        text = stringResource(R.string.quality_chroma_444_desc),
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

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}
