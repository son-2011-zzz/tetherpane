package dev.tetherpane.client.v2

import android.view.HapticFeedbackConstants
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Mouse
import androidx.compose.material.icons.rounded.PhotoCamera
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.UnfoldMore
import androidx.compose.material.icons.rounded.ZoomOutMap
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import kotlin.math.min
import kotlin.math.roundToInt

private object ViewerPalette {
    val Background = Color(0xFF070A12)
    val Surface = Color(0xFF0F172A)
    val Pad = Color(0xFF0B1220)
    val Glass = Color(0xB30F172A)
    val Cyan = Color(0xFF38BDF8)
    val Emerald = Color(0xFF34D399)
    val Amber = Color(0xFFF59E0B)
    val Rose = Color(0xFFFB7185)
    val Text = Color(0xFFE2E8F0)
    val Muted = Color(0xFF94A3B8)
    val Border = Color(0x3338BDF8)
}

private const val ViewerMinZoom = 1f
private const val ViewerMaxZoom = 4f

/** Full trackpad width swipe moves the remote cursor across 125% of the remote screen at 1x zoom. */
private const val ViewerTrackpadGain = 1.25f

/** One mouse-wheel notch in Windows wheel-delta units. */
private const val ViewerWheelNotch = 120f

/** Finger travel on the scroll strip that produces one wheel notch. */
private const val ViewerScrollStepDp = 18f

private fun viewerText(language: String, vi: String, en: String): String =
    if (language.lowercase().startsWith("vi")) vi else en

/**
 * Live PC screen viewer with pinch-to-zoom, pan, normalized tap mapping and a precision trackpad dock.
 *
 * Coordinates passed to [onTapRemote] and [onRightClickRemote] are normalized to the remote frame
 * (`0f..1f` on both axes, origin top-left), independent of zoom, pan and letterboxing.
 * [onScrollRemote] deltas use wheel-delta units (120 per notch); positive `deltaY` scrolls down.
 *
 * When [frameBitmap] is null, [liveSurface] (for example a hardware-decoded TextureView) is drawn
 * aspect-fit into the same letterbox rect, sized from [remoteWidth] x [remoteHeight], so tap mapping,
 * zoom and pan behave identically.
 */
