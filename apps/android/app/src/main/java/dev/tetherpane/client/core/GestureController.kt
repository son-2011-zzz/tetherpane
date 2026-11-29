package dev.tetherpane.client.core

import kotlin.math.hypot

enum class InputMode {
    DIRECT_TOUCH,
    VIRTUAL_TRACKPAD,
    STYLUS,
}

enum class PointerToolType {
    FINGER,
    STYLUS,
    MOUSE,
}

enum class PointerAction {
    DOWN,
    POINTER_DOWN,
    MOVE,
    POINTER_UP,
    UP,
    HOVER_MOVE,
    CANCEL,
}

enum class TwoFingerButtonPolicy {
    /** Secondary finger left of primary holds left button; right of primary holds right button. */
    AUTO_BY_SIDE,
    FORCE_LEFT,
    FORCE_RIGHT,
}

data class PointerSample(
    val pointerId: Int,
    val x: Float,
    val y: Float,
    val pressure: Float = 1f,
    val tilt: Float = 0f,
    val orientation: Float = 0f,
    val toolType: PointerToolType = PointerToolType.FINGER,
)

data class GestureResult(
    val events: List<InputEventDto> = emptyList(),
    val tierGateRequired: SubscriptionTier? = null,
    val holdFeedbackTriggered: Boolean = false,
)

/**
 * Pure-Kotlin, deterministic gesture state machine supporting:
 * - Direct Touch & Virtual Trackpad relative delta cursor modes
 * - 320ms hold-and-drag window movement vs 320ms hold-and-lift right-click
 * - Simultaneous two-finger left/right mouse button hold while dragging
 * - Wacom/Stylus pressure, tilt, and orientation forwarding (Ultra tier gated)
 */
