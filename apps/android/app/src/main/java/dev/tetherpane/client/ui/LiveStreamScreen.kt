package dev.tetherpane.client.ui

import android.annotation.SuppressLint
import android.view.HapticFeedbackConstants
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DragIndicator
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.KeyboardHide
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.tetherpane.client.core.ConnectionState
import dev.tetherpane.client.core.GestureMotionAdapter
import dev.tetherpane.client.core.TransportPath
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.ConfirmModal
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.components.TierGateBanner
import dev.tetherpane.client.ui.theme.TetherPaneColors
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlin.math.roundToInt

/**
 * S09 — Live Remote Stream & Floating Bar
 * - Full-screen hardware-decoded remote SurfaceView (never resizes when IME opens)
 * - Movable FloatingControlBar (privacy curtain, PC audio, monitor switcher, input/quality drawer)
 * - Pinned Show/Hide Keyboard toggle + PC hotkey strip handled cleanly with imePadding on overlay only
 */
@SuppressLint("ClickableViewAccessibility")
@Composable
fun LiveStreamScreen(
    hostId: String,
    viewModel: TetherPaneViewModel,
    onExitStream: () -> Unit,
    onOpenUpgrade: () -> Unit,
) {
    val connectionState by viewModel.connectionState.collectAsState()
    val controls by viewModel.streamControls.collectAsState()
    val lastRttMs by viewModel.lastRttMs.collectAsState()
    val liveFps by viewModel.liveFps.collectAsState()
    val account by viewModel.account.collectAsState()

    var showInputQualityDrawer by remember { mutableStateOf(false) }
    var showMonitorSheet by remember { mutableStateOf(false) }
    var floatingBarExpanded by remember { mutableStateOf(true) }
    var barOffsetX by remember { mutableFloatStateOf(24f) }
    var barOffsetY by remember { mutableFloatStateOf(48f) }

    // Pinned Keyboard state (adjustNothing in Manifest + imePadding on shortcut bar only -> zero viewport jump)
    var keyboardVisible by remember { mutableStateOf(false) }
    var keyboardInputBuffer by remember { mutableStateOf("") }
    val keyboardFocusRequester = remember { FocusRequester() }
    val softwareKeyboard = LocalSoftwareKeyboardController.current

    // 32ms tick for deterministic 320ms hold-drag haptic detection
    LaunchedEffect(hostId) {
        while (isActive) {
            delay(32L)
            viewModel.gestureController.onTick(System.currentTimeMillis())
        }
    }

    LaunchedEffect(keyboardVisible) {
        if (keyboardVisible) {
            runCatching { keyboardFocusRequester.requestFocus() }
            softwareKeyboard?.show()
        } else {
            softwareKeyboard?.hide()
        }
    }

    DisposableEffect(hostId) {
        onDispose {
            softwareKeyboard?.hide()
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black),
    ) {
        // 1. Fixed full-screen remote viewport SurfaceView (unaffected by IME)
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                SurfaceView(ctx).apply {
                    keepScreenOn = true
                    holder.addCallback(
                        object : SurfaceHolder.Callback {
                            override fun surfaceCreated(holder: SurfaceHolder) {
                                viewModel.videoDecoder.attachSurface(
                                    newSurface = holder.surface,
                                    width = width.coerceAtLeast(1280),
                                    height = height.coerceAtLeast(720),
                                )
                            }

                            override fun surfaceChanged(
                                holder: SurfaceHolder,
                                format: Int,
                                width: Int,
                                height: Int,
                            ) {
                                viewModel.gestureController.updateViewport(
                                    width.toFloat(),
                                    height.toFloat(),
                                )
                            }

                            override fun surfaceDestroyed(holder: SurfaceHolder) {
                                viewModel.videoDecoder.attachSurface(null, 0, 0)
                            }
                        },
                    )

                    setOnTouchListener { view, motionEvent ->
                        viewModel.gestureController.updateViewport(
                            view.width.toFloat(),
                            view.height.toFloat(),
                        )
                        val result = GestureMotionAdapter.dispatchMotionEvent(
                            controller = viewModel.gestureController,
                            event = motionEvent,
                        )
                        if (result.holdFeedbackTriggered) {
                            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                        }
                        if (result.tierGateRequired != null) {
                            viewModel.reportTierGate(result.tierGateRequired)
                        }
                        result.events.forEach { ev -> viewModel.sendInputEvent(ev) }
                        true
                    }

                    setOnGenericMotionListener { view, motionEvent ->
                        viewModel.gestureController.updateViewport(
                            view.width.toFloat(),
                            view.height.toFloat(),
                        )
                        val result = GestureMotionAdapter.dispatchMotionEvent(
                            controller = viewModel.gestureController,
                            event = motionEvent,
                        )
                        result.events.forEach { ev -> viewModel.sendInputEvent(ev) }
                        true
                    }
                }
            },
        )

        // 2. Connection status overlay for loading / reconnecting / error states
        when (val state = connectionState) {
            is ConnectionState.Connecting -> {
                StreamStateOverlay(
                    title = "Connecting over ${state.path.name}…",
                    subtitle = "Performing X25519 + AES-256-GCM handshake with ${state.targetLabel}",
                    showSpinner = true,
                    onCancel = {
                        viewModel.disconnectStream()
                        onExitStream()
                    },
                )
            }
            is ConnectionState.Reconnecting -> {
                StreamStateOverlay(
                    title = "Reconnecting (${state.path.name}, attempt ${state.attempt})…",
                    subtitle = state.reason,
                    showSpinner = true,
                    onCancel = {
                        viewModel.disconnectStream()
                        onExitStream()
                    },
                )
            }
            is ConnectionState.Error -> {
                StreamStateOverlay(
                    title = "Stream Disconnected",
                    subtitle = state.message,
                    showSpinner = false,
                    onCancel = {
                        viewModel.disconnectStream()
                        onExitStream()
                    },
                )
            }
            is ConnectionState.Revoked -> {
                ConfirmModal(
                    title = "Device Access Revoked (403)",
                    body = state.reason,
                    confirmLabel = "Return to Hosts",
                    isDanger = true,
                    onConfirm = {
                        viewModel.disconnectStream()
                        onExitStream()
                    },
                    onDismiss = {
                        viewModel.disconnectStream()
                        onExitStream()
                    },
                )
            }
            else -> Unit
        }

        // 3. Top-right Live Latency (ms) + FPS HUD Pill (Entrepreneur Fix #1)
        val connectedState = connectionState as? ConnectionState.Connected
        if (connectedState != null) {
            Row(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(14.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val rttDisplay = lastRttMs?.let { "${it}ms" } ?: "--ms"
                val fpsDisplay = if (liveFps > 0) liveFps else connectedState.negotiated.fps
                val chromaTag = if (controls.quality.chroma444) " · 4:4:4" else ""
                val hudLabel = buildString {
                    append(if (connectedState.path == TransportPath.LAN) "LAN" else "E2EE RELAY")
                    append(" · ")
                    append("$rttDisplay · ${fpsDisplay}fps")
                    append(" · ")
                    append("${connectedState.negotiated.w}x${connectedState.negotiated.h}")
                    append(chromaTag)
                }
                StatusBadge(
                    label = hudLabel,
                    variant = if (connectedState.path == TransportPath.LAN) {
                        BadgeVariant.ONLINE_LAN
                    } else {
                        BadgeVariant.ONLINE_RELAY
                    },
                )
            }
        }

        // 4. Movable FloatingControlBar
        FloatingControlBar(
            expanded = floatingBarExpanded,
            privacyActive = controls.privacyCurtainEnabled,
            audioEnabled = controls.audioEnabled,
            keyboardVisible = keyboardVisible,
            modifier = Modifier
                .offset { IntOffset(barOffsetX.roundToInt(), barOffsetY.roundToInt()) }
                .pointerInput(Unit) {
                    detectDragGestures { change, dragAmount ->
                        change.consume()
                        barOffsetX = (barOffsetX + dragAmount.x).coerceIn(0f, 900f)
                        barOffsetY = (barOffsetY + dragAmount.y).coerceIn(0f, 1600f)
                    }
                },
            onToggleExpand = { floatingBarExpanded = !floatingBarExpanded },
            onTogglePrivacy = { viewModel.togglePrivacyCurtain() },
            onToggleAudio = { viewModel.toggleAudio() },
            onOpenMonitors = {
                viewModel.refreshDisplays()
                showMonitorSheet = true
            },
            onOpenInputQuality = { showInputQualityDrawer = true },
            onToggleKeyboard = { keyboardVisible = !keyboardVisible },
            onDisconnect = {
                viewModel.disconnectStream()
                onExitStream()
            },
        )

        // 5. Tier Gate prompt overlay (e.g. Stylus attempted on non-Ultra tier)
        controls.tierGatePrompt?.let { requiredTier ->
            Box(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .padding(top = 64.dp, start = 16.dp, end = 16.dp),
            ) {
                TierGateBanner(
                    requiredTier = requiredTier,
                    message = "Upgrade to ${requiredTier.displayName} (${requiredTier.monthlyPriceLabel}) to unlock this streaming or input feature.",
                    onUpgradeClick = {
                        viewModel.dismissTierGatePrompt()
                        onOpenUpgrade()
                    },
                    onDismiss = { viewModel.dismissTierGatePrompt() },
                )
            }
        }

        // 6. Pinned Keyboard Toggle & Hotkey Shortcut Bar (handles imePadding cleanly without shifting viewport)
        PinnedKeyboardShortcutBar(
            keyboardVisible = keyboardVisible,
            inputBuffer = keyboardInputBuffer,
            focusRequester = keyboardFocusRequester,
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .imePadding()
                .padding(horizontal = 12.dp, vertical = 10.dp),
            onToggleKeyboard = { keyboardVisible = !keyboardVisible },
            onInputChanged = { updated ->
                if (updated.length < keyboardInputBuffer.length) {
                    viewModel.sendShortcutKey("Backspace")
                } else if (updated.length > keyboardInputBuffer.length) {
                    val delta = updated.substring(keyboardInputBuffer.length)
                    // Entrepreneur Fix #6: UTF-8 IME-safe text input fallback (Vietnamese/CJK/emoji)
                    viewModel.sendUtf8TextInput(delta)
                }
                keyboardInputBuffer = if (updated.length > 32) "" else updated
            },
            onShortcutKey = { key, mods -> viewModel.sendShortcutKey(key, mods) },
        )
    }

    // S10 Overlay: Input Mode & Stream Quality Drawer
    if (showInputQualityDrawer) {
        InputQualityDrawer(
            currentTier = account.tier,
            controls = controls,
            onSelectInputMode = { viewModel.setInputMode(it) },
            onSensitivityChange = { viewModel.setTrackpadSensitivity(it) },
            onQualityChange = { viewModel.updateQuality(it) },
            onApplyTextSharp444Preset = { viewModel.applyTextSharp444Preset() },
            onToggleAdaptiveBitrate = { viewModel.toggleAdaptiveBitrate(it) },
            onUpgradeClick = {
                showInputQualityDrawer = false
                onOpenUpgrade()
            },
            onDismiss = { showInputQualityDrawer = false },
        )
    }

    // S11 Overlay: Monitor Switcher & Virtual Extended Display
    if (showMonitorSheet) {
        MonitorSwitcherSheet(
            viewModel = viewModel,
            onUpgradeClick = {
                showMonitorSheet = false
                onOpenUpgrade()
            },
            onDismiss = { showMonitorSheet = false },
        )
    }
}

