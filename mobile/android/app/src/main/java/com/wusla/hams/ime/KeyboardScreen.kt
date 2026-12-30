package com.wusla.hams.ime

import android.view.HapticFeedbackConstants
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.tappableElement
import kotlin.math.roundToInt
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.layout.layout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import com.wusla.hams.R
import com.wusla.hams.core.BoxAction
import com.wusla.hams.core.CloudUsage
import com.wusla.hams.core.Delivery
import com.wusla.hams.core.Dictation
import com.wusla.hams.core.DictationKind
import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Lang
import com.wusla.hams.core.Mic
import com.wusla.hams.core.Pad
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Phase
import com.wusla.hams.core.SettingsDoc
import com.wusla.hams.core.Snippet
import com.wusla.hams.core.UsageWords
import com.wusla.hams.core.io
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.LevelBars
import com.wusla.hams.ui.components.Mark
import com.wusla.hams.ui.components.VoiceEnd
import com.wusla.hams.ui.components.VoiceHint
import com.wusla.hams.ui.components.diffOf
import com.wusla.hams.ui.components.liveTail
import com.wusla.hams.ui.components.rememberReducedMotion
import com.wusla.hams.ui.components.runs
import com.wusla.hams.ui.components.voiceGesture
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlin.math.abs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** How long the space bar is held before it listens; anything shorter types a space. */
private const val SPACE_HOLD_MS = 300L

/** The recorder card over the letters: low enough that the top row still shows. */
private val RECORDER_HEIGHT = 172.dp

/** Where the space bar sits in the typing row, as shares of its width: the card grows from there. */
private const val SPACE_LEFT = 3.0f / 8.6f
private const val SPACE_RIGHT = 2.2f / 8.6f

/** One height in every phase, so the app above never jumps (the floating voice bar is the one exception). */
private val KEYBOARD_HEIGHT = 300.dp

/**
 * The keyboard: voice first, with letter keys one tap away. One fixed height in every
 * phase (the same rule as the desktop overlay's fixed pill).
 *
 *   ┌ strip: mic|keys switch, Fix · Polite · Mine · Saved (REC while recording)  ┐
 *   │ pad:   hold to talk · after a dictation: what was written, wide mic bar     │
 *   └ lang  ,  .  ?  [ space ]  ⌫  ⏎                                             ┘
 *
 * The switch swaps the pad for the letter keys ([LetterPad]) and the row for
 * `123 lang , [space: hold to talk] . ⏎`; holding the switch lists the other keyboards.
 * Fix and Polite change the words in the box, typed or spoken; Saved puts in a snippet.
 * While recording, a voice panel shows the live words, the level bars and the controls.
 * Over the mic pad it takes the pad's place; over the letters it grows out of the space
 * bar as a card, and the keys stay where they are, faded.
 */