@Composable
fun EnhancedScreenViewer(
    frameBitmap: ImageBitmap?,
    fps: Float,
    pingMs: Long?,
    remoteWidth: Int,
    remoteHeight: Int,
    language: String = "vi",
    onTapRemote: (normX: Float, normY: Float) -> Unit,
    onRightClickRemote: (normX: Float, normY: Float) -> Unit,
    onScrollRemote: (deltaX: Float, deltaY: Float) -> Unit,
    onSendText: (String) -> Unit,
    onSaveSnapshot: () -> Unit,
    onToggleFullscreen: () -> Unit,
    liveSurface: (@Composable () -> Unit)? = null,
) {
    val view = LocalView.current
    var zoom by remember { mutableFloatStateOf(ViewerMinZoom) }
    var pan by remember { mutableStateOf(Offset.Zero) }
    var cursorX by remember { mutableFloatStateOf(0.5f) }
    var cursorY by remember { mutableFloatStateOf(0.5f) }
    var trackpadOpen by rememberSaveable { mutableStateOf(true) }
    var keyboardOpen by rememberSaveable { mutableStateOf(false) }

    val latestTap by rememberUpdatedState(onTapRemote)
    val latestRightClick by rememberUpdatedState(onRightClickRemote)

    // The drawn frame defines the letterbox rect; fall back to the reported remote size.
    val frameW = frameBitmap?.width ?: remoteWidth
    val frameH = frameBitmap?.height ?: remoteHeight
    val hudW = if (remoteWidth > 0) remoteWidth else frameBitmap?.width ?: 0
    val hudH = if (remoteHeight > 0) remoteHeight else frameBitmap?.height ?: 0

    val resetZoom = {
        zoom = ViewerMinZoom
        pan = Offset.Zero
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(ViewerPalette.Background),
    ) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .clipToBounds()
                .background(Color.Black)
                .pointerInput(Unit) {
                    detectTransformGestures { centroid, panChange, zoomChange, _ ->
                        val nextZoom = (zoom * zoomChange).coerceIn(ViewerMinZoom, ViewerMaxZoom)
                        val applied = nextZoom / zoom
                        val proposed = centroid - (centroid - pan) * applied + panChange
                        zoom = nextZoom
                        pan = viewerClampPan(proposed, nextZoom, size.toSize())
                    }
                }
                .pointerInput(frameW, frameH) {
                    detectTapGestures(
                        onDoubleTap = { resetZoom() },
                        onLongPress = { position ->
                            viewerScreenToNorm(position, size.toSize(), frameW, frameH, zoom, pan)?.let { norm ->
                                cursorX = norm.x
                                cursorY = norm.y
                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                latestRightClick(norm.x, norm.y)
                            }
                        },
                        onTap = { position ->
                            viewerScreenToNorm(position, size.toSize(), frameW, frameH, zoom, pan)?.let { norm ->
                                cursorX = norm.x
                                cursorY = norm.y
                                latestTap(norm.x, norm.y)
                            }
                        },
                    )
                },
        ) {
            val surfaceFrame = frameBitmap == null && liveSurface != null && remoteWidth > 0 && remoteHeight > 0
            if (surfaceFrame && liveSurface != null) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            transformOrigin = TransformOrigin(0f, 0f)
                            scaleX = zoom
                            scaleY = zoom
                            translationX = pan.x
                            translationY = pan.y
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.aspectRatio(remoteWidth.toFloat() / remoteHeight.toFloat())) { liveSurface() }
                }
            }
            if (frameBitmap != null || surfaceFrame) {
                if (frameBitmap != null) Image(
                    bitmap = frameBitmap,
                    contentDescription = viewerText(language, "Màn hình PC trực tiếp", "Live PC screen"),
                    modifier = Modifier
                        .fillMaxSize()
                        .graphicsLayer {
                            transformOrigin = TransformOrigin(0f, 0f)
                            scaleX = zoom
                            scaleY = zoom
                            translationX = pan.x
                            translationY = pan.y
                        },
                    contentScale = ContentScale.Fit,
                    filterQuality = FilterQuality.Medium,
                )
                if (trackpadOpen) {
                    Canvas(Modifier.fillMaxSize()) {
                        val rect = viewerFitRect(size, frameW, frameH)
                        val point = Offset(
                            rect.left + cursorX * rect.width,
                            rect.top + cursorY * rect.height,
                        ) * zoom + pan
                        val radius = 9.dp.toPx()
                        val stroke = 1.5.dp.toPx()
                        drawCircle(ViewerPalette.Cyan.copy(alpha = 0.22f), radius = radius, center = point)
                        drawCircle(ViewerPalette.Cyan, radius = radius, center = point, style = Stroke(width = stroke))
                        val inner = radius * 0.45f
                        val outer = radius * 1.8f
                        drawLine(ViewerPalette.Cyan, Offset(point.x - outer, point.y), Offset(point.x - inner, point.y), stroke)
                        drawLine(ViewerPalette.Cyan, Offset(point.x + inner, point.y), Offset(point.x + outer, point.y), stroke)
                        drawLine(ViewerPalette.Cyan, Offset(point.x, point.y - outer), Offset(point.x, point.y - inner), stroke)
                        drawLine(ViewerPalette.Cyan, Offset(point.x, point.y + inner), Offset(point.x, point.y + outer), stroke)
                    }
                }
            } else {
                ViewerWaiting(language, Modifier.align(Alignment.Center))
            }

            ViewerHud(
                fps = fps,
                pingMs = pingMs,
                width = hudW,
                height = hudH,
                zoom = zoom,
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(12.dp),
            )
            Row(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (zoom > ViewerMinZoom + 0.01f) {
                    ViewerGlassIconButton(Icons.Rounded.ZoomOutMap, viewerText(language, "Đặt lại zoom 1×", "Reset zoom to 1×"), resetZoom)
                }
                ViewerGlassIconButton(Icons.Rounded.Fullscreen, viewerText(language, "Toàn màn hình", "Fullscreen"), onToggleFullscreen)
            }
        }

        Box(
            Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(ViewerPalette.Border),
        )
        AnimatedVisibility(visible = trackpadOpen, enter = expandVertically(), exit = shrinkVertically()) {
            ViewerPrecisionTrackpad(
                language = language,
                onMoveCursor = { dx, dy ->
                    // Finer cursor control while zoomed in.
                    cursorX = (cursorX + dx / zoom).coerceIn(0f, 1f)
                    cursorY = (cursorY + dy / zoom).coerceIn(0f, 1f)
                },
                onLeftClick = {
                    view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                    onTapRemote(cursorX, cursorY)
                },
                onRightClick = {
                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                    onRightClickRemote(cursorX, cursorY)
                },
                onScroll = onScrollRemote,
            )
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(ViewerPalette.Surface)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ViewerDockChip(
                icon = Icons.Rounded.TouchApp,
                label = "Trackpad",
                selected = trackpadOpen,
                modifier = Modifier.weight(1f),
                onClick = { trackpadOpen = !trackpadOpen },
            )
            ViewerDockChip(
                icon = Icons.Rounded.Keyboard,
                label = viewerText(language, "Bàn phím", "Keyboard"),
                selected = keyboardOpen,
                modifier = Modifier.weight(1f),
                onClick = { keyboardOpen = true },
            )
            ViewerDockChip(
                icon = Icons.Rounded.PhotoCamera,
                label = viewerText(language, "Chụp", "Snapshot"),
                selected = false,
                modifier = Modifier.weight(1f),
                onClick = {
                    view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                    onSaveSnapshot()
                },
            )
        }
    }

    if (keyboardOpen) {
        ViewerKeyboardDialog(
            language = language,
            onDismiss = { keyboardOpen = false },
            onSend = { text ->
                view.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
                onSendText(text)
            },
        )
    }
}