@Composable
private fun FloatingControlBar(
    expanded: Boolean,
    privacyActive: Boolean,
    audioEnabled: Boolean,
    keyboardVisible: Boolean,
    modifier: Modifier = Modifier,
    onToggleExpand: () -> Unit,
    onTogglePrivacy: () -> Unit,
    onToggleAudio: () -> Unit,
    onOpenMonitors: () -> Unit,
    onOpenInputQuality: () -> Unit,
    onToggleKeyboard: () -> Unit,
    onDisconnect: () -> Unit,
) {
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(999.dp),
        color = TetherPaneColors.Surface.copy(alpha = 0.92f),
        border = BorderStroke(1.dp, TetherPaneColors.Outline),
        shadowElevation = 8.dp,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            IconButton(onClick = onToggleExpand, modifier = Modifier.size(38.dp)) {
                Icon(
                    imageVector = Icons.Rounded.DragIndicator,
                    contentDescription = "Drag or toggle control bar",
                    tint = TetherPaneColors.Primary,
                )
            }
            if (expanded) {
                IconButton(onClick = onTogglePrivacy, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = if (privacyActive) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                        contentDescription = "Toggle host privacy curtain",
                        tint = if (privacyActive) TetherPaneColors.Warning else TetherPaneColors.TextPrimary,
                    )
                }
                IconButton(onClick = onToggleAudio, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = if (audioEnabled) {
                            Icons.AutoMirrored.Rounded.VolumeUp
                        } else {
                            Icons.AutoMirrored.Rounded.VolumeOff
                        },
                        contentDescription = "Toggle PC audio",
                        tint = if (audioEnabled) TetherPaneColors.Secondary else TetherPaneColors.TextSecondary,
                    )
                }
                IconButton(onClick = onOpenMonitors, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.Monitor,
                        contentDescription = "Switch monitor or virtual display",
                        tint = TetherPaneColors.TextPrimary,
                    )
                }
                IconButton(onClick = onOpenInputQuality, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.Tune,
                        contentDescription = "Input mode and stream quality",
                        tint = TetherPaneColors.TextPrimary,
                    )
                }
                IconButton(onClick = onToggleKeyboard, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = if (keyboardVisible) Icons.Rounded.KeyboardHide else Icons.Rounded.Keyboard,
                        contentDescription = "Show or hide keyboard",
                        tint = if (keyboardVisible) TetherPaneColors.Primary else TetherPaneColors.TextPrimary,
                    )
                }
                IconButton(onClick = onDisconnect, modifier = Modifier.size(38.dp)) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = "Disconnect session",
                        tint = TetherPaneColors.Error,
                    )
                }
            }
        }
    }
}

