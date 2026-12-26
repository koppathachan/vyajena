package com.purplechaamba.vyajena

import android.Manifest
import android.app.Activity
import android.content.ContentValues
import android.content.Intent
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.provider.Settings
import androidx.annotation.RequiresApi
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors

// app-ui: Save a photo or video (change `save-resend-media`). Adds one picture or
// clip to the phone's gallery, in Pictures/Vyajena or Movies/Vyajena. Nothing is
// converted here; the core makes the picture file and the clip is already an MP4.
// Android 10 and later need no permission to add; older versions ask for
// WRITE_EXTERNAL_STORAGE, and only when something is saved.
//
// The method channel ("chat.vyajena/gallery"):
// - "ask" -> Bool: asks if the phone needs to; whether the app may add.
// - "saveImage({bytes, png})", "saveVideo({path})": ask when needed, then add. An
//   error with code "denied" when the user refused, "failed" otherwise.
// - "openSettings": the app's page in the phone's settings.
class Gallery(private val activity: Activity) {
    companion object {
        const val CHANNEL = "chat.vyajena/gallery"
        const val PERMISSION_REQUEST = 41
        private const val FOLDER = "Vyajena"
        private val worker = Executors.newSingleThreadExecutor()
    }

    private val main = Handler(Looper.getMainLooper())
    private val asking = mutableListOf<(Boolean) -> Unit>()

    fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "ask" -> ask { result.success(it) }
            "saveImage" -> {
                val bytes = call.argument<ByteArray>("bytes")
                val png = call.argument<Boolean>("png") ?: false
                if (bytes == null) return result.error("failed", "no picture", null)
                val kind = if (png) Kind.PNG else Kind.JPEG
                save(kind, result) { bytes.inputStream() }
            }
            "saveVideo" -> {
                val path = call.argument<String>("path")
                    ?: return result.error("failed", "no clip", null)
                save(Kind.MP4, result) { File(path).inputStream() }
            }
            "openSettings" -> {
                val page = Uri.fromParts("package", activity.packageName, null)
                activity.startActivity(
                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, page),
                )
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }

    fun onPermissionResult() {
        val allowed = allowed()
        asking.toList().also { asking.clear() }.forEach { it(allowed) }
    }

    private fun allowed() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q ||
        activity.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) ==
        PackageManager.PERMISSION_GRANTED

    private fun ask(done: (Boolean) -> Unit) {
        if (allowed()) return done(true)
        asking += done
        if (asking.size == 1) {
            activity.requestPermissions(
                arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE),
                PERMISSION_REQUEST,
            )
        }
    }

    private enum class Kind(val mime: String, val extension: String, val folder: String) {
        JPEG("image/jpeg", "jpg", Environment.DIRECTORY_PICTURES),
        PNG("image/png", "png", Environment.DIRECTORY_PICTURES),
        MP4("video/mp4", "mp4", Environment.DIRECTORY_MOVIES),
    }

    private fun save(kind: Kind, result: MethodChannel.Result, open: () -> InputStream) = ask {
        if (!it) return@ask result.error("denied", null, null)
        worker.execute {
            val error = runCatching {
                val stamp = SimpleDateFormat("yyyyMMdd-HHmmss-SSS", Locale.US).format(Date())
                val name = "vyajena-$stamp.${kind.extension}"
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    insert(kind, name, open)
                } else {
                    write(kind, name, open)
                }
            }.exceptionOrNull()
            main.post {
                if (error == null) {
                    result.success(null)
                } else {
                    result.error("failed", error.javaClass.simpleName, null)
                }
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun insert(kind: Kind, name: String, open: () -> InputStream) {
        val resolver = activity.contentResolver
        val collection = if (kind == Kind.MP4) {
            MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        } else {
            MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        }
        val entry = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, kind.mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, "${kind.folder}/$FOLDER")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val uri = resolver.insert(collection, entry) ?: throw IOException("no gallery entry")
        try {
            val out = resolver.openOutputStream(uri) ?: throw IOException("no gallery file")
            out.use { open().use { input -> input.copyTo(out) } }
            val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
            resolver.update(uri, done, null, null)
        } catch (error: Exception) {
            resolver.delete(uri, null, null)
            throw error
        }
    }

    @Suppress("DEPRECATION")
    private fun write(kind: Kind, name: String, open: () -> InputStream) {
        val folder = File(Environment.getExternalStoragePublicDirectory(kind.folder), FOLDER)
        if (!folder.isDirectory && !folder.mkdirs()) throw IOException("no gallery folder")
        val file = File(folder, name)
        try {
            file.outputStream().use { out -> open().use { it.copyTo(out) } }
        } catch (error: Exception) {
            file.delete()
            throw error
        }
        MediaScannerConnection.scanFile(activity, arrayOf(file.path), arrayOf(kind.mime), null)
    }
}
