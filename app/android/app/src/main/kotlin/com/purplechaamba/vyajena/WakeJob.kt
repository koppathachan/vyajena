package com.purplechaamba.vyajena

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import androidx.annotation.RequiresApi
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A wake's catch-up as an expedited job (Android 12+, change
 * `android-wake-fallback`): it runs at once with network, also in Doze, and is
 * not bound by the few seconds FCM gives its callback. One job at a time: a wake
 * that arrives while it is scheduled or running makes it catch up once more
 * before it finishes. A job the system stops keeps the fixed "New message"
 * notification.
 */
class WakeJob : JobService() {
    private var run: WakeRunner.Run? = null
    private var stopped = false

    override fun onStartJob(params: JobParameters): Boolean {
        running.set(true)
        again.set(false)
        stopped = false
        next(params)
        return true
    }

    private fun next(params: JobParameters) {
        run = WakeRunner.start(applicationContext, DART_LIMIT_MS, CAP_MS) {
            run = null
            if (stopped) return@start
            if (again.getAndSet(false)) {
                next(params)
            } else {
                running.set(false)
                jobFinished(params, false)
            }
        }
    }

    override fun onStopJob(params: JobParameters): Boolean {
        stopped = true
        running.set(false)
        run?.cancel()
        run = null
        return false
    }

    companion object {
        private const val ID = 7302

        /** The job's cut-off, and Dart's share of it for the catch-up. */
        private const val CAP_MS = 30_000L
        private const val DART_LIMIT_MS = 25_000L

        private val running = AtomicBoolean(false)
        private val again = AtomicBoolean(false)

        /**
         * Asks for the catch-up job; true if it is scheduled or already on its
         * way. Never re-schedules the id: that would stop a running job.
         */
        @RequiresApi(Build.VERSION_CODES.S)
        fun request(context: Context): Boolean {
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return false
            if (running.get() || scheduler.getPendingJob(ID) != null) {
                again.set(true)
                return true
            }
            val job = JobInfo.Builder(ID, ComponentName(context, WakeJob::class.java))
                .setExpedited(true)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .build()
            return try {
                scheduler.schedule(job) == JobScheduler.RESULT_SUCCESS
            } catch (error: Exception) {
                false
            }
        }
    }
}
