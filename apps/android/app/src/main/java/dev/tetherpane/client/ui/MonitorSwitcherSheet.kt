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
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.core.DisplayDescriptorDto
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.components.TierGateBanner
import dev.tetherpane.client.ui.theme.TetherPaneColors

/**
 * S11 — Android Monitor Switcher & Virtual Extended Display
 * - Enumerates GET /local/v1/displays
 * - Switches active physical monitor via WS control `switch_monitor`
 * - Toggles HiDPI Virtual Extended Display via POST /local/v1/displays/virtual
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MonitorSwitcherSheet(
    viewModel: TetherPaneViewModel,
    onUpgradeClick: () -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val displays by viewModel.displays.collectAsState()
    val controls by viewModel.streamControls.collectAsState()
    val account by viewModel.account.collectAsState()
    val tierSpec = TierCapabilities.specFor(account.tier)

    var selectedVirtualMode by remember { mutableStateOf(controls.virtualDisplayMode) }
    var selectedVirtualRes by remember { mutableStateOf(Pair(1920, 1080)) }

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
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Monitors & Extended Display",
                    style = MaterialTheme.typography.headlineMedium,
                    color = TetherPaneColors.TextPrimary,
                )
                IconButton(onClick = { viewModel.refreshDisplays() }) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = "Refresh displays",
                        tint = TetherPaneColors.Primary,
                    )
                }
            }

            if (controls.displaysLoading) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                    Text("Querying host monitors…", style = MaterialTheme.typography.bodyMedium, color = TetherPaneColors.TextSecondary)
                }
            }

            controls.displaysError?.let { err ->
                StatusBadge(label = err, variant = BadgeVariant.ERROR)
            }

            // Physical & active display list
            Text(
                text = "Connected Displays",
                style = MaterialTheme.typography.titleMedium,
                color = TetherPaneColors.TextPrimary,
            )

            if (displays.isEmpty()) {
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp),
                    colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                ) {
                    Text(
                        text = "Primary Windows monitor active. Tap Refresh to enumerate all physical and virtual outputs.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            } else {
                displays.forEach { display ->
                    MonitorCard(
                        display = display,
                        selected = display.id == controls.activeDisplayId || display.isActive,
                        onSelect = { viewModel.selectDisplay(display.id) },
                    )
                }
            }

            // Virtual Extended Display Card
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Virtual Extended Display",
                                style = MaterialTheme.typography.titleMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                            Text(
                                text = if (controls.vddReady) {
                                    "Spin up a HiDPI virtual monitor on Windows (up to ${tierSpec.maxWidth}x${tierSpec.maxHeight}@${tierSpec.maxFps}Hz)."
                                } else {
                                    "Install Virtual Display Driver on your Windows host first."
                                },
                                style = MaterialTheme.typography.bodyMedium,
                                color = TetherPaneColors.TextSecondary,
                            )
                        }
                        Switch(
                            checked = controls.virtualDisplayEnabled,
                            enabled = controls.vddReady,
                            onCheckedChange = { enabled ->
                                viewModel.toggleVirtualDisplay(
                                    enabled = enabled,
                                    width = selectedVirtualRes.first,
                                    height = selectedVirtualRes.second,
                                    refreshHz = tierSpec.maxFps.coerceAtMost(60),
                                    dpiScale = 125,
                                    mode = selectedVirtualMode,
                                )
                            },
                        )
                    }

                    // Extend vs Mirror mode selector
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        listOf("extend" to "Extend Desktop", "mirror" to "Mirror Primary").forEach { (key, label) ->
                            FilterChip(
                                selected = selectedVirtualMode == key,
                                onClick = {
                                    selectedVirtualMode = key
                                    if (controls.virtualDisplayEnabled) {
                                        viewModel.toggleVirtualDisplay(
                                            enabled = true,
                                            width = selectedVirtualRes.first,
                                            height = selectedVirtualRes.second,
                                            refreshHz = tierSpec.maxFps.coerceAtMost(60),
                                            mode = key,
                                        )
                                    }
                                },
                                label = { Text(label) },
                            )
                        }
                    }

                    // Entrepreneur Fix #3: 1-Click Virtual Display Presets (1080p, 2K, 4K, Portrait Tablet 1600x2560)
                    Text(
                        text = "1-Click Virtual Display Presets",
                        style = MaterialTheme.typography.labelLarge,
                        color = TetherPaneColors.TextPrimary,
                    )
                    val presets = TierCapabilities.virtualDisplayPresets()
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        presets.forEach { preset ->
                            val allowed = TierCapabilities.isVirtualDisplayPresetAllowed(account.tier, preset)
                            val isSelected = controls.selectedVirtualPresetId == preset.id && controls.virtualDisplayEnabled
                            Card(
                                onClick = {
                                    selectedVirtualRes = Pair(preset.width, preset.height)
                                    viewModel.applyVirtualDisplayPreset(preset)
                                },
                                modifier = Modifier.fillMaxWidth(),
                                shape = RoundedCornerShape(10.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = if (isSelected) {
                                        TetherPaneColors.Primary.copy(alpha = 0.16f)
                                    } else {
                                        TetherPaneColors.Surface
                                    },
                                ),
                                border = BorderStroke(
                                    width = if (isSelected) 1.5.dp else 1.dp,
                                    color = if (isSelected) TetherPaneColors.Primary else TetherPaneColors.Outline,
                                ),
                            ) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 12.dp, vertical = 10.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = preset.label,
                                            style = MaterialTheme.typography.titleMedium,
                                            color = TetherPaneColors.TextPrimary,
                                        )
                                        Text(
                                            text = preset.subtitle,
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = TetherPaneColors.TextSecondary,
                                        )
                                    }
                                    if (!allowed) {
                                        StatusBadge(
                                            label = preset.requiredTier.displayName.uppercase(),
                                            variant = BadgeVariant.PLAN_LOCKED,
                                        )
                                    } else if (isSelected) {
                                        Icon(
                                            imageVector = Icons.Rounded.CheckCircle,
                                            contentDescription = "Active preset",
                                            tint = TetherPaneColors.Primary,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if (account.tier == SubscriptionTier.FREE) {
                TierGateBanner(
                    requiredTier = SubscriptionTier.PRO,
                    message = "Free tier caps virtual extended displays at 1080p 30fps. Upgrade to Pro for 2K 60fps or Premium for 4K 60fps.",
                    onUpgradeClick = onUpgradeClick,
                )
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }
}

@Composable
private fun MonitorCard(
    display: DisplayDescriptorDto,
    selected: Boolean,
    onSelect: () -> Unit,
) {
    Card(
        onClick = onSelect,
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(12.dp),
        colors = CardDefaults.cardColors(
            containerColor = if (selected) TetherPaneColors.Primary.copy(alpha = 0.14f) else TetherPaneColors.SurfaceVariant,
        ),
        border = BorderStroke(
            width = if (selected) 1.5.dp else 1.dp,
            color = if (selected) TetherPaneColors.Primary else TetherPaneColors.Outline,
        ),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Monitor,
                contentDescription = display.label,
                tint = if (selected) TetherPaneColors.Primary else TetherPaneColors.TextSecondary,
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = buildString {
                        append(display.label)
                        if (display.isPrimary) append(" · Primary")
                        if (display.isVirtual) append(" · Virtual")
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = TetherPaneColors.TextPrimary,
                )
                Text(
                    text = "${display.width}×${display.height} · ${display.refreshHz}Hz · ${display.dpiScale}% DPI",
                    style = MaterialTheme.typography.bodyMedium,
                    color = TetherPaneColors.TextSecondary,
                )
            }
            if (selected) {
                Icon(
                    imageVector = Icons.Rounded.CheckCircle,
                    contentDescription = "Selected monitor",
                    tint = TetherPaneColors.Primary,
                )
            }
        }
    }
}
