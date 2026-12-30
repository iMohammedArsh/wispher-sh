package com.wusla.hams.core

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * One engine per process, shared by the keyboard and the app screens. The
 * engine is the Rust `hams-mobile` crate: transcription, clean-up, dictionary,
 * styles, AI polish and history are the same code the desktop app runs.
 */
object Hams {
    private const val TAG = "Hams"

    @Volatile
    var engineOrNull: HamsEngine? = null
        private set

    /** Why the engine couldn't start (shown on Home), or null. */
    var startError: String? = null
        private set

    val engine: HamsEngine
        get() = engineOrNull ?: error(startError ?: "Hams engine not started")

    private lateinit var app: Context
    private val main = Handler(Looper.getMainLooper())

    /** How the last dictation reached the person: typed into the field, or copied. */
    @Volatile
    var lastDelivery: Delivery = Delivery.NONE
        private set

    /** What the keyboard is attached to; set by the keyboard service. */
    @Volatile
    var field: FieldBridge? = null

    private val _status = MutableStateFlow(idleStatus())
    /** The current dictation phase, for the keyboard and the app. */
    val status: StateFlow<DictationStatus> = _status.asStateFlow()

    private val _level = MutableStateFlow(0f)
    val level: StateFlow<Float> = _level.asStateFlow()

    private val _partial = MutableStateFlow("")
    val partial: StateFlow<String> = _partial.asStateFlow()

    private val _meeting = MutableStateFlow<DictationStatus?>(null)
    /**
     * The meeting being recorded or written, or how it ended (until [clearMeeting]). Kept apart
     * from [status], so the keyboard and the mic buttons don't take it for a dictation.
     */
    val meeting: StateFlow<DictationStatus?> = _meeting.asStateFlow()

    private val _transcript = MutableStateFlow("")
    /** What has been written of the meeting so far. */
    val transcript: StateFlow<String> = _transcript.asStateFlow()

    /** The screen has shown how the meeting ended. */
    fun clearMeeting() {
        val phase = _meeting.value?.phase
        if (phase == Phase.DONE || phase == Phase.ERROR) {
            _meeting.value = null
            _transcript.value = ""
        }
    }

    private val _dataVersion = MutableStateFlow(0)
    /** Bumped whenever history, the dictionary or settings change. */
    val dataVersion: StateFlow<Int> = _dataVersion.asStateFlow()

    private val _account = MutableStateFlow<Account?>(null)
    /** Who is signed in. Dictation needs an account; null shows sign-in. */
    val account: StateFlow<Account?> = _account.asStateFlow()

    private val _ready = MutableStateFlow(false)
    /** True once [init] has finished (engine started, or failed with [startError]). */
    val ready: StateFlow<Boolean> = _ready.asStateFlow()

    /**
     * Start the engine on a background thread, so the app can draw its first
     * frame while the native library loads (about 2-4 s on a cold start).
     * Anything that needs the engine right away (the keyboard) calls [init],
     * which waits for this.
     */
    fun initAsync(context: Context) {
        val appContext = context.applicationContext
        Thread({ init(appContext) }, "hams-init").start()
    }

    @Synchronized
    fun init(context: Context) {
        if (_ready.value) return
        try {
            start(context)
        } finally {
            _ready.value = true
        }
    }

    private fun start(context: Context) {
        app = context.applicationContext
        Mic.init(app)
        chooseEngineBuild()
        try {
            engineOrNull = HamsEngine(app.filesDir.absolutePath, Router, KeystoreVault(app), deviceDetails())
            // The "Hams Test" copy starts My style after a few messages, not a week, so it can be
            // tried today. The Play app (com.wusla.hams) never does.
            engineOrNull?.setStyleQuick(app.packageName.endsWith(".test"))
            readAccount()
            startError = null
        } catch (t: Throwable) {
            // UnsatisfiedLinkError (missing .so) or a database error: keep the
            // app usable enough to show what went wrong.
            Log.e(TAG, "Engine failed to start", t)
            startError = t.message ?: t.javaClass.simpleName
        }
    }

    private fun readAccount() {
        val engine = engineOrNull ?: return
        _account.value = parseAccount(engine.accountJson())
    }

    /** What the account lists for this phone. */
    private fun deviceDetails(): DeviceDetails {
        val version = app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: ""
        // Debug builds only: `files/account-server` and `files/cloud-server` point them at the computer.
        val debuggable = app.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0
        fun override(name: String) = java.io.File(app.filesDir, name).takeIf { debuggable && it.exists() }?.readText()?.trim()
        return DeviceDetails(android.os.Build.MODEL, version, override("account-server"), override("cloud-server"))
    }

    @Volatile private var warmed = false

