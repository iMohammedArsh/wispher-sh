package com.wusla.hams.ime

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.core.Dictation
import com.wusla.hams.core.DictationKind
import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Lang
import com.wusla.hams.core.Mic
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Pad
import com.wusla.hams.core.Phase
import com.wusla.hams.core.SettingsDoc
import com.wusla.hams.core.io
import com.wusla.hams.R
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.VoiceEnd
import com.wusla.hams.ui.components.VoiceHint
import com.wusla.hams.ui.components.liveTail
import com.wusla.hams.ui.components.voiceGesture
import com.wusla.hams.ui.components.LevelBars
import com.wusla.hams.ui.components.Mark
import com.wusla.hams.ui.components.diffOf
import com.wusla.hams.ui.components.runs
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlin.math.abs

/** Rewrite chips shown after a dictation: (style id, label). */
private val REWRITES = listOf("messaging" to "Casual", "email" to "Formal", "docs" to "Tidy")

/** One height in every phase, so the app above never jumps. */
private val KEYBOARD_HEIGHT = 300.dp

/**
 * The keyboard: voice first, with no letter keys. One fixed height in every phase
 * (the same rule as the desktop overlay's fixed pill).
 *
 *   ┌ strip: language, Undo + rewrite chips (REC and the time while recording) ┐
 *   │ pad:   hold to talk · after a dictation: what was written, wide mic bar    │
 *   └ 🌐  ,  .  ?  [ language ]  ⌫  ⏎                                           ┘
 *
 * While recording, a voice panel covers the pad and the key row: live words, the
 * level bars and the controls.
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
    val view = LocalView.current
    val scope = rememberCoroutineScope()

    var last by remember { mutableStateOf<Dictation?>(null) }
    var canUndo by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf<String?>(null) }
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

    // After each dictation (history is written right after delivery), refresh the strip.
    LaunchedEffect(dataVersion, status.phase, ready) {
        val engine = Hams.engineOrNull ?: return@LaunchedEffect
        io { lastDictation() to canUndo() }.onSuccess { (dictation, undoable) ->
            last = dictation
            canUndo = undoable
        }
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
        } else if (canRetry) {
            canRetry = false
            notice = null
        }
    }

    val recording = status.phase == Phase.RECORDING
    val working = status.phase == Phase.TRANSCRIBING || status.phase == Phase.POLISHING || status.phase == Phase.DELIVERING
    val paused by Mic.paused.collectAsState()
    val seconds = elapsedSeconds(status.startedAt, recording)
    val undoable = last.takeIf { canUndo }
    val spaceLabel = when {
        language == "auto" || language.isEmpty() -> "Auto"
        else -> catalog[language]?.title ?: language.uppercase()
    }

    Box(Modifier.fillMaxWidth().background(c.ground).navigationBarsPadding().height(KEYBOARD_HEIGHT)) {
        Column(Modifier.fillMaxSize().padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 8.dp)) {
            Strip(
                modifier = Modifier.fillMaxWidth().height(46.dp),
                last = undoable,
                busy = busy,
                notice = notice,
                canRetry = canRetry,
                onRetry = { Hams.engineOrNull?.retry() },
                recording = recording,
                paused = paused,
                seconds = seconds,
                kind = status.kind,
                language = language,
                showLanguage = ready,
                onLanguage = { if (languages.size >= 2) picker = true else service.openApp("languages") },
                onLongLanguage = { picker = true },
                clip = clip,
                onPaste = {
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    service.pasteClip()
                },
                onDismissClip = { service.dismissClip() },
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
                onRewrite = { style, label ->
                    busy = label
                    scope.launch {
                        io { restyleLast(style) }.onFailure { notice = it.message }
                        busy = null
                    }
                },
                onSettings = { service.openApp(null) },
            )
            Spacer(Modifier.height(8.dp))
            Box(Modifier.fillMaxWidth().weight(1f)) {
                Column(Modifier.fillMaxSize()) {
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
                    KeyRow(service, editor, spaceLabel)
                }
                if (recording) {
                    VoicePanel(
                        modifier = Modifier.fillMaxSize(),
                        kind = status.kind,
                        partial = partial,
                        liveWords = status.preview || status.kind == DictationKind.COMMAND,
                        level = level,
                        paused = paused,
                        locked = status.locked,
                        onNotice = { notice = it },
                    )
                }
            }
        }
        if (picker) {
            LanguagePanel(
                current = language,
                codes = languages,
                catalog = catalog,
                onPick = { code ->
                    picker = false
                    language = code
                    scope.launch { io { setLanguage(code) }.onFailure { notice = it.message } }
                },
                onAdd = { picker = false; service.openApp("languages") },
                onClose = { picker = false },
            )
        }
    }
}

// ---- the strip above the pad ------------------------------------------------------------

@Composable
private fun Strip(
    modifier: Modifier,
    last: Dictation?,
    busy: String?,
    notice: String?,
    canRetry: Boolean,
    onRetry: () -> Unit,
    recording: Boolean,
    paused: Boolean,
    seconds: Long,
    kind: DictationKind,
    language: String,
    showLanguage: Boolean,
    onLanguage: () -> Unit,
    onLongLanguage: () -> Unit,
    clip: ClipOffer?,
    onPaste: () -> Unit,
    onDismissClip: () -> Unit,
    packTip: Boolean,
    packTipEnglishOnly: Boolean,
    onPackTip: () -> Unit,
    onDismissPackTip: () -> Unit,
    onUndo: () -> Unit,
    onRewrite: (String, String) -> Unit,
    onSettings: () -> Unit,
) {
    val c = Tokens.colors
    Row(modifier.padding(horizontal = 2.dp), verticalAlignment = Alignment.CenterVertically) {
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
            else -> {
                if (showLanguage) {
                    LanguageChip(language, onLanguage, onLongLanguage)
                    Spacer(Modifier.width(8.dp))
                }
                Row(
                    Modifier.weight(1f).horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    // What you just copied comes first, like a suggestion on a typing keyboard.
                    if (clip != null) PasteChip(ClipSuggestions.preview(clip.text), onPaste, onDismissClip)
                    when {
                        packTip -> PackTip(packTipEnglishOnly, onPackTip, onDismissPackTip)
                        last != null -> {
                            StripChip("Undo", icon = R.drawable.ic_undo, enabled = busy == null, onClick = onUndo)
                            REWRITES.forEach { (style, label) ->
                                StripChip(if (busy == label) "$label…" else label, enabled = busy == null) { onRewrite(style, label) }
                            }
                        }
                        clip != null -> {}
                        else -> {
                            Mark(size = 14, tint = c.mint)
                            Text("Hams cleans it up as you speak", style = HamsType.small, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                Spacer(Modifier.width(8.dp))
                Box(
                    Modifier
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(c.active)
                        .semantics { contentDescription = "Open Hams settings" }
                        .clickable(onClick = onSettings),
                    contentAlignment = Alignment.Center,
                ) { HamsIcon(R.drawable.ic_styles, tint = c.text, size = 18.dp) }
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

/** The dictation language. With several, a tap lists them; with one or none a tap opens Languages in the app. A long press always lists them. */
@Composable
private fun LanguageChip(language: String, onTap: () -> Unit, onLongPress: () -> Unit) {
    val c = Tokens.colors
    val label = if (language == "auto" || language.isEmpty()) "AUTO" else language.uppercase()
    Box(
        Modifier
            .clip(RoundedCornerShape(50))
            .background(c.surface)
            .border(1.dp, c.border, RoundedCornerShape(50))
            .pointerInput(Unit) { detectTapGestures(onTap = { onTap() }, onLongPress = { onLongPress() }) }
            .semantics { contentDescription = "Dictation language: $label. Tap to change it." }
            .padding(horizontal = 12.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, style = HamsType.label.copy(fontSize = 13.sp), color = c.text)
    }
}

