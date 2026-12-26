package dev.sidepixel

import android.media.MediaCodecInfo
import android.os.Build
import android.util.Log
import kotlin.concurrent.thread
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
    @Volatile private var running = false
    private var output: Thread? = null
    @Volatile private var outputError: Exception? = null
    private var started = false

    private fun start(frame: ByteArray) {
        val config = parameters(frame)
        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, 1920, 1080)
        format.setByteBuffer("csd-0", config.getValue(7))
        format.setByteBuffer("csd-1", config.getValue(8))
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, 4_194_304)
        val lowLatency = Build.VERSION.SDK_INT >= 30 &&
            codec.codecInfo.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
                .isFeatureSupported(MediaCodecInfo.CodecCapabilities.FEATURE_LowLatency)
        if (Build.VERSION.SDK_INT >= 30 && lowLatency) format.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
        Log.i("SidepixelVideo", "Decoder ${codec.name}, low latency mode $lowLatency")
        codec.configure(format, surface, null, 0)
        codec.start()
        started = true
        running = true
        // Render as soon as the decoder releases a frame, even while the
        // receiver is waiting for the next network packet.
        output = thread(name = "sidepixel-render") {
            val info = MediaCodec.BufferInfo()
            var startNs = System.nanoTime()
            var frames = 0
            var skipped = 0
            var totalNs = 0L
            try {
                while (running) {
                    var index = codec.dequeueOutputBuffer(info, 10_000)
                    if (index < 0) continue
                    // Keep decoding every reference frame. After a Wi-Fi burst,
                    // only post the newest ready picture to the display.
                    while (true) {
                        totalNs += System.nanoTime() - info.presentationTimeUs * 1000
                        frames++
                        val next = codec.dequeueOutputBuffer(info, 0)
                        if (next < 0) break
                        codec.releaseOutputBuffer(index, false)
                        skipped++
                        index = next
                    }
                    codec.releaseOutputBuffer(index, true)
                    val now = System.nanoTime()
                    val elapsed = now - startNs
                    if (elapsed >= 5_000_000_000L) {
                        val fps = frames * 1_000_000_000.0 / elapsed
                        val meanMs = totalNs / frames / 1_000_000.0
                        Log.i("SidepixelVideo", "Decoded %.1f fps, decoder queue to output %.1f ms, skipped $skipped stale frames".format(fps, meanMs))
                        skipped = 0
                        frames = 0
                        totalNs = 0
                        startNs = now
                    }
                }
            } catch (e: Exception) {
                outputError = e
            }
        }
    }

    fun play(frame: ByteArray) {
        if (!started) start(frame)
        while (surface.isValid) {
            outputError?.let { throw it }
            val index = codec.dequeueInputBuffer(10_000)
            if (index < 0) continue
            codec.getInputBuffer(index)!!.put(frame)
            codec.queueInputBuffer(index, 0, frame.size, System.nanoTime() / 1000, 0)
            return
        }
        error("Display closed")
    }

    override fun close() {
        running = false
        output?.join()
        codec.release()
    }
}