@Composable
fun KeyboardScreen(service: HamsKeyboardService) {
    val c = Tokens.colors
    val editor by service.editor.collectAsState()
    val status by Hams.status.collectAsState()
    val level by Hams.level.collectAsState()
    val partial by Hams.partial.collectAsState()
    val dataVersion by Hams.dataVersion.collectAsState()
    val ready by Hams.ready.collectAsState()
    val clip by service.clip.collectAsState()
    val typed by service.typed.collectAsState()
    // What the word under way would become, ways to finish it, the words that may come next, and
    // how likely each letter is. Looked up off the main thread; the word before is read on it.
    var offer by remember { mutableStateOf(HamsKeyboardService.Offer.NONE) }
    var before by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(typed, editor.cursor, editor.field) {
        val opens = service.typedOpensSentence
        val returned = service.typedReturned
        // The word before changes only when a word ends or the cursor goes to another; reading it costs a call to the app.
        if (typed.length <= 1 || returned) before = service.contextWord()
        val previous = before
        val ask = service.emojiAsk(typed, previous)
        offer = withContext(Dispatchers.Default) { service.offer(typed, opens, previous, ask, returned) }
    }
    val view = LocalView.current
    val scope = rememberCoroutineScope()

    var last by remember { mutableStateOf<Dictation?>(null) }
    var canUndo by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf<BoxAction?>(null) }
    // Hams has learned how this person writes, so Mine is offered next to Fix and Polite.
    var hasStyle by remember { mutableStateOf(false) }
    // Which of Fix, Polite and Mine changed the box last: that button now reads Undo.
    var changed by remember(editor.field) { mutableStateOf<BoxAction?>(null) }
    var saved by remember { mutableStateOf<List<Snippet>?>(null) }
    var aiReady by remember { mutableStateOf(false) }
    val account by Hams.account.collectAsState()
    val keyed by service.keyed.collectAsState()
    // The sentence "My way" is offered for, and the AI's version of it once asked for.
    var sentence by remember(editor.field) { mutableStateOf<String?>(null) }
    var preview by remember(editor.field) { mutableStateOf<Preview?>(null) }
    // The ending shown for the sentence being typed, and the sentence the last one was asked for.
    var ending by remember(editor.field) { mutableStateOf<Ending?>(null) }
    var endingAsked by remember(editor.field) { mutableStateOf<String?>(null) }
    var emojiOpen by remember(editor.field) { mutableStateOf(false) }
    var clipboardOpen by remember(editor.field) { mutableStateOf(false) }
    var toolsOpen by remember(editor.field) { mutableStateOf(false) }
    val clips by service.clips.collectAsState()
    val keepsCopies by service.keepsCopies.collectAsState()
    val presses = remember { Presses() }
    var notice by remember { mutableStateOf<String?>(null) }
    // The last dictation failed in speech-to-text and the recording is still here to send again.
    var canRetry by remember { mutableStateOf(false) }
    // Dictation language ("auto" or a code) and the user's languages, for the chip.
    var language by remember { mutableStateOf("auto") }
    var languages by remember { mutableStateOf<List<String>>(emptyList()) }
    // A bigger speech pack would suit the user's languages better, and they haven't dismissed the hint.
    var picker by remember { mutableStateOf(false) }
    var catalog by remember { mutableStateOf<Map<String, Lang>>(emptyMap()) }
    var packTip by remember { mutableStateOf(false) }
    // The pack only writes English but the user speaks other languages: not dismissible for good.
    var needsMultilingual by remember { mutableStateOf(false) }
    val tipPrefs = remember { service.getSharedPreferences("hams_keyboard", android.content.Context.MODE_PRIVATE) }
    var endingsOn by remember { mutableStateOf(tipPrefs.getBoolean("endings", false)) }

    // After each dictation (history is written right after delivery), refresh the strip.
    LaunchedEffect(dataVersion, status.phase, ready) {
        val engine = Hams.engineOrNull ?: return@LaunchedEffect
        io { lastDictation() to canUndo() }.onSuccess { (dictation, undoable) ->
            last = dictation
            canUndo = undoable
        }
        io { hasStyle() }.onSuccess { hasStyle = it }
        io { aiReady() }.onSuccess { aiReady = it }
        io { SettingsDoc.parse(settingsJson()) }.onSuccess {
            language = it.language
            languages = it.languages
            val suggested = engine.recommendedModel()
            val onPhone = it.json.optJSONObject("speech")?.optString("engine").let { e -> e != "cloud" && e != "remote" }
            val need = if (onPhone) PackAdvice.need(it.model, it.languages, suggested) else PackAdvice.Need.NONE
            needsMultilingual = need == PackAdvice.Need.MULTILINGUAL
            packTip = need == PackAdvice.Need.MULTILINGUAL ||
                (need == PackAdvice.Need.BETTER && !tipPrefs.getBoolean("pack_tip_dismissed", false))
        }
        if (catalog.isEmpty()) io { Parse.languages(languagesJson()) }.onSuccess { list -> catalog = list.associateBy { it.code } }
        if (engine.isRecording()) notice = null
    }
    // The "how the mic works" hint after a tap that wasn't a hold goes away by itself.
    LaunchedEffect(notice) {
        if (notice == VoiceHint.TEXT) {
            delay(VoiceHint.VISIBLE_MS)
            if (notice == VoiceHint.TEXT) notice = null
        }
    }
    LaunchedEffect(status) {
        if (status.phase == Phase.ERROR) {
            notice = status.message
            canRetry = status.canRetry
            // With a recording to retry the message stays until the person acts on it.
            if (!status.canRetry) {
                delay(5_000)
                if (notice == status.message) notice = null
            }
        } else if (status.phase == Phase.DONE && status.message != null) {
            // The words came out differently from usual, and the message says why.
            canRetry = false
            notice = status.message
            delay(5_000)
            if (notice == status.message) notice = null
        } else if (canRetry) {
            canRetry = false
            notice = null
        }
    }

    LaunchedEffect(status.phase) { if (status.phase == Phase.RECORDING) changed = null }
    // Messages from the buttons go away by themselves.
    fun say(message: String) {
        notice = message
        scope.launch {
            delay(4_000)
            if (notice == message) notice = null
        }
    }
    fun edited() {
        canUndo = false
        changed = null
    }
    fun onAction(action: BoxAction) {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        val signedIn = Hams.account.value != null
        scope.launch {
            busy = action
            if (changed == action) {
                io { undoRewrite() }
                    .onSuccess { if (!it) say("The text moved, so there's nothing to undo.") }
                    .onFailure { say(it.message ?: "That didn't work.") }
                changed = null
            } else if (!signedIn) {
                say("Sign in to Hams to use this.")
                service.openApp("signin")
            } else if (action == BoxAction.MINE && !io { canWriteMine() }.getOrDefault(true)) {
                // Mine needs no setup, only their yes to Hams cloud, which My style asks for.
                say("Say yes under My style in Hams to use Mine.")
                service.openApp("mystyle")
            } else if (action == BoxAction.MINE || io { aiReady() }.getOrDefault(false)) {
                io { rewriteBox(action) }
                    .onSuccess { if (it) { changed = action; canUndo = false } else say("Nothing to change.") }
                    .onFailure { say(it.message ?: "That didn't work.") }
            } else {
                say("Set up AI in Hams to use this.")
                service.openApp("ai")
            }
            busy = null
        }
    }

    val recording = status.phase == Phase.RECORDING
    val working = status.phase == Phase.TRANSCRIBING || status.phase == Phase.POLISHING || status.phase == Phase.DELIVERING
    val paused by Mic.paused.collectAsState()
    val seconds = elapsedSeconds(status.startedAt, recording)
    val undoable = last.takeIf { canUndo }
    // Letters or mic. Password, number and phone boxes open on letters; elsewhere the last choice holds.
    var typing by remember(editor.field, editor.kind) {
        mutableStateOf(KeyboardMode.startsTyping(editor.kind, tipPrefs.getBoolean("typing", false)))
    }
    var numbers by remember(editor.field, editor.kind) { mutableStateOf(KeyboardMode.startsOnNumbers(editor.kind)) }
    fun setTyping(on: Boolean) {
        typing = on
        if (KeyboardMode.remembers(editor.kind)) tipPrefs.edit().putBoolean("typing", on).apply()
    }
    // Keys picked under "Type in" without touching the speech languages; kept until a dictation language is picked.
    var typeIn by remember { mutableStateOf(tipPrefs.getString("type_language", "").orEmpty()) }
    fun setTypeIn(code: String) {
        typeIn = code
        tipPrefs.edit().putString("type_language", code).apply()
    }
    val typingLanguage = KeyboardMode.typingLanguage(language, languages, typeIn)
    val ownLayout = remember(typingLanguage) { service.layout(Layouts.idFor(typingLanguage)) }
    val ownIsLatin = ownLayout.scripts == listOf("LATIN")
    // A second language script keeps English letters one tap away, and password boxes start there.
    var english by remember(editor.field, typingLanguage, editor.kind) {
        mutableStateOf(!ownIsLatin && KeyboardMode.wantsLatin(editor.kind))
    }
    val englishLayout = remember { service.layout("qwerty") }
    val symbolLayout = remember { service.layout("symbols") }
    val letters = if (english) englishLayout else ownLayout
    // Spelling is fixed for English letters only; other languages' words are offered, never put in.
    val shown = if (english) "en" else typingLanguage
    val beside = KeyboardMode.beside(language, languages, typeIn, shown)
        .filter { service.layout(Layouts.idFor(it)).scripts == letters.scripts }
    SideEffect { service.typingIn(shown, beside) }
    val englishLetters = shown == "en"
    val followed = service.hasWords(shown)
    // The chances reach the keys through a state, so a new guess redraws them and nothing is composed again.
    val guess by rememberUpdatedState(if (englishLetters && editor.suggests && !numbers) offer.odds else null)
    val oddsOf = remember { { if (service.exactTouches) null else guess } }

    // A pause after typing a sentence brings up "My way". Nothing is sent until it is tapped.
    val mayRewrite = typing && !numbers && keyed && aiReady && account != null && !recording &&
        editor.suggests && !editor.private && !editor.hasSelection && KeyboardMode.micShown(editor.kind)
    LaunchedEffect(typed, editor.cursor, editor.field, mayRewrite, endingsOn) {
        sentence = null
        preview = null
        // An ending on screen shortens as they type along, and goes when their words part from it.
        ending?.let { open ->
            val now = if (mayRewrite && endingsOn) service.typedSentence() else null
            if (now != null && Finish.pieces(open.asked, open.text, now).isNotEmpty()) {
                ending = open.copy(now = now)
                return@LaunchedEffect
            }
            ending = null
        }
        if (mayRewrite) {
            delay(MyWay.PAUSE_MS)
            val asked = service.typedSentence()
            sentence = asked
            if (!endingsOn || asked == null || asked == endingAsked || !Finish.worthAsking(asked)) return@LaunchedEffect
            val today = java.time.LocalDate.now().toEpochDay()
            val usedDay = tipPrefs.getLong("endings_day", 0)
            val used = tipPrefs.getInt("endings_used", 0)
            if (!Finish.allowed(today, usedDay, used)) return@LaunchedEffect
            tipPrefs.edit().putLong("endings_day", today).putInt("endings_used", if (usedDay == today) used + 1 else 1).apply()
            // Nobody asked for this by hand, so a failure says nothing.
            val words = io { suggestEnding(asked) }.getOrNull()
            endingAsked = asked
            if (words != null) ending = Ending(asked, words, asked)
        }
    }
    // In the person's own style once Hams knows it; until then only the mistakes are fixed.
    val myWay = if (hasStyle) BoxAction.MINE else BoxAction.FIX

    fun openClipboard() {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        service.openClipboard()
        clipboardOpen = true
    }

    fun openSaved() {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        scope.launch {
            io { Parse.snippets(snippetsJson()) }.onSuccess { saved = it }.onFailure { say(it.message ?: "That didn't work.") }
        }
    }

    fun useTool(tool: Tools.Tool) {
        toolsOpen = false
        val action = tool.action
        if (action != null) {
            // One rewrite at a time, as on the top row.
            if (busy == null) onAction(action)
            return
        }
        when (tool) {
            Tools.Tool.CLIPBOARD -> return openClipboard()
            Tools.Tool.SAVED -> return openSaved()
            else -> view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        }
        when (tool) {
            Tools.Tool.LANGUAGES -> picker = true
            Tools.Tool.EMOJI -> { presses.flush(); emojiOpen = true }
            Tools.Tool.ENDINGS -> {
                endingsOn = !endingsOn
                tipPrefs.edit().putBoolean("endings", endingsOn).apply()
                // Turning it on says what leaves the phone.
                say(if (endingsOn) "When you pause, your sentence goes to the AI to suggest an ending." else "Endings are off.")
            }
            Tools.Tool.SETTINGS -> service.openApp(null)
            else -> Unit
        }
    }

    fun askMyWay() {
        val asked = sentence ?: return
        val action = myWay
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        scope.launch {
            busy = action
            val answer = io { previewRewrite(action, asked) }
            busy = null
            // Typed on while the AI worked: the answer is for words that have moved on.
            if (sentence != asked) return@launch
            answer
                .onSuccess {
                    if (it == null) {
                        sentence = null
                        say("Nothing to change.")
                    } else {
                        preview = Preview(action, asked, it)
                    }
                }
                .onFailure { say(it.message ?: "That didn't work.") }
        }
    }

    fun usePreview() {
        val shownNow = preview ?: return
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        preview = null
        sentence = null
        scope.launch {
            io { applyRewrite(shownNow.action, shownNow.sentence, shownNow.rewritten) }
                .onSuccess { changed = shownNow.action; canUndo = false }
                .onFailure { say(it.message ?: "That didn't work.") }
        }
    }

    // While Hams listens and writes, the keyboard folds into the floating voice bar, so the app
    // behind keeps the screen. `floating` remembers that this dictation began in the bar.
    var floating by remember { mutableStateOf(false) }
    var lingering by remember { mutableStateOf(false) }
    val reduced = rememberReducedMotion()
    val panelOpen = picker || saved != null || emojiOpen || clipboardOpen || toolsOpen
    LaunchedEffect(status.phase, editor.kind, panelOpen) {
        when (status.phase) {
            Phase.RECORDING ->
                if (KeyboardMode.floats(Phase.RECORDING, false, false, editor.kind, panelOpen)) { floating = true; lingering = false }
                else floating = false
            Phase.TRANSCRIBING, Phase.POLISHING, Phase.DELIVERING -> Unit
            Phase.DONE -> if (floating) {
                // "Written" stays a moment, then the keys come back.
                lingering = true
                delay(800)
                lingering = false
                floating = false
            }
            Phase.IDLE, Phase.ERROR -> { floating = false; lingering = false }
        }
    }
    val floats = KeyboardMode.floats(status.phase, floating, lingering, editor.kind, panelOpen)
    // Hams cloud is nearly used up (the numbers kept on this phone; the app looks again after each dictation).
    var cloudNote by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(dataVersion, status.phase == Phase.RECORDING) {
        cloudNote = io {
            if (!usesCloud()) null else CloudUsage.parse(cloudUsageJson(false))?.let { UsageWords.keyboard(it, System.currentTimeMillis() / 1000) }
        }.getOrNull()
    }
    val fold by animateFloatAsState(if (floats) 1f else 0f, tween(if (reduced) 0 else 180, easing = FastOutSlowInEasing), label = "fold")

    // The one deliberate exception to the fixed height: the window keeps its size, but while the bar
    // floats it only claims the bar's own space (see `onComputeInsets`), and its background clears.
    val density = LocalDensity.current
    val lift = with(density) {
        BottomRow.lift(WindowInsets.navigationBars.getBottom(density).toDp().value, WindowInsets.tappableElement.getBottom(density).toDp().value).dp
    }
    Box(
        Modifier.fillMaxWidth().background(c.ground.copy(alpha = 1f - fold))
            .navigationBarsPadding().padding(bottom = lift).height(KEYBOARD_HEIGHT),
    ) {
        Column(Modifier.fillMaxSize().graphicsLayer { alpha = 1f - fold }.padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 8.dp)) {
            Strip(
                modifier = Modifier.fillMaxWidth().height(46.dp),
                typing = typing,
                // A password box has nothing to switch to: Hams doesn't listen there.
                showSwitch = KeyboardMode.micShown(editor.kind),
                onTyping = { setTyping(it) },
                onPickKeyboard = { service.showPicker() },
                canUndo = undoable != null,
                // Hams doesn't listen or send anything from password boxes.
                showActions = KeyboardMode.micShown(editor.kind),
                showRewrites = !editor.private,
                hasStyle = hasStyle,
                busy = busy,
                changed = changed,
                notice = notice,
                canRetry = canRetry,
                onRetry = { Hams.engineOrNull?.retry() },
                recording = recording,
                paused = paused,
                seconds = seconds,
                kind = status.kind,
                clip = clip,
                // A fresh copy comes before guesses at the next word.
                // Straight after a rewrite the buttons stay, so Undo is there to tap.
                choices = if (typing && editor.suggests && followed && changed == null && !(clip != null && typed.isEmpty())) choicesFor(typed, offer) else emptyList(),
                // Not while the row is all emoji because one was asked for.
                myWay = if (sentence != null && offer.asked == 0) if (hasStyle) "✨ My way" else "✨ Fix" else null,
                myWayBusy = busy == myWay,
                onMyWay = ::askMyWay,
                ending = ending?.let { Finish.pieces(it.asked, it.text, it.now) }.orEmpty(),
                onAddEnding = { words ->
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    // Only onto the sentence it was offered for.
                    if (service.typedSentence() == ending?.now) service.addEnding(words) else ending = null
                    edited()
                },
                onDismissEnding = { ending = null },
                preview = preview?.rewritten?.trim(),
                onUsePreview = ::usePreview,
                onDismissPreview = { preview = null; sentence = null },
                betweenWords = typed.isEmpty(),
                onChoice = {
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    if (it.emoji) service.swapForEmoji(it.word, it.asked) else service.pick(it.word)
                    edited()
                },
                onPaste = {
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    service.pasteClip()
                    edited()
                },
                onDismissClip = { service.dismissClip() },
                onTools = {
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    toolsOpen = true
                },
                packTip = packTip,
                packTipEnglishOnly = needsMultilingual,
                onPackTip = { service.openApp("languages") },
                onDismissPackTip = {
                    packTip = false
                    tipPrefs.edit().putBoolean("pack_tip_dismissed", true).apply()
                },
                onUndo = {
                    scope.launch {
                        io { undoLast() }.onSuccess { if (it) canUndo = false }
                    }
                },
                onAction = ::onAction,
            )
            Spacer(Modifier.height(8.dp))
            Box(Modifier.fillMaxWidth().weight(1f)) {
                // Over the letters the recorder grows out of the space bar; the keys stay put behind it.
                val onKeys = recording && typing && !floats
                val grown by animateFloatAsState(if (onKeys) 1f else 0f, tween(180, easing = FastOutSlowInEasing), label = "recorder")
                Column(Modifier.fillMaxSize().graphicsLayer { alpha = 1f - 0.75f * grown }) {
                    if (typing) {
                        LetterPad(
                            presses = presses,
                            layout = if (numbers) symbolLayout else letters,
                            language = if (english) "en" else typingLanguage,
                            symbols = numbers,
                            editor = editor,
                            preview = editor.kind != FieldKind.PASSWORD,
                            // The guess is English; other letters and the number page are left as they are.
                            odds = oddsOf,
                            // Undo is for the last dictation, which is no longer the last thing in the box.
                            onType = { service.key(it, followed, letters.stop); edited() },
                            onBackspace = { presses.flush(); service.backspace(); edited() },
                            onDeleteWord = { service.deleteWord(); edited() },
                            modifier = Modifier.fillMaxWidth().weight(1f),
                        )
                        Spacer(Modifier.height(4.dp))
                        TypingRow(
                            presses = presses,
                            service = service,
                            editor = editor,
                            ready = ready,
                            working = working,
                            numbers = numbers,
                            layout = letters,
                            english = followed,
                            otherScript = if (ownIsLatin) null else if (english) typingLanguage.uppercase() else "EN",
                            onNumbers = { numbers = !numbers },
                            onOtherScript = { english = !english; numbers = false },
                            language = languageLabel(language),
                            onLanguage = { picker = true },
                            onTyped = ::edited,
                            onNotice = ::say,
                            onEmoji = { presses.flush(); emojiOpen = true },
                        )
                    } else {
                        MicPad(
                            modifier = Modifier.fillMaxWidth().weight(1f),
                            editor = editor,
                            ready = ready,
                            phase = status.phase,
                            result = undoable.takeIf { notice == null && !working },
                            onOpenApp = { service.openApp(it) },
                            onNotice = { notice = it },
                        )
                        Spacer(Modifier.height(8.dp))
                        KeyRow(
                            service = service,
                            editor = editor,
                            language = languageLabel(language),
                            onLanguage = { picker = true },
                            onLongLanguage = { picker = true },
                            onTyped = ::edited,
                        )
                    }
                }
                val recorder: @Composable (Modifier, Boolean) -> Unit = { modifier, compact ->
                    VoicePanel(
                        modifier = modifier,
                        compact = compact,
                        kind = status.kind,
                        partial = partial,
                        liveWords = status.preview || status.kind == DictationKind.COMMAND,
                        level = level,
                        paused = paused,
                        locked = status.locked,
                        onNotice = { notice = it },
                    )
                }
                if (typing) {
                    if (onKeys || grown > 0f) RecorderCard(grown, blocks = onKeys) { recorder(Modifier.fillMaxSize(), true) }
                } else if (recording && !floats) {
                    recorder(Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }, false)
                }
            }
        }
        AnimatedVisibility(
            visible = floats,
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = fadeIn(tween(if (reduced) 0 else 160)),
            exit = ExitTransition.None,
        ) {
            VoiceBar(
                service = service,
                phase = status.phase,
                kind = status.kind,
                locked = status.locked,
                paused = paused,
                partial = partial,
                liveWords = status.preview || status.kind == DictationKind.COMMAND,
                // A private box types words in but keeps them off the screen.
                showWords = !editor.private,
                level = level,
                seconds = seconds,
                copied = Hams.lastDelivery == Delivery.COPIED,
                note = cloudNote,
                onNotice = { notice = it },
            )
        }
        if (toolsOpen) {
            ToolsPanel(
                groups = Tools.groups(KeyboardMode.micShown(editor.kind), !editor.private, hasStyle),
                changed = changed,
                endings = endingsOn,
                onPick = ::useTool,
                onClose = { toolsOpen = false },
            )
        }
        if (picker) {
            LanguagePanel(
                current = language,
                codes = languages,
                catalog = catalog,
                typeIn = typeIn,
                onPick = { code ->
                    picker = false
                    language = code
                    // Picking what to dictate in puts the keys back with it.
                    setTypeIn("")
                    scope.launch { io { setLanguage(code) }.onFailure { notice = it.message } }
                },
                onType = { code ->
                    picker = false
                    setTypeIn(code)
                },
                onAdd = { picker = false; service.openApp("languages") },
                onClose = { picker = false },
            )
        }
        saved?.let { snippets ->
            SavedPanel(
                snippets = snippets,
                onPick = { snippet ->
                    saved = null
                    service.type(snippet.expansion)
                    edited()
                },
                onAdd = { saved = null; service.openApp("words") },
                onClose = { saved = null },
            )
        }
        if (clipboardOpen) {
            ClipboardPanel(
                clips = clips,
                keeps = keepsCopies,
                onPaste = { clipboardOpen = false; service.pasteKept(it); edited() },
                onPin = { clip -> service.pinClip(clip.text, !clip.pinned) },
                onRemove = { service.removeClip(it) },
                onClear = { service.clearClips() },
                onKeep = { service.setKeepsCopies(it) },
                onClose = { clipboardOpen = false },
            )
        }
        if (emojiOpen) {
            EmojiPanel(
                recent = { service.recentEmoji() },
                onPick = { service.typeEmoji(it); edited() },
                onBackspace = { service.backspace(); edited() },
                onDeleteWord = { service.deleteWord(); edited() },
                onClose = { emojiOpen = false },
            )
        }
    }
}

