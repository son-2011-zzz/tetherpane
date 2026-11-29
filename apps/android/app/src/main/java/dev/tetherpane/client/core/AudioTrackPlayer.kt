package dev.tetherpane.client.core

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Low-latency PCM / decoded PC audio playback engine backed by Android AudioTrack.
 */
class AudioTrackPlayer(
    private val sampleRateHz: Int = 48_000,
    private val channelMask: Int = AudioFormat.CHANNEL_OUT_STEREO,
    private val encoding: Int = AudioFormat.ENCODING_PCM_16BIT,
) {
    private val lock = Any()
    private val muted = AtomicBoolean(false)
    private var audioTrack: AudioTrack? = null

    fun start() {
        synchronized(lock) {
            if (audioTrack != null) return
            val minBuffer = AudioTrack.getMinBufferSize(sampleRateHz, channelMask, encoding)
                .coerceAtLeast(4096)
            val attributes = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                .build()
            val format = AudioFormat.Builder()
                .setEncoding(encoding)
                .setSampleRate(sampleRateHz)
                .setChannelMask(channelMask)
                .build()
            val track = AudioTrack.Builder()
                .setAudioAttributes(attributes)
                .setAudioFormat(format)
                .setBufferSizeInBytes(minBuffer * 2)
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .build()
            track.play()
            audioTrack = track
        }
    }

    fun setMuted(isMuted: Boolean) {
        muted.set(isMuted)
        synchronized(lock) {
            audioTrack?.setVolume(if (isMuted) 0f else 1f)
        }
    }

    fun isMuted(): Boolean = muted.get()

    fun enqueueAudioFrame(frame: WireProtocol.BinaryMediaFrame) {
        if (frame.frameType != WireProtocol.FrameType.AUDIO) return
        if (muted.get() || frame.payload.isEmpty()) return
        synchronized(lock) {
            val track = audioTrack ?: return
            if (track.playState == AudioTrack.PLAYSTATE_PLAYING) {
                track.write(
                    frame.payload,
                    0,
                    frame.payload.size,
                    AudioTrack.WRITE_NON_BLOCKING,
                )
            }
        }
    }

    fun stopAndRelease() {
        synchronized(lock) {
            val current = audioTrack
            audioTrack = null
            if (current != null) {
                runCatching { current.pause() }
                runCatching { current.flush() }
                runCatching { current.stop() }
                runCatching { current.release() }
            }
        }
    }
}
