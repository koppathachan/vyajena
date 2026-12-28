package com.purplechaamba.vyajena

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.media.AudioAttributes
import android.net.Uri
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat

/**
 * The local notifications built from the core's metadata-only summary
 * (smarter-notifications; local-notifications: The device builds the
 * notification locally). The words come from Dart (`notification_text.dart`), so
 * iOS and Android show the same thing: this only posts them, one per
 * conversation inside one Android group, plus the group's summary line. Nothing
 * here knows a sender or a message body.
 *
 * A wake first shows the fixed [PENDING_TEXT] on its own ([showPending]), as iOS
 * shows the server's alert; [show] replaces it, or [clearPending] removes it when
 * there is nothing to say (change `android-wake-fallback`).
 */
object LocalNotifications {
    const val CHANNEL = "messages"

    /**
     * arcade-sounds: a second message channel carrying the arcade receive sound.
     * A channel's sound is immutable after creation, so the custom sound needs
     * its own channel; the theme picks between this, [CHANNEL_BOUNCY] and
     * [CHANNEL] (the default sound, on the Calm theme) per notification.
     */
    const val CHANNEL_ARCADE = "messages_arcade"

    /** arcade-sounds: the Bouncy Balls theme's channel. */
    const val CHANNEL_BOUNCY = "messages_bouncy"

    /** game-push: the referee's game pushes ("Your turn in Room"). */
    const val CHANNEL_GAMES = "games"

    /** Devices that ask to be back and quiet devices (change
     *  `quiet-devices-self-rejoin`): never over the screen in use. */
    private const val CHANNEL_DEVICES = "devices"

    /** The text of a game push that could not be opened on this device. */
    const val GAME_UPDATE_TEXT = "Game update"
    private const val GROUP = "vyajena-messages"
    private const val PENDING_ID = 0
    private const val SUMMARY_ID = 1

    /** The fixed text of a wake not yet caught up: the same as the iOS alert. */
    const val PENDING_TEXT = "New message"

    /** The app icon's yellow (`app/store/icon/draw.swift`), the accent. */
    private const val BRAND = 0xFFE6D84D.toInt()

    @Volatile
    private var largeIcon: Bitmap? = null
    const val EXTRA_TAPPED = "vyajena.notificationTapped"
    const val EXTRA_CHAT = "vyajena.notificationChat"

    /** A game push's group id (hex): the tap opens that game group. */
    const val EXTRA_GROUP = "vyajena.notificationGroup"

    /** A device notice's subject: the tap opens the screen that answers it. */
    const val EXTRA_NOTICE = "vyajena.notificationNotice"

    /** One line to show; [chatId] is the conversation a tap opens, if any. */
    class Line(val key: String, val text: String, val chatId: Int?)

    fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Messages", NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            soundChannel(context, CHANNEL_ARCADE, "Messages (arcade sound)", "arcade_recv"),
        )
        manager.createNotificationChannel(
            soundChannel(context, CHANNEL_BOUNCY, "Messages (bouncy sound)", "bouncy_recv"),
        )
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL_GAMES, "Games", NotificationManager.IMPORTANCE_HIGH),
        )
        manager.createNotificationChannel(
            NotificationChannel(
                CHANNEL_DEVICES,
                "Devices",
                NotificationManager.IMPORTANCE_DEFAULT,
            ),
        )
    }

    /**
     * arcade-sounds: a sound-bearing channel. Same importance/visibility as the
     * default one, with a bundled receive sound set at creation (the only time a
     * channel's sound can be set).
     */
    @RequiresApi(Build.VERSION_CODES.O)
    private fun soundChannel(context: Context, id: String, name: String, sound: String) =
        NotificationChannel(id, name, NotificationManager.IMPORTANCE_HIGH).apply {
            setSound(
                Uri.parse("android.resource://${context.packageName}/raw/$sound"),
                AudioAttributes.Builder()
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                    .build(),
            )
        }

    private const val PREFS = "vyajena-notifications"
    private const val KEY_SOUND = "theme-sound"

    /** What versions with one sound saved: whether it was the Arcade one. */
    private const val KEY_ARCADE_SOUND = "arcade-sound"

    /**
     * arcade-sounds: Sounds follow the theme. Keeps the theme's sound
     * (saved by Dart on start and on every theme change), so [showPending],
     * which alerts before any Dart runs, plays the same sound as the
     * notifications that replace it.
     */
    fun saveSound(context: Context, sound: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_SOUND, sound)
            .remove(KEY_ARCADE_SOUND)
            .apply()
    }

    private fun channelFor(sound: String?): String = when (sound) {
        "arcade" -> CHANNEL_ARCADE
        "bouncy" -> CHANNEL_BOUNCY
        else -> CHANNEL
    }

    private fun savedChannel(context: Context): String {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val before = if (prefs.getBoolean(KEY_ARCADE_SOUND, false)) "arcade" else null
        return channelFor(prefs.getString(KEY_SOUND, before))
    }

    /** The id of the notification for [key]: stable, so a repeat replaces it. */
    private fun idOf(key: String): Int = 2 + (key.hashCode() and 0x3fffffff)

    private fun opening(
        context: Context,
        chatId: Int?,
        requestCode: Int,
        groupId: String? = null,
        notice: String? = null,
    ): PendingIntent {
        val intent = Intent(context, MainActivity::class.java).apply {
            action = "com.purplechaamba.vyajena.OPEN"
            putExtra(EXTRA_TAPPED, true)
            if (chatId != null) putExtra(EXTRA_CHAT, chatId)
            if (groupId != null) putExtra(EXTRA_GROUP, groupId)
            if (notice != null) putExtra(EXTRA_NOTICE, notice)
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or
                Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        return PendingIntent.getActivity(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    /** The launcher icon as a bitmap (the adaptive icon, masked by the system). */
    private fun appIcon(context: Context): Bitmap? {
        largeIcon?.let { return it }
        val drawable = ContextCompat.getDrawable(context, R.mipmap.ic_launcher) ?: return null
        val size = context.resources.getDimensionPixelSize(
            android.R.dimen.notification_large_icon_width,
        )
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, size, size)
        drawable.draw(Canvas(bitmap))
        largeIcon = bitmap
        return bitmap
    }

    /** What every notification of the app shares: the glyph, the brand, the tap. */
    private fun styled(
        context: Context,
        text: String,
        tap: PendingIntent,
        channel: String = CHANNEL,
    ) =
        NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(BRAND)
            .setLargeIcon(appIcon(context))
            .setContentText(text)
            .setContentIntent(tap)
            .setAutoCancel(true)
            .setPriority(NotificationCompat.PRIORITY_HIGH)

    private fun base(
        context: Context,
        text: String,
        tap: PendingIntent,
        channel: String = CHANNEL,
    ) = styled(context, text, tap, channel).setGroup(GROUP)

    /**
     * Shows [PENDING_TEXT] at once for a wake while the app is not in front; it
     * alerts, with the sound last saved for the theme.
     * Does nothing without notification permission.
     */
    fun showPending(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        manager.notify(
            PENDING_ID,
            styled(
                context,
                PENDING_TEXT,
                opening(context, null, PENDING_ID),
                savedChannel(context),
            ).build(),
        )
    }

    private const val PET_ID = 3
    private const val REMINDER_ID = 4

    /**
     * device-pause: Nudge a quiet device. Shows [LastConnected.TEXT] for a wake after
     * a week without a connection, in place of [PENDING_TEXT]; it stays when the wake
     * finds no message. Does nothing without notification permission.
     */
    fun showReminder(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        manager.notify(
            REMINDER_ID,
            styled(
                context,
                LastConnected.TEXT,
                opening(context, null, REMINDER_ID),
                savedChannel(context),
            ).build(),
        )
    }

    /** Removes the reminder: the app is open. */
    fun clearReminder(context: Context) {
        context.getSystemService(NotificationManager::class.java)?.cancel(REMINDER_ID)
    }

    /**
     * The id of the device notice about [notice]: negative, apart from the fixed ones
     * and those of [idOf].
     */
    private fun deviceNoticeId(notice: String): Int = -1 - (notice.hashCode() and 0x3fffffff)

    /**
     * Shows one device notice ([notice]: what it is about, [text]: no person's name),
     * replacing the one for the same subject. Does nothing without notification
     * permission.
     */
    fun showDeviceNotice(context: Context, arguments: Map<*, *>?) {
        val notice = arguments?.get("notice") as? String ?: return
        val text = arguments["text"] as? String ?: return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        val id = deviceNoticeId(notice)
        manager.notify(
            id,
            styled(
                context,
                text,
                opening(context, null, id, notice = notice),
                CHANNEL_DEVICES,
            ).setPriority(NotificationCompat.PRIORITY_DEFAULT).build(),
        )
    }

    /** Removes the device notice about [notice]: it was answered in the app. */
    fun clearDeviceNotice(context: Context, notice: String) {
        context.getSystemService(NotificationManager::class.java)?.cancel(deviceNoticeId(notice))
    }

    /**
     * Shows one pet nudge ([text], no sender, no message content) at once, replacing
     * the last one (change `activity-pet-health`). Does nothing without notification
     * permission.
     */
    fun showPetNudge(context: Context, text: String) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        manager.notify(PET_ID, styled(context, text, opening(context, null, PET_ID)).build())
    }

    /**
     * game-push: shows one game push ([text], from the opened push, or
     * [GAME_UPDATE_TEXT]) on the "Games" channel, one per game group; a tap opens
     * the group [groupId] (hex), or the chat list when it is unknown. Does
     * nothing without notification permission.
     */
    fun showGame(context: Context, text: String, groupId: String?) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        val id = idOf("game-${groupId ?: ""}")
        manager.notify(
            id,
            styled(context, text, opening(context, null, id, groupId), CHANNEL_GAMES).build(),
        )
    }

    /** Removes the [PENDING_TEXT] notification: the wake had nothing to say. */
    fun clearPending(context: Context) {
        context.getSystemService(NotificationManager::class.java)?.cancel(PENDING_ID)
    }

    /**
     * Shows [lines] as the app's notifications, replacing what was shown, with
     * [combined] as the group's summary line and [singleChat] as what a tap on
     * the summary opens. Replaces the [PENDING_TEXT] notification, silently if it
     * was showing (it already alerted for this wake). Does nothing without
     * notification permission.
     */
    fun show(
        context: Context,
        lines: List<Line>,
        combined: String,
        singleChat: Int?,
        sound: String? = null,
    ) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (!manager.areNotificationsEnabled()) return
        ensureChannel(context)
        val channel = channelFor(sound)
        val ours = manager.activeNotifications.filter { it.packageName == context.packageName }
        // FCM's own notifications use id 0 with a tag; the pending one has none.
        val quiet = ours.any { it.id == PENDING_ID && it.tag == null }
        val keep = lines.map { idOf(it.key) }.toSet() + SUMMARY_ID
        // What an earlier wake showed and this one no longer does, and the
        // pending notification this one replaces. Device notices and the reminder
        // are about something else and stay.
        ours.filter { it.id >= 0 && it.id != REMINDER_ID && it.id !in keep }.forEach { manager.cancel(it.tag, it.id) }
        for (line in lines) {
            val id = idOf(line.key)
            manager.notify(
                id,
                base(context, line.text, opening(context, line.chatId, id), channel)
                    .setSilent(quiet)
                    .build(),
            )
        }
        manager.notify(
            SUMMARY_ID,
            base(context, combined, opening(context, singleChat, SUMMARY_ID), channel)
                .setGroupSummary(true)
                .setSilent(quiet)
                .build(),
        )
    }

    /** Removes the notification of the conversation [chatId], and the summary if it was the last. */
    fun clear(context: Context, chatId: Int) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        manager.cancel(idOf("chat-$chatId"))
        val rest = manager.activeNotifications.count {
            it.packageName == context.packageName && it.id >= 0 &&
                it.id != SUMMARY_ID && it.id != REMINDER_ID
        }
        if (rest == 0) manager.cancel(SUMMARY_ID)
    }

    fun clearAll(context: Context) {
        context.getSystemService(NotificationManager::class.java)?.cancelAll()
    }
}
