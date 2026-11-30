package com.purplechaamba.vyajena

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import androidx.annotation.RequiresApi

/**
 * A wake's catch-up as an expedited job (Android 12+, change
 * `android-wake-fallback`): it runs at once with network, also in Doze, and is
 * not bound by the few seconds FCM gives its callback.
 *
 * One catch-up at a time. The bookkeeping is under one lock, so a wake either
 * reaches the running job ([again]: it catches up once more before finishing)
 * or schedules a new job; a job that is finishing is never counted on. New jobs
 * alternate between two ids, so scheduling never replaces a job the system has
 * not yet seen finish. A job the system stops keeps the fixed "New message".
 */
class WakeJob : JobService() {
    private var params: JobParameters? = null
    private var run: WakeRunner.Run? = null

    override fun onStartJob(params: JobParameters): Boolean {
        synchronized(lock) {
            if (current != null) {
                // Another job of this process is catching up: it runs again.
                again = true
                return false
            }
            current = this
            again = false
        }
        this.params = params
        next()
        return true
    }

    private fun next() {
        val started = WakeRunner.start(applicationContext, DART_LIMIT_MS, CAP_MS) { ended() }
        if (!started.over) run = started
    }

    private fun ended() {
        run = null
        val params = params ?: return
        val more = synchronized(lock) {
            if (current !== this) return
            if (again) {
                again = false
                true
            } else {
                // From here a wake schedules a new job instead.
                current = null
                scheduled = false
                false
            }
        }
        if (more) {
            next()
        } else {
            this.params = null
            jobFinished(params, false)
        }
    }

    override fun onStopJob(params: JobParameters): Boolean {
        synchronized(lock) {
            if (current === this) {
                current = null
                scheduled = false
            }
        }
        this.params = null
        run?.cancel()
        run = null
        return false
    }

    companion object {
        private const val FIRST_ID = 7302

        /** The job's cut-off, and Dart's share of it for the catch-up. */
        private const val CAP_MS = 30_000L
        private const val DART_LIMIT_MS = 25_000L

        private val lock = Any()
        private var current: WakeJob? = null
        private var scheduled = false
        private var again = false
        private var nextId = FIRST_ID

        /** Asks for the catch-up job; true if a job will catch this wake up. */
        @RequiresApi(Build.VERSION_CODES.S)
        fun request(context: Context): Boolean {
            val scheduler = context.getSystemService(JobScheduler::class.java) ?: return false
            synchronized(lock) {
                if (current != null) {
                    again = true
                    return true
                }
                if (scheduled && scheduler.allPendingJobs.any { it.id == FIRST_ID || it.id == FIRST_ID + 1 }) {
                    // Scheduled and not started yet: it will see this message.
                    return true
                }
                val id = nextId
                nextId = if (id == FIRST_ID) FIRST_ID + 1 else FIRST_ID
                val job = JobInfo.Builder(id, ComponentName(context, WakeJob::class.java))
                    .setExpedited(true)
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                    .build()
                scheduled = try {
                    scheduler.schedule(job) == JobScheduler.RESULT_SUCCESS
                } catch (error: Exception) {
                    false
                }
                return scheduled
            }
        }
    }
}
