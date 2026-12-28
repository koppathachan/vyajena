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
 *    posted at once, so a wake is never silent (as on iOS). After a week without a
 *    connection it is the reminder to open the app instead (device-pause: Nudge a
 *    quiet device).
 * 2. The catch-up runs in [WakeJob], an expedited job (Android 12+), or else
 *    inside the FCM callback for the few seconds FCM allows. Out of time, Dart
 *    is asked to stop its core before the engine is destroyed; the app's own
 *    engine waits for a headless one to end before opening the core
 *    ([whenIdle]).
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
        if (!inFront) {
            if (LastConnected.isLongAgo(app)) {
                LocalNotifications.showReminder(app)
            } else {
                LocalNotifications.showPending(app)
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && WakeJob.request(app)) return
        runInCallback(app)
    }

    /** How long a game push may take to open before "Game update" shows. */
    private const val GAME_PUSH_CAP_MS = 5_000L

    /**
     * game-push: FCM delivered the referee's sealed game push (on FCM's worker
     * thread). Rust opens it ([kid], [sealed]: base64url) in the app's engine if
     * it runs, or in a headless one running `gamePush`; no core opens, nothing
     * catches up and nothing connects (Android opens a game push without
     * catching up). Out of time or failing, it shows "Game update".
     */
    fun onGamePush(context: Context, kid: String, sealed: String) {
        val app = context.applicationContext
        val done = CountDownLatch(1)
        val shown = java.util.concurrent.atomic.AtomicBoolean(false)
        val show = { text: String, groupId: String? ->
            if (shown.compareAndSet(false, true)) {
                if (!inFront) LocalNotifications.showGame(app, text, groupId)
                done.countDown()
            }
        }
        Handler(Looper.getMainLooper()).post { openGamePush(app, kid, sealed, show) }
        if (!done.await(GAME_PUSH_CAP_MS, TimeUnit.MILLISECONDS)) {
            show(LocalNotifications.GAME_UPDATE_TEXT, null)
        }
    }

    /** On the main thread: opens one game push in Dart and calls [show] once. */
    private fun openGamePush(
        app: Context,
        kid: String,
        sealed: String,
        show: (String, String?) -> Unit,
    ) {
        val shownBy = { result: Any? ->
            val map = result as? Map<*, *>
            show(
                map?.get("text") as? String ?: LocalNotifications.GAME_UPDATE_TEXT,
                map?.get("groupId") as? String,
            )
        }
        val args = mapOf("k" to kid, "g" to sealed)
        val live = PushChannel.channel
        if (live != null) {
            live.invokeMethod("gamePush", args, object : MethodChannel.Result {
                override fun success(result: Any?) = shownBy(result)
                override fun error(code: String, message: String?, details: Any?) = shownBy(null)
                override fun notImplemented() = shownBy(null)
            })
            return
        }
        val engine = try {
            Keyring.initializeNdkContext(app)
            val loader = FlutterInjector.instance().flutterLoader()
            loader.startInitialization(app)
            loader.ensureInitializationComplete(app, null)
            FlutterEngine(app)
        } catch (error: Exception) {
            shownBy(null)
            return
        }
        val main = Handler(Looper.getMainLooper())
        var destroyed = false
        val destroy = {
            if (!destroyed) {
                destroyed = true
                engine.destroy()
            }
        }
        // A Dart side that never answers is cut off after the cap.
        main.postDelayed({ destroy() }, GAME_PUSH_CAP_MS + ABORT_GRACE_MS)
        MethodChannel(engine.dartExecutor.binaryMessenger, "vyajena/push")
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "gamePushArgs" -> result.success(args)
                    "gamePushDone" -> {
                        result.success(null)
                        shownBy(call.arguments)
                        main.post { destroy() }
                    }
                    else -> result.notImplemented()
                }
            }
        // In the main library, as `notificationWake` (AOT keeps only those).
        engine.dartExecutor.executeDartEntrypoint(
            DartExecutor.DartEntrypoint(
                FlutterInjector.instance().flutterLoader().findAppBundlePath(),
                "gamePush",
            ),
        )
    }

    /** Blocks the calling (FCM) thread until the wake is handled or the cap. */
    private fun runInCallback(app: Context) {
        val done = CountDownLatch(1)
        Handler(Looper.getMainLooper()).post {
            start(app, CALLBACK_DART_LIMIT_MS, CALLBACK_CAP_MS) { done.countDown() }
        }
        done.await(CALLBACK_CAP_MS + 1_000L, TimeUnit.MILLISECONDS)
    }

    /** How long a wake that ran out of time gets to stop its core cleanly. */
    private const val ABORT_GRACE_MS = 3_000L

    /** The headless run in progress, if any (main thread only). */
    private var headlessRun: Run? = null

    /**
     * On the main thread: runs [then] once no headless wake holds the core's
     * database, asking a running one to stop first. The app's own engine calls
     * this before it opens the core, so two cores never share the database.
     */
    fun whenIdle(then: () -> Unit) {
        val run = headlessRun
        if (run == null) {
            then()
        } else {
            run.afterEnd(then)
            run.abort()
        }
    }

    /**
     * On the main thread: one catch-up, in the app's engine or a headless one,
     * that Dart may let run [dartLimitMs]; at [capMs] it is asked to stop and,
     * after a short grace, cut off. [finished] runs once, on the main thread,
     * when it has ended either way and a headless engine is gone.
     */
    fun start(app: Context, dartLimitMs: Long, capMs: Long, finished: () -> Unit): Run {
        val run = Run(app, finished)
        val live = PushChannel.channel
        if (live != null) {
            // The app's engine is alive (open, or in the background): Dart
            // decides, and does nothing while the app is in front.
            run.channel = live
            live.invokeMethod("wake", dartLimitMs, object : MethodChannel.Result {
                override fun success(result: Any?) = run.end(result as? Map<*, *>)
                override fun error(code: String, message: String?, details: Any?) = run.end(null)
                override fun notImplemented() = run.end(null)
            })
        } else {
            val engine = startHeadless(app, dartLimitMs, run)
            if (engine == null) {
                run.end(null)
                return run
            }
            run.engine = engine
            headlessRun = run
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
        private val cutOff = Runnable { end(null) }
        private val cap = Runnable { abort() }
        private val waiters = mutableListOf<() -> Unit>()
        internal var engine: FlutterEngine? = null
        internal var channel: MethodChannel? = null
        private var aborting = false

        /** Whether the run has ended. */
        var over = false
            private set

        internal fun arm(capMs: Long) {
            if (!over) main.postDelayed(cap, capMs)
        }

        internal fun afterEnd(then: () -> Unit) {
            if (over) then() else waiters.add(then)
        }

        /** Asks Dart to stop now; cut off if it does not answer in time. */
        fun abort() {
            if (over || aborting) return
            aborting = true
            channel?.invokeMethod("abortWake", null)
            main.postDelayed(cutOff, ABORT_GRACE_MS)
        }

        /** Ends the run with Dart's [outcome] (null: it did not finish). */
        internal fun end(outcome: Map<*, *>?) {
            if (over) return
            over = true
            main.removeCallbacks(cap)
            main.removeCallbacks(cutOff)
            if (outcome?.get("caughtUp") == true && outcome["shown"] != true) {
                LocalNotifications.clearPending(app)
            }
            val headless = engine
            engine = null
            channel = null
            if (headlessRun === this) headlessRun = null
            val after = {
                waiters.forEach { it() }
                waiters.clear()
                finished()
            }
            if (headless == null) {
                after()
            } else {
                // The old engine is gone before anything else opens the core.
                main.post {
                    headless.destroy()
                    after()
                }
            }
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
                    "deviceModel" -> result.success(Build.MODEL)
                    else -> result.notImplemented()
                }
            }
            val push = MethodChannel(messenger, "vyajena/push")
            run.channel = push
            push.setMethodCallHandler { call, result ->
                when (call.method) {
                    "showNotifications" -> {
                        showNotifications(app, call.arguments as? Map<*, *>)
                        result.success(null)
                    }
                    "showDeviceNotice" -> {
                        LocalNotifications.showDeviceNotice(app, call.arguments as? Map<*, *>)
                        result.success(null)
                    }
                    "clearDeviceNotice" -> {
                        (call.arguments as? String)?.let {
                            LocalNotifications.clearDeviceNotice(app, it)
                        }
                        result.success(null)
                    }
                    "saveLastConnected" -> {
                        LastConnected.save(app, (call.arguments as? Number)?.toLong())
                        result.success(null)
                    }
                    "saveSnapshot" -> result.success(null)
                    "saveNotificationSound" -> {
                        LocalNotifications.saveSound(app, call.arguments as? String ?: "none")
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
            // In the main library: an AOT build keeps only the entry points of
            // libraries the app imports (main.dart's `notificationWake`).
            engine.dartExecutor.executeDartEntrypoint(
                DartExecutor.DartEntrypoint(loader.findAppBundlePath(), "notificationWake"),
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
            arguments["sound"] as? String,
        )
    }
}
