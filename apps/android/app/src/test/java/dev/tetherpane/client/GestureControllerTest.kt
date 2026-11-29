package dev.tetherpane.client

import dev.tetherpane.client.core.GestureController
import dev.tetherpane.client.core.InputEventDto
import dev.tetherpane.client.core.InputMode
import dev.tetherpane.client.core.PointerAction
import dev.tetherpane.client.core.PointerSample
import dev.tetherpane.client.core.PointerToolType
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TwoFingerButtonPolicy
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GestureControllerTest {

    @Test
    fun hold320msThenDrag_startsLeftButtonWindowDragAndReleasesOnUp() {
        val controller = GestureController(
            mode = InputMode.DIRECT_TOUCH,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
            dragSlopPx = 10f,
        )

        // Touch down at t=1000
        val downRes = controller.onPointerEvent(
            action = PointerAction.DOWN,
            pointers = listOf(PointerSample(pointerId = 0, x = 200f, y = 200f)),
            timestampMs = 1_000L,
        )
        assertEquals(1, downRes.events.size)
        assertEquals(InputEventDto.KIND_MOUSE_MOVE, downRes.events[0].kind)

        // Hold stationary until t=1320 (exact 320ms threshold)
        val tickRes = controller.onTick(1_320L)
        assertTrue(tickRes.holdFeedbackTriggered)

        // Move beyond drag slop -> triggers left-button down + touch_drag start
        val dragStart = controller.onPointerEvent(
            action = PointerAction.MOVE,
            pointers = listOf(PointerSample(pointerId = 0, x = 260f, y = 240f)),
            timestampMs = 1_350L,
        )
        assertEquals(2, dragStart.events.size)
        assertEquals(InputEventDto.KIND_MOUSE_BTN, dragStart.events[0].kind)
        assertEquals("left", dragStart.events[0].button)
        assertEquals("down", dragStart.events[0].action)
        assertEquals(InputEventDto.KIND_TOUCH_DRAG, dragStart.events[1].kind)
        assertEquals("start", dragStart.events[1].phase)

        // Continue dragging
        val dragMove = controller.onPointerEvent(
            action = PointerAction.MOVE,
            pointers = listOf(PointerSample(pointerId = 0, x = 350f, y = 300f)),
            timestampMs = 1_380L,
        )
        assertEquals(1, dragMove.events.size)
        assertEquals(InputEventDto.KIND_TOUCH_DRAG, dragMove.events[0].kind)
        assertEquals("move", dragMove.events[0].phase)

        // Lift finger -> touch_drag end + left-button up
        val dragEnd = controller.onPointerEvent(
            action = PointerAction.UP,
            pointers = listOf(PointerSample(pointerId = 0, x = 350f, y = 300f)),
            timestampMs = 1_420L,
        )
        assertEquals(2, dragEnd.events.size)
        assertEquals(InputEventDto.KIND_TOUCH_DRAG, dragEnd.events[0].kind)
        assertEquals("end", dragEnd.events[0].phase)
        assertEquals(InputEventDto.KIND_MOUSE_BTN, dragEnd.events[1].kind)
        assertEquals("left", dragEnd.events[1].button)
        assertEquals("up", dragEnd.events[1].action)
    }

    @Test
    fun hold320msAndLiftWithoutDrag_triggersRightClick() {
        val controller = GestureController(
            mode = InputMode.DIRECT_TOUCH,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
        )

        controller.onPointerEvent(
            action = PointerAction.DOWN,
            pointers = listOf(PointerSample(pointerId = 0, x = 400f, y = 500f)),
            timestampMs = 2_000L,
        )

        // Lift at t=2320 (>= 320ms) without moving beyond slop
        val upRes = controller.onPointerEvent(
            action = PointerAction.UP,
            pointers = listOf(PointerSample(pointerId = 0, x = 402f, y = 501f)),
            timestampMs = 2_320L,
        )
        assertEquals(2, upRes.events.size)
        assertEquals(InputEventDto.KIND_MOUSE_BTN, upRes.events[0].kind)
        assertEquals("right", upRes.events[0].button)
        assertEquals("down", upRes.events[0].action)
        assertEquals("right", upRes.events[1].button)
        assertEquals("up", upRes.events[1].action)
    }

    @Test
    fun shortTapUnder320ms_triggersLeftClick() {
        val controller = GestureController(
            mode = InputMode.DIRECT_TOUCH,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
        )

        controller.onPointerEvent(
            action = PointerAction.DOWN,
            pointers = listOf(PointerSample(pointerId = 0, x = 400f, y = 500f)),
            timestampMs = 2_000L,
        )
        val upRes = controller.onPointerEvent(
            action = PointerAction.UP,
            pointers = listOf(PointerSample(pointerId = 0, x = 401f, y = 500f)),
            timestampMs = 2_310L, // 310ms < 320ms
        )
        assertEquals(2, upRes.events.size)
        assertEquals("left", upRes.events[0].button)
        assertEquals("down", upRes.events[0].action)
        assertEquals("left", upRes.events[1].button)
        assertEquals("up", upRes.events[1].action)
    }

    @Test
    fun twoFingerSimultaneousLeftAndRightButtonHoldWhileDragging() {
        val controller = GestureController(
            mode = InputMode.DIRECT_TOUCH,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
            twoFingerButtonPolicy = TwoFingerButtonPolicy.AUTO_BY_SIDE,
        )

        // 1. Secondary finger to the RIGHT of primary -> right-button drag
        val p0 = PointerSample(pointerId = 0, x = 300f, y = 400f)
        val p1Right = PointerSample(pointerId = 1, x = 450f, y = 400f)

        controller.onPointerEvent(PointerAction.DOWN, listOf(p0), actionIndex = 0, timestampMs = 100L)
        val rightDown = controller.onPointerEvent(
            PointerAction.POINTER_DOWN,
            listOf(p0, p1Right),
            actionIndex = 1,
            timestampMs = 120L,
        )
        assertEquals("right", rightDown.events[0].button)
        assertEquals("down", rightDown.events[0].action)

        val rightDrag = controller.onPointerEvent(
            PointerAction.MOVE,
            listOf(p0.copy(x = 380f, y = 460f), p1Right),
            timestampMs = 150L,
        )
        assertEquals(InputEventDto.KIND_TOUCH_DRAG, rightDrag.events[0].kind)
        assertEquals("right", rightDrag.events[0].button)
        assertEquals("move", rightDrag.events[0].phase)

        val rightRelease = controller.onPointerEvent(
            PointerAction.POINTER_UP,
            listOf(p0.copy(x = 380f, y = 460f), p1Right),
            actionIndex = 1,
            timestampMs = 180L,
        )
        assertEquals("right", rightRelease.events[1].button)
        assertEquals("up", rightRelease.events[1].action)
        controller.onPointerEvent(PointerAction.UP, listOf(p0.copy(x = 380f, y = 460f)), timestampMs = 200L)

        // 2. Secondary finger to the LEFT of primary -> left-button drag
        val p2 = PointerSample(pointerId = 0, x = 500f, y = 400f)
        val p3Left = PointerSample(pointerId = 1, x = 350f, y = 400f)
        controller.onPointerEvent(PointerAction.DOWN, listOf(p2), actionIndex = 0, timestampMs = 500L)
        val leftDown = controller.onPointerEvent(
            PointerAction.POINTER_DOWN,
            listOf(p2, p3Left),
            actionIndex = 1,
            timestampMs = 520L,
        )
        assertEquals("left", leftDown.events[0].button)
        assertEquals("down", leftDown.events[0].action)
    }

    @Test
    fun virtualTrackpad_appliesRelativeDeltaAndClampsBounds() {
        val controller = GestureController(
            mode = InputMode.VIRTUAL_TRACKPAD,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
            trackpadSensitivity = 2.0f,
            dragSlopPx = 5f,
        )

        // Initial cursor is centered at (0.5, 0.5)
        assertEquals(0.5, controller.cursorX, 1e-6)
        assertEquals(0.5, controller.cursorY, 1e-6)

        controller.onPointerEvent(
            PointerAction.DOWN,
            listOf(PointerSample(0, x = 100f, y = 100f)),
            timestampMs = 10L,
        )
        // Move +100px X, -50px Y with 2.0 sensitivity -> +0.2 X, -0.1 Y
        val moveRes = controller.onPointerEvent(
            PointerAction.MOVE,
            listOf(PointerSample(0, x = 200f, y = 50f)),
            timestampMs = 25L,
        )
        assertEquals(1, moveRes.events.size)
        assertEquals(InputEventDto.KIND_MOUSE_MOVE, moveRes.events[0].kind)
        assertEquals(0.7, controller.cursorX, 1e-5)
        assertEquals(0.4, controller.cursorY, 1e-5)

        // Large delta clamps cleanly to [0.0, 1.0]
        controller.onPointerEvent(
            PointerAction.MOVE,
            listOf(PointerSample(0, x = 900f, y = -800f)),
            timestampMs = 40L,
        )
        assertEquals(1.0, controller.cursorX, 1e-6)
        assertEquals(0.0, controller.cursorY, 1e-6)
    }

    @Test
    fun stylusPressureTiltAndOrientation_gatedByUltraTier() {
        val stylusSample = PointerSample(
            pointerId = 0,
            x = 500f,
            y = 250f,
            pressure = 0.72f,
            tilt = 0.45f,
            orientation = 1.57f,
            toolType = PointerToolType.STYLUS,
        )

        // Non-Ultra tier (Premium) must block stylus pressure/tilt forwarding
        val premiumController = GestureController(
            mode = InputMode.STYLUS,
            tier = SubscriptionTier.PREMIUM,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
        )
        val blocked = premiumController.onPointerEvent(
            action = PointerAction.MOVE,
            pointers = listOf(stylusSample),
            timestampMs = 100L,
        )
        assertTrue(blocked.events.isEmpty())
        assertEquals(SubscriptionTier.ULTRA, blocked.tierGateRequired)

        // Ultra tier allows full stylus pressure + tilt + orientation forwarding
        val ultraController = GestureController(
            mode = InputMode.STYLUS,
            tier = SubscriptionTier.ULTRA,
            viewportWidth = 1000f,
            viewportHeight = 1000f,
        )
        val allowed = ultraController.onPointerEvent(
            action = PointerAction.MOVE,
            pointers = listOf(stylusSample),
            timestampMs = 100L,
        )
        assertNull(allowed.tierGateRequired)
        assertEquals(1, allowed.events.size)
        val ev = allowed.events[0]
        assertEquals(InputEventDto.KIND_STYLUS, ev.kind)
        assertEquals(0.5, ev.x!!, 1e-5)
        assertEquals(0.25, ev.y!!, 1e-5)
        assertEquals(0.72, ev.pressure!!, 1e-5)
        assertEquals(0.45, ev.tilt!!, 1e-5)
        assertEquals(1.57, ev.orientation!!, 1e-5)
        assertEquals("move", ev.phase)
    }
}
