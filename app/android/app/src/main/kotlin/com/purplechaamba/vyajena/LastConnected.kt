package com.purplechaamba.vyajena

import android.content.Context

/**
 * device-pause: Nudge a quiet device (change `quiet-devices-self-rejoin`). A wake
 * carries no words of its own, so after a week without a connection the phone
 * itself shows a fixed reminder. Only the time of the last connection is kept for
 * this.
 */
object LastConnected {
    const val TEXT = "Open the app to keep this device connected"
    private const val QUIET_AFTER_MS = 7 * 24 * 60 * 60 * 1000L
    private const val PREFS = "vyajena-notifications"
    private const val KEY = "last-connected"

    /** Saves the time, in milliseconds since 1970; null forgets it. */
    fun save(context: Context, atMs: Long?) {
        val edit = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
        if (atMs == null) edit.remove(KEY) else edit.putLong(KEY, atMs)
        edit.apply()
    }

    /** Whether the last connection is a week or more ago; false if none was saved. */
    fun isLongAgo(context: Context, nowMs: Long = System.currentTimeMillis()): Boolean {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return prefs.contains(KEY) && nowMs - prefs.getLong(KEY, 0) >= QUIET_AFTER_MS
    }
}
