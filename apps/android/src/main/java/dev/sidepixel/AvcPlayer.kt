package dev.sidepixel

import android.media.MediaCodec
import android.media.MediaFormat
import android.view.Surface
import java.nio.ByteBuffer

/** Extract Annex B sequence and picture parameters from the initial keyframe. */
internal fun parameters(frame: ByteArray): Map<Int, ByteBuffer> {
    val starts = (0..frame.size - 4).filter { i ->
        frame[i] == 0.toByte() && frame[i + 1] == 0.toByte() && frame[i + 2] == 1.toByte()
    }
    val result = mutableMapOf<Int, ByteBuffer>()
    starts.forEachIndexed { index, start ->
        val type = frame[start + 3].toInt() and 31
        if (type == 7 || type == 8) {
            var end = starts.getOrNull(index + 1) ?: frame.size
            while (end > start + 3 && frame[end - 1] == 0.toByte()) end--
            result[type] = ByteBuffer.wrap(byteArrayOf(0) + frame.copyOfRange(start, end))
        }
    }
    return result
}

internal class AvcPlayer(private val surface: Surface) : AutoCloseable {
    private val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
    private val info = MediaCodec.BufferInfo()
    private var started = false

    private fun start(frame: ByteArray) {
        val config = parameters(frame)
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, 1920, 1080)
        format.setByteBuffer("csd-0", config.getValue(7))
        format.setByteBuffer("csd-1", config.getValue(8))
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 4_194_304)
        codec.configure(format, surface, null, 0)
        codec.start()
        started = true
    }

    fun play(frame: ByteArray) {
        if (!started) start(frame)
        while (surface.isValid) {
            drain()
            val index = codec.dequeueInputBuffer(10_000)
            if (index < 0) continue
            codec.getInputBuffer(index)!!.put(frame)
            codec.queueInputBuffer(index, 0, frame.size, System.nanoTime() / 1000, 0)
            drain()
            return
        }
        error("Display closed")
    }

    private fun drain() {
        while (true) {
            val index = codec.dequeueOutputBuffer(info, 0)
            if (index == MediaCodec.INFO_TRY_AGAIN_LATER) return
            if (index >= 0) codec.releaseOutputBuffer(index, true)
        }
    }

    override fun close() = codec.release()
}