    /** Load the speech model ahead of the first dictation (once, until memory is trimmed). */
    fun warmUpOnce() {
        val engine = engineOrNull ?: return
        if (warmed || !engine.modelReady()) return
        warmed = true
        engine.warmUp()
    }

    fun releaseModel() {
        warmed = false
        engineOrNull?.releaseModel()
    }

    /**
     * The arm64 engine is built for ARMv8.2 dot-product instructions (several
     * times faster Whisper). Phones without them load the baseline build.
     */
    private fun chooseEngineBuild() {
        val arm64 = android.os.Build.SUPPORTED_ABIS.firstOrNull() == "arm64-v8a"
        if (arm64 && !CpuFeatures.hasDotProduct()) {
            Log.i(TAG, "CPU has no dot-product instructions; using the compatible engine build")
            System.setProperty("uniffi.component.hams_mobile.libraryOverride", "hams_mobile_compat")
        }
    }

    fun notifyDataChanged() {
        _dataVersion.value += 1
    }

    /** Engine → phone. Called on engine threads. */
    private object Router : Host {
        override fun micStart(): Boolean = Mic.start { bytes, rate -> engineOrNull?.pushAudioPcm16(bytes, rate.toUInt()) }
        override fun micStop() = Mic.stop()

        override fun field(): FieldInfo = field?.info() ?: NO_FIELD
        override fun textBeforeCursor(maxUtf16: UInt): String = field?.textBeforeCursor(maxUtf16.toInt()) ?: ""
        override fun selectedText(): String = field?.selectedText() ?: ""
        override fun fieldText(): String = field?.fieldText() ?: ""
        override fun commit(token: ULong, text: String): Boolean {
            val typed = field?.commit(token.toLong(), text) ?: false
            if (typed) lastDelivery = Delivery.TYPED
            return typed
        }
        override fun deleteBeforeCursor(token: ULong, count: UInt): Boolean =
            field?.deleteBeforeCursor(token.toLong(), count.toInt()) ?: false

        override fun copy(text: String) {
            lastDelivery = Delivery.COPIED
            main.post {
                val clipboard = app.getSystemService(ClipboardManager::class.java)
                clipboard?.setPrimaryClip(ClipData.newPlainText("Hams", text))
            }
        }

        override fun onStatus(status: DictationStatus) {
            if (status.kind == DictationKind.NOTE) return onMeeting(status)
            if (status.phase == Phase.RECORDING && _status.value.phase != Phase.RECORDING) {
                lastDelivery = Delivery.NONE
                // The recording must outlive the keyboard window, so Android needs to know before it hides.
                main.post { ListeningService.start(app) }
            }
            // The Learn Hams guide ticks "go hands-free" from this: a locked recording, from the
            // app's mic or the keyboard (both run in this process). One small flag, nothing logged.
            if (status.phase == Phase.RECORDING && status.locked) GuidePrefs.markHandsFreeSeen(app)
            _status.value = status
            if (status.phase != Phase.RECORDING) {
                _level.value = 0f
                _partial.value = ""
            }
        }

        private fun onMeeting(status: DictationStatus) {
            if (status.phase == Phase.RECORDING && _meeting.value?.phase != Phase.RECORDING) {
                _transcript.value = ""
                // Set first: the service reads it to know how long it may have to stay awake.
                _meeting.value = status
                main.post { ListeningService.start(app) }
            }
            _meeting.value = status.takeIf { it.phase != Phase.IDLE }
            if (status.phase != Phase.RECORDING) _level.value = 0f
        }

        override fun onNoteProgress(text: String) {
            _transcript.value = text
        }

        override fun onLevel(level: Float) {
            _level.value = level
        }

        override fun onPartial(text: String) {
            _partial.value = text
        }

        override fun onDataChanged() = notifyDataChanged()

        override fun onAccountChanged() = readAccount()

        override fun log(level: UByte, message: String) {
            val priority = when (level.toInt()) {
                1 -> Log.ERROR
                2 -> Log.WARN
                3 -> Log.INFO
                else -> Log.DEBUG
            }
            Log.println(priority, TAG, message)
        }
    }

    private val NO_FIELD = FieldInfo(0uL, "", "", FieldKind.TEXT)

    fun idleStatus() = DictationStatus(
        phase = Phase.IDLE, kind = DictationKind.DICTATE, locked = false, startedAt = 0L,
        message = null, text = null, app = null, preview = false, canRetry = false, meeting = false,
    )
}

enum class Delivery { NONE, TYPED, COPIED }

/** The text field under the keyboard. Implemented by the keyboard service. */
interface FieldBridge {
    fun info(): FieldInfo
    fun textBeforeCursor(max: Int): String
    fun selectedText(): String
    fun fieldText(): String
    fun commit(token: Long, text: String): Boolean
    fun deleteBeforeCursor(token: Long, count: Int): Boolean
}