// ---- the strip above the pad ------------------------------------------------------------

@Composable
private fun Strip(
    modifier: Modifier,
    typing: Boolean,
    showSwitch: Boolean,
    onTyping: (Boolean) -> Unit,
    onPickKeyboard: () -> Unit,
    canUndo: Boolean,
    showActions: Boolean,
    showRewrites: Boolean,
    hasStyle: Boolean,
    busy: BoxAction?,
    changed: BoxAction?,
    notice: String?,
    canRetry: Boolean,
    onRetry: () -> Unit,
    recording: Boolean,
    paused: Boolean,
    seconds: Long,
    kind: DictationKind,
    clip: ClipOffer?,
    /** The words offered for the one being typed; they take the buttons' place meanwhile. */
    choices: List<Choice>,
    /** The label of the button for the sentence just typed, or null. */
    myWay: String?,
    myWayBusy: Boolean,
    onMyWay: () -> Unit,
    /** The words that might end that sentence, shown before anything is added. */
    ending: List<Finish.Piece>,
    onAddEnding: (String) -> Unit,
    onDismissEnding: () -> Unit,
    /** The AI's version of that sentence, shown before anything is replaced. */
    preview: String?,
    onUsePreview: () -> Unit,
    onDismissPreview: () -> Unit,
    /** No word is under way, so the Tools button keeps its place beside the choices. */
    betweenWords: Boolean,
    onChoice: (Choice) -> Unit,
    onPaste: () -> Unit,
    onDismissClip: () -> Unit,
    onTools: () -> Unit,
    packTip: Boolean,
    packTipEnglishOnly: Boolean,
    onPackTip: () -> Unit,
    onDismissPackTip: () -> Unit,
    onUndo: () -> Unit,
    onAction: (BoxAction) -> Unit,
) {
    val c = Tokens.colors
    Row(modifier.padding(horizontal = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        // Always in the same place, so the mic is one tap away from the letters.
        if (showSwitch && !recording && preview == null) {
            ModeSwitch(typing, onTyping, onPickKeyboard)
            Spacer(Modifier.width(8.dp))
        }
        when {
            recording -> Listening(kind, paused, seconds, Modifier.fillMaxSize().padding(horizontal = 4.dp))
            notice != null -> Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxSize().padding(horizontal = 4.dp)) {
                Box(Modifier.size(8.dp).clip(RoundedCornerShape(50)).background(c.live))
                Spacer(Modifier.width(8.dp))
                Text(notice, style = HamsType.small, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (canRetry) {
                    Spacer(Modifier.width(8.dp))
                    StripChip("Try again", onClick = onRetry)
                }
            }
            preview != null -> PreviewCard(preview, onUsePreview, onDismissPreview, Modifier.weight(1f))
            ending.isNotEmpty() -> EndingCard(ending, onAddEnding, onDismissEnding, Modifier.weight(1f))
            choices.isNotEmpty() -> {
                // The button takes a word's room.
                ChoiceRow(if (myWay != null) fewer(choices) else choices, onChoice, Modifier.weight(1f))
                if (myWay != null) {
                    Spacer(Modifier.width(6.dp))
                    ActionChip(myWay, undo = false, working = myWayBusy, enabled = busy == null, main = true, onClick = onMyWay)
                } else if (betweenWords) {
                    Spacer(Modifier.width(6.dp))
                    ToolsButton(onTools)
                }
            }
            else -> {
                Row(
                    Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // What you just copied comes first, like a suggestion on a typing keyboard.
                    if (clip != null) {
                        PasteChip(if (clip.masked) ClipSuggestions.DOTS else ClipSuggestions.preview(clip.text), onPaste, onDismissClip)
                    }
                    when {
                        packTip -> PackTip(packTipEnglishOnly, onPackTip, onDismissPackTip)
                        showActions -> {
                            // Beside the old Fix, which changes the whole box, this one says what it changes.
                            if (myWay != null) ActionChip(if (myWay == "✨ Fix") "✨ Fix sentence" else myWay, undo = false, working = myWayBusy, enabled = busy == null, main = true, onClick = onMyWay)
                            if (canUndo) UndoDictation(onUndo)
                            if (showRewrites) {
                                ActionChip("Fix", changed == BoxAction.FIX, busy == BoxAction.FIX, busy == null, main = myWay == null) { onAction(BoxAction.FIX) }
                                val second = Tools.beside(hasStyle, changed)
                                val label = if (second == BoxAction.MINE) "Mine" else "Polite"
                                ActionChip(label, changed == second, busy == second, busy == null) { onAction(second) }
                            }
                        }
                    }
                }
                Spacer(Modifier.width(8.dp))
                // The rest is behind one button that is always in this place.
                ToolsButton(onTools)
            }
        }
    }
}

/** The AI's version of a typed sentence, waiting to be tapped. */
private data class Preview(val action: BoxAction, val sentence: String, val rewritten: String)

/**
 * A word offered above the keys. [fix] marks the one Space would put in by itself, [emoji] one
 * that takes its word's place, or the place of the [asked] characters of "… emoji".
 */
private data class Choice(val word: String, val fix: Boolean, val emoji: Boolean = false, val asked: Int = 0)

/** Two places: the first word, or what was typed and its fix, with an emoji if there is one. */
private fun fewer(choices: List<Choice>): List<Choice> {
    val emoji = choices.firstOrNull { it.emoji }
    return if (emoji == null) choices.take(2) else choices.filterNot { it.emoji }.take(1) + emoji
}

/** An ending on offer: what was in the box when it was asked for, the words, and the box now. */
private data class Ending(val asked: String, val text: String, val now: String)

/** How the sentence might end. Tapping a word adds everything up to it, so the last adds it all. */
@Composable
private fun EndingCard(pieces: List<Finish.Piece>, onAdd: (String) -> Unit, onDismiss: () -> Unit, modifier: Modifier) {
    val c = Tokens.colors
    Row(modifier.fillMaxHeight(), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .clip(RoundedCornerShape(12.dp))
                .background(c.active)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("…", style = HamsType.body, color = c.muted)
            pieces.forEach { piece ->
                Box(
                    Modifier
                        .fillMaxHeight()
                        .clickable(onClickLabel = "Add up to here") { onAdd(piece.insert) }
                        .padding(horizontal = 3.dp),
                    contentAlignment = Alignment.Center,
                ) { Text(piece.label, style = HamsType.body, color = c.text, maxLines = 1) }
            }
        }
        Spacer(Modifier.width(6.dp))
        Box(
            Modifier
                .size(36.dp)
                .clip(CircleShape)
                .semantics { contentDescription = "Hide the suggestion" }
                .clickable(onClick = onDismiss),
            contentAlignment = Alignment.Center,
        ) { Text("✕", style = HamsType.body, color = c.text) }
    }
}

