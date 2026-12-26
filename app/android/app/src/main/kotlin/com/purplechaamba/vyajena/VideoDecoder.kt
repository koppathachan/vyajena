package com.purplechaamba.vyajena

import android.media.MediaCodec
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaFormat
import android.os.Build
import android.view.Surface

class UnsupportedVideoException : Exception("This phone can't read this kind of video.")

/**
 * A started decoder for a video track, drawing onto [surface].
 *
 * Many Android phones have no Dolby Vision decoder. Profiles 4, 7, 8 (iPhone HDR
 * clips) and 9 carry a base picture that a plain HEVC or AVC decoder reads.
 * Profile 5 has none.
 */
fun startVideoDecoder(source: MediaFormat, surface: Surface): MediaCodec {
    val mime = source.getString(MediaFormat.KEY_MIME) ?: MediaFormat.MIMETYPE_VIDEO_AVC
    var format = source
    val codec = try {
        MediaCodec.createDecoderByType(mime)
    } catch (e: Exception) {
        if (mime != MediaFormat.MIMETYPE_VIDEO_DOLBY_VISION) throw e
        val base = dolbyVisionBase(source) ?: throw UnsupportedVideoException()
        format = source.apply {
            setString(MediaFormat.KEY_MIME, base)
            // Both describe the Dolby Vision stream; the base decoder rejects them.
            setInteger(MediaFormat.KEY_PROFILE, baseProfile(base))
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) removeKey(MediaFormat.KEY_LEVEL)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setInteger(
                    MediaFormat.KEY_COLOR_TRANSFER_REQUEST,
                    MediaFormat.COLOR_TRANSFER_SDR_VIDEO,
                )
            }
        }
        MediaCodec.createDecoderByType(base)
    }
    try {
        codec.configure(format, surface, null, 0)
        codec.start()
    } catch (e: Exception) {
        codec.release()
        throw e
    }
    return codec
}

private fun dolbyVisionBase(format: MediaFormat): String? {
    if (!format.containsKey(MediaFormat.KEY_PROFILE)) return null
    return when (format.getInteger(MediaFormat.KEY_PROFILE)) {
        CodecProfileLevel.DolbyVisionProfileDvheDtr,
        CodecProfileLevel.DolbyVisionProfileDvheDtb,
        CodecProfileLevel.DolbyVisionProfileDvheSt,
        -> MediaFormat.MIMETYPE_VIDEO_HEVC
        CodecProfileLevel.DolbyVisionProfileDvavSe -> MediaFormat.MIMETYPE_VIDEO_AVC
        else -> null
    }
}

/** iPhone HDR is 10-bit HEVC; the AVC base of profile 9 is 8-bit High. */
private fun baseProfile(mime: String): Int =
    if (mime == MediaFormat.MIMETYPE_VIDEO_HEVC) CodecProfileLevel.HEVCProfileMain10
    else CodecProfileLevel.AVCProfileHigh
