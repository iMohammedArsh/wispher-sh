package com.wusla.hams.ime

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.drawable.ColorDrawable
import android.inputmethodservice.InputMethodService
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputMethodManager
import androidx.compose.ui.platform.ComposeView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.SavedStateRegistry
import androidx.savedstate.SavedStateRegistryController
import androidx.savedstate.SavedStateRegistryOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import com.wusla.hams.core.DictationKind
import com.wusla.hams.core.FieldBridge
import com.wusla.hams.core.FieldInfo
import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Hams
import com.wusla.hams.core.ListeningService
import com.wusla.hams.core.Mic
import com.wusla.hams.core.Pad
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Phase
import com.wusla.hams.core.SettingsDoc
import com.wusla.hams.core.io
import com.wusla.hams.ui.MainActivity
import com.wusla.hams.ui.theme.HamsTheme
import com.wusla.hams.ui.theme.SystemBarsFollowTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * The Hams voice keyboard. It owns no dictation state: the engine's controller
 * does. This class is the bridge to the text field (the engine's "desktop")
 * and hosts the Compose keyboard.
 *
 * Every field the keyboard attaches to gets a new token. The engine notes the
 * token when recording starts and inserts only if the same field is still
 * attached, so switching fields mid-dictation copies instead of typing in the
 * wrong place.
 */
class HamsKeyboardService :
    InputMethodService(), LifecycleOwner, SavedStateRegistryOwner, ViewModelStoreOwner, FieldBridge {

    private val lifecycleRegistry = LifecycleRegistry(this)
    private val savedState = SavedStateRegistryController.create(this)
    override val lifecycle: Lifecycle get() = lifecycleRegistry
    override val savedStateRegistry: SavedStateRegistry get() = savedState.savedStateRegistry
    override val viewModelStore = ViewModelStore()

    private val main = Handler(Looper.getMainLooper())
    private var nextToken = 1L
    private var fieldKey: String? = null
    private var lastPackage: String? = null
    @Volatile private var field = FieldInfo(0uL, "", "", FieldKind.TEXT)

    /** What the keyboard UI shows about the current field. */
    data class Editor(
        val enter: FieldKinds.Enter = FieldKinds.Enter.NEWLINE,
        val kind: FieldKind = FieldKind.TEXT,
        val hasSelection: Boolean = false,
        val micAllowed: Boolean = true,
        val speechReady: Boolean = true,
        val engineError: String? = null,
        /** Changes with the text box, and `cursor` with every move in it. */
        val field: Long = 0L,
        val cursor: Int = 0,
        val capsAtCursor: Boolean = false,
        /** The box asked for nothing to be learned from it: Fix and Polite are off. */
        val private: Boolean = false,
        /** Words are typed here, so they can be offered above the keys. */
        val suggests: Boolean = false,
        /** The box also lets their spelling be fixed as they are typed. */
        val corrects: Boolean = false,
    )

    private val _editor = MutableStateFlow(Editor())
    val editor: StateFlow<Editor> = _editor.asStateFlow()

    // ---- the clipboard: the Paste chip and what was copied before it ------------------------

    private val _clip = MutableStateFlow<ClipOffer?>(null)
    /** A fresh copy to offer on the strip, or null. */
    val clip: StateFlow<ClipOffer?> = _clip.asStateFlow()

    private val _clips = MutableStateFlow(emptyList<Clip>())
    /** The clipboard panel's list, pinned first. */
    val clips: StateFlow<List<Clip>> = _clips.asStateFlow()
    private val _keepsCopies = MutableStateFlow(true)
    val keepsCopies: StateFlow<Boolean> = _keepsCopies.asStateFlow()

    /** The copy the chip is done with in one box: typed past, or pasted into a password box. */
    private var passedClip = 0uL to 0L
    private val clipboard by lazy { getSystemService(ClipboardManager::class.java) }
    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener { refreshClip(copiedNow = true) }

    /**
     * Look at the clipboard: keep a new copy, and decide whether to offer it. [copiedNow] is
     * true when this is the copy being made. Passwords are never kept: nothing a password
     * manager marked sensitive, and nothing copied in a password or private box.
     */
    private fun refreshClip(copiedNow: Boolean = false) {
        val cm = clipboard
        val desc = try { cm?.primaryClipDescription } catch (_: Exception) { null }
        if (desc == null || !desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) && !desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)) {
            _clip.value = null
            showClips(storedClips())
            return
        }
        // The key Android 13 names; password managers set it on older phones too.
        val sensitive = desc.extras?.getBoolean("android.content.extra.IS_SENSITIVE", false) == true
        val stamp = desc.timestamp
        val now = System.currentTimeMillis()
        val password = field.kind == FieldKind.PASSWORD
        val here = field.token to stamp
        val handled = when {
            passedClip == here -> stamp
            // A password is often typed twice ("confirm"), so each password box gets the offer.
            password -> 0L
            else -> prefs.getLong(CLIP_USED, 0L)
        }
        val private = field.private
        val offered = ClipSuggestions.offer("x", stamp, sensitive, password, private, handled, now) != null
        val secretBox = (password || private) && field.token != 0uL
        val unseen = stamp != prefs.getLong(CLIP_SEEN, 0L)
        val keep = unseen && _keepsCopies.value && !sensitive && !secretBox && now - stamp <= ClipHistory.KEEP_MS
        // The text is read only when it will be offered or kept.
        val text = if (offered || keep) {
            try { cm?.primaryClip?.getItemAt(0)?.text?.toString() } catch (_: Exception) { null }
        } else {
            null
        }
        var stored = storedClips()
        if (keep && text != null) stored = ClipHistory.add(stored, text, stamp)
        // Once kept (or copied somewhere secret) it isn't looked at again, so what was
        // removed from the list stays removed.
        if (keep && text != null || copiedNow && (sensitive || secretBox)) prefs.edit().putLong(CLIP_SEEN, stamp).apply()
        saveClips(stored)
        _clip.value = ClipSuggestions.offer(text, stamp, sensitive, password, private, handled, now)
    }

    private fun storedClips(): List<Clip> = ClipHistory.decode(prefs.getString(CLIPS, "[]").orEmpty())

    private fun saveClips(clips: List<Clip>) {
        val pruned = ClipHistory.prune(clips, System.currentTimeMillis())
        val json = ClipHistory.encode(pruned)
        if (json != prefs.getString(CLIPS, "[]")) prefs.edit().putString(CLIPS, json).apply()
        showClips(pruned)
    }

    private fun showClips(clips: List<Clip>) {
        _clips.value = ClipHistory.listed(ClipHistory.prune(clips, System.currentTimeMillis()))
    }

    /** Read the list again: an hour may have passed, or "Delete everything" was pressed. */
    fun openClipboard() = saveClips(storedClips())

    /** Type the offered copy into the field (replacing a selection), then retire the chip. */
    fun pasteClip() {
        val offer = _clip.value ?: return
        type(offer.text)
        used(offer.stamp, offer.text)
    }

    /** The user waved the chip away; the same copy is not offered again. */
    fun dismissClip() {
        _clip.value?.let {
            passedClip = field.token to it.stamp
            if (!it.masked) prefs.edit().putLong(CLIP_USED, it.stamp).apply()
        }
        _clip.value = null
    }

    /** Something from the clipboard panel. */
    fun pasteKept(text: String) {
        val offer = _clip.value
        type(text)
        if (offer != null && offer.text == text) used(offer.stamp, text)
    }

    /**
     * The copy was pasted, so it isn't offered any more. One that went into a password box is
     * taken to be a password and isn't kept.
     */
    private fun used(stamp: Long, text: String) {
        passedClip = field.token to stamp
        if (field.kind == FieldKind.PASSWORD) {
            prefs.edit().putLong(CLIP_SEEN, stamp).apply()
            saveClips(ClipHistory.remove(storedClips(), text))
        } else {
            prefs.edit().putLong(CLIP_USED, stamp).apply()
        }
        _clip.value = null
    }

    fun pinClip(text: String, pinned: Boolean) = saveClips(ClipHistory.pin(storedClips(), text, pinned, System.currentTimeMillis()))

    fun removeClip(text: String) = saveClips(ClipHistory.remove(storedClips(), text))

    /** Everything that isn't pinned. */
    fun clearClips() = saveClips(storedClips().filter { it.pinned })

    /** Off: nothing new is kept, and what wasn't pinned goes now. */
    fun setKeepsCopies(keep: Boolean) {
        prefs.edit().putBoolean(KEEP_COPIES, keep).apply()
        _keepsCopies.value = keep
        if (!keep) clearClips()
    }

    override fun onCreate() {
        super.onCreate()
        _keepsCopies.value = prefs.getBoolean(KEEP_COPIES, true)
        clipboard?.addPrimaryClipChangedListener(clipListener)
        savedState.performAttach()
        savedState.performRestore(null)
        lifecycleRegistry.handleLifecycleEvent(Lifecycle.Event.ON_CREATE)
        // The app process may have been started for the keyboard: never wait for
        // the engine on the main thread (that would also freeze the app's own
        // window). The keyboard shows "Starting…" until it's ready.
        Hams.initAsync(applicationContext)
        scope.launch(Dispatchers.Default) {
            // Until it is read, words are typed as they are.
            words = Words.load(assetLines("words/en.txt"), assetLines("words/en_extra.txt"), assetLines("words/en_next.txt") + assetLines("words/en_next_extra.txt"))
            val glyphs = Paint()
            emojiWords = EmojiWords(
                EmojiWords.parseFeelings(assetLines("emoji/feelings.txt")),
                EmojiWords.parseAll(assetLines("emoji/words.txt")),
                glyphs::hasGlyph,
            )
        }
        scope.launch {
            Hams.ready.first { it }
            refreshEngineState()
            // The first box may have come before the engine was up.
            refreshLearning()
            // Names and words added under Words are spelled right by definition.
            Hams.dataVersion.collect {
                io { Parse.dictionary(dictionaryJson()) }.onSuccess { entries ->
                    mine = entries.flatMap { (it.replacement ?: it.term).lowercase().split(' ') }.toSet()
                }
            }
        }
    }

    companion object {
        const val PREFS = "hams_keyboard"
        const val KEPT_WORDS = "kept_words"
        private const val MOST_WORDS_KEPT = 500
        const val FIX_SPELLING = "fix_spelling"
        const val RECENT_EMOJI = "recent_emoji"
        private const val MOST_RECENT_EMOJI = 40
        private const val MOST_BESIDE = 2
        /** The clipboard panel's list, and whether new copies join it. */
        const val CLIPS = "clips"
        private const val KEEP_COPIES = "keep_copies"
        /** The time stamps of the last copy kept and the last one pasted or waved away. */
        private const val CLIP_SEEN = "clip_seen"
        private const val CLIP_USED = "clip_used"
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var inputViewShown = false

    /** What the keyboard needs to know from the engine: is it running, mic, speech. */
    private fun refreshEngineState() {
        val engine = Hams.engineOrNull
        _editor.value = _editor.value.copy(
            micAllowed = Mic.hasPermission(this),
            speechReady = engine?.speechReady() ?: false,
            engineError = Hams.startError,
        )
        if (inputViewShown) Hams.warmUpOnce()
    }

    override fun onCreateInputView(): View {
        // The voice bar floats over the app, so nothing of this window may paint behind it.
        window.window?.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        // Compose needs these owners on the IME window, which an InputMethodService doesn't provide.
        window.window?.decorView?.let { decor ->
            decor.setViewTreeLifecycleOwner(this)
            decor.setViewTreeSavedStateRegistryOwner(this)
            decor.setViewTreeViewModelStoreOwner(this)
        }
        return ComposeView(this).apply {
            setViewTreeLifecycleOwner(this@HamsKeyboardService)
            setViewTreeSavedStateRegistryOwner(this@HamsKeyboardService)
            setViewTreeViewModelStoreOwner(this@HamsKeyboardService)
            setContent {
                HamsTheme {
                    SystemBarsFollowTheme()
                    KeyboardScreen(this@HamsKeyboardService)
                }
            }
        }
    }

    // ---- field lifecycle ---------------------------------------------------------------

    override fun onStartInput(attribute: EditorInfo?, restarting: Boolean) {
        super.onStartInput(attribute, restarting)
        val info = attribute ?: return
        val pkg = info.packageName.orEmpty()
        // Apps restart input on the same field (after a commit, on rotation); keep its token then.
        // A normal tab and a private one can look alike otherwise.
        val private = FieldKinds.isPrivate(info.imeOptions)
        val key = "$pkg:${info.fieldId}:${info.inputType}:$private"
        // Another app in between means it is not the same box, even if the ids happen to match.
        val interrupted = lastPackage != null && lastPackage != pkg
        lastPackage = pkg
        if (key != fieldKey || field.token == 0uL || interrupted) {
            fieldKey = key
            field = FieldInfo(nextToken++.toULong(), pkg, appLabel(pkg), FieldKinds.kindOf(info.inputType), private)
            forgetWord()
            _keyed.value = false
            main.removeCallbacks(lookAtBox)
            catcher.forget()
            refreshLearning()
        }
        Hams.field = this
        _editor.value = _editor.value.copy(
            enter = FieldKinds.enterOf(info.inputType, info.imeOptions),
            kind = field.kind,
            hasSelection = info.initialSelStart != info.initialSelEnd,
            field = field.token.toLong(),
            private = field.private,
            cursor = _editor.value.cursor + 1,
            capsAtCursor = FieldKinds.wantsCapital(info.inputType, info.initialCapsMode),
            suggests = FieldKinds.suggests(info.inputType),
            corrects = FieldKinds.corrects(info.inputType),
        )
        refreshClip()
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        lifecycleRegistry.handleLifecycleEvent(Lifecycle.Event.ON_RESUME)
        inputViewShown = true
        refreshEngineState()
        // The clipboard may have changed while another keyboard or app was in front.
        refreshClip()
        // Opened on a word already there: it gets its choices too.
        if (_editor.value.suggests && !_editor.value.hasSelection) {
            auto.moved(box)
            _typed.value = auto.whole
        }
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        // The keyboard went away mid-dictation (a tap outside, another app, the screen turning off).
        // A hands-free recording goes on: ListeningService keeps it alive and its notification
        // holds Stop and Cancel. A hold-to-talk one has lost its finger, so it ends here like a
        // release would (the words are written, or copied if the field is gone) instead of
        // being thrown away.
        Hams.engineOrNull?.let { engine ->
            if (engine.isRecording() && !ListeningService.active) {
                // Nothing keeps the mic alive (Android refused the service): don't record silence.
                engine.cancel()
            } else if (engine.isRecording() && !Hams.status.value.locked) engine.release(if (Hams.status.value.kind == DictationKind.COMMAND) Pad.COMMAND else Pad.DICTATE)
        }
        inputViewShown = false
        lifecycleRegistry.handleLifecycleEvent(Lifecycle.Event.ON_PAUSE)
        super.onFinishInputView(finishingInput)
    }

    override fun onFinishInput() {
        super.onFinishInput()
        if (dictationInFlight()) {
            // Keep the field the dictation started in: coming back to the very same box before
            // Stop types the words there. `commit` fails with no input connection, and the engine
            // then copies them, so nothing lands in a box it wasn't started in.
            return
        }
        field = field.copy(token = 0uL)
        fieldKey = null
    }

    /** A recording, or the writing after it, is going on. */
    private fun dictationInFlight(): Boolean = when (Hams.status.value.phase) {
        Phase.RECORDING, Phase.TRANSCRIBING, Phase.POLISHING, Phase.DELIVERING -> true
        else -> false
    }

    override fun onUpdateSelection(oldSelStart: Int, oldSelEnd: Int, newSelStart: Int, newSelEnd: Int, candidatesStart: Int, candidatesEnd: Int) {
        super.onUpdateSelection(oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd)
        val inputType = currentInputEditorInfo?.inputType ?: 0
        _editor.value = _editor.value.copy(
            hasSelection = newSelStart != newSelEnd,
            cursor = _editor.value.cursor + 1,
            capsAtCursor = FieldKinds.wantsCapital(inputType, currentInputConnection?.getCursorCapsMode(inputType) ?: 0),
        )
        // Pasted some other way (the box's own Paste): the chip has done its job.
        _clip.value?.let {
            if (newSelStart == newSelEnd && newSelStart - oldSelStart == it.text.length && box.before(it.text.length) == it.text) {
                used(it.stamp, it.text)
            }
        }
        if (newSelStart != newSelEnd) auto.reset() else auto.moved(box, takeUp = _editor.value.suggests)
        _typed.value = auto.whole
        if (learnsHere()) {
            catcher.moved(oldSelStart, newSelStart, newSelEnd)
            // Look at the box once typing pauses, not on every key.
            if (newSelStart == newSelEnd && newSelStart > oldSelStart) {
                main.removeCallbacks(lookAtBox)
                main.postDelayed(lookAtBox, 1_200L)
            }
        }
    }

    override fun onDestroy() {
        if (Hams.field === this) Hams.field = null
        clipboard?.removePrimaryClipChangedListener(clipListener)
        scope.cancel()
        lifecycleRegistry.handleLifecycleEvent(Lifecycle.Event.ON_DESTROY)
        viewModelStore.clear()
        super.onDestroy()
    }

    // The keyboard is never fullscreen: it's a strip under the app, not an editor.
    override fun onEvaluateFullscreenMode(): Boolean = false

    // ---- the floating voice bar ----------------------------------------------------------------

    /** Where the floating bar is, in this window's pixels, or null while the keyboard is shown whole. */
    private var floatingBounds: Rect? = null

    /**
     * While the voice bar floats, the keyboard window keeps its size but tells Android that only the
     * bar is keyboard: the app behind gets the rest of the screen (so the chat stays in view) and
     * touches outside the bar go to the app. A hold that began on the mic pad keeps its finger,
     * because a touch stays with the window it started in.
     */
    override fun onComputeInsets(outInsets: Insets) {
        super.onComputeInsets(outInsets)
        val bar = floatingBounds ?: return
        outInsets.contentTopInsets = bar.top
        outInsets.visibleTopInsets = bar.top
        outInsets.touchableInsets = Insets.TOUCHABLE_INSETS_REGION
        outInsets.touchableRegion.set(bar)
    }

    /** The bar reports where it is (null when it goes away); Android asks for the insets again. */
    fun setFloatingBounds(bounds: Rect?) {
        if (floatingBounds == bounds) return
        floatingBounds = bounds?.let { Rect(it) }
        window.window?.decorView?.requestLayout()
    }

    // ---- FieldBridge (called by the engine on its threads) ---------------------------------

    override fun info(): FieldInfo = field

    override fun textBeforeCursor(max: Int): String =
        onMain("") { currentInputConnection?.getTextBeforeCursor(max, 0)?.toString() ?: "" }

    override fun selectedText(): String =
        onMain("") { currentInputConnection?.getSelectedText(0)?.toString() ?: "" }

    override fun fieldText(): String = onMain("") {
        currentInputConnection?.getExtractedText(ExtractedTextRequest(), 0)?.text?.toString() ?: ""
    }

    override fun commit(token: Long, text: String): Boolean = onMain(false) {
        val ic = currentInputConnection
        if (token.toULong() != field.token || ic == null) return@onMain false
        forgetWord()
        _keyed.value = false
        ic.beginBatchEdit()
        val ok = ic.commitText(text, 1)
        ic.endBatchEdit()
        ok
    }

    override fun deleteBeforeCursor(token: Long, count: Int): Boolean = onMain(false) {
        val ic = currentInputConnection
        if (token.toULong() != field.token || ic == null) return@onMain false
        forgetWord()
        // Hams is changing the words itself (Fix, Undo, a correction): the box emptying is not a send.
        catcher.quiet()
        ic.deleteSurroundingText(count, 0)
    }

    /** InputConnection calls belong on the main thread; the engine waits briefly for the answer. */
    private fun <T> onMain(fallback: T, block: () -> T): T {
        if (Looper.myLooper() == Looper.getMainLooper()) return block()
        val result = AtomicReference(fallback)
        val latch = CountDownLatch(1)
        main.post {
            try {
                result.set(block())
            } finally {
                latch.countDown()
            }
        }
        latch.await(1_500, TimeUnit.MILLISECONDS)
        return result.get()
    }

    // ---- keys -------------------------------------------------------------------------

    private val layouts = mutableMapOf<String, Layout>()

    /** A typing layout from the app's assets, read once. */
    fun layout(id: String): Layout =
        layouts.getOrPut(id) { Layouts.parse(assets.open("layouts/$id.txt").bufferedReader().use { it.readText() }) }

    // Spelling: the word being typed is followed so it can be fixed when it ends.

    @Volatile private var words: Words? = null
    @Volatile private var emoji: EmojiNames? = null
    @Volatile private var emojiWords: EmojiWords? = null
    private val auto = AutoCorrect({ words }, { mine + yours + written }, { fixesHere }, ::remember, emoji = { emoji }, theirs = ::theirs)
    @Volatile private var mine: Set<String> = emptySet()
    @Volatile private var written: Set<String> = emptySet()
    private val prefs by lazy { getSharedPreferences(PREFS, MODE_PRIVATE) }
    /**
     * Words the person insisted on: they put one back after a correction, or tapped their own
     * spelling. Kept on this phone only, and removed by "Delete everything".
     */
    private val yours: Set<String> get() = prefs.getStringSet(KEPT_WORDS, null).orEmpty()

    private fun remember(word: String) {
        val now = yours
        if (word in now || now.size >= MOST_WORDS_KEPT) return
        // A new set: the one the preferences hand out must not be changed.
        prefs.edit().putStringSet(KEPT_WORDS, now + word).apply()
    }

    /** Delete was used in the word under way, so the next letters are taken exactly as touched. */
    @Volatile var exactTouches = false
        private set

    /** The "Fix spelling as I type" switch in the app. */
    private val fixing: Boolean get() = prefs.getBoolean(FIX_SPELLING, true)

    /** Spelling is changed by itself only where the person wants it and the box allows it. */
    private val fixesHere: Boolean get() = fixing && _editor.value.corrects && wordLanguage == "en"

    /** The language of the letters on the keys, and the others offered beside it. */
    @Volatile private var wordLanguage = "en"
    @Volatile private var besideLanguages = emptyList<String>()
    private val wordLists = java.util.concurrent.ConcurrentHashMap<String, WordList>()
    private val listed: Set<String> by lazy { assets.list("words/lang").orEmpty().map { it.removeSuffix(".txt") }.toSet() }

    /** Whether words can be offered for [language]. */
    fun hasWords(language: String): Boolean = language == "en" || language in listed

    fun typingIn(language: String, beside: List<String>) {
        wordLanguage = language
        besideLanguages = beside.filter(::hasWords).take(MOST_BESIDE)
    }

    /** Read on first use; call it off the main thread. */
    private fun wordList(language: String): WordList? = if (language !in listed) null else
        wordLists[language] ?: WordList.load(assetLines("words/lang/$language.txt"), language).also { wordLists[language] = it }

    /** Only from lists already read, so a key never waits for one. */
    private fun theirs(typed: String): Boolean = besideLanguages.any { wordLists[it]?.common(typed) == true }
    // My style: a finished message is noticed (Send, or the app's own Send emptying the box) and
    // kept on this phone so Hams can learn how the person writes. Held in memory until then.
    @Volatile private var learning = false
    private val catcher = SampleCatcher({ System.currentTimeMillis() }) { text ->
        val app = field.appName
        val from = field.token
        val pasted = notTyped()
        scope.launch(Dispatchers.IO) {
            val engine = Hams.engineOrNull ?: return@launch
            engine.addTypedSample(text, app, from, pasted)
            // Does nothing unless they turned it on and enough new messages have come.
            engine.studyIfDue()
        }
    }
    /** Snippets and pastes put in whole lately. Held in memory only. */
    private val putIn = ArrayDeque<String>()

    /** Words that may be in a message without having been typed: put in whole, or copied. */
    private fun notTyped(): List<String> {
        val copied = try {
            clipboard?.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()
        } catch (_: Exception) {
            null
        }
        return putIn + storedClips().map { it.text } + listOfNotNull(copied)
    }
    private val lookAtBox = Runnable { if (learnsHere() && !_editor.value.hasSelection) catcher.look(box.before(SampleCatcher.MAX_CHARS + 1)) }

    /** Plain text boxes only: never passwords, private boxes, addresses, numbers, searches or address bars. */
    private fun learnsHere(): Boolean {
        val e = _editor.value
        return learning && !field.private && (field.kind == FieldKind.TEXT || field.kind == FieldKind.SHORT_TEXT) &&
            e.enter != FieldKinds.Enter.SEARCH && e.enter != FieldKinds.Enter.GO
    }

    private fun refreshLearning() {
        scope.launch(Dispatchers.IO) {
            learning = Hams.engineOrNull?.let { runCatching { SettingsDoc.parse(it.settingsJson()).learnStyle }.getOrDefault(false) } ?: false
            // Read again with each new box: the rules can change while the keyboard runs.
            Hams.engineOrNull?.let { engine -> runCatching { EmojiNames.parse(engine.emojiNamesJson()) }.onSuccess { emoji = it } }
            // What My style has seen the person write again and again is how they spell it.
            written = Hams.engineOrNull?.let { runCatching { it.styleWords().toSet() }.getOrNull() }.orEmpty()
        }
    }

    private val _typed = MutableStateFlow("")
    /** The word under way, for the choices above the keys. Held in memory only. */
    val typed: StateFlow<String> = _typed.asStateFlow()

    private val _keyed = MutableStateFlow(false)
    /** The last words came from the keys, not from talking or pasting. */
    val keyed: StateFlow<Boolean> = _keyed.asStateFlow()

    /** The sentence just typed, if there is one to rewrite. Reads the text box: main thread. */
    fun typedSentence(): String? = MyWay.sentence(box.before(MyWay.READ), box.after(8))

    private val box = object : TextBox {
        override fun before(most: Int): String = currentInputConnection?.getTextBeforeCursor(most, 0)?.toString().orEmpty()

        override fun after(most: Int): String = currentInputConnection?.getTextAfterCursor(most, 0)?.toString().orEmpty()

        override fun replace(delete: Int, insert: String, ahead: Int) {
            val ic = currentInputConnection ?: return
            // A plain letter is one call to the app; only a correction needs the two to land together.
            if (delete == 0 && ahead == 0) {
                ic.commitText(insert, 1)
                return
            }
            ic.beginBatchEdit()
            ic.deleteSurroundingText(delete, ahead)
            ic.commitText(insert, 1)
            ic.endBatchEdit()
        }
    }

    private fun assetLines(path: String): Sequence<String> = assets.open(path).bufferedReader().readLines().asSequence()

    private fun forgetWord() {
        auto.reset()
        _typed.value = ""
    }

    /** What the keys above the letters offer, and how likely each next letter is. */
    class Offer(
        /** What Space would make of the word under way. */
        val fix: String?,
        /** Ways to finish the word under way. */
        val endings: List<String>,
        /** Words that tend to come after the last finished one, when no word is under way. */
        val next: List<String>,
        /** The chance of each letter a to z being next, or null when nothing is known. */
        val odds: FloatArray?,
        /** Emoji for the word under way or just finished, or for what "… emoji" asks. */
        val emoji: List<String> = emptyList(),
        /** How many characters "… emoji" takes, when that is what [emoji] replaces; else 0. */
        val asked: Int = 0,
    ) {
        companion object {
            val NONE = Offer(null, emptyList(), emptyList(), null)
        }
    }

    /**
     * The word before the one being typed, if it is in the same sentence: it tells what comes
     * next. Reads the text box, so call it on the main thread; the answer is held in memory only.
     */
    fun contextWord(): String? = AutoCorrect.wordBefore(box.before(80), auto.word)

    /**
     * The end of the box when it reads "… emoji" (just typed, or with its space), else null.
     * Reads the text box, so call it on the main thread.
     */
    fun emojiAsk(word: String, previous: String?): String? {
        val ends = word.equals("emoji", ignoreCase = true) || word.isEmpty() && previous == "emoji"
        return if (ends) box.before(60) else null
    }

    /** What the word under way would become, ways to finish it, and what may follow. Safe off the main thread. */
    fun offer(word: String, sentenceStart: Boolean, previous: String?, ask: String?, returned: Boolean): Offer {
        val list = words ?: return Offer.NONE
        val language = wordLanguage
        // Read the other languages' lists now, so Space knows their words too.
        val others = besideLanguages.mapNotNull(::wordList)
        val english = language == "en" || "en" in besideLanguages
        if (language != "en") return offerIn(wordList(language), if (english) list else null, others, word, previous, ask)
        val asked = ask?.let { text -> emojiWords?.asked(text) { emoji?.of(it) } }
        if (asked != null) return Offer(null, emptyList(), emptyList(), list.letterOdds(word, previous), asked.choices, asked.length)
        if (word.isEmpty()) {
            return Offer(null, emptyList(), list.next(previous, 3), list.letterOdds("", previous), previous?.let { emojiFor(it) }.orEmpty())
        }
        // Space changes nothing in a word gone back to, so nothing there is marked as what it would write.
        val fix = if (returned || !fixesHere || auto.leaves(word) || theirs(word)) null else list.correct(word, sentenceStart, mine, previous)
        // Your own words first, then what shorthand stands for, then the usual endings.
        val own = yours.filter { it.length > word.length && it.startsWith(word.lowercase()) }.sorted().take(1)
        val longer = own + listOfNotNull(list.meaning(word)) + list.complete(word, 3, previous)
        // What may have been meant: first for a word gone back to, else where there is room.
        val meant = if (returned || longer.size < 2) list.guesses(word, sentenceStart, previous) else emptyList()
        val endings = (if (returned) meant + longer else longer + meant).distinct().take(3)
        // One place goes to another of the person's languages, where it has something to say.
        val beside = others.firstNotNullOfOrNull { it.suggest(word, 1).firstOrNull() }
        val mixed = if (beside == null) endings else (endings.take(2) + beside).distinct()
        return Offer(fix, mixed, emptyList(), list.letterOdds(word, previous), emojiFor(word))
    }

    /**
     * Choices on another language's keys: its own words, one of English if the person writes
     * that too, and nothing Space would change.
     */
    private fun offerIn(own: WordList?, english: Words?, others: List<WordList>, word: String, previous: String?, ask: String?): Offer {
        val asked = if (english == null) null else ask?.let { text -> emojiWords?.asked(text) { emoji?.of(it) } }
        if (asked != null) return Offer(null, emptyList(), emptyList(), null, asked.choices, asked.length)
        if (word.isEmpty()) {
            return Offer(null, emptyList(), emptyList(), null, if (english == null) emptyList() else previous?.let { emojiFor(it) }.orEmpty())
        }
        val mine = own?.suggest(word).orEmpty()
        val beside = english?.complete(word, 1, previous)?.firstOrNull()
            ?: others.firstNotNullOfOrNull { it.suggest(word, 1).firstOrNull() }
        val endings = if (beside == null) mine else (mine.take(2) + beside + mine.drop(2)).distinct().take(3)
        return Offer(null, endings, emptyList(), null, if (english == null) emptyList() else emojiFor(word))
    }

    /** The emoji to offer for a word of an ordinary sentence. */
    private fun emojiFor(word: String): List<String> =
        (listOfNotNull(emoji?.of(word)) + emojiWords?.feeling(word).orEmpty()).distinct().take(3)

    val typedOpensSentence: Boolean get() = auto.sentenceStart

    /** Whether the word under way is one the cursor went back to. */
    val typedReturned: Boolean get() = auto.returned

    /**
     * A key on the keyboard. [english] is whether words are followed on these letters, and [stop] the
     * full stop of the language on the keys.
     */
    fun key(text: String, english: Boolean, stop: String = ".") {
        val words = _editor.value.suggests
        _keyed.value = true
        auto.key(text, box, english && words, stop.takeIf { words })
        _typed.value = auto.whole
        // Typing past the chip puts it away here; the clipboard panel still has the copy.
        // A password box has no panel, so there it stays.
        _clip.value?.let {
            if (!it.masked && text.any(Char::isLetterOrDigit)) {
                passedClip = field.token to it.stamp
                _clip.value = null
            }
        }
        // A new word: guessing may help again.
        if (auto.word.isEmpty()) exactTouches = false
    }

    /** A word tapped above the keys: it takes the place of the one being typed, or follows the last one. */
    fun pick(word: String) {
        _keyed.value = true
        if (auto.word.isEmpty()) auto.suggest(word, box) else auto.pick(word, box, learn = !field.private)
        _typed.value = auto.whole
    }

    /** An emoji tapped above the keys, in place of its word, or of the [asked] "… emoji". */
    fun swapForEmoji(emoji: String, asked: Int = 0) {
        _keyed.value = true
        if (asked > 0) auto.swapPhrase(emoji, asked, box) else auto.swap(emoji, box)
        _typed.value = auto.whole
    }

    /** The emoji panel's recent ones, newest first. Kept on this phone only. */
    fun recentEmoji(): List<String> = prefs.getString(RECENT_EMOJI, "").orEmpty().split(' ').filter { it.isNotEmpty() }

    /** Put an emoji from the panel in the box. Private boxes leave no trace in the recent ones. */
    fun typeEmoji(emoji: String) {
        forgetWord()
        currentInputConnection?.commitText(emoji, 1)
        if (field.private || field.kind == FieldKind.PASSWORD) return
        val recent = (listOf(emoji) + recentEmoji()).distinct().take(MOST_RECENT_EMOJI)
        prefs.edit().putString(RECENT_EMOJI, recent.joinToString(" ")).apply()
    }

    /** Words from the ending offered above the keys. They are the AI's, so My style doesn't learn them. */
    fun addEnding(words: String) {
        putIn.addLast(words)
        if (putIn.size > 10) putIn.removeFirst()
        forgetWord()
        currentInputConnection?.commitText(words, 1)
    }

    /** Text put in whole: a saved snippet, something pasted. */
    fun type(text: String) {
        putIn.addLast(text)
        if (putIn.size > 10) putIn.removeFirst()
        forgetWord()
        _keyed.value = false
        currentInputConnection?.commitText(text, 1)
    }

    fun backspace() {
        val ic = currentInputConnection ?: return
        if (!ic.getSelectedText(0).isNullOrEmpty()) {
            forgetWord()
            ic.commitText("", 1)
            return
        }
        // Straight after a correction, Delete gives back what was typed.
        if (!auto.backspace(box, learn = !field.private)) sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
        exactTouches = true
        _typed.value = auto.whole
    }

    /** Delete the word before the cursor (long-press backspace). */
    fun deleteWord() {
        val ic = currentInputConnection ?: return
        forgetWord()
        val before = ic.getTextBeforeCursor(64, 0)?.toString() ?: return
        val trimmed = before.trimEnd()
        val start = trimmed.lastIndexOfAny(charArrayOf(' ', '\n')) + 1
        val count = before.length - start
        if (count > 0) ic.deleteSurroundingText(count, 0)
    }

    fun enter(english: Boolean) {
        val ic = currentInputConnection ?: return
        val enter = _editor.value.enter
        if (enter == FieldKinds.Enter.NEWLINE) {
            if (FieldKinds.typesNewline(currentInputEditorInfo?.inputType ?: 0)) {
                key("\n", english)
            } else {
                // A one-line box has no line to break: send the Enter key itself, which apps and
                // web forms react to (typed text "\n" they ignore).
                auto.finish(box, english && _editor.value.suggests)
                _typed.value = ""
                sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
            }
        } else {
            auto.finish(box, english && _editor.value.suggests)
            _typed.value = ""
            if (enter == FieldKinds.Enter.SEND && learnsHere()) catcher.sent(box.before(SampleCatcher.MAX_CHARS + 1))
            ic.performEditorAction(FieldKinds.actionOf(enter))
        }
    }

    fun showPicker() {
        getSystemService(InputMethodManager::class.java)?.showInputMethodPicker()
    }

    /** Open the app (permissions, model download). */
    fun openApp(section: String? = null) {
        startActivity(
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                .putExtra(MainActivity.EXTRA_SECTION, section),
        )
    }

    private val labels = HashMap<String, String>()

    private fun appLabel(pkg: String): String {
        if (pkg.isEmpty()) return ""
        return labels.getOrPut(pkg) {
            try {
                packageManager.getApplicationLabel(packageManager.getApplicationInfo(pkg, 0)).toString()
            } catch (_: Exception) {
                pkg
            }
        }
    }
}