/** A sentence as the AI would write it: tap it to use it. A long one scrolls. */
@Composable
private fun PreviewCard(text: String, onUse: () -> Unit, onDismiss: () -> Unit, modifier: Modifier) {
    val c = Tokens.colors
    Row(modifier.fillMaxHeight(), verticalAlignment = Alignment.CenterVertically) {
        Column(
            Modifier
                .weight(1f)
                .fillMaxHeight()
                .clip(RoundedCornerShape(12.dp))
                .background(c.active)
                .clickable(onClickLabel = "Replace your sentence", onClick = onUse)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 10.dp, vertical = 2.dp),
            verticalArrangement = Arrangement.Center,
        ) {
            Text("✨ $text", style = HamsType.small, color = c.text)
        }
        Spacer(Modifier.width(6.dp))
        Box(
            Modifier
                .size(36.dp)
                .clip(CircleShape)
                .semantics { contentDescription = "Keep your own words" }
                .clickable(onClick = onDismiss),
            contentAlignment = Alignment.Center,
        ) { Text("✕", style = HamsType.body, color = c.text) }
    }
}

/** What was typed, then what Space would make of it, then ways to finish it; between words, what may come next. */
private fun choicesFor(typed: String, offer: HamsKeyboardService.Offer): List<Choice> {
    val emoji = offer.emoji.map { Choice(it, fix = false, emoji = true, asked = offer.asked) }
    // Asked for an emoji: the whole row is emoji.
    if (offer.asked > 0) return emoji
    val words = if (typed.isEmpty()) {
        offer.next.map { Choice(it, false) }
    } else {
        (listOf(Choice(typed, false)) + listOfNotNull(offer.fix?.let { Choice(it, true) }) + offer.endings.map { Choice(it, false) })
            .distinctBy { it.word }
    }
    // Emoji for the word take the last place, a little narrower each.
    return if (emoji.isEmpty()) words.take(3) else words.take(2) + emoji
}

