package com.purplechaamba.vyajena

import android.graphics.PixelFormat
import android.media.ImageReader
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.opengl.GLES20
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.MethodChannel
import java.nio.ByteBuffer
import java.util.concurrent.Executors

/**
 * video-sticker: Frames are read on the device. Reads part of a clip as upright,
 * centre-cropped square RGBA frames, back to back, and its sound ([VideoSound]). The
 * core encodes them; nothing is written.
 */
object VideoFrames {
    private const val TIMEOUT_US = 10_000L
    private const val US_PER_SECOND = 1_000_000L

    private val worker = Executors.newSingleThreadExecutor()

    fun handle(args: Map<*, *>?, result: MethodChannel.Result) {
        val path = args?.get("path") as? String
        val startMs = (args?.get("startMs") as? Number)?.toLong()
        val frames = (args?.get("frames") as? Number)?.toInt()
        val fps = (args?.get("fps") as? Number)?.toInt()
        val edge = (args?.get("edge") as? Number)?.toInt()
        if (path == null || startMs == null || frames == null || fps == null || edge == null) {
            result.error("frames", "missing argument", null)
            return
        }
        val main = Handler(Looper.getMainLooper())
        worker.execute {
            try {
                val read = read(path, startMs, frames, fps, edge)
                main.post { result.success(read) }
            } catch (e: Exception) {
                main.post { result.error("frames", e.message ?: "cannot read the clip", null) }
            }
        }
    }

    private class Clip(val durationMs: Long, val width: Int, val height: Int, val rotation: Int)

    private fun clip(path: String): Clip {
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(path)
            fun number(key: Int) = retriever.extractMetadata(key)?.toLongOrNull() ?: 0L
            val rotation = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION).toInt()
            val width = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH).toInt()
            val height = number(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT).toInt()
            require(width > 0 && height > 0) { "no video track" }
            val sideways = rotation == 90 || rotation == 270
            return Clip(
                number(MediaMetadataRetriever.METADATA_KEY_DURATION),
                if (sideways) height else width,
                if (sideways) width else height,
                rotation,
            )
        } finally {
            retriever.release()
        }
    }

    private fun read(path: String, startMs: Long, most: Int, fps: Int, edge: Int): Map<String, Any?> {
        val clip = clip(path)
        val count = ((clip.durationMs - startMs) * fps / 1000).coerceIn(1L, most.toLong()).toInt()
        val target = ImageReader.newInstance(edge, edge, PixelFormat.RGBA_8888, 1)
        try {
            val window = InputSurface(target.surface)
            try {
                window.makeCurrent()
                // Larger than the square on the long side, so the middle fills it.
                val scale = edge.toDouble() / minOf(clip.width, clip.height)
                val width = Math.round(clip.width * scale).toInt()
                val height = Math.round(clip.height * scale).toInt()
                GLES20.glViewport((edge - width) / 2, (edge - height) / 2, width, height)
                val texture = OutputSurface(clip.rotation)
                try {
                    val rgba = decode(path, startMs * 1000, count, fps, edge, texture)
                    return mapOf(
                        "rgba" to rgba,
                        "edge" to edge,
                        "count" to count,
                        "clipMs" to clip.durationMs,
                        "wav" to sound(path, startMs * 1000, count * US_PER_SECOND / fps),
                    )
                } finally {
                    texture.release()
                }
            } finally {
                window.release()
            }
        } finally {
            target.close()
        }
    }

    /** A sound this phone cannot read makes a silent sticker, not none. */
    private fun sound(path: String, startUs: Long, lengthUs: Long): ByteArray? = try {
        VideoSound.read(path, startUs, lengthUs)
    } catch (e: Exception) {
        null
    }

    /**
     * Decodes from the key frame before [startUs] and keeps, for each of the
     * [count] moments, the first frame at or after it.
     */
    private fun decode(
        path: String,
        startUs: Long,
        count: Int,
        fps: Int,
        edge: Int,
        texture: OutputSurface,
    ): ByteArray {
        val extractor = MediaExtractor()
        var decoder: MediaCodec? = null
        try {
            extractor.setDataSource(path)
            val track = (0 until extractor.trackCount).firstOrNull {
                extractor.getTrackFormat(it).getString(MediaFormat.KEY_MIME)
                    ?.startsWith("video/") == true
            } ?: error("no video track")
            extractor.selectTrack(track)
            extractor.seekTo(startUs, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            val format = extractor.getTrackFormat(track)
            val codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
            decoder = codec
            codec.configure(format, texture.surface, null, 0)
            codec.start()

            val size = edge * edge * 4
            val out = ByteArray(size * count)
            val picture = ByteBuffer.allocateDirect(size)
            val info = MediaCodec.BufferInfo()
            var next = 0
            var fed = false
            var drained = false
            while (next < count && !drained) {
                if (!fed) {
                    val index = codec.dequeueInputBuffer(TIMEOUT_US)
                    if (index >= 0) {
                        val read = extractor.readSampleData(codec.getInputBuffer(index)!!, 0)
                        if (read < 0) {
                            codec.queueInputBuffer(
                                index, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                            )
                            fed = true
                        } else {
                            codec.queueInputBuffer(index, 0, read, extractor.sampleTime, 0)
                            extractor.advance()
                        }
                    }
                }
                val index = codec.dequeueOutputBuffer(info, TIMEOUT_US)
                if (index < 0) continue
                drained = info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0
                fun due() = next < count &&
                    info.presentationTimeUs >= startUs + next * US_PER_SECOND / fps
                val wanted = info.size != 0 && due()
                codec.releaseOutputBuffer(index, wanted)
                if (!wanted) continue
                texture.awaitNewImage()
                texture.drawImage()
                picture.clear()
                GLES20.glReadPixels(
                    0, 0, edge, edge, GLES20.GL_RGBA, GLES20.GL_UNSIGNED_BYTE, picture,
                )
                val first = next
                copyUpright(picture, out, first * size, edge)
                next++
                while (due()) {
                    out.copyInto(out, next * size, first * size, (first + 1) * size)
                    next++
                }
            }
            check(next > 0) { "no frame at that time" }
            // The last picture stays until the end of a clip whose sound is longer.
            while (next < count) {
                out.copyInto(out, next * size, (next - 1) * size, next * size)
                next++
            }
            return out
        } finally {
            decoder?.release()
            extractor.release()
        }
    }

    /** OpenGL gives the bottom row first. */
    private fun copyUpright(from: ByteBuffer, to: ByteArray, at: Int, edge: Int) {
        val row = edge * 4
        for (y in 0 until edge) {
            from.position((edge - 1 - y) * row)
            from.get(to, at + y * row, row)
        }
    }
}
