package dev.tetherpane.client.core

import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.media.MediaCodec
import android.media.MediaFormat
import android.view.Surface
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Hardware H.264 / HEVC MediaCodec decoder rendering directly to a SurfaceView's Surface,
 * with automatic JPEG/MJPEG software fallback so both negotiated stream modes render cleanly.
 */
class MediaCodecVideoDecoder {
    private val lock = Any()
    private val released = AtomicBoolean(false)

    private var surface: Surface? = null
    private var codec: MediaCodec? = null
    private var activeCodecName: String = "h264"
    private var videoWidth: Int = 1920
    private var videoHeight: Int = 1080
    private var waitingForKeyframe: Boolean = true
    private val mjpegPaint = Paint(Paint.FILTER_BITMAP_FLAG)

    fun attachSurface(newSurface: Surface?, width: Int, height: Int, codecName: String = activeCodecName) {
        synchronized(lock) {
            surface = newSurface
            videoWidth = width.coerceAtLeast(320)
            videoHeight = height.coerceAtLeast(240)
            activeCodecName = codecName.lowercase()
            releaseCodecLocked()
            if (newSurface != null && newSurface.isValid && activeCodecName != "mjpeg") {
                configureHardwareCodecLocked(newSurface, activeCodecName, videoWidth, videoHeight)
            }
        }
    }

    fun reconfigure(codecName: String, width: Int, height: Int) {
        synchronized(lock) {
            activeCodecName = codecName.lowercase()
            videoWidth = width.coerceAtLeast(320)
            videoHeight = height.coerceAtLeast(240)
            waitingForKeyframe = true
            releaseCodecLocked()
            val targetSurface = surface
            if (targetSurface != null && targetSurface.isValid && activeCodecName != "mjpeg") {
                configureHardwareCodecLocked(targetSurface, activeCodecName, videoWidth, videoHeight)
            }
        }
    }

    fun queueFrame(frame: WireProtocol.BinaryMediaFrame) {
        if (released.get()) return
        if (frame.frameType != WireProtocol.FrameType.VIDEO_KEY &&
            frame.frameType != WireProtocol.FrameType.VIDEO_DELTA
        ) {
            return
        }

        synchronized(lock) {
            val targetSurface = surface ?: return
            if (!targetSurface.isValid) return

            if (activeCodecName == "mjpeg") {
                renderMjpegFrameLocked(targetSurface, frame.payload)
                return
            }

            if (waitingForKeyframe && frame.frameType != WireProtocol.FrameType.VIDEO_KEY) {
                return
            }
            if (frame.frameType == WireProtocol.FrameType.VIDEO_KEY) {
                waitingForKeyframe = false
            }

            val mc = codec ?: run {
                configureHardwareCodecLocked(targetSurface, activeCodecName, videoWidth, videoHeight)
                codec
            } ?: return

            try {
                val inputIndex = mc.dequeueInputBuffer(8_000L)
                if (inputIndex >= 0) {
                    val inputBuffer = mc.getInputBuffer(inputIndex)
                    if (inputBuffer != null && inputBuffer.capacity() >= frame.payload.size) {
                        inputBuffer.clear()
                        inputBuffer.put(frame.payload)
                        val flags = if (frame.frameType == WireProtocol.FrameType.VIDEO_KEY) {
                            MediaCodec.BUFFER_FLAG_KEY_FRAME
                        } else {
                            0
                        }
                        mc.queueInputBuffer(
                            inputIndex,
                            0,
                            frame.payload.size,
                            frame.tsMs * 1_000L,
                            flags,
                        )
                    }
                }

                val bufferInfo = MediaCodec.BufferInfo()
                var outputIndex = mc.dequeueOutputBuffer(bufferInfo, 0L)
                while (outputIndex >= 0) {
                    mc.releaseOutputBuffer(outputIndex, true)
                    outputIndex = mc.dequeueOutputBuffer(bufferInfo, 0L)
                }
            } catch (_: IllegalStateException) {
                // Recover cleanly from codec resets or display mode changes
                waitingForKeyframe = true
                releaseCodecLocked()
            }
        }
    }

    private fun configureHardwareCodecLocked(
        targetSurface: Surface,
        codecName: String,
        width: Int,
        height: Int,
    ) {
        val mime = when (codecName) {
            "hevc", "h265" -> MediaFormat.MIMETYPE_VIDEO_HEVC
            else -> MediaFormat.MIMETYPE_VIDEO_AVC
        }
        try {
            val format = MediaFormat.createVideoFormat(mime, width, height).apply {
                setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, width * height)
                setInteger(MediaFormat.KEY_PRIORITY, 0) // Real-time low latency
            }
            val instance = MediaCodec.createDecoderByType(mime)
            instance.configure(format, targetSurface, null, 0)
            instance.start()
            codec = instance
            waitingForKeyframe = true
        } catch (_: Exception) {
            // Fall back to MJPEG software rendering if hardware decoder cannot initialize
            releaseCodecLocked()
            activeCodecName = "mjpeg"
        }
    }

    private fun renderMjpegFrameLocked(targetSurface: Surface, jpegBytes: ByteArray) {
        val bitmap = BitmapFactory.decodeByteArray(jpegBytes, 0, jpegBytes.size) ?: return
        try {
            val canvas = targetSurface.lockCanvas(null)
            try {
                canvas.drawColor(Color.BLACK)
                val dstRect = Rect(0, 0, canvas.width, canvas.height)
                canvas.drawBitmap(bitmap, null, dstRect, mjpegPaint)
            } finally {
                targetSurface.unlockCanvasAndPost(canvas)
            }
        } catch (_: Exception) {
            // Surface may have been torn down mid-frame
        } finally {
            bitmap.recycle()
        }
    }

    private fun releaseCodecLocked() {
        val current = codec
        codec = null
        if (current != null) {
            runCatching { current.stop() }
            runCatching { current.release() }
        }
    }

    fun release() {
        released.set(true)
        synchronized(lock) {
            releaseCodecLocked()
            surface = null
        }
    }
}