/** Words or emoji to tap, the way a typing keyboard offers them. */
@Composable
private fun ChoiceRow(choices: List<Choice>, onChoice: (Choice) -> Unit, modifier: Modifier) {
    val c = Tokens.colors
    val mixed = choices.any { !it.emoji }
    Row(modifier.fillMaxHeight(), verticalAlignment = Alignment.CenterVertically) {
        choices.forEachIndexed { index, choice ->
            if (index > 0) Box(Modifier.width(1.dp).height(20.dp).background(c.border))
            val narrow = choice.emoji && mixed
            Box(
                Modifier
                    .weight(if (narrow) 0.45f else 1f)
                    .height(36.dp)
                    .padding(horizontal = if (narrow) 1.dp else 3.dp)
                    .clip(RoundedCornerShape(50))
                    .background(if (choice.fix) c.active else Color.Transparent)
                    .clickable { onChoice(choice) }
                    .padding(horizontal = if (choice.emoji) 0.dp else 6.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(choice.word, style = HamsType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Opens everything that isn't on the top row. */
@Composable
private fun ToolsButton(onClick: () -> Unit) {
    val c = Tokens.colors
    Box(
        Modifier
            .size(36.dp)
            .clip(CircleShape)
            .background(c.active)
            .semantics { contentDescription = "Tools" }
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { HamsIcon(R.drawable.ic_tools, tint = c.text, size = 18.dp) }
}

/** Fix, Polite, Mine or ✨. After it has changed the box it offers to undo that. */
@Composable
private fun ActionChip(label: String, undo: Boolean, working: Boolean, enabled: Boolean, main: Boolean = false, onClick: () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(50)
    val ink = when {
        undo -> c.voice
        main -> c.primaryInk
        else -> c.text
    }
    Box(
        Modifier
            .height(36.dp)
            .clip(shape)
            .background(if (undo) c.voiceSoft else if (main) c.primary else c.surface)
            .border(1.dp, if (undo) c.voice else if (main) c.primary else c.border, shape)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp),
        contentAlignment = Alignment.Center,
    ) {
        // The label keeps its place while the AI works, so the row doesn't jump.
        Text(if (undo) "Undo" else label, style = HamsType.label, color = if (working) Color.Transparent else ink, maxLines = 1)
        if (working) CircularProgressIndicator(color = ink, strokeWidth = 2.dp, modifier = Modifier.size(16.dp))
    }
}

/** Take back the last dictation. */
@Composable
private fun UndoDictation(onUndo: () -> Unit) {
    val c = Tokens.colors
    Box(
        Modifier
            .size(36.dp)
            .clip(CircleShape)
            .background(c.surface)
            .border(1.dp, c.border, CircleShape)
            .semantics { contentDescription = "Undo the last dictation" }
            .clickable(onClick = onUndo),
        contentAlignment = Alignment.Center,
    ) { HamsIcon(R.drawable.ic_undo, tint = c.text, size = 16.dp) }
}

/** Snippets over the whole keyboard: tap one to put it in the box. */
@Composable
private fun SavedPanel(snippets: List<Snippet>, onPick: (Snippet) -> Unit, onAdd: () -> Unit, onClose: () -> Unit) {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(40.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Saved", style = HamsType.section, color = c.text, modifier = Modifier.weight(1f))
            Box(
                Modifier.size(40.dp).clip(CircleShape).clickable(onClick = onClose).semantics { contentDescription = "Close" },
                contentAlignment = Alignment.Center,
            ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 18.dp) }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            snippets.forEach { LanguageRow(it.trigger, it.expansion, false) { onPick(it) } }
            LanguageRow(
                if (snippets.isEmpty()) "Nothing saved yet" else "Add or change",
                if (snippets.isEmpty()) "Add your address, email or a usual reply as a snippet" else "Opens snippets in Hams",
                false,
                onClick = onAdd,
            )
        }
    }
}

/** Voice or letters. The mic keeps its coral even when the letters are showing, to invite a try. */
@Composable
private fun ModeSwitch(typing: Boolean, onTyping: (Boolean) -> Unit, onPickKeyboard: () -> Unit) {
    val c = Tokens.colors
    val view = LocalView.current
    val pick by rememberUpdatedState(onPickKeyboard)
    val change by rememberUpdatedState(onTyping)
    Row(
        Modifier.clip(CircleShape).background(c.surface).border(1.dp, c.border, CircleShape).padding(3.dp),
    ) {
        listOf(false, true).forEach { keys ->
            val on = typing == keys
            Box(
                Modifier
                    .width(44.dp)
                    .height(32.dp)
                    .clip(CircleShape)
                    .background(if (!on) Color.Transparent else if (keys) c.active else c.voice)
                    .semantics {
                        contentDescription = if (keys) "Letter keys" else "Voice typing"
                        selected = on
                        onClick { change(keys); true }
                    }
                    .pointerInput(keys) {
                        detectTapGestures(
                            onTap = {
                                view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                                change(keys)
                            },
                            onLongPress = {
                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                pick()
                            },
                        )
                    },
                contentAlignment = Alignment.Center,
            ) {
                HamsIcon(
                    if (keys) R.drawable.ic_keyboard else R.drawable.ic_mic,
                    tint = if (keys) { if (on) c.text else c.muted } else { if (on) c.voiceInk else c.voice },
                    size = 19.dp,
                )
            }
        }
    }
}

/** While recording, the strip shows REC (or EDIT, or PAUSED) and the time. The words come in the voice panel. */
@Composable
private fun Listening(kind: DictationKind, paused: Boolean, seconds: Long, modifier: Modifier) {
    val c = Tokens.colors
    val pulse = rememberInfiniteTransition(label = "dot")
    val blink by pulse.animateFloat(0.35f, 1f, infiniteRepeatable(tween(600), RepeatMode.Reverse), label = "alpha")
    Row(modifier, verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(10.dp).clip(CircleShape).background(if (paused) c.faint else c.live.copy(alpha = blink)))
        Spacer(Modifier.width(10.dp))
        Text(
            when {
                paused -> "PAUSED"
                kind == DictationKind.COMMAND -> "EDIT"
                else -> "REC"
            },
            style = HamsType.label.copy(letterSpacing = 1.2.sp), color = c.text,
        )
        Spacer(Modifier.weight(1f))
        Text(
            "%d:%02d".format(seconds / 60, seconds % 60),
            style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 18.sp, fontWeight = FontWeight.Medium),
            color = c.text,
        )
    }
}

/** Whole seconds recorded since `startedAt` while `active`, not counting time spent paused. */
@Composable
private fun elapsedSeconds(startedAt: Long, active: Boolean): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(startedAt, active) {
        while (isActive && active) {
            now = System.currentTimeMillis()
            delay(250)
        }
    }
    if (!active || startedAt <= 0) return 0
    val paused = Mic.pausedTotalMs + if (Mic.pausedSince > 0) now - Mic.pausedSince else 0
    return ((now - startedAt - paused) / 1000).coerceAtLeast(0)
}

@Composable
private fun StripChip(text: String, icon: Int? = null, enabled: Boolean = true, onClick: () -> Unit) {
    val c = Tokens.colors
    Row(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(c.surface)
            .border(1.dp, c.border, RoundedCornerShape(50))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            HamsIcon(icon, tint = if (enabled) c.text else c.faint, size = 15.dp)
            Spacer(Modifier.width(5.dp))
        }
        Text(text, style = HamsType.label, color = if (enabled) c.text else c.faint)
    }
}

/**
 * "Paste" with a preview of what was just copied: one tap types it, so nobody has to
 * long-press the field and find Paste in the menu. The small ✕ waves it away.
 */
@Composable
private fun PasteChip(preview: String, onPaste: () -> Unit, onDismiss: () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(50)
    Row(
        Modifier
            .clip(shape)
            .background(c.dataSoft)
            .border(1.dp, c.border, shape),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .clickable(onClick = onPaste)
                .semantics { contentDescription = "Paste what you copied: $preview" }
                .padding(start = 12.dp, end = 6.dp, top = 7.dp, bottom = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            HamsIcon(R.drawable.ic_paste, tint = c.text, size = 15.dp)
            Spacer(Modifier.width(6.dp))
            Text(preview, style = HamsType.label, color = c.text, maxLines = 1)
        }
        Box(
            Modifier
                .clickable(onClick = onDismiss)
                .semantics { contentDescription = "Dismiss the paste suggestion" }
                .padding(start = 4.dp, end = 10.dp, top = 7.dp, bottom = 7.dp),
            contentAlignment = Alignment.Center,
        ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 13.dp) }
    }
}

/** The dictation language on a key. */
private fun languageLabel(language: String) = if (language == "auto" || language.isEmpty()) "AUTO" else language.uppercase()

/** Every language the user has, over the whole keyboard: tap one to dictate in it. */
@Composable
private fun LanguagePanel(
    current: String,
    codes: List<String>,
    catalog: Map<String, Lang>,
    typeIn: String,
    onPick: (String) -> Unit,
    onType: (String) -> Unit,
    onAdd: () -> Unit,
    onClose: () -> Unit,
) {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(40.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Dictate in", style = HamsType.section, color = c.text, modifier = Modifier.weight(1f))
            Box(
                Modifier.size(40.dp).clip(CircleShape).clickable(onClick = onClose).semantics { contentDescription = "Close" },
                contentAlignment = Alignment.Center,
            ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 18.dp) }
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState())) {
            LanguageRow("Auto", "Detect among your languages", current == "auto" || current !in codes) { onPick("auto") }
            codes.forEach { code ->
                val lang = catalog[code]
                LanguageRow(lang?.title ?: code.uppercase(), lang?.subtitle, current == code) { onPick(code) }
            }
            LanguageRow("Add a language", "Choose from every language Whisper knows", false, onClick = onAdd)
            // Keys for any language, whatever is dictated: this changes the letters and nothing else.
            Text("Type in", style = HamsType.section, color = c.text, modifier = Modifier.padding(top = 14.dp, bottom = 2.dp, start = 8.dp))
            Text("Changes the keys only. Dictation stays as it is.", style = HamsType.small, color = c.muted, modifier = Modifier.padding(start = 8.dp, bottom = 4.dp))
            LanguageRow("Same as dictation", "The keys follow the language above", typeIn.isEmpty()) { onType("") }
            // Your languages first, then the rest by name. Chinese, Japanese and Korean need a conversion engine, so they have no keys.
            val typable = catalog.values.filter { it.code !in Layouts.NO_KEYS }
            val mine = codes.mapNotNull { code -> typable.firstOrNull { it.code == code } }
            (mine + typable.filter { it !in mine }.sortedBy { it.name }).forEach { lang ->
                LanguageRow(lang.title, lang.subtitle, typeIn == lang.code) { onType(lang.code) }
            }
        }
    }
}

