package com.purplechaamba.vyajena

import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

/**
 * video-sticker: Keep the sound of a clip. Reads the sound of part of a clip as a mono
 * 16-bit WAV, which the core encodes when the user keeps it. Nothing is written.
 */
object VideoSound {
    private const val TIMEOUT_US = 10_000L
    private const val US_PER_SECOND = 1_000_000L

    /**
     * The sound from [startUs] for [lengthUs], silent where the clip has none, or null
     * when it has none there at all.
     */
    fun read(path: String, startUs: Long, lengthUs: Long): ByteArray? {
        val extractor = MediaExtractor()
        var decoder: MediaCodec? = null
        try {
            extractor.setDataSource(path)
            val track = (0 until extractor.trackCount).firstOrNull {
                extractor.getTrackFormat(it).getString(MediaFormat.KEY_MIME)
                    ?.startsWith("audio/") == true
            } ?: return null
            extractor.selectTrack(track)
            extractor.seekTo(startUs, MediaExtractor.SEEK_TO_PREVIOUS_SYNC)
            val format = extractor.getTrackFormat(track)
            val codec = MediaCodec.createDecoderByType(format.getString(MediaFormat.KEY_MIME)!!)
            decoder = codec
            codec.configure(format, null, null, 0)
            codec.start()

            var part: Part? = null
            val info = MediaCodec.BufferInfo()
            var fed = false
            var drained = false
            while (!drained) {
                if (!fed) {
                    val index = codec.dequeueInputBuffer(TIMEOUT_US)
                    if (index >= 0) {
                        val read = extractor.readSampleData(codec.getInputBuffer(index)!!, 0)
                        if (read < 0 || extractor.sampleTime >= startUs + lengthUs) {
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
                if (info.size > 0) {
                    val out = codec.getOutputFormat(index)
                    val rate = out.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    val into = part ?: Part(rate, startUs, lengthUs).also { part = it }
                    val pcm = codec.getOutputBuffer(index)!!
                    pcm.position(info.offset)
                    pcm.limit(info.offset + info.size)
                    into.add(
                        pcm.slice().order(ByteOrder.nativeOrder()),
                        out.getInteger(MediaFormat.KEY_CHANNEL_COUNT),
                        out.containsKey(MediaFormat.KEY_PCM_ENCODING) &&
                            out.getInteger(MediaFormat.KEY_PCM_ENCODING) ==
                            AudioFormat.ENCODING_PCM_FLOAT,
                        info.presentationTimeUs,
                    )
                }
                codec.releaseOutputBuffer(index, false)
            }
            return part?.wav()
        } finally {
            decoder?.release()
            extractor.release()
        }
    }

    /** The mono samples of the wanted part. */
    private class Part(private val rate: Int, private val startUs: Long, lengthUs: Long) {
        private val samples = ShortArray((lengthUs * rate / US_PER_SECOND).toInt())
        private var next = 0
        private var heard = false

        fun add(pcm: ByteBuffer, channels: Int, float: Boolean, atUs: Long) {
            val stated = ((atUs - startUs) * rate / US_PER_SECOND).toInt()
            // Times are rounded: buffers that follow each other must leave no gap.
            val first = if (abs(stated - next) < rate / 50) next else stated
            val width = channels * if (float) 4 else 2
            val count = pcm.remaining() / width
            for (i in 0 until count) {
                val at = first + i
                if (at !in samples.indices) continue
                var sum = 0f
                for (channel in 0 until channels) {
                    sum += if (float) {
                        pcm.getFloat(i * width + channel * 4) * Short.MAX_VALUE
                    } else {
                        pcm.getShort(i * width + channel * 2).toFloat()
                    }
                }
                samples[at] = (sum / channels).toInt()
                    .coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort()
                heard = true
            }
            next = first + count
        }

        fun wav(): ByteArray? {
            if (!heard) return null
            val data = samples.size * 2
            val out = ByteBuffer.allocate(44 + data).order(ByteOrder.LITTLE_ENDIAN)
            out.put("RIFF".toByteArray()).putInt(36 + data).put("WAVEfmt ".toByteArray())
            out.putInt(16).putShort(1).putShort(1).putInt(rate).putInt(rate * 2)
            out.putShort(2).putShort(16).put("data".toByteArray()).putInt(data)
            for (sample in samples) out.putShort(sample)
            return out.array()
        }
    }
}