class GestureController(
    var mode: InputMode = InputMode.DIRECT_TOUCH,
    var tier: SubscriptionTier = SubscriptionTier.FREE,
    var viewportWidth: Float = 1920f,
    var viewportHeight: Float = 1080f,
    var trackpadSensitivity: Float = 1.35f,
    var dragSlopPx: Float = 14f,
    var twoFingerButtonPolicy: TwoFingerButtonPolicy = TwoFingerButtonPolicy.AUTO_BY_SIDE,
) {
    companion object {
        const val HOLD_THRESHOLD_MS: Long = 320L

        /**
         * Entrepreneur Fix #6: UTF-8 IME-safe text input event builder.
         * Preserves Vietnamese diacritics, CJK, and emoji as `{"kind":"text","utf8":"..."}`
         * so remote typing works reliably regardless of the host Windows keyboard locale.
         */
        fun buildUtf8TextEvent(rawText: String): InputEventDto? {
            if (rawText.isEmpty()) return null
            val normalized = java.text.Normalizer.normalize(rawText, java.text.Normalizer.Form.NFC)
            return InputEventDto.utf8Text(normalized)
        }
    }

    var cursorX: Double = 0.5
        private set
    var cursorY: Double = 0.5
        private set

    private var primaryPointerId: Int = -1
    private var secondaryPointerId: Int = -1
    private var downX: Float = 0f
    private var downY: Float = 0f
    private var lastPrimaryX: Float = 0f
    private var lastPrimaryY: Float = 0f
    private var downTimeMs: Long = 0L
    private var holdActivated: Boolean = false
    private var singleFingerDragging: Boolean = false
    private var movedBeyondSlop: Boolean = false
    private var twoFingerHeldButton: String? = null
    private var suppressUntilAllUp: Boolean = false

    fun updateViewport(width: Float, height: Float) {
        if (width > 0f && height > 0f) {
            viewportWidth = width
            viewportHeight = height
        }
    }

    fun reset() {
        primaryPointerId = -1
        secondaryPointerId = -1
        holdActivated = false
        singleFingerDragging = false
        movedBeyondSlop = false
        twoFingerHeldButton = null
        suppressUntilAllUp = false
    }

    /**
     * Optional periodic tick (e.g. every 32ms while pointer is down) so the UI can trigger
     * subtle haptic feedback the moment the 320ms hold threshold elapses.
     */
    fun onTick(nowMs: Long): GestureResult {
        if (primaryPointerId != -1 &&
            secondaryPointerId == -1 &&
            twoFingerHeldButton == null &&
            !movedBeyondSlop &&
            !holdActivated &&
            (nowMs - downTimeMs) >= HOLD_THRESHOLD_MS
        ) {
            holdActivated = true
            return GestureResult(holdFeedbackTriggered = true)
        }
        return GestureResult()
    }

    fun onPointerEvent(
        action: PointerAction,
        pointers: List<PointerSample>,
        actionIndex: Int = 0,
        timestampMs: Long,
    ): GestureResult {
        if (pointers.isEmpty()) {
            if (action == PointerAction.CANCEL) {
                return cancelActiveDrags()
            }
            return GestureResult()
        }

        val activePointer = pointers.getOrElse(actionIndex) { pointers.first() }

        // Stylus routing: either explicit STYLUS mode or hardware stylus tool
        if (mode == InputMode.STYLUS || activePointer.toolType == PointerToolType.STYLUS) {
            return handleStylusEvent(action, activePointer)
        }

        return when (action) {
            PointerAction.DOWN -> handlePrimaryDown(activePointer, timestampMs)
            PointerAction.POINTER_DOWN -> handleSecondaryDown(pointers, actionIndex)
            PointerAction.MOVE -> handleMove(pointers, timestampMs)
            PointerAction.POINTER_UP -> handlePointerUp(pointers, actionIndex)
            PointerAction.UP -> handleFinalUp(activePointer, timestampMs)
            PointerAction.HOVER_MOVE -> handleHoverMove(activePointer)
            PointerAction.CANCEL -> cancelActiveDrags()
        }
    }

    private fun handleStylusEvent(action: PointerAction, sample: PointerSample): GestureResult {
        if (!TierCapabilities.isAllowed(tier, GatedFeature.STYLUS_PRESSURE_TILT)) {
            return GestureResult(
                events = emptyList(),
                tierGateRequired = SubscriptionTier.ULTRA,
            )
        }
        val normX = normalizeX(sample.x)
        val normY = normalizeY(sample.y)
        cursorX = normX
        cursorY = normY
        val phase = when (action) {
            PointerAction.HOVER_MOVE -> "hover"
            PointerAction.DOWN, PointerAction.POINTER_DOWN -> "down"
            PointerAction.MOVE -> "move"
            PointerAction.UP, PointerAction.POINTER_UP, PointerAction.CANCEL -> "up"
        }
        val event = InputEventDto.stylus(
            x = normX,
            y = normY,
            pressure = sample.pressure.toDouble().coerceIn(0.0, 1.0),
            tilt = sample.tilt.toDouble(),
            orientation = sample.orientation.toDouble(),
            phase = phase,
        )
        return GestureResult(events = listOf(event))
    }

    private fun handlePrimaryDown(sample: PointerSample, timestampMs: Long): GestureResult {
        reset()
        primaryPointerId = sample.pointerId
        downX = sample.x
        downY = sample.y
        lastPrimaryX = sample.x
        lastPrimaryY = sample.y
        downTimeMs = timestampMs

        val events = mutableListOf<InputEventDto>()
        if (mode == InputMode.DIRECT_TOUCH) {
            cursorX = normalizeX(sample.x)
            cursorY = normalizeY(sample.y)
            events += InputEventDto.mouseMove(cursorX, cursorY)
        }
        return GestureResult(events = events)
    }

    private fun handleSecondaryDown(
        pointers: List<PointerSample>,
        actionIndex: Int,
    ): GestureResult {
        if (primaryPointerId == -1 || pointers.size < 2) return GestureResult()
        val primary = pointers.firstOrNull { it.pointerId == primaryPointerId } ?: pointers.first()
        val secondary = pointers.getOrElse(actionIndex) {
            pointers.first { it.pointerId != primary.pointerId }
        }
        secondaryPointerId = secondary.pointerId

        val events = mutableListOf<InputEventDto>()
        // If a single-finger 320ms drag was active, cleanly end it before switching to 2-finger drag
        if (singleFingerDragging) {
            events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = "left", phase = "end")
            events += InputEventDto.mouseBtn("left", "up", cursorX, cursorY)
            singleFingerDragging = false
        }

        val button = when (twoFingerButtonPolicy) {
            TwoFingerButtonPolicy.FORCE_LEFT -> "left"
            TwoFingerButtonPolicy.FORCE_RIGHT -> "right"
            TwoFingerButtonPolicy.AUTO_BY_SIDE ->
                if (secondary.x >= primary.x) "right" else "left"
        }
        twoFingerHeldButton = button
        movedBeyondSlop = true
        lastPrimaryX = primary.x
        lastPrimaryY = primary.y

        events += InputEventDto.mouseBtn(button, "down", cursorX, cursorY)
        events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = button, phase = "start")
        return GestureResult(events = events)
    }

    private fun handleMove(pointers: List<PointerSample>, timestampMs: Long): GestureResult {
        if (suppressUntilAllUp || primaryPointerId == -1) return GestureResult()

        val primary = pointers.firstOrNull { it.pointerId == primaryPointerId } ?: return GestureResult()
        val rawDx = primary.x - lastPrimaryX
        val rawDy = primary.y - lastPrimaryY
        lastPrimaryX = primary.x
        lastPrimaryY = primary.y

        // Active simultaneous two-finger button-hold + drag
        val activeTwoFingerBtn = twoFingerHeldButton
        if (activeTwoFingerBtn != null) {
            val (normDx, normDy) = applyCursorMovement(primary.x, primary.y, rawDx, rawDy)
            return GestureResult(
                events = listOf(
                    InputEventDto.touchDrag(
                        x = cursorX,
                        y = cursorY,
                        dx = normDx,
                        dy = normDy,
                        button = activeTwoFingerBtn,
                        phase = "move",
                    ),
                ),
            )
        }

        val distFromDown = hypot((primary.x - downX).toDouble(), (primary.y - downY).toDouble())
        val elapsed = timestampMs - downTimeMs
        var holdJustTriggered = false

        if (!holdActivated && !movedBeyondSlop && elapsed >= HOLD_THRESHOLD_MS) {
            holdActivated = true
            holdJustTriggered = true
        }

        val events = mutableListOf<InputEventDto>()

        if (holdActivated && !singleFingerDragging && distFromDown > dragSlopPx) {
            // 320ms hold followed by drag -> start left-button window drag
            singleFingerDragging = true
            movedBeyondSlop = true
            val (normDx, normDy) = applyCursorMovement(primary.x, primary.y, rawDx, rawDy)
            events += InputEventDto.mouseBtn("left", "down", cursorX, cursorY)
            events += InputEventDto.touchDrag(
                x = cursorX,
                y = cursorY,
                dx = normDx,
                dy = normDy,
                button = "left",
                phase = "start",
            )
            return GestureResult(events = events, holdFeedbackTriggered = holdJustTriggered)
        }

        if (singleFingerDragging) {
            val (normDx, normDy) = applyCursorMovement(primary.x, primary.y, rawDx, rawDy)
            events += InputEventDto.touchDrag(
                x = cursorX,
                y = cursorY,
                dx = normDx,
                dy = normDy,
                button = "left",
                phase = "move",
            )
            return GestureResult(events = events)
        }

        if (distFromDown > dragSlopPx) {
            movedBeyondSlop = true
            val (normDx, normDy) = applyCursorMovement(primary.x, primary.y, rawDx, rawDy)
            events += InputEventDto.mouseMove(cursorX, cursorY, normDx, normDy)
        }

        return GestureResult(events = events, holdFeedbackTriggered = holdJustTriggered)
    }

    private fun handlePointerUp(pointers: List<PointerSample>, actionIndex: Int): GestureResult {
        val lifted = pointers.getOrNull(actionIndex) ?: return GestureResult()
        val heldBtn = twoFingerHeldButton
        if (heldBtn != null && (lifted.pointerId == secondaryPointerId || lifted.pointerId == primaryPointerId)) {
            val events = listOf(
                InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = heldBtn, phase = "end"),
                InputEventDto.mouseBtn(heldBtn, "up", cursorX, cursorY),
            )
            twoFingerHeldButton = null
            secondaryPointerId = -1
            suppressUntilAllUp = true
            return GestureResult(events = events)
        }
        return GestureResult()
    }

    private fun handleFinalUp(sample: PointerSample, timestampMs: Long): GestureResult {
        if (suppressUntilAllUp) {
            reset()
            return GestureResult()
        }

        val events = mutableListOf<InputEventDto>()
        val heldBtn = twoFingerHeldButton
        val elapsed = timestampMs - downTimeMs

        when {
            heldBtn != null -> {
                events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = heldBtn, phase = "end")
                events += InputEventDto.mouseBtn(heldBtn, "up", cursorX, cursorY)
            }
            singleFingerDragging -> {
                events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = "left", phase = "end")
                events += InputEventDto.mouseBtn("left", "up", cursorX, cursorY)
            }
            !movedBeyondSlop && (holdActivated || elapsed >= HOLD_THRESHOLD_MS) -> {
                // 320ms hold and lift without drag -> right-click
                if (mode == InputMode.DIRECT_TOUCH) {
                    cursorX = normalizeX(sample.x)
                    cursorY = normalizeY(sample.y)
                }
                events += InputEventDto.mouseBtn("right", "down", cursorX, cursorY)
                events += InputEventDto.mouseBtn("right", "up", cursorX, cursorY)
            }
            !movedBeyondSlop -> {
                // Short tap -> left-click
                if (mode == InputMode.DIRECT_TOUCH) {
                    cursorX = normalizeX(sample.x)
                    cursorY = normalizeY(sample.y)
                }
                events += InputEventDto.mouseBtn("left", "down", cursorX, cursorY)
                events += InputEventDto.mouseBtn("left", "up", cursorX, cursorY)
            }
        }

        reset()
        return GestureResult(events = events)
    }

    private fun handleHoverMove(sample: PointerSample): GestureResult {
        cursorX = normalizeX(sample.x)
        cursorY = normalizeY(sample.y)
        return GestureResult(events = listOf(InputEventDto.mouseMove(cursorX, cursorY)))
    }

    private fun cancelActiveDrags(): GestureResult {
        val events = mutableListOf<InputEventDto>()
        twoFingerHeldButton?.let { btn ->
            events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = btn, phase = "end")
            events += InputEventDto.mouseBtn(btn, "up", cursorX, cursorY)
        }
        if (singleFingerDragging) {
            events += InputEventDto.touchDrag(cursorX, cursorY, 0.0, 0.0, button = "left", phase = "end")
            events += InputEventDto.mouseBtn("left", "up", cursorX, cursorY)
        }
        reset()
        return GestureResult(events = events)
    }

    private fun applyCursorMovement(x: Float, y: Float, rawDx: Float, rawDy: Float): Pair<Double, Double> {
        val prevX = cursorX
        val prevY = cursorY
        if (mode == InputMode.VIRTUAL_TRACKPAD) {
            val deltaX = (rawDx * trackpadSensitivity) / viewportWidth.coerceAtLeast(1f)
            val deltaY = (rawDy * trackpadSensitivity) / viewportHeight.coerceAtLeast(1f)
            cursorX = (cursorX + deltaX).coerceIn(0.0, 1.0)
            cursorY = (cursorY + deltaY).coerceIn(0.0, 1.0)
        } else {
            cursorX = normalizeX(x)
            cursorY = normalizeY(y)
        }
        return Pair(cursorX - prevX, cursorY - prevY)
    }

    private fun normalizeX(x: Float): Double =
        (x / viewportWidth.coerceAtLeast(1f)).toDouble().coerceIn(0.0, 1.0)

    private fun normalizeY(y: Float): Double =
        (y / viewportHeight.coerceAtLeast(1f)).toDouble().coerceIn(0.0, 1.0)
}