@Composable
private fun LanguageRow(title: String, subtitle: String?, selected: Boolean, onClick: () -> Unit) {
    val c = Tokens.colors
    Row(
        Modifier.fillMaxWidth().height(48.dp).clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = HamsType.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (subtitle != null) Text(subtitle, style = HamsType.small, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (selected) HamsIcon(R.drawable.ic_check, tint = c.data, size = 18.dp)
    }
}

/** A one-time hint that a bigger speech pack suits the user's languages. The ✕ hides it for good. */
@Composable
private fun PackTip(englishOnly: Boolean, onOpen: () -> Unit, onDismiss: () -> Unit) {
    val c = Tokens.colors
    Row(
        Modifier.clip(RoundedCornerShape(50)).background(c.surface).border(1.dp, c.border, RoundedCornerShape(50)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            if (englishOnly) "This pack only writes English. Get one for your languages" else "Wrong language? Get the better pack",
            style = HamsType.label, color = c.text,
            modifier = Modifier.clickable(onClick = onOpen).padding(start = 12.dp, top = 7.dp, bottom = 7.dp, end = 6.dp),
        )
        // An English-only pack can't serve the languages, so that hint stays until it is fixed.
        if (!englishOnly) Box(
            Modifier.clickable(onClick = onDismiss).semantics { contentDescription = "Dismiss" }.padding(horizontal = 8.dp, vertical = 7.dp),
        ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 13.dp) } else Spacer(Modifier.width(8.dp))
    }
}

// ---- the mic pad ----------------------------------------------------------------------

/**
 * Where you hold to talk. Ready, it is a big pad with a mic. Right after a dictation
 * it becomes what was written (with the changed words marked and what was heard under
 * it) above a wide "keep talking" bar. The touch surface is the pad, or the bar, and
 * it stays where it is while the voice panel opens over it, so the hold carries on.
 */