@Composable
private fun ViewerPrecisionTrackpad(
    language: String,
    onMoveCursor: (dx: Float, dy: Float) -> Unit,
    onLeftClick: () -> Unit,
    onRightClick: () -> Unit,
    onScroll: (deltaX: Float, deltaY: Float) -> Unit,
) {
    val latestMove by rememberUpdatedState(onMoveCursor)
    val latestLeft by rememberUpdatedState(onLeftClick)
    val latestRight by rememberUpdatedState(onRightClick)
    val latestScroll by rememberUpdatedState(onScroll)
    val scrollStepPx = with(LocalDensity.current) { ViewerScrollStepDp.dp.toPx() }
    val padShape = RoundedCornerShape(16.dp)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(ViewerPalette.Surface)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(148.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(padShape)
                    .background(ViewerPalette.Pad)
                    .border(1.dp, ViewerPalette.Border, padShape)
                    .pointerInput(Unit) {
                        detectDragGestures { change, drag ->
                            change.consume()
                            val w = size.width.coerceAtLeast(1)
                            val h = size.height.coerceAtLeast(1)
                            latestMove(drag.x / w * ViewerTrackpadGain, drag.y / h * ViewerTrackpadGain)
                        }
                    }
                    .pointerInput(Unit) {
                        detectTapGestures(
                            onTap = { latestLeft() },
                            onLongPress = { latestRight() },
                        )
                    },
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Icon(Icons.Rounded.TouchApp, contentDescription = null, tint = ViewerPalette.Cyan.copy(alpha = 0.6f))
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = viewerText(language, "Kéo 1 ngón để di chuyển con trỏ", "Drag one finger to move the cursor"),
                        color = ViewerPalette.Muted,
                        fontSize = 12.sp,
                        textAlign = TextAlign.Center,
                    )
                    Text(
                        text = viewerText(language, "Chạm = click trái · Giữ = click phải", "Tap = left click · Hold = right click"),
                        color = ViewerPalette.Muted.copy(alpha = 0.7f),
                        fontSize = 11.sp,
                        textAlign = TextAlign.Center,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .width(52.dp)
                    .fillMaxHeight()
                    .clip(padShape)
                    .background(ViewerPalette.Pad)
                    .border(1.dp, ViewerPalette.Border, padShape)
                    .pointerInput(scrollStepPx) {
                        var accumulated = 0f
                        detectVerticalDragGestures(
                            onDragEnd = { accumulated = 0f },
                            onDragCancel = { accumulated = 0f },
                        ) { change, dragAmount ->
                            change.consume()
                            accumulated += dragAmount
                            val notches = (accumulated / scrollStepPx).toInt()
                            if (notches != 0) {
                                accumulated -= notches * scrollStepPx
                                latestScroll(0f, notches * ViewerWheelNotch)
                            }
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxHeight()
                        .padding(vertical = 8.dp),
                    verticalArrangement = Arrangement.SpaceBetween,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Icon(Icons.Rounded.KeyboardArrowUp, contentDescription = null, tint = ViewerPalette.Muted)
                    Icon(
                        imageVector = Icons.Rounded.UnfoldMore,
                        contentDescription = viewerText(language, "Dải cuộn", "Scroll strip"),
                        tint = ViewerPalette.Emerald,
                    )
                    Icon(Icons.Rounded.KeyboardArrowDown, contentDescription = null, tint = ViewerPalette.Muted)
                }
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ViewerActionButton(
                icon = Icons.Rounded.Mouse,
                label = viewerText(language, "Click trái", "Left click"),
                color = ViewerPalette.Cyan,
                modifier = Modifier.weight(1f),
                onClick = { latestLeft() },
            )
            ViewerActionButton(
                icon = Icons.Rounded.Mouse,
                label = viewerText(language, "Click phải", "Right click"),
                color = ViewerPalette.Amber,
                modifier = Modifier.weight(1f),
                onClick = { latestRight() },
            )
            ViewerActionButton(
                icon = Icons.Rounded.KeyboardArrowUp,
                label = viewerText(language, "Cuộn lên", "Scroll up"),
                color = ViewerPalette.Emerald,
                modifier = Modifier.weight(1f),
                onClick = { latestScroll(0f, -ViewerWheelNotch) },
            )
            ViewerActionButton(
                icon = Icons.Rounded.KeyboardArrowDown,
                label = viewerText(language, "Cuộn xuống", "Scroll down"),
                color = ViewerPalette.Emerald,
                modifier = Modifier.weight(1f),
                onClick = { latestScroll(0f, ViewerWheelNotch) },
            )
        }
    }
}

