package com.purplechaamba.vyajena

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import io.crates.keyring.Keyring
import io.flutter.FlutterInjector
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/**
 * Runs the app's side of a data wake (smarter-notifications; message-delivery:
 * Wake push payload is content-free and metadata-minimal; change
 * `android-wake-fallback`). The server's push is only "wake up".
 *
 * 1. While the app is not in front, the fixed "New message" notification is
 *    posted at once, so a wake is never silent (as on iOS).
 * 2. The catch-up runs in [WakeJob], an expedited job (Android 12+), or else
 *    inside the FCM callback for the few seconds FCM allows.
 * 3. The Rust core catches up in the app's engine if it is alive, or in a
 *    headless one running `notificationWake`; Dart posts the metadata-only
 *    notifications, which replace the fixed one, and reports how it went: caught
 *    up with nothing to show removes the fixed one, not caught up keeps it.
 */
object WakeRunner {
    /** The FCM callback's own budget, and Dart's share of it. */
    private const val CALLBACK_CAP_MS = 9_000L
    private const val CALLBACK_DART_LIMIT_MS = 8_000L

    /** Whether the app's activity is resumed (MainActivity keeps it). */
    @Volatile
    var inFront = false

    /** FCM delivered a wake (on FCM's worker thread). */
    fun onWake(context: Context) {
        val app = context.applicationContext
        if (!inFront) LocalNotifications.showPending(app)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && WakeJob.request(app)) return
        runInCallback(app)
    }

    /** Blocks the calling (FCM) thread until the wake is handled or the cap. */
    private fun runInCallback(app: Context) {
        val done = CountDownLatch(1)
        Handler(Looper.getMainLooper()).post {
            start(app, CALLBACK_DART_LIMIT_MS, CALLBACK_CAP_MS) { done.countDown() }
        }
        done.await(CALLBACK_CAP_MS + 1_000L, TimeUnit.MILLISECONDS)
    }

    /**
     * On the main thread: one catch-up, in the app's engine or a headless one,
     * that Dart may let run [dartLimitMs] and that is cut off after [capMs].
     * [finished] runs once, on the main thread, when it ends either way.
     */
    fun start(app: Context, dartLimitMs: Long, capMs: Long, finished: () -> Unit): Run {
        val run = Run(app, finished)
        val live = PushChannel.channel
        if (live != null) {
            // The app's engine is alive (open, or in the background): Dart
            // decides, and does nothing while the app is in front.
            live.invokeMethod("wake", dartLimitMs, object : MethodChannel.Result {
                override fun success(result: Any?) = run.end(result as? Map<*, *>)
                override fun error(code: String, message: String?, details: Any?) = run.end(null)
                override fun notImplemented() = run.end(null)
            })
        } else {
            run.engine = startHeadless(app, dartLimitMs, run)
            if (run.engine == null) {
                run.end(null)
                return run
            }
        }
        run.arm(capMs)
        return run
    }

    /** One catch-up in progress; every method runs on the main thread. */
    class Run internal constructor(
        private val app: Context,
        private val finished: () -> Unit,
    ) {
        private val main = Handler(Looper.getMainLooper())
        private val cap = Runnable { end(null) }
        internal var engine: FlutterEngine? = null
        private var over = false

        internal fun arm(capMs: Long) {
            if (!over) main.postDelayed(cap, capMs)
        }

        /** Ends the run with Dart's [outcome] (null: it did not finish). */
        internal fun end(outcome: Map<*, *>?) {
            if (over) return
            over = true
            main.removeCallbacks(cap)
            if (outcome?.get("caughtUp") == true && outcome["shown"] != true) {
                LocalNotifications.clearPending(app)
            }
            val headless = engine
            engine = null
            if (headless != null) main.post { headless.destroy() }
            finished()
        }

        /** The system stopped the work: end it, keeping the fixed notification. */
        fun cancel() = end(null)
    }

    private fun startHeadless(app: Context, dartLimitMs: Long, run: Run): FlutterEngine? {
        return try {
            Keyring.initializeNdkContext(app)
            val loader = FlutterInjector.instance().flutterLoader()
            loader.startInitialization(app)
            loader.ensureInitializationComplete(app, null)
            val engine = FlutterEngine(app)
            val messenger = engine.dartExecutor.binaryMessenger
            // The core's data folder, the same one the app uses.
            MethodChannel(messenger, "vyajena/platform").setMethodCallHandler { call, result ->
                when (call.method) {
                    "dataDir" -> result.success(coreDataDir(app).path)
                    else -> result.notImplemented()
                }
            }
            MethodChannel(messenger, "vyajena/push").setMethodCallHandler { call, result ->
                when (call.method) {
                    "showNotifications" -> {
                        showNotifications(app, call.arguments as? Map<*, *>)
                        result.success(null)
                    }
                    "wakeLimit" -> result.success(dartLimitMs)
                    "wakeDone" -> {
                        result.success(null)
                        run.end(call.arguments as? Map<*, *>)
                    }
                    else -> result.notImplemented()
                }
            }
            engine.dartExecutor.executeDartEntrypoint(
                DartExecutor.DartEntrypoint(
                    loader.findAppBundlePath(),
                    "package:vyajena/push/wake_entry.dart",
                    "notificationWake",
                ),
            )
            engine
        } catch (error: Exception) {
            null
        }
    }

    /** The folder the Rust core keeps its database in (also MainActivity's). */
    fun coreDataDir(context: Context): File {
        val dir = File(context.noBackupFilesDir, "core")
        dir.mkdirs()
        return dir
    }

    /** Posts what Dart built: lines and a combined summary, words and ids only. */
    fun showNotifications(context: Context, arguments: Map<*, *>?) {
        if (arguments == null) return
        val lines = (arguments["lines"] as? List<*>)?.mapNotNull {
            val line = it as? Map<*, *> ?: return@mapNotNull null
            LocalNotifications.Line(
                line["key"] as? String ?: return@mapNotNull null,
                line["text"] as? String ?: return@mapNotNull null,
                (line["chatId"] as? Number)?.toInt(),
            )
        } ?: return
        LocalNotifications.show(
            context,
            lines,
            arguments["combined"] as? String ?: "",
            (arguments["singleChatId"] as? Number)?.toInt(),
        )
    }
}
