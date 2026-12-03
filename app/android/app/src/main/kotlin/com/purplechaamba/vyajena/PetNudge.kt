package com.purplechaamba.vyajena

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * The opt-in pet nudge (change `activity-pet-health`; app-ui: Pet nudges are
 * opt-in). The app schedules one local notification for the day its pet turns
 * hungry from inactivity; this alarm fires it while the app is closed. No server
 * push and no message content: only the words the app gave. An inexact alarm
 * is enough (a nudge, not a deadline); it does not survive a reboot, and the
 * app schedules it again the next time it leaves the screen.
 */
object PetNudge {
    private const val EXTRA_TEXT = "vyajena.petNudgeText"
    private const val REQUEST = 3

    private fun pending(context: Context, text: String?): PendingIntent {
        val intent = Intent(context, PetNudgeReceiver::class.java).apply {
            if (text != null) putExtra(EXTRA_TEXT, text)
        }
        return PendingIntent.getBroadcast(
            context,
            REQUEST,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /** Schedules the one nudge for [atMs] (epoch milliseconds), replacing any before. */
    fun schedule(context: Context, atMs: Long, text: String) {
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.setAndAllowWhileIdle(AlarmManager.RTC, atMs, pending(context, text))
    }

    /** Cancels the scheduled nudge, if any. */
    fun cancel(context: Context) {
        val alarms = context.getSystemService(AlarmManager::class.java) ?: return
        alarms.cancel(pending(context, null))
    }

    /** Fires the nudge the alarm carries. */
    class PetNudgeReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val text = intent.getStringExtra(EXTRA_TEXT) ?: return
            LocalNotifications.showPetNudge(context, text)
        }
    }
}