@Composable
private fun ViewerKeyboardDialog(language: String, onDismiss: () -> Unit, onSend: (String) -> Unit) {
    var text by rememberSaveable { mutableStateOf("") }
    val focusRequester = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        runCatching { focusRequester.requestFocus() }
    }
    val submit: () -> Unit = {
        if (text.isNotEmpty()) {
            onSend(text)
            text = ""
            onDismiss()
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = ViewerPalette.Surface,
        iconContentColor = ViewerPalette.Cyan,
        titleContentColor = ViewerPalette.Text,
        textContentColor = ViewerPalette.Muted,
        icon = { Icon(Icons.Rounded.Keyboard, contentDescription = null) },
        title = { Text(viewerText(language, "Nhập nhanh lên PC", "Quick input to PC")) },
        text = {
            Column {
                Text(
                    text = viewerText(
                        language,
                        "Văn bản sẽ được gõ vào cửa sổ đang focus trên PC.",
                        "Text is typed into the focused window on the PC.",
                    ),
                    fontSize = 13.sp,
                )
                Spacer(Modifier.height(12.dp))
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(focusRequester),
                    placeholder = { Text(viewerText(language, "Nhập văn bản…", "Type text…")) },
                    minLines = 2,
                    maxLines = 6,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { submit() }),
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedTextColor = ViewerPalette.Text,
                        unfocusedTextColor = ViewerPalette.Text,
                        focusedBorderColor = ViewerPalette.Cyan,
                        unfocusedBorderColor = ViewerPalette.Border,
                        cursorColor = ViewerPalette.Cyan,
                        focusedContainerColor = ViewerPalette.Pad,
                        unfocusedContainerColor = ViewerPalette.Pad,
                        focusedPlaceholderColor = ViewerPalette.Muted,
                        unfocusedPlaceholderColor = ViewerPalette.Muted,
                    ),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = submit,
                enabled = text.isNotEmpty(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = ViewerPalette.Cyan,
                    contentColor = ViewerPalette.Background,
                ),
            ) {
                Icon(Icons.AutoMirrored.Rounded.Send, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(6.dp))
                Text(viewerText(language, "Gửi", "Send"), fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(viewerText(language, "Huỷ", "Cancel"), color = ViewerPalette.Muted)
            }
        },
    )
}

@Composable
private fun ViewerHud(fps: Float, pingMs: Long?, width: Int, height: Int, zoom: Float, modifier: Modifier = Modifier) {
    val fpsValue = if (fps.isFinite() && fps > 0f) fps.roundToInt() else 0
    val pingColor = when {
        pingMs == null -> ViewerPalette.Muted
        pingMs < 60L -> ViewerPalette.Emerald
        pingMs < 150L -> ViewerPalette.Amber
        else -> ViewerPalette.Rose
    }
    Row(
        modifier = modifier
            .clip(CircleShape)
            .background(ViewerPalette.Glass)
            .border(1.dp, ViewerPalette.Border, CircleShape)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            Modifier
                .size(7.dp)
                .clip(CircleShape)
                .background(if (fpsValue > 0) ViewerPalette.Emerald else ViewerPalette.Rose),
        )
        ViewerHudValue("$fpsValue", "FPS", ViewerPalette.Cyan)
        ViewerHudDivider()
        ViewerHudValue(pingMs?.toString() ?: "—", "ms", pingColor)
        ViewerHudDivider()
        ViewerHudValue(if (width > 0 && height > 0) "$width × $height" else "—", "", ViewerPalette.Text)
        if (zoom > ViewerMinZoom + 0.01f) {
            ViewerHudDivider()
            ViewerHudValue("${(zoom * 100f).roundToInt()}", "%", ViewerPalette.Amber)
        }
    }
}

