package com.purplechaamba.vyajena

import android.Manifest
import android.app.NotificationManager
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import com.google.firebase.FirebaseApp
import com.google.firebase.messaging.FirebaseMessaging
import io.crates.keyring.Keyring
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File

class MainActivity : FlutterActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // The Rust core's Android Keystore store needs the app's Context
        // before Dart makes its first bridge call (flutter-app design D4).
        Keyring.initializeNdkContext(applicationContext)
        super.onCreate(savedInstanceState)
        createMessagesChannel()
        noteTap(intent, launching = true)
        // A share that launched the app (cold start): captured now, pulled by
        // Dart's `takeInitialShare` once the core is ready.
        captureShare(intent)
    }

    // Whether a wake should show the fixed "New message" (change
    // `android-wake-fallback`): not while the user has the app in front.
    override fun onResume() {
        super.onResume()
        WakeRunner.inFront = true
        LocalNotifications.clearReminder(this)
    }

    override fun onPause() {
        WakeRunner.inFront = false
        super.onPause()
    }

    /**
     * A tapped notification (app-ui: A notification opens its conversation):
     * remembered for Dart to read at launch, or sent to Dart if it is running.
     */
    private fun noteTap(intent: Intent?, launching: Boolean) {
        if (intent?.getBooleanExtra(LocalNotifications.EXTRA_TAPPED, false) != true) return
        val chat = if (intent.hasExtra(LocalNotifications.EXTRA_CHAT)) {
            intent.getIntExtra(LocalNotifications.EXTRA_CHAT, 0)
        } else {
            null
        }
        val group = intent.getStringExtra(LocalNotifications.EXTRA_GROUP)
        val notice = intent.getStringExtra(LocalNotifications.EXTRA_NOTICE)
        if (launching) {
            launchTap = Tap(chat, group, notice)
        } else if (notice != null) {
            PushChannel.channel?.invokeMethod("notificationTapped", mapOf("notice" to notice))
        } else if (group != null) {
            PushChannel.channel?.invokeMethod("notificationTapped", mapOf("groupId" to group))
        } else {
            PushChannel.channel?.invokeMethod("notificationTapped", chat)
        }
    }

    private var pendingPermission: MethodChannel.Result? = null

    private val gallery = Gallery(this)

    // The share another app sent, until Dart takes it (change
    // `message-actions-share`). Shape: {type: "text"|"image", text|path: ...}.
    private var pendingShare: Map<String, Any?>? = null

    // The `vyajena/platform` channel, kept to push a share that arrives while
    // the app is already running (onNewIntent).
    private var platformChannel: MethodChannel? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val platform =
            MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "vyajena/platform")
        platformChannel = platform
        platform.setMethodCallHandler { call, result ->
            when (call.method) {
                // A headless wake ends (its core stopped) before the app opens
                // the same database (change `android-wake-fallback`).
                "dataDir" -> WakeRunner.whenIdle { result.success(coreDataDir().path) }
                "deviceModel" -> result.success(Build.MODEL)
                "share" -> {
                    val text = call.argument<String>("text")
                    if (text == null) {
                        result.error("share", "no text", null)
                    } else {
                        share(text)
                        result.success(null)
                    }
                }
                "takeInitialShare" -> {
                    result.success(pendingShare)
                    pendingShare = null
                }
                else -> result.notImplemented()
            }
        }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, Sticker.CHANNEL)
            .setMethodCallHandler { call, result -> Sticker.handle(applicationContext, call, result) }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, VideoNormalize.CHANNEL)
            .setMethodCallHandler { call, result ->
                VideoNormalize.handle(call.method, call.arguments as? Map<*, *>, result)
            }
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, Gallery.CHANNEL)
            .setMethodCallHandler(gallery::handle)
        val push = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "vyajena/push")
        PushChannel.channel = push
        push.setMethodCallHandler { call, result ->
            when (call.method) {
                "ensurePermission" -> ensurePermission(result)
                "token" -> token(result)
                "deleteToken" -> deleteToken(result)
                "clearNotifications" -> {
                    LocalNotifications.clearAll(this)
                    result.success(null)
                }
                "clearConversation" -> {
                    (call.arguments as? Number)?.let { LocalNotifications.clear(this, it.toInt()) }
                    result.success(null)
                }
                "showNotifications" -> {
                    WakeRunner.showNotifications(this, call.arguments as? Map<*, *>)
                    result.success(null)
                }
                "showDeviceNotice" -> {
                    LocalNotifications.showDeviceNotice(this, call.arguments as? Map<*, *>)
                    result.success(null)
                }
                "clearDeviceNotice" -> {
                    (call.arguments as? String)?.let {
                        LocalNotifications.clearDeviceNotice(this, it)
                    }
                    result.success(null)
                }
                "saveLastConnected" -> {
                    LastConnected.save(this, (call.arguments as? Number)?.toLong())
                    result.success(null)
                }
                "showPetNudge" -> {
                    (call.arguments as? String)?.let { LocalNotifications.showPetNudge(this, it) }
                    result.success(null)
                }
                "schedulePetNudge" -> {
                    val args = call.arguments as? Map<*, *>
                    val at = (args?.get("atMs") as? Number)?.toLong()
                    val text = args?.get("text") as? String
                    if (at != null && text != null) PetNudge.schedule(this, at, text)
                    result.success(null)
                }
                "cancelPetNudge" -> {
                    PetNudge.cancel(this)
                    result.success(null)
                }
                // Android shows its notifications itself: nothing to keep.
                "saveSnapshot" -> result.success(null)
                // The theme's sound, for the next wake's first notification.
                "saveNotificationSound" -> {
                    LocalNotifications.saveSound(this, call.arguments as? String ?: "none")
                    result.success(null)
                }
                "takeLaunchTap" -> {
                    val tap = launchTap
                    launchTap = null
                    result.success(
                        tap?.let {
                            mapOf(
                                "chatId" to it.chatId,
                                "groupId" to it.groupId,
                                "notice" to it.notice,
                            )
                        },
                    )
                }
                "wakeDone" -> result.success(null)
                else -> result.notImplemented()
            }
        }
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        PushChannel.channel = null
        platformChannel = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    // A share arriving while the app runs (launchMode singleTop keeps one
    // activity): capture it and push it to Dart, which opens the picker.
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        noteTap(intent, launching = false)
        captureShare(intent)
        val share = pendingShare
        if (share != null) {
            pendingShare = null
            platformChannel?.invokeMethod("sharedContent", share)
        }
    }

    // --- Share target (change `message-actions-share`) ---

    /** Reads a shared text or image from a SEND / SEND_MULTIPLE [intent] into
     *  [pendingShare]; leaves it unchanged for any other intent. Only the raw
     *  content is kept — no key or ciphertext is involved. */
    private fun captureShare(intent: Intent?) {
        intent ?: return
        val action = intent.action
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return
        val type = intent.type ?: return
        when {
            type == "text/plain" -> {
                val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
                if (text.isNotEmpty()) {
                    pendingShare = mapOf("type" to "text", "text" to text)
                }
            }
            type.startsWith("image/") -> {
                val uri = sharedImageUri(intent) ?: return
                val bytes = readBytes(uri) ?: return
                pendingShare = mapOf("type" to "image", "bytes" to bytes)
            }
        }
    }

    /** The first shared image URI of [intent] (SEND, or the first of
     *  SEND_MULTIPLE — this version forwards one). */
    @Suppress("DEPRECATION")
    private fun sharedImageUri(intent: Intent): Uri? =
        if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.firstOrNull()
        } else {
            intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }

    /** The raw bytes of the content at [uri], read now because a content URI
     *  from another app is only readable while this intent is current; null if
     *  it cannot be read. Dart hands these straight to the core — the app opens
     *  no file (app-ui: UI goes through the core). */
    private fun readBytes(uri: Uri): ByteArray? =
        try {
            contentResolver.openInputStream(uri)?.use { it.readBytes() }
        } catch (_: Exception) {
            null
        }

    // --- Push (app-ui: Push notifications; push design D8, D9) ---

    /** Firebase started from the build's google-services.json resources. */
    private fun pushReady(): Boolean = FirebaseApp.getApps(this).isNotEmpty()

    private fun notificationsAllowed(): Boolean =
        getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() == true

    /** The channel the app's local notifications are shown on. */
    private fun createMessagesChannel() = LocalNotifications.ensureChannel(this)

    /** Asks once per install (Android 13+), then reports whether allowed. */
    private fun ensurePermission(result: MethodChannel.Result) {
        if (!pushReady()) {
            result.success(false)
            return
        }
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            val prefs = getSharedPreferences("push", MODE_PRIVATE)
            if (!prefs.getBoolean("asked", false) && pendingPermission == null) {
                prefs.edit().putBoolean("asked", true).apply()
                pendingPermission = result
                requestPermissions(
                    arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                    NOTIFICATIONS_REQUEST,
                )
                return
            }
        }
        result.success(notificationsAllowed())
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == NOTIFICATIONS_REQUEST) {
            pendingPermission?.success(notificationsAllowed())
            pendingPermission = null
        }
        if (requestCode == Gallery.PERMISSION_REQUEST) gallery.onPermissionResult()
    }

    private fun token(result: MethodChannel.Result) {
        if (!pushReady()) {
            result.success(null)
            return
        }
        FirebaseMessaging.getInstance().token.addOnCompleteListener { task ->
            result.success(if (task.isSuccessful) task.result else null)
        }
    }

    private fun deleteToken(result: MethodChannel.Result) {
        if (!pushReady()) {
            result.success(null)
            return
        }
        FirebaseMessaging.getInstance().deleteToken().addOnCompleteListener {
            result.success(null)
        }
    }

    /**
     * A tapped notification: the conversation it opens, or a game push's group
     * id (hex), or a device notice's subject, or none of them for the chat list.
     */
    class Tap(val chatId: Int?, val groupId: String? = null, val notice: String? = null)

    private companion object {
        const val NOTIFICATIONS_REQUEST = 7301

        /** The tap that launched the app, until Dart reads it. */
        @Volatile
        var launchTap: Tap? = null
    }

    // The system share sheet for an invite, link request or link approval
    // the user chose to share (flutter-app design D5). Never message text.
    private fun share(text: String) {
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text)
        }
        startActivity(Intent.createChooser(send, null))
    }

    // The folder the Rust core keeps its database in (app-ui: Data on the
    // phone): app-private storage that Android never backs up or transfers
    // (noBackupFilesDir), on top of allowBackup="false". Keys are not here:
    // the core keeps them in the Android Keystore.
    private fun coreDataDir(): File = WakeRunner.coreDataDir(this)
}
