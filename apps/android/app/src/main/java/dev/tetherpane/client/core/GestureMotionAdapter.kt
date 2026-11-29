package dev.tetherpane.client.core

import android.view.MotionEvent

/**
 * Android MotionEvent adapter converting framework touch & Wacom/Stylus axes
 * (AXIS_PRESSURE, AXIS_TILT, AXIS_ORIENTATION) into pure-Kotlin GestureController samples.
 */
object GestureMotionAdapter {
    fun dispatchMotionEvent(
        controller: GestureController,
        event: MotionEvent,
    ): GestureResult {
        val action = when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> PointerAction.DOWN
            MotionEvent.ACTION_POINTER_DOWN -> PointerAction.POINTER_DOWN
            MotionEvent.ACTION_MOVE -> PointerAction.MOVE
            MotionEvent.ACTION_POINTER_UP -> PointerAction.POINTER_UP
            MotionEvent.ACTION_UP -> PointerAction.UP
            MotionEvent.ACTION_HOVER_MOVE -> PointerAction.HOVER_MOVE
            MotionEvent.ACTION_CANCEL -> PointerAction.CANCEL
            else -> return GestureResult()
        }

        val samples = List(event.pointerCount) { idx ->
            val toolType = when (event.getToolType(idx)) {
                MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER -> PointerToolType.STYLUS
                MotionEvent.TOOL_TYPE_MOUSE -> PointerToolType.MOUSE
                else -> PointerToolType.FINGER
            }
            PointerSample(
                pointerId = event.getPointerId(idx),
                x = event.getX(idx),
                y = event.getY(idx),
                pressure = event.getAxisValue(MotionEvent.AXIS_PRESSURE, idx),
                tilt = event.getAxisValue(MotionEvent.AXIS_TILT, idx),
                orientation = event.getAxisValue(MotionEvent.AXIS_ORIENTATION, idx),
                toolType = toolType,
            )
        }

        return controller.onPointerEvent(
            action = action,
            pointers = samples,
            actionIndex = event.actionIndex,
            timestampMs = event.eventTime,
        )
    }
}