@Composable
private fun ViewerHudValue(value: String, unit: String, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(value, color = color, fontFamily = FontFamily.Monospace, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
        if (unit.isNotEmpty()) {
            Spacer(Modifier.width(3.dp))
            Text(unit, color = ViewerPalette.Muted, fontSize = 10.sp)
        }
    }
}

@Composable
private fun ViewerHudDivider() {
    Box(
        Modifier
            .width(1.dp)
            .height(12.dp)
            .background(ViewerPalette.Border),
    )
}

@Composable
private fun ViewerWaiting(language: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        CircularProgressIndicator(
            modifier = Modifier.size(36.dp),
            color = ViewerPalette.Cyan,
            strokeWidth = 2.dp,
        )
        Spacer(Modifier.height(12.dp))
        Text(
            text = viewerText(language, "Đang chờ khung hình từ PC…", "Waiting for frames from the PC…"),
            color = ViewerPalette.Muted,
            fontSize = 13.sp,
        )
    }
}

@Composable
private fun ViewerGlassIconButton(icon: ImageVector, description: String, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(ViewerPalette.Glass)
            .border(1.dp, ViewerPalette.Border, CircleShape)
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = description, tint = ViewerPalette.Text, modifier = Modifier.size(20.dp))
    }
}

@Composable
private fun ViewerDockChip(
    icon: ImageVector,
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(12.dp)
    val tint = if (selected) ViewerPalette.Cyan else ViewerPalette.Muted
    Row(
        modifier = modifier
            .clip(shape)
            .background(if (selected) ViewerPalette.Cyan.copy(alpha = 0.16f) else ViewerPalette.Pad)
            .border(1.dp, if (selected) ViewerPalette.Cyan.copy(alpha = 0.6f) else ViewerPalette.Border, shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text(label, color = if (selected) ViewerPalette.Cyan else ViewerPalette.Text, fontSize = 12.sp, maxLines = 1)
    }
}

@Composable
private fun ViewerActionButton(
    icon: ImageVector,
    label: String,
    color: Color,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier = modifier
            .clip(shape)
            .background(color.copy(alpha = 0.10f))
            .border(1.dp, color.copy(alpha = 0.35f), shape)
            .clickable(onClick = onClick)
            .padding(vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(icon, contentDescription = null, tint = color, modifier = Modifier.size(18.dp))
        Spacer(Modifier.height(2.dp))
        Text(label, color = ViewerPalette.Text, fontSize = 11.sp, maxLines = 1)
    }
}

/** Rect occupied by a `frameW × frameH` frame drawn with [ContentScale.Fit] inside [container]. */
private fun viewerFitRect(container: Size, frameW: Int, frameH: Int): Rect {
    if (container.width <= 0f || container.height <= 0f) return Rect.Zero
    if (frameW <= 0 || frameH <= 0) return Rect(0f, 0f, container.width, container.height)
    val scale = min(container.width / frameW, container.height / frameH)
    val w = frameW * scale
    val h = frameH * scale
    val left = (container.width - w) / 2f
    val top = (container.height - h) / 2f
    return Rect(left, top, left + w, top + h)
}

/**
 * Maps a touch in viewer coordinates to normalized remote coordinates, undoing the
 * `screen = content * zoom + pan` transform (origin top-left). Returns null for letterbox touches.
 */
private fun viewerScreenToNorm(
    position: Offset,
    container: Size,
    frameW: Int,
    frameH: Int,
    zoom: Float,
    pan: Offset,
): Offset? {
    val rect = viewerFitRect(container, frameW, frameH)
    if (rect.width <= 0f || rect.height <= 0f || zoom <= 0f) return null
    val content = (position - pan) / zoom
    val nx = (content.x - rect.left) / rect.width
    val ny = (content.y - rect.top) / rect.height
    if (nx !in 0f..1f || ny !in 0f..1f) return null
    return Offset(nx, ny)
}

/** Keeps the zoomed content covering the viewport so no empty edge can be panned into view. */
private fun viewerClampPan(proposed: Offset, zoom: Float, container: Size): Offset {
    val minX = (container.width - container.width * zoom).coerceAtMost(0f)
    val minY = (container.height - container.height * zoom).coerceAtMost(0f)
    return Offset(proposed.x.coerceIn(minX, 0f), proposed.y.coerceIn(minY, 0f))
}
