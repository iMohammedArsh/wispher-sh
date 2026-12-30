package com.wusla.hams.core

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.wusla.hams.R
import com.wusla.hams.ui.MainActivity
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * Keeps a dictation alive when the keyboard hides, the user switches apps or the screen
 * turns off. Without a microphone foreground service Android silences the mic of an
 * app that isn't on screen, so the recording used to be thrown away when the keyboard
 * went away.
 *
 * A meeting ([Hams.meeting]) is kept alive the same way, for as long as it lasts.
 *
 * It owns no dictation state: it follows [Hams.status] and shows it as a notification
 * (a timer, Stop / Pause / Cancel, and on Android 16 a chip in the status bar). The
 * mic itself is still opened and closed by the engine only while someone dictates.
 * It stops itself when the recording and its writing are over.
 */
class ListeningService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var follow: Job? = null
    private var wake: PowerManager.WakeLock? = null
    private var foreground = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> if (Hams.meeting.value?.phase == Phase.RECORDING) Hams.engineOrNull?.finishNote() else Hams.engineOrNull?.stop()
            ACTION_CANCEL -> Hams.engineOrNull?.cancel()
            ACTION_PAUSE -> if (Mic.paused.value) Mic.resume() else Mic.pause()
        }
        if (!foreground) {
            if (!goForeground()) {
                stopSelf()
                return START_NOT_STICKY
            }
            takeWakeLock()
            follow = scope.launch { follow() }
        } else if (intent?.action == null) {
            // Another recording starting while the service is still up: it may need longer awake.
            takeWakeLock()
        }
        return START_NOT_STICKY
    }

    private fun goForeground(): Boolean {
        val channel = NotificationChannel(CHANNEL, "Listening", NotificationManager.IMPORTANCE_LOW).apply {
            description = "Shows that Hams is listening, with Stop and Cancel."
            setShowBadge(false)
            lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        }
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        return try {
            ServiceCompat.startForeground(
                this, ID, Hams.meeting.value?.let(::meeting) ?: listening(Hams.status.value, ""),
                if (Build.VERSION.SDK_INT >= 30) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0,
            )
            foreground = true
            active = true
            true
        } catch (_: Throwable) {
            // No microphone permission, or Android refused a start from the background.
            false
        }
    }

    private fun takeWakeLock() {
        val power = getSystemService(PowerManager::class.java)
        // Not held for good: a dictation is capped at ten minutes and the writing after it is
        // short. A meeting has no cap of its own; past this one the phone may doze.
        releaseWake()
        wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "hams:listening").apply {
            setReferenceCounted(false)
            acquire(if (Hams.meeting.value != null) MEETING_WAKE_LIMIT_MS else WAKE_LIMIT_MS)
        }
    }

    private suspend fun follow() {
        var inMeeting = false
        combine(Hams.status, Hams.meeting, Hams.partial, Mic.paused) { status, meeting, partial, _ -> Triple(status, meeting, partial) }.collect { (status, meeting, partial) ->
            if (meeting != null && meeting.phase in GOING) inMeeting = true
            if (inMeeting) {
                when (meeting?.phase) {
                    null -> finishWith(null)
                    Phase.DONE -> finishWith(saved())
                    Phase.ERROR -> finishWith(failed(meeting))
                    else -> notify(meeting(meeting))
                }
                return@collect
            }
            when (status.phase) {
                Phase.RECORDING, Phase.TRANSCRIBING, Phase.POLISHING, Phase.DELIVERING -> {
                    notify(listening(status, partial))
                }
                Phase.DONE -> {
                    finishWith(done(status))
                    return@collect
                }
                Phase.ERROR -> {
                    finishWith(failed(status))
                    return@collect
                }
                Phase.IDLE -> {
                    // A blip between the end of one status and the next; a real end stops it.
                    scope.launch {
                        delay(IDLE_GRACE_MS)
                        if (Hams.status.value.phase == Phase.IDLE) finishWith(null)
                    }
                }
            }
        }
    }

    /** Leave a short result notice (or none), release the mic's keeper and stop. */
    private fun finishWith(result: Notification?) {
        follow?.cancel()
        releaseWake()
        // Keep the result on screen after the service is gone.
        ServiceCompat.stopForeground(this, if (result != null) ServiceCompat.STOP_FOREGROUND_DETACH else ServiceCompat.STOP_FOREGROUND_REMOVE)
        if (result != null) notify(result)
        stopSelf()
    }

    private fun notify(notification: Notification) {
        getSystemService(NotificationManager::class.java).notify(ID, notification)
    }

    private fun builder(): Notification.Builder =
        Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_mic)
            .setCategory(Notification.CATEGORY_SERVICE)
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setContentIntent(
                PendingIntent.getActivity(
                    this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                ),
            )

    /** What the lock screen shows: no words, ever. */
    private fun publicVersion(title: String): Notification =
        Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.ic_mic).setContentTitle(title).build()

    private fun listening(status: DictationStatus, partial: String): Notification {
        val recording = status.phase == Phase.RECORDING
        val title = when {
            !recording -> "Writing…"
            Mic.paused.value -> "Hams is paused"
            else -> "Hams is listening"
        }
        val b = builder()
            .setContentTitle(title)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setPublicVersion(publicVersion(title))
        // Android 12 began holding such notices back unless told not to; older phones show them at once.
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        status.app?.takeIf { it.isNotBlank() }?.let { b.setSubText(it) }
        if (recording && status.startedAt > 0) {
            if (Mic.paused.value) b.setShowWhen(false) else b.setWhen(status.startedAt).setUsesChronometer(true).setShowWhen(true)
        }
        // Live words only where words may be kept: not in a private tab, not in a password box.
        val text = if (recording && fieldAllowsWords()) liveTail(partial) else ""
        if (text.isNotEmpty()) b.setContentText(text)
        if (recording) {
            b.addAction(action("Stop and write", ACTION_STOP, 1))
            b.addAction(action(if (Mic.paused.value) "Resume" else "Pause", ACTION_PAUSE, 2))
            b.addAction(action("Cancel", ACTION_CANCEL, 3))
        }
        if (Build.VERSION.SDK_INT >= 36) {
            // The chip in the status bar (Android 16 "live updates"). Set through the extras the
            // platform reads, so it builds against any SDK; a phone that doesn't allow it
            // shows a normal notification.
            b.addExtras(
                android.os.Bundle().apply {
                    putBoolean("android.requestPromotedOngoing", true)
                    putString("android.shortCriticalText", if (recording) "Listening" else "Writing")
                },
            )
        }
        return b.build()
    }

    /** A meeting's notice has no live words and no Cancel: one stray tap mustn't lose an hour. */
    private fun meeting(status: DictationStatus): Notification {
        val recording = status.phase == Phase.RECORDING
        val title = when {
            !recording -> "Writing up the meeting…"
            Mic.paused.value -> "Meeting paused"
            else -> "Hams is recording a meeting"
        }
        val b = builder()
            .setContentTitle(title)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setPublicVersion(publicVersion(title))
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (recording && status.startedAt > 0) {
            if (Mic.paused.value) b.setShowWhen(false)
            else b.setWhen(status.startedAt + Mic.pausedTotalMs).setUsesChronometer(true).setShowWhen(true)
        }
        if (recording) {
            b.addAction(action("Finish", ACTION_STOP, 1))
            b.addAction(action(if (Mic.paused.value) "Resume" else "Pause", ACTION_PAUSE, 2))
        }
        if (Build.VERSION.SDK_INT >= 36) {
            b.addExtras(
                android.os.Bundle().apply {
                    putBoolean("android.requestPromotedOngoing", true)
                    putString("android.shortCriticalText", if (recording) "Meeting" else "Writing")
                },
            )
        }
        return b.build()
    }

    private fun saved(): Notification =
        builder()
            .setContentTitle("Meeting saved")
            .setOngoing(false)
            .setAutoCancel(true)
            .setPublicVersion(publicVersion("Meeting saved"))
            .build()

    private fun done(status: DictationStatus): Notification {
        val copied = Hams.lastDelivery == Delivery.COPIED
        val title = if (copied) "Copied. Paste it anywhere." else "Written${status.app?.takeIf { it.isNotBlank() }?.let { " into $it" } ?: ""}"
        return builder()
            .setContentTitle(title)
            .setOngoing(false)
            .setAutoCancel(true)
            .setPublicVersion(publicVersion(title))
            .setTimeoutAfter(if (copied) COPIED_NOTICE_MS else WRITTEN_NOTICE_MS)
            .build()
    }

    private fun failed(status: DictationStatus): Notification {
        val title = status.message?.takeIf { it.isNotBlank() } ?: "Couldn't write that."
        return builder()
            .setContentTitle(title)
            .setOngoing(false)
            .setAutoCancel(true)
            .setPublicVersion(publicVersion("Hams couldn't write that"))
            .setTimeoutAfter(COPIED_NOTICE_MS)
            .build()
    }

    private fun action(label: String, action: String, code: Int): Notification.Action =
        Notification.Action.Builder(
            null, label,
            PendingIntent.getService(
                this, code, Intent(this, ListeningService::class.java).setAction(action),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            ),
        ).build()

    private fun fieldAllowsWords(): Boolean {
        val info = Hams.field?.info() ?: return false
        return !info.private && info.kind != FieldKind.PASSWORD
    }

    private fun releaseWake() {
        wake?.takeIf { it.isHeld }?.release()
        wake = null
    }

    override fun onDestroy() {
        active = false
        releaseWake()
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        const val CHANNEL = "listening"
        private const val ID = 4401

        /**
         * The service is really running in the foreground, so a recording may outlive the keyboard.
         * When Android refused to start it (or the microphone permission is missing), the mic
         * would be silent once the keyboard hides, so the keyboard cancels as it always did.
         */
        @Volatile
        var active = false
            private set
        private const val ACTION_STOP = "com.wusla.hams.STOP"
        private const val ACTION_CANCEL = "com.wusla.hams.CANCEL"
        private const val ACTION_PAUSE = "com.wusla.hams.PAUSE"
        private const val WAKE_LIMIT_MS = 11 * 60 * 1000L
        private const val MEETING_WAKE_LIMIT_MS = 4 * 60 * 60 * 1000L
        private val GOING = setOf(Phase.RECORDING, Phase.TRANSCRIBING, Phase.POLISHING, Phase.DELIVERING)
        private const val IDLE_GRACE_MS = 1_500L
        private const val WRITTEN_NOTICE_MS = 2_000L
        private const val COPIED_NOTICE_MS = 60_000L

        /** Start (or keep) the service. Called as a recording starts, while the keyboard is still on screen. */
        fun start(context: Context) {
            try {
                ContextCompat.startForegroundService(context, Intent(context, ListeningService::class.java))
            } catch (_: Throwable) {
                // Android refused (no permission yet, or the app isn't allowed to start it now):
                // the recording still works while the keyboard is up.
            }
        }

        /** The last ~60 characters of the live words, with "…" where it is cut. */
        fun liveTail(text: String, max: Int = 60): String {
            val t = text.trim()
            if (t.length <= max) return t
            val cut = t.takeLast(max)
            val space = cut.indexOf(' ')
            return "…" + (if (space in 1..15) cut.substring(space + 1) else cut)
        }
    }
}
