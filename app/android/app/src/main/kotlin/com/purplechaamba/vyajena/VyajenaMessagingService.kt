package com.purplechaamba.vyajena

import android.os.Handler
import android.os.Looper
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import io.flutter.plugin.common.MethodChannel

/**
 * FCM's callbacks (app-ui: Push notifications; smarter-notifications). The
 * server's ping is a high-priority data message that carries nothing but a
 * wake flag: [onMessageReceived] runs the app's side of it ([WakeRunner]), which
 * shows "New message" at once, catches up on the device and replaces it with a
 * metadata-only local notification (change `android-wake-fallback`). If the app
 * was force-stopped, Android delivers nothing and the next app open catches up. A rotated token goes to Dart while the
 * app runs; otherwise the next start reads it.
 */
class VyajenaMessagingService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        Handler(Looper.getMainLooper()).post {
            PushChannel.channel?.invokeMethod("tokenChanged", token)
        }
    }

    // FCM calls this on a worker thread and gives the app a few seconds.
    override fun onMessageReceived(message: RemoteMessage) {
        // game-push: the referee's sealed game push (`k` key id, `g` sealed
        // body): opened in Rust, never a catch-up (Android opens a game push
        // without catching up).
        val kid = message.data["k"]
        val sealed = message.data["g"]
        if (kid != null && sealed != null) {
            WakeRunner.onGamePush(applicationContext, kid, sealed)
            return
        }
        if (message.data["wake"] != "1") return
        WakeRunner.onWake(applicationContext)
    }
}

/** The `vyajena/push` channel while a Flutter engine runs. */
object PushChannel {
    @Volatile
    var channel: MethodChannel? = null
}