/** Every language the user has, over the whole keyboard: tap one to dictate in it. */
@Composable
private fun LanguagePanel(
    current: String,
    codes: List<String>,
    catalog: Map<String, Lang>,
    onPick: (String) -> Unit,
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

    // Setup problems the keyboard can't fix itself: send the user to the app.
    val blocker: Pair<String, String?>? = when {
        !ready -> "Starting…" to "-"
        engine == null -> "Hams couldn't start. Open the app to see why." to null
        !signedIn -> "Tap to sign in to Hams." to "signin"
        editor.kind == FieldKind.PASSWORD -> "Hams is off in password fields." to "-"
        !editor.micAllowed -> "Tap to allow the microphone in Hams." to "permission"
        !editor.speechReady -> "Tap to set up speech in Hams." to "model"
        else -> null
    }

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

/** The big mic: coral when ready (forest when editing a selection), a spinner while working, flat when it can't be used. */
@Composable
private fun MicOrb(working: Boolean, enabled: Boolean, edit: Boolean) {
    val c = Tokens.colors
    val body = when {
        !enabled -> c.control
        working -> c.active
        edit -> c.primary
        else -> c.voice
    }
    val ink = when {
        !enabled -> c.muted
        working -> c.data
        edit -> c.primaryInk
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
@Composable
private fun VoicePanel(
    modifier: Modifier,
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
    Column(
        modifier.background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(horizontal = 6.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.fillMaxWidth().height(68.dp)) {
            if (partial.isBlank()) {
                Text(
                    when {
                        kind == DictationKind.COMMAND -> "Say what to change…"
                        liveWords -> "Say something…"
                        else -> "Listening… Each sentence shows once you pause."
                    },
                    style = HamsType.written.copy(fontSize = if (liveWords) 21.sp else 16.sp, lineHeight = if (liveWords) 28.sp else 22.sp), color = c.faint,
                )
            } else {
                Text(
                    liveTail(partial),
                    style = HamsType.written.copy(fontSize = 21.sp, lineHeight = 28.sp, fontWeight = FontWeight.Medium), color = c.text,
                    maxLines = 2, overflow = TextOverflow.Clip,
                )
            }
        }
        LevelBars(level, live = !paused, color = c.voice, modifier = Modifier.fillMaxWidth().height(54.dp))
        Row(Modifier.fillMaxWidth().height(18.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(if (locked) "Hands-free is on" else "Slide up to lock · slide left to cancel", style = HamsType.small.copy(fontSize = 12.sp), color = c.muted, modifier = Modifier.weight(1f))
            if (locked) Text("Pause keeps what you said", style = HamsType.small.copy(fontSize = 12.sp), color = c.muted)
        }
        Row(Modifier.fillMaxWidth().height(52.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            RoundButton(R.drawable.ic_close, "Cancel recording", filled = false) {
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
                    if (paused) "Resume recording" else "Pause recording", filled = false,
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
private fun RoundButton(icon: Int?, description: String, filled: Boolean, size: Dp = 52.dp, onClick: () -> Unit) {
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
private fun KeyRow(service: HamsKeyboardService, editor: HamsKeyboardService.Editor, spaceLabel: String) {
    val enterLabel = when (editor.enter) {
        FieldKinds.Enter.GO -> "Go"
        FieldKinds.Enter.SEARCH -> "Search"
        FieldKinds.Enter.SEND -> "Send"
        FieldKinds.Enter.NEXT -> "Next"
        FieldKinds.Enter.DONE -> "Done"
        FieldKinds.Enter.PREVIOUS -> "Back"
        FieldKinds.Enter.NEWLINE -> "⏎"
    }
    Row(Modifier.fillMaxWidth().height(52.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Key("", Modifier.weight(1f), alt = true, icon = R.drawable.ic_globe, description = "Switch keyboard", onLongPress = { service.showPicker() }) { service.switchKeyboard() }
        Key(",", Modifier.weight(1f)) { service.type(",") }
        Key(".", Modifier.weight(1f)) { service.type(".") }
        Key("?", Modifier.weight(1f)) { service.type("?") }
        Key(spaceLabel, Modifier.weight(3f), quiet = true, description = "Space") { service.type(" ") }
        RepeatKey(Modifier.weight(1.3f), description = "Delete", onLongPress = { service.deleteWord() }) { service.backspace() }
        Key(
            if (editor.enter == FieldKinds.Enter.NEWLINE) "" else enterLabel, Modifier.weight(1.4f),
            primary = true, icon = if (editor.enter == FieldKinds.Enter.NEWLINE) R.drawable.ic_enter else null,
            description = if (editor.enter == FieldKinds.Enter.NEWLINE) "Enter" else enterLabel,
        ) { service.enter() }
    }
}

@Composable
private fun RowScope.Key(
    label: String,
    modifier: Modifier,
    primary: Boolean = false,
    quiet: Boolean = false,
    alt: Boolean = false,
    icon: Int? = null,
    description: String? = null,
    onLongPress: (() -> Unit)? = null,
    onTap: () -> Unit,
) {
    val c = Tokens.colors
    val view = LocalView.current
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
            .pointerInput(onLongPress) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    var longPressed = false
                    if (onLongPress != null) {
                        val released = withTimeoutOrNull(450) { waitUntilUp() }
                        if (released == null) {
                            longPressed = true
                            view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            onLongPress()
                            waitUntilUp()
                        }
                    } else {
                        waitUntilUp()
                    }
                    if (!longPressed) onTap()
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        val ink = when {
            primary -> c.primaryInk
            quiet -> c.muted
            else -> c.text
        }
        if (icon != null) {
            HamsIcon(icon, tint = ink, size = 22.dp)
        } else {
            Text(label, style = if (label.length > 2) HamsType.label else HamsType.heading, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Wait until every finger is up. */
private suspend fun AwaitPointerEventScope.waitUntilUp() {
    while (true) {
        if (awaitPointerEvent().changes.none { it.pressed }) return
    }
}

/** Backspace: repeats while held, speeding up; after a second and a half it deletes whole words. */
@Composable
private fun RowScope.RepeatKey(modifier: Modifier, description: String, onLongPress: () -> Unit, onTap: () -> Unit) {
    val c = Tokens.colors
    val view = LocalView.current
    val scope = rememberCoroutineScope()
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
                    onTap()
                    val repeater = scope.launch {
                        delay(450)
                        val started = System.currentTimeMillis()
                        var interval = 110L
                        while (isActive) {
                            if (System.currentTimeMillis() - started > 1_500) onLongPress() else onTap()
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