@Composable
private fun PinnedKeyboardShortcutBar(
    keyboardVisible: Boolean,
    inputBuffer: String,
    focusRequester: FocusRequester,
    modifier: Modifier = Modifier,
    onToggleKeyboard: () -> Unit,
    onInputChanged: (String) -> Unit,
    onShortcutKey: (String, List<String>) -> Unit,
) {
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(14.dp),
        color = TetherPaneColors.Surface.copy(alpha = 0.90f),
        border = BorderStroke(1.dp, TetherPaneColors.Outline),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // Pinned Show/Hide Keyboard toggle button
            Button(
                onClick = onToggleKeyboard,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.height(36.dp),
            ) {
                Icon(
                    imageVector = if (keyboardVisible) Icons.Rounded.KeyboardHide else Icons.Rounded.Keyboard,
                    contentDescription = "Toggle Keyboard",
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                Text(
                    text = if (keyboardVisible) "Hide KB" else "Keyboard",
                    style = MaterialTheme.typography.labelLarge,
                )
            }

            // Hidden/compact IME bridge text field kept inside overlay so SurfaceView stays locked
            if (keyboardVisible) {
                BasicTextField(
                    value = inputBuffer,
                    onValueChange = onInputChanged,
                    singleLine = true,
                    cursorBrush = SolidColor(TetherPaneColors.Primary),
                    textStyle = MaterialTheme.typography.bodyMedium.copy(color = TetherPaneColors.TextPrimary),
                    modifier = Modifier
                        .width(1.dp)
                        .height(1.dp)
                        .focusRequester(focusRequester),
                )
            }

            Row(
                modifier = Modifier
                    .weight(1f)
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                ShortcutChip("Esc") { onShortcutKey("Escape", emptyList()) }
                ShortcutChip("Tab") { onShortcutKey("Tab", emptyList()) }
                ShortcutChip("Ctrl+C") { onShortcutKey("c", listOf("ctrl")) }
                ShortcutChip("Ctrl+V") { onShortcutKey("v", listOf("ctrl")) }
                ShortcutChip("Alt+Tab") { onShortcutKey("Tab", listOf("alt")) }
                ShortcutChip("Win") { onShortcutKey("Meta", emptyList()) }
                ShortcutChip("Del") { onShortcutKey("Delete", emptyList()) }
            }
        }
    }
}

@Composable
private fun ShortcutChip(label: String, onClick: () -> Unit) {
    OutlinedButton(
        onClick = onClick,
        shape = RoundedCornerShape(8.dp),
        modifier = Modifier.height(34.dp),
        border = BorderStroke(1.dp, TetherPaneColors.Outline),
    ) {
        Text(label, style = MaterialTheme.typography.labelSmall, color = TetherPaneColors.TextPrimary)
    }
}

@Composable
private fun StreamStateOverlay(
    title: String,
    subtitle: String,
    showSpinner: Boolean,
    onCancel: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(TetherPaneColors.Background.copy(alpha = 0.85f)),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier.padding(28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (showSpinner) {
                CircularProgressIndicator(color = TetherPaneColors.Primary)
            }
            Text(title, style = MaterialTheme.typography.titleLarge, color = TetherPaneColors.TextPrimary)
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = TetherPaneColors.TextSecondary)
            OutlinedButton(onClick = onCancel) {
                Text("Disconnect", color = TetherPaneColors.TextPrimary)
            }
        }
    }
}