@Composable
private fun MicPad(
    modifier: Modifier,
    editor: HamsKeyboardService.Editor,
    ready: Boolean,
    phase: Phase,
    result: Dictation?,
    onOpenApp: (String?) -> Unit,
    onNotice: (String) -> Unit,
) {
    val c = Tokens.colors
    val view = LocalView.current
    val engine = Hams.engineOrNull
    val signedIn = Hams.account.collectAsState().value != null
    val recording = phase == Phase.RECORDING
    val working = phase == Phase.TRANSCRIBING || phase == Phase.POLISHING || phase == Phase.DELIVERING
    val pad = if (editor.hasSelection) Pad.COMMAND else Pad.DICTATE

    val blocker = micBlocker(editor, ready, engine != null, signedIn)

    val density = LocalDensity.current
    val cancelDistance = with(density) { 96.dp.toPx() }
    val lockDistance = with(density) { 72.dp.toPx() }

    // The hold gesture: press, hold until every finger is up, sliding sideways cancels.
    val hold: Modifier = if (blocker != null) {
        Modifier.clickable {
            when (val target = blocker.second) {
                "-" -> Unit
                else -> onOpenApp(target)
            }
        }
    } else {
        Modifier.pointerInput(pad) {
            awaitEachGesture {
                val end = if (engine == null) VoiceEnd.Tap else voiceGesture(engine, pad, view, lockDistance, cancelDistance, null)
                // Not a hold: say how the mic works instead of flashing the recorder.
                if (end == VoiceEnd.Tap) onNotice(VoiceHint.TEXT)
            }
        }
    }

    if (result != null && pad == Pad.DICTATE) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ResultCard(result, Modifier.weight(1f).fillMaxWidth())
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(54.dp)
                    .clip(CircleShape)
                    .background(if (blocker != null) c.control else c.voice)
                    .semantics { contentDescription = if (recording) "Recording. Release to insert." else "Hold to keep talking" }
                    .then(hold),
                contentAlignment = Alignment.Center,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    HamsIcon(R.drawable.ic_mic, tint = if (blocker != null) c.muted else c.voiceInk, size = 24.dp)
                    Text(
                        blocker?.first ?: "Hold to keep talking",
                        style = HamsType.bodyStrong.copy(fontSize = 16.sp),
                        color = if (blocker != null) c.muted else c.voiceInk,
                        maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        return
    }

    val shape = RoundedCornerShape(24.dp)
    Box(
        modifier
            .clip(shape)
            .background(c.surface)
            .border(1.dp, c.border, shape)
            .semantics { contentDescription = if (recording) "Recording. Release to insert." else "Hold to talk" }
            .then(hold),
    ) {
        Row(Modifier.fillMaxSize().padding(start = 18.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (blocker != null) {
                    Text(blocker.first, style = HamsType.body, color = c.muted, maxLines = 3, overflow = TextOverflow.Ellipsis)
                } else {
                    Text(
                        when {
                            working -> when (phase) {
                                Phase.POLISHING -> "Polishing…"
                                Phase.DELIVERING -> "Writing…"
                                else -> "Transcribing…"
                            }
                            pad == Pad.COMMAND -> "Say how to change it"
                            else -> "Hold to talk"
                        },
                        style = HamsType.heading.copy(fontSize = 22.sp), color = c.text, maxLines = 1,
                    )
                    if (!working) {
                        Text(
                            if (pad == Pad.COMMAND) "\"friendlier\", \"in Malayalam\"" else "Slide up to lock it hands-free. Slide aside to cancel.",
                            style = HamsType.small, color = c.muted, maxLines = 3, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
            Spacer(Modifier.width(8.dp))
            MicOrb(working = working, enabled = blocker == null, edit = pad == Pad.COMMAND)
        }
    }
}

/** Setup problems the keyboard can't fix itself: what to say, and where in the app to go ("-": nowhere). */
private fun micBlocker(editor: HamsKeyboardService.Editor, ready: Boolean, started: Boolean, signedIn: Boolean): Pair<String, String?>? = when {
    !ready -> "Starting…" to "-"
    !started -> "Hams couldn't start. Open the app to see why." to null
    !signedIn -> "Tap to sign in to Hams." to "signin"
    editor.kind == FieldKind.PASSWORD -> "Hams is off in password fields." to "-"
    !editor.micAllowed -> "Tap to allow the microphone in Hams." to "permission"
    !editor.speechReady -> "Tap to set up speech in Hams." to "model"
    else -> null
}

/** The big mic: emerald when ready (ink when editing a selection), a spinner while working, flat when it can't be used. */
@Composable
private fun MicOrb(working: Boolean, enabled: Boolean, edit: Boolean) {
    val c = Tokens.colors
    val body = when {
        !enabled -> c.control
        working -> c.active
        edit -> c.text
        else -> c.voice
    }
    val ink = when {
        !enabled -> c.muted
        working -> c.data
        edit -> c.ground
        else -> c.voiceInk
    }
    Box(Modifier.size(110.dp), contentAlignment = Alignment.Center) {
        if (enabled && !working) Box(Modifier.size(110.dp).clip(CircleShape).background(body.copy(alpha = 0.28f)))
        Box(Modifier.size(92.dp).clip(CircleShape).background(body), contentAlignment = Alignment.Center) {
            if (working) {
                CircularProgressIndicator(color = ink, strokeWidth = 3.dp, modifier = Modifier.size(34.dp))
            } else {
                HamsIcon(R.drawable.ic_mic, tint = ink, size = 38.dp)
            }
        }
    }
}

/** What was written, with the words Hams changed marked and what was heard under it. */
@Composable
private fun ResultCard(result: Dictation, modifier: Modifier) {
    val c = Tokens.colors
    val diff = remember(result.raw, result.text) { diffOf(result.raw, result.text) }
    val changed = result.raw.isNotBlank() && (diff.dropped > 0 || diff.added > 0)
    val shape = RoundedCornerShape(22.dp)
    Column(
        modifier.clip(shape).background(c.surface).border(1.dp, c.border, shape).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            HamsIcon(R.drawable.ic_check, tint = c.data, size = 12.dp)
            Spacer(Modifier.width(6.dp))
            Text("WRITTEN", style = HamsType.small.copy(fontSize = 11.sp, fontWeight = FontWeight.Bold, letterSpacing = 1.sp), color = c.data)
        }
        Spacer(Modifier.height(4.dp))
        Text(
            runs(diff.written, c),
            style = HamsType.written.copy(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium), color = c.text,
            maxLines = if (changed) 2 else 3, overflow = TextOverflow.Ellipsis,
        )
        if (changed) {
            Spacer(Modifier.height(4.dp))
            Text(
                buildAnnotatedString {
                    append("Heard: ")
                    append(runs(diff.heard, c))
                },
                style = HamsType.small.copy(fontSize = 12.sp, lineHeight = 16.sp), color = c.muted,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

// ---- the voice panel (while recording) ---------------------------------------------------

/**
 * Over the pad and the key row while recording: the words as they come, the level
 * bars, and the controls. It swallows touches so nothing underneath is pressed; the
 * hold that started the recording is already tracked by the pad below it.
 */
/**
 * The space bar, grown into the recorder. The finger that is holding it stays where it was,
 * so the words are at the top of the card, clear of the thumb.
 */
@Composable
private fun RecorderCard(grown: Float, blocks: Boolean, content: @Composable () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(26.dp)
    BoxWithConstraints(
        // While recording, the faded keys around the card must not type.
        Modifier.fillMaxSize().then(if (blocks) Modifier.pointerInput(Unit) { detectTapGestures { } } else Modifier),
        contentAlignment = Alignment.BottomStart,
    ) {
        val width = maxWidth
        Box(
            Modifier
                .padding(start = width * (SPACE_LEFT * (1f - grown)), end = width * (SPACE_RIGHT * (1f - grown)))
                .fillMaxWidth()
                .height(lerp(48.dp, RECORDER_HEIGHT, grown))
                .clip(shape)
                .background(c.surface)
                .border(1.dp, c.border, shape),
            contentAlignment = Alignment.Center,
        ) {
            // Laid out at full size from the start, so nothing reflows while it grows.
            Box(Modifier.requiredWidth(width).requiredHeight(RECORDER_HEIGHT).graphicsLayer { alpha = grown }) { content() }
        }
    }
}

/** [compact] is the card over the letters; otherwise it fills the mic pad. */
@Composable
private fun VoicePanel(
    modifier: Modifier,
    compact: Boolean,
    kind: DictationKind,
    partial: String,
    liveWords: Boolean,
    level: Float,
    paused: Boolean,
    locked: Boolean,
    onNotice: (String) -> Unit,
) {
    val c = Tokens.colors
    val view = LocalView.current
    val engine = Hams.engineOrNull
    val wordSize = if (compact) 17.sp else 21.sp
    val wordLine = if (compact) 23.sp else 28.sp
    val controls = if (compact) 46.dp else 52.dp
    Column(
        modifier.padding(horizontal = if (compact) 14.dp else 6.dp, vertical = if (compact) 8.dp else 0.dp),
        verticalArrangement = Arrangement.spacedBy(if (compact) 5.dp else 10.dp),
    ) {
        Box(Modifier.fillMaxWidth().height(if (compact) 46.dp else 68.dp)) {
            if (partial.isBlank()) {
                Text(
                    when {
                        kind == DictationKind.COMMAND -> "Say what to change…"
                        liveWords -> "Say something…"
                        else -> "Listening… Each sentence shows once you pause."
                    },
                    style = HamsType.written.copy(fontSize = if (liveWords) wordSize else 16.sp, lineHeight = if (liveWords) wordLine else 22.sp), color = c.faint,
                )
            } else {
                Text(
                    liveTail(partial),
                    style = HamsType.written.copy(fontSize = wordSize, lineHeight = wordLine, fontWeight = FontWeight.Medium), color = c.text,
                    maxLines = 2, overflow = TextOverflow.Clip,
                )
            }
        }
        LevelBars(level, live = !paused, color = c.voice, modifier = Modifier.fillMaxWidth().height(if (compact) 30.dp else 54.dp))
        Row(Modifier.fillMaxWidth().height(if (compact) 16.dp else 18.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(if (locked) "Hands-free is on" else "Slide up to lock · slide left to cancel", style = HamsType.small.copy(fontSize = 12.sp), color = c.muted, modifier = Modifier.weight(1f))
            if (locked) Text("Pause keeps what you said", style = HamsType.small.copy(fontSize = 12.sp), color = c.muted)
        }
        Row(Modifier.fillMaxWidth().height(controls), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(R.drawable.ic_close, "Cancel recording", filled = false, size = controls) {
                view.performHapticFeedback(HapticFeedbackConstants.REJECT)
                engine?.cancel()
            }
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(CircleShape)
                    .background(c.primary)
                    .then(
                        if (locked) {
                            Modifier
                                .semantics { contentDescription = "Stop listening and insert" }
                                .clickable {
                                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_RELEASE)
                                    engine?.stop()
                                }
                        } else {
                            Modifier
                        },
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (locked) "Stop and write" else if (kind == DictationKind.COMMAND) "Release to change it" else "Release to write",
                    style = HamsType.bodyStrong.copy(fontSize = 16.sp), color = c.primaryInk,
                )
            }
            if (locked) {
                RoundButton(
                    if (paused) R.drawable.ic_mic else null,
                    if (paused) "Resume recording" else "Pause recording", filled = false, size = controls,
                ) {
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    if (paused) {
                        if (!Mic.resume()) onNotice("Couldn't reopen the microphone. Another app may be using it.")
                    } else {
                        Mic.pause()
                    }
                }
            }
        }
    }
}

/** A round action on the recorder. A null `icon` draws the pause glyph (two bars). */
@Composable
internal fun RoundButton(icon: Int?, description: String, filled: Boolean, size: Dp = 52.dp, onClick: () -> Unit) {
    val c = Tokens.colors
    Box(
        Modifier
            .size(size)
            .clip(CircleShape)
            .background(if (filled) c.primary else c.active)
            .semantics { contentDescription = description }
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (icon != null) {
            HamsIcon(icon, tint = if (filled) c.primaryInk else c.text, size = 22.dp)
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                repeat(2) { Box(Modifier.width(4.dp).height(16.dp).clip(RoundedCornerShape(2.dp)).background(c.text)) }
            }
        }
    }
}

// ---- the essential keys ------------------------------------------------------------------

@Composable
private fun KeyRow(
    service: HamsKeyboardService,
    editor: HamsKeyboardService.Editor,
    language: String,
    onLanguage: () -> Unit,
    onLongLanguage: () -> Unit,
    onTyped: () -> Unit,
) {
    fun type(text: String) {
        service.key(text, english = false)
        onTyped()
    }
    Row(Modifier.fillMaxWidth().height(52.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Key(language, Modifier.weight(1.3f), alt = true, description = "Dictation language: $language. Tap to change it.", onLongPress = onLongLanguage, onTap = onLanguage)
        Key(",", Modifier.weight(1f)) { type(",") }
        Key(".", Modifier.weight(1f)) { type(".") }
        Key("?", Modifier.weight(1f)) { type("?") }
        Key("space", Modifier.weight(2.4f), quiet = true, description = "Space") { type(" ") }
        RepeatKey(Modifier.weight(1.3f), description = "Delete", onLongPress = { service.deleteWord(); onTyped() }) { service.backspace(); onTyped() }
        EnterKey(service, editor, Modifier.weight(1.4f))
    }
}

/** Under the letters: numbers, language, punctuation, the space bar you hold to talk, and Enter. */
@Composable
private fun TypingRow(
    presses: Presses,
    service: HamsKeyboardService,
    editor: HamsKeyboardService.Editor,
    ready: Boolean,
    working: Boolean,
    numbers: Boolean,
    layout: Layout,
    english: Boolean,
    otherScript: String?,
    onNumbers: () -> Unit,
    onOtherScript: () -> Unit,
    language: String,
    onLanguage: () -> Unit,
    onTyped: () -> Unit,
    onNotice: (String) -> Unit,
    onEmoji: () -> Unit,
) {
    val marks = BottomRow.marks(editor.kind, numbers, layout.comma, layout.stop)
    fun type(text: String) {
        service.key(text, english, layout.stop)
        onTyped()
    }
    Row(Modifier.fillMaxWidth().height(48.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Key(if (numbers) "ABC" else "123", Modifier.weight(1.1f), alt = true, onTap = onNumbers)
        // One key for both: a tap changes language (with a second script it flips the letters),
        // holding it opens emoji, which the small face in its corner says.
        Key(
            "", Modifier.weight(1f), alt = true, icon = R.drawable.ic_globe, corner = R.drawable.ic_emoji,
            description = (if (otherScript != null) "Switch to $otherScript letters." else "Dictation language: $language. Tap to change it.") + " Hold for emoji.",
            onLongPress = onEmoji, onTap = if (otherScript != null) onOtherScript else onLanguage,
        )
        if (marks.hold.isEmpty()) {
            Key(marks.before, Modifier.weight(0.9f), presses = presses) { type(marks.before) }
        } else {
            MarkKey(marks.before, marks.hold, presses, Modifier.weight(0.9f), ::type)
        }
        // With one mark, the space bar takes the other's room.
        SpaceKey(presses, service, editor, ready, working, layout.name, Modifier.weight(if (marks.after == null) 4.8f else 3.9f), onSpace = { type(" ") }, onNotice = onNotice)
        marks.after?.let { after -> Key(after, Modifier.weight(0.9f), presses = presses) { type(after) } }
        EnterKey(service, editor, Modifier.weight(1.3f), presses, english)
    }
}

/**
 * The one punctuation key: a tap types [mark], holding it opens [more] above, and sliding picks
 * one. Lifting without sliding takes the first, which is the full stop.
 */
@Composable
private fun RowScope.MarkKey(mark: String, more: List<String>, presses: Presses, modifier: Modifier, onType: (String) -> Unit) {
    val c = Tokens.colors
    val view = LocalView.current
    val density = LocalDensity.current
    val type by rememberUpdatedState(onType)
    val tapped by rememberUpdatedState(mark)
    val held by rememberUpdatedState(more)
    var chosen by remember { mutableStateOf<Int?>(null) }
    var left by remember { mutableStateOf(0f) }
    val cell = with(density) { 38.dp.toPx() }
    // How far the choices move left so that they all fit on the screen.
    val shift = minOf(0f, view.width - left - cell * more.size)
    Box(modifier.fillMaxHeight().onGloballyPositioned { left = it.positionInRoot().x }) {
        Box(
            Modifier
                .fillMaxSize()
                .clip(RoundedCornerShape(HamsShape.key + 2.dp))
                .background(c.surface)
                .semantics {
                    contentDescription = "$mark Hold for more marks."
                    onClick { type(tapped); true }
                }
                .pointerInput(Unit) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                        val press = presses.down { type(chosen?.let { held.getOrNull(it) } ?: tapped) }
                        if (withTimeoutOrNull(350) { waitUntilUp() } == null) {
                            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            chosen = 0
                            while (true) {
                                val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                chosen = ((change.position.x - down.position.x) / cell).roundToInt().coerceIn(0, held.lastIndex)
                                change.consume()
                            }
                        }
                        press.finish()
                        chosen = null
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Text(more.first(), style = HamsType.small, color = c.muted, modifier = Modifier.align(Alignment.TopEnd).padding(end = 6.dp))
            Text(mark, style = HamsType.heading, color = c.text)
        }
        chosen?.let { pick ->
            Row(
                Modifier
                    // Its own size, above the key and outside it.
                    .layout { measurable, _ ->
                        val placed = measurable.measure(Constraints())
                        layout(0, 0) { placed.place(shift.roundToInt(), -placed.height - 4.dp.roundToPx()) }
                    }
                    .size(with(density) { (cell * more.size).toDp() }, 44.dp)
                    .clip(RoundedCornerShape(HamsShape.key))
                    .background(c.surface)
                    .border(1.dp, c.border, RoundedCornerShape(HamsShape.key)),
            ) {
                more.forEachIndexed { i, label ->
                    Box(
                        Modifier.weight(1f).fillMaxHeight().background(if (i == pick) c.primary else c.surface),
                        contentAlignment = Alignment.Center,
                    ) { Text(label, style = HamsType.heading, color = if (i == pick) c.primaryInk else c.text) }
                }
            }
        }
    }
}

/** Tap for a space, hold to talk: the biggest key, so talking is never far from typing. */
@Composable
private fun RowScope.SpaceKey(
    presses: Presses,
    service: HamsKeyboardService,
    editor: HamsKeyboardService.Editor,
    ready: Boolean,
    working: Boolean,
    name: String,
    modifier: Modifier,
    onSpace: () -> Unit,
    onNotice: (String) -> Unit,
) {
    val c = Tokens.colors
    val view = LocalView.current
    val engine = Hams.engineOrNull
    val signedIn = Hams.account.collectAsState().value != null
    val talks = KeyboardMode.micShown(editor.kind)
    val blocker by rememberUpdatedState(micBlocker(editor, ready, engine != null, signedIn))
    val space by rememberUpdatedState(onSpace)
    val say by rememberUpdatedState(onNotice)
    val pad = if (editor.hasSelection) Pad.COMMAND else Pad.DICTATE
    val density = LocalDensity.current
    val cancelDistance = with(density) { 96.dp.toPx() }
    val lockDistance = with(density) { 72.dp.toPx() }
    val shape = RoundedCornerShape(26.dp)
    Row(
        modifier
            .fillMaxHeight()
            .clip(shape)
            .background(c.surface)
            .border(1.dp, c.border, shape)
            .semantics {
                contentDescription = if (talks) "Space. Hold to talk." else "Space"
                onClick { space(); true }
            }
            .pointerInput(pad, talks, engine) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    val press = presses.down { space() }
                    val released = withTimeoutOrNull(SPACE_HOLD_MS) { waitUntilUp() }
                    // Another key went down meanwhile: a space typed fast, not a hold.
                    if (released != null || !talks || press.done) {
                        if (released == null) waitUntilUp()
                        press.finish()
                        return@awaitEachGesture
                    }
                    press.cancel()
                    val why = blocker
                    if (why != null || engine == null) {
                        why?.let {
                            say(it.first)
                            if (it.second != "-") service.openApp(it.second)
                        }
                        waitUntilUp()
                        return@awaitEachGesture
                    }
                    voiceGesture(engine, pad, view, lockDistance, cancelDistance, null, held = down)
                }
            },
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (working) {
            CircularProgressIndicator(color = c.voice, strokeWidth = 2.dp, modifier = Modifier.size(20.dp))
        } else if (talks) {
            HamsIcon(R.drawable.ic_mic, tint = c.voice, size = 17.dp)
            Spacer(Modifier.width(6.dp))
            Text("Hold to talk", style = HamsType.label, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        } else {
            Text(name, style = HamsType.label, color = c.muted, maxLines = 1)
        }
    }
}

@Composable
private fun RowScope.EnterKey(
    service: HamsKeyboardService,
    editor: HamsKeyboardService.Editor,
    modifier: Modifier,
    presses: Presses? = null,
    english: Boolean = false,
) {
    val enterLabel = when (editor.enter) {
        FieldKinds.Enter.GO -> "Go"
        FieldKinds.Enter.SEARCH -> "Search"
        FieldKinds.Enter.SEND -> "Send"
        FieldKinds.Enter.NEXT -> "Next"
        FieldKinds.Enter.DONE -> "Done"
        FieldKinds.Enter.PREVIOUS -> "Back"
        FieldKinds.Enter.NEWLINE -> "⏎"
    }
    // Enter and Search show a picture; the other actions say their word.
    val icon = when (editor.enter) {
        FieldKinds.Enter.NEWLINE -> R.drawable.ic_enter
        FieldKinds.Enter.SEARCH -> R.drawable.ic_search
        else -> null
    }
    Key(
        if (icon != null) "" else enterLabel, modifier,
        primary = true, icon = icon,
        presses = presses,
        description = if (editor.enter == FieldKinds.Enter.NEWLINE) "Enter" else enterLabel,
    ) { service.enter(english) }
}

@Composable
private fun RowScope.Key(
    label: String,
    modifier: Modifier,
    primary: Boolean = false,
    quiet: Boolean = false,
    alt: Boolean = false,
    icon: Int? = null,
    /** A small picture in the corner for what holding the key does. */
    corner: Int? = null,
    description: String? = null,
    onLongPress: (() -> Unit)? = null,
    /** Set on the typing row, so a letter still under a finger is typed before this key. */
    presses: Presses? = null,
    onTap: () -> Unit,
) {
    val c = Tokens.colors
    val view = LocalView.current
    val currentTap by rememberUpdatedState(onTap)
    val currentLongPress by rememberUpdatedState(onLongPress)
    Box(
        modifier
            .fillMaxHeight()
            .clip(if (primary) RoundedCornerShape(26.dp) else RoundedCornerShape(HamsShape.key + 2.dp))
            .background(
                when {
                    primary -> c.primary
                    alt -> c.active
                    else -> c.surface
                },
            )
            .semantics { contentDescription = description ?: label }
            .pointerInput(onLongPress != null) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    var longPressed = false
                    val press = presses?.down { currentTap() }
                    if (onLongPress != null) {
                        val released = withTimeoutOrNull(450) { waitUntilUp() }
                        if (released == null) {
                            longPressed = true
                            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            currentLongPress?.invoke()
                            waitUntilUp()
                        }
                    } else {
                        waitUntilUp()
                    }
                    if (longPressed) press?.cancel() else if (press != null) press.finish() else currentTap()
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        val ink = when {
            primary -> c.primaryInk
            quiet -> c.muted
            else -> c.text
        }
        if (corner != null) {
            Box(Modifier.align(Alignment.TopEnd).padding(top = 4.dp, end = 4.dp)) { HamsIcon(corner, tint = c.muted, size = 12.dp) }
        }
        if (icon != null) {
            HamsIcon(icon, tint = ink, size = 22.dp)
        } else {
            Text(label, style = if (label.length > 2) HamsType.label else HamsType.heading, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Wait until every finger is up. */
internal suspend fun AwaitPointerEventScope.waitUntilUp() {
    while (true) {
        if (awaitPointerEvent().changes.none { it.pressed }) return
    }
}

/** Backspace: repeats while held, speeding up; after a second and a half it deletes whole words. */
@Composable
internal fun RowScope.RepeatKey(modifier: Modifier, description: String, onLongPress: () -> Unit, onTap: () -> Unit) {
    val c = Tokens.colors
    val view = LocalView.current
    val scope = rememberCoroutineScope()
    val currentTap by rememberUpdatedState(onTap)
    val currentLongPress by rememberUpdatedState(onLongPress)
    Box(
        modifier
            .fillMaxHeight()
            .clip(RoundedCornerShape(HamsShape.key + 2.dp))
            .background(c.active)
            .semantics { contentDescription = description }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    val tap = currentTap
                    tap()
                    val repeater = scope.launch {
                        delay(450)
                        val started = System.currentTimeMillis()
                        var interval = 110L
                        while (isActive) {
                            if (System.currentTimeMillis() - started > 1_500) currentLongPress() else currentTap()
                            delay(interval)
                            interval = (interval * 0.9).toLong().coerceAtLeast(45)
                        }
                    }
                    waitUntilUp()
                    repeater.cancel()
                }
            },
        contentAlignment = Alignment.Center,
    ) { HamsIcon(R.drawable.ic_backspace, tint = c.text, size = 22.dp) }
}
