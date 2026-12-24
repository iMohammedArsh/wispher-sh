package com.wusla.hams.ime

import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.ColorDrawable
import android.inputmethodservice.InputMethodService
import android.os.Build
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
        /** Words are typed here, so their spelling may be fixed. */
        val corrects: Boolean = false,
    )

    private val _editor = MutableStateFlow(Editor())
    val editor: StateFlow<Editor> = _editor.asStateFlow()

    // ---- the Paste chip: what the user just copied, one tap away ---------------------------

    private val _clip = MutableStateFlow<ClipOffer?>(null)
    /** A fresh, non-sensitive copy to offer on the strip, or null. Held in memory only. */
    val clip: StateFlow<ClipOffer?> = _clip.asStateFlow()
    private var handledClip = 0L
    private val clipboard by lazy { getSystemService(ClipboardManager::class.java) }
    private val clipListener = ClipboardManager.OnPrimaryClipChangedListener { refreshClip() }

    /**
     * Look at the clipboard and decide whether to offer it. The description (type, time, the
     * "sensitive" flag password managers set) is read first; the text itself only when the rules
     * say a chip could show. Nothing is offered in password or private fields.
     */
    private fun refreshClip() {
        val cm = clipboard
        val blocked = field.kind == FieldKind.PASSWORD || field.private
        val desc = try { if (blocked) null else cm?.primaryClipDescription } catch (_: Exception) { null }
        if (desc == null || !desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_PLAIN) && !desc.hasMimeType(ClipDescription.MIMETYPE_TEXT_HTML)) {
            _clip.value = null
            return
        }
        val sensitive = Build.VERSION.SDK_INT >= 33 && desc.extras?.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE, false) == true
        val stamp = desc.timestamp
        // Cheap checks first, so a stale or sensitive clip's text is never read.
        if (ClipSuggestions.offer("x", stamp, sensitive, false, handledClip, System.currentTimeMillis()) == null) {
            _clip.value = null
            return
        }
        val text = try { cm?.primaryClip?.getItemAt(0)?.text?.toString() } catch (_: Exception) { null }
        _clip.value = ClipSuggestions.offer(text, stamp, sensitive, false, handledClip, System.currentTimeMillis())
    }

    /** Type the offered copy into the field (replacing a selection), then retire the chip. */
    fun pasteClip() {
        val offer = _clip.value ?: return
        forgetWord()
        currentInputConnection?.commitText(offer.text, 1)
        handledClip = offer.stamp
        _clip.value = null
    }

    /** The user waved the chip away; the same copy is not offered again. */
    fun dismissClip() {
        _clip.value?.let { handledClip = it.stamp }
        _clip.value = null
    }

    override fun onCreate() {
        super.onCreate()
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
            setContent { HamsTheme { KeyboardScreen(this@HamsKeyboardService) } }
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
        if (newSelStart != newSelEnd) auto.reset() else auto.moved(box)
        _typed.value = auto.word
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
    private val auto = AutoCorrect({ words }, { mine + yours + written }, { fixing }, ::remember, emoji = { emoji })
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
    // My style: a finished message is noticed (Send, or the app's own Send emptying the box) and
    // kept on this phone so Hams can learn how the person writes. Held in memory until then.
    @Volatile private var learning = false
    private val catcher = SampleCatcher({ System.currentTimeMillis() }) { text ->
        val app = field.appName
        scope.launch(Dispatchers.IO) { Hams.engineOrNull?.addTypedSample(text, app) }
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

    private val box = object : TextBox {
        override fun before(most: Int): String = currentInputConnection?.getTextBeforeCursor(most, 0)?.toString().orEmpty()

        override fun replace(delete: Int, insert: String) {
            val ic = currentInputConnection ?: return
            // A plain letter is one call to the app; only a correction needs the two to land together.
            if (delete == 0) {
                ic.commitText(insert, 1)
                return
            }
            ic.beginBatchEdit()
            ic.deleteSurroundingText(delete, 0)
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
        /** The emoji the word under way, or the one just finished, stands for. */
        val emoji: String? = null,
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

    /** What the word under way would become, ways to finish it, and what may follow. Safe off the main thread. */
    fun offer(word: String, sentenceStart: Boolean, previous: String?): Offer {
        val list = words ?: return Offer.NONE
        if (word.isEmpty()) {
            return Offer(null, emptyList(), list.next(previous, 3), list.letterOdds("", previous), previous?.let { emoji?.of(it) })
        }
        val fix = if (!fixing || auto.leaves(word)) null else list.correct(word, sentenceStart, mine, previous)
        // Your own words first, then what shorthand stands for, then the usual endings.
        val own = yours.filter { it.length > word.length && it.startsWith(word.lowercase()) }.sorted().take(1)
        val endings = (own + listOfNotNull(list.meaning(word)) + list.complete(word, 3, previous)).distinct().take(3)
        return Offer(fix, endings, emptyList(), list.letterOdds(word, previous), emoji?.of(word))
    }

    val typedOpensSentence: Boolean get() = auto.sentenceStart

    /**
     * A key on the keyboard. [english] is whether its letters are English ones, and [stop] the
     * full stop of the language on the keys.
     */
    fun key(text: String, english: Boolean, stop: String = ".") {
        val words = _editor.value.corrects
        auto.key(text, box, english && words, stop.takeIf { words })
        _typed.value = auto.word
        // A new word: guessing may help again.
        if (auto.word.isEmpty()) exactTouches = false
    }

    /** A word tapped above the keys: it takes the place of the one being typed, or follows the last one. */
    fun pick(word: String) {
        if (auto.word.isEmpty()) auto.suggest(word, box) else auto.pick(word, box, learn = !field.private)
        _typed.value = auto.word
    }

    /** An emoji tapped above the keys, in place of its word. */
    fun swapForEmoji(emoji: String) {
        auto.swap(emoji, box)
        _typed.value = auto.word
    }

    /** The emoji panel's recent ones, newest first. Kept on this phone only. */
    fun recentEmoji(): List<String> = prefs.getString(RECENT_EMOJI, "").orEmpty().split(' ').filter { it.isNotEmpty() }

    /** Put an emoji from the panel in the box. Private boxes leave no trace in the recent ones. */
    fun typeEmoji(emoji: String) {
        type(emoji)
        if (field.private || field.kind == FieldKind.PASSWORD) return
        val recent = (listOf(emoji) + recentEmoji()).distinct().take(MOST_RECENT_EMOJI)
        prefs.edit().putString(RECENT_EMOJI, recent.joinToString(" ")).apply()
    }

    /** Text put in whole: a saved snippet, an emoji. */
    fun type(text: String) {
        forgetWord()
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
        _typed.value = auto.word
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
                auto.finish(box, english && _editor.value.corrects)
                _typed.value = ""
                sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
            }
        } else {
            auto.finish(box, english && _editor.value.corrects)
            _typed.value = ""
            if (enter == FieldKinds.Enter.SEND && learnsHere()) catcher.sent(box.before(SampleCatcher.MAX_CHARS + 1))
            ic.performEditorAction(FieldKinds.actionOf(enter))
        }
    }

    /** Back to the user's typing keyboard. */
    fun switchKeyboard() {
        if (!switchToPreviousInputMethod()) {
            if (!switchToNextInputMethod(false)) showPicker()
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
