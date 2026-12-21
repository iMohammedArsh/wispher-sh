package com.wusla.hams.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.border
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.sp
import com.wusla.hams.ui.components.LevelBars
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.core.Hams
import com.wusla.hams.core.HistoryItem
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Phase
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.TryField
import com.wusla.hams.ui.TryFieldLifecycle
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Orb
import com.wusla.hams.ui.components.OrbMood
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.RoundIcon
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.UsageLine
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.components.liveTail
import com.wusla.hams.ui.components.VoiceDrag
import com.wusla.hams.ui.components.VoiceHint
import com.wusla.hams.ui.holdToTalk
import com.wusla.hams.ui.openKeyboardSettings
import com.wusla.hams.ui.showKeyboardPicker
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay

/**
 * Home: a greeting, the orb (hold it to dictate right here), and what you've
 * said lately. The search button turns the list into a search over everything.
 */
@Composable
fun HomeScreen(model: AppModel, requestMic: ((Boolean) -> Unit) -> Unit, openSettings: (String) -> Unit) {
    var searching by rememberSaveable { mutableStateOf(false) }
    var query by rememberSaveable { mutableStateOf("") }
    var found by remember { mutableStateOf<List<HistoryItem>>(emptyList()) }
    var expanded by remember { mutableLongStateOf(-1L) }
    val version by Hams.dataVersion.collectAsState()
    TryFieldLifecycle()
    // The Hams cloud meters (only while cloud is in use) are looked at each time Home shows.
    LaunchedEffect(Unit) { model.refreshCloudUsage() }

    LaunchedEffect(searching, query, version) {
        if (!searching) return@LaunchedEffect
        delay(if (query.isEmpty()) 0 else 200)
        io { Parse.history(historyJson(query, 300)) }.onSuccess { found = it }
    }
    val list = if (searching) found else model.recent

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 120.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            AnimatedContent(searching, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "header") { search ->
                if (search) {
                    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 4.dp)) {
                        Field(query, { query = it }, "", modifier = Modifier.weight(1f), placeholder = "Search what you've said")
                        Spacer(Modifier.width(10.dp))
                        RoundIcon(R.drawable.ic_close, { searching = false; query = "" }, description = "Close search")
                    }
                } else {
                    Greeting(model, openSettings) { searching = true }
                }
            }
        }

        if (!searching) {
            if (!model.setup.complete) {
                item {
                    Column {
                        SectionTitle("Finish setup · ${4 - model.setup.missing} of 4")
                        SetupChecklist(model, requestMic, openSettings)
                    }
                }
            }
            item { Hero(model, requestMic, openSettings) }
            model.cloudUsage?.takeIf { model.usesCloud }?.let { usage -> item { UsageLine(usage, { openSettings("cloud") }) } }
            // Setup is done and there has been a first dictation: what else Hams can do.
            if (model.setup.complete && model.recent.isNotEmpty()) item { LearnHams(model, openSettings) }
            if (model.myStyle?.offer == true) item { StyleReadyCard(openSettings) }
            if (list.isNotEmpty()) item { SectionTitle("Recent") }
        }

        if (list.isEmpty() && searching) {
            item { Muted(if (query.isEmpty()) "Nothing here yet." else "Nothing matches \"$query\".", Modifier.padding(8.dp)) }
        }
        items(list, key = { it.id }) { item ->
            DictationCard(model, item, open = expanded == item.id) { expanded = if (expanded == item.id) -1L else item.id }
        }
        if (searching && query.isEmpty() && list.isNotEmpty()) {
            item {
                Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                    ConfirmLink("Clear history (keeps pinned)", "Tap again to clear") { model.run("History cleared") { historyClear() } }
                }
            }
        }
    }
}

@Composable
private fun Greeting(model: AppModel, openSettings: (String) -> Unit, onSearch: () -> Unit) {
    val c = Tokens.colors
    val st = model.settings
    val label = st?.let {
        val code = if (it.language == "auto") it.languages.firstOrNull() else it.language
        val name = code?.let { k -> model.lang(k)?.native } ?: "Language"
        if (it.language == "auto") "$name · Auto" else name
    } ?: ""
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 8.dp, bottom = 4.dp)) {
        Text("Hams", style = HamsType.display.copy(fontSize = 26.sp, lineHeight = 32.sp), color = c.text, modifier = Modifier.weight(1f))
        if (model.recent.isNotEmpty()) {
            RoundIcon(R.drawable.ic_search, onSearch, description = "Search")
            Spacer(Modifier.width(8.dp))
        }
        if (label.isNotEmpty()) {
            val shape = RoundedCornerShape(22.dp)
            Box(
                Modifier.height(44.dp).clip(shape).background(c.surface).border(1.dp, c.border, shape)
                    .semantics { contentDescription = "Language: $label" }
                    .bounceClick { openSettings("languages") }.padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = HamsType.label, color = c.text) }
        }
    }
}

/** Stands for "the words being said" in the talk card (never shown as text). */
private const val LIVE = "\u0000live"

/** The talk card: say it right here. Hold the mic; the words appear as you speak. */
@Composable
private fun Hero(model: AppModel, requestMic: ((Boolean) -> Unit) -> Unit, openSettings: (String) -> Unit) {
    val context = LocalContext.current
    val c = Tokens.colors
    val setup = model.setup
    val status by Hams.status.collectAsState()
    val level by Hams.level.collectAsState()
    val partial by Hams.partial.collectAsState()
    val tried by TryField.text.collectAsState()
    val drag = remember { VoiceDrag() }
    val tappedAt by VoiceHint.tappedAt.collectAsState()
    var hintShown by remember { mutableStateOf(false) }
    LaunchedEffect(tappedAt) {
        if (tappedAt == 0L) return@LaunchedEffect
        hintShown = true
        delay(VoiceHint.VISIBLE_MS)
        hintShown = false
    }
    val ready = setup.micAllowed && setup.speechReady
    val phase = status.phase
    val listening = ready && phase == Phase.RECORDING
    val working = ready && (phase == Phase.TRANSCRIBING || phase == Phase.POLISHING || phase == Phase.DELIVERING)
    val shape = RoundedCornerShape(28.dp)
    var seconds by remember { mutableLongStateOf(0L) }
    LaunchedEffect(listening) {
        seconds = 0
        if (listening) {
            val t0 = System.currentTimeMillis()
            while (true) {
                seconds = (System.currentTimeMillis() - t0) / 1000
                delay(250)
            }
        }
    }
    val clock = "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
    // Always the same height, so the mic never moves under the finger: the first tap of a
    // double tap starts recording, and the second must still land on the mic (it used to
    // slide down as the card grew, so hands-free never started).
    val cardHeight = 300.dp

    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(
            Modifier.fillMaxWidth().clip(shape).background(c.primary).padding(22.dp).heightIn(min = cardHeight),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (listening) {
                    Box(Modifier.size(9.dp).clip(CircleShape).background(c.voice))
                    Spacer(Modifier.width(8.dp))
                }
                Text(
                    when {
                        listening -> if (status.locked) "HANDS-FREE · $clock" else "LISTENING · $clock"
                        working -> "WRITING IT DOWN"
                        ready -> "READY"
                        else -> "SET UP"
                    },
                    style = HamsType.small.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 1.sp),
                    color = c.primaryInk.copy(alpha = 0.85f),
                )
            }
            Spacer(Modifier.height(12.dp))
            val line = when {
                !setup.micAllowed -> "Tap the mic to let Hams hear you."
                !setup.speechReady -> "One step left. Tap the mic to set up speech."
                listening && partial.isNotBlank() -> LIVE
                listening && !status.preview && !status.locked -> "Go on, I'm listening."
                listening -> "Go on, I'm listening."
                working -> "Just a moment…"
                phase == Phase.ERROR && !status.message.isNullOrBlank() -> status.message.orEmpty()
                hintShown -> VoiceHint.TEXT
                else -> "Hold the mic and talk."
            }
            // The crossfade is for changes of state. Live words are drawn as they come, so
            // a new word never fades the whole line out and in again.
            AnimatedContent(line, transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "line") { shown ->
                val text = if (shown == LIVE) liveTail(partial, 120) else shown
                Text(
                    text,
                    style = HamsType.title.copy(fontSize = if (text.length > 60) 20.sp else 30.sp, lineHeight = if (text.length > 60) 27.sp else 36.sp),
                    color = c.primaryInk, maxLines = 4, overflow = TextOverflow.Ellipsis,
                )
            }
            if (ready && phase == Phase.ERROR && status.canRetry) {
                // The recording is still here: send it again instead of speaking it all again.
                Spacer(Modifier.height(10.dp))
                Chip("Try again", onClick = { Hams.engineOrNull?.retry() })
            }
            Spacer(Modifier.height(16.dp))
            Row(verticalAlignment = Alignment.Bottom) {
                Box(Modifier.weight(1f).height(40.dp), contentAlignment = Alignment.CenterStart) {
                    LevelBars(level, listening, c.primaryInk, Modifier.fillMaxWidth(0.8f).height(40.dp))
                }
                Box(
                    Modifier.size(96.dp).holdToTalk(ready, drag) {
                        if (!setup.micAllowed) requestMic { model.refreshSetup() } else openSettings("model")
                    },
                    contentAlignment = Alignment.Center,
                ) {
                    // Drawn above the mic without taking room, so the mic never moves under the finger.
                    LockHint(listening, status.locked, drag, Modifier.align(Alignment.TopCenter).offset(y = (-38).dp))
                    val ring by animateFloatAsState(if (listening) 14f + level.coerceIn(0f, 1f) * 10f else 8f, label = "ring")
                    Box(Modifier.size(76.dp + (ring - 8f).dp).clip(CircleShape).background(c.voice.copy(alpha = 0.28f)), contentAlignment = Alignment.Center) {
                        Box(
                            Modifier.size(76.dp).clip(CircleShape).background(if (ready) c.voice else c.voice.copy(alpha = 0.45f)),
                            contentAlignment = Alignment.Center,
                        ) { HamsIcon(R.drawable.ic_mic, tint = c.voiceInk, size = 32.dp) }
                    }
                }
            }
        }

        if (listening) {
            Text(
                if (status.locked) "Hands-free is on. Tap the mic to finish." else "Release to write it · slide up to lock · slide left to cancel",
                style = HamsType.small, color = c.muted, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth(),
            )
            if (status.locked) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
                    Chip("Cancel", onClick = { Hams.engineOrNull?.cancel() })
                }
            }
        }

        // What you just said and what Hams wrote, with the same actions as in the list.
        val last = model.recent.firstOrNull()
        AnimatedVisibility(tried.isNotBlank() && !listening, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Panel(color = c.dataSoft, padding = PaddingValues(16.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("Just now", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.data, modifier = Modifier.weight(1f))
                    Text("Clear", style = HamsType.label, color = c.data, modifier = Modifier.bounceClick { TryField.clear() }.padding(8.dp))
                }
                Spacer(Modifier.height(6.dp))
                if (last != null && last.text.trim() == tried.trim()) {
                    HeardWritten(last.raw, last.text, mark = c.mint, modifier = Modifier.animateContentSize())
                    Spacer(Modifier.height(12.dp))
                    DictationActions(model, last, showDelete = false)
                } else {
                    Text(tried.trim(), style = HamsType.written, color = c.text, modifier = Modifier.animateContentSize())
                }
            }
        }

        // One quiet line about the keyboard, as a row with its own state.
        if (ready) KeyboardRow(setup.keyboardEnabled, setup.keyboardSelected, { openKeyboardSettings(context) }, { showKeyboardPicker(context) })
    }
}

/**
 * Above the mic while holding it: "slide up to lock" that fills in as the finger rises, "Locked"
 * once it has, and a "cancel" that shows as the finger slides left.
 */
@Composable
private fun LockHint(listening: Boolean, locked: Boolean, drag: VoiceDrag, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    val up = if (locked) 1f else drag.up
    val shape = RoundedCornerShape(50)
    Row(modifier.alpha(if (listening) 1f else 0f), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (!locked && drag.left > 0.05f) {
            Text("Cancel", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.primaryInk.copy(alpha = 0.4f + 0.6f * drag.left))
        }
        Box(
            Modifier.clip(shape).background(c.primaryInk.copy(alpha = 0.12f + 0.5f * up)).padding(horizontal = 12.dp, vertical = 5.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                if (locked) "Locked" else "↑ Lock",
                style = HamsType.small.copy(fontWeight = FontWeight.SemiBold),
                color = if (up > 0.6f) c.primary else c.primaryInk,
            )
        }
    }
}

/** Is the Hams keyboard on, and is it the one in use? One line, one action. */
@Composable
private fun KeyboardRow(enabled: Boolean, selected: Boolean, turnOn: () -> Unit, pick: () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(20.dp)
    Row(
        Modifier.fillMaxWidth().height(52.dp).clip(shape).background(c.surface).border(1.dp, c.border, shape).padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(if (enabled && selected) c.mint else c.control))
        Spacer(Modifier.width(10.dp))
        Text(
            when {
                !enabled -> "Hams keyboard is off"
                !selected -> "Hams keyboard is on, not in use"
                else -> "Hams keyboard is on"
            },
            style = HamsType.bodyStrong, color = c.text, modifier = Modifier.weight(1f),
        )
        if (!(enabled && selected)) {
            Text(
                if (enabled) "Switch" else "Turn on", style = HamsType.bodyStrong, color = c.data,
                modifier = Modifier.bounceClick { if (enabled) pick() else turnOn() }.padding(horizontal = 4.dp, vertical = 8.dp),
            )
        }
    }
}

fun orbMood(phase: Phase, ready: Boolean): OrbMood = when {
    !ready -> OrbMood.Off
    phase == Phase.RECORDING -> OrbMood.Listening
    phase == Phase.TRANSCRIBING || phase == Phase.POLISHING || phase == Phase.DELIVERING -> OrbMood.Working
    phase == Phase.DONE -> OrbMood.Done
    phase == Phase.ERROR -> OrbMood.Error
    else -> OrbMood.Idle
}

/** One dictation: the app and when, then what you said → what Hams wrote. Tap to open its actions. */
@Composable
fun DictationCard(model: AppModel, item: HistoryItem, open: Boolean, onToggle: () -> Unit) {
    val c = Tokens.colors
    Panel(modifier = Modifier.bounceClick(onClick = onToggle).animateContentSize().border(1.dp, c.border, RoundedCornerShape(24.dp)), padding = PaddingValues(18.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(c.voice))
            Spacer(Modifier.width(8.dp))
            Text(
                "${item.app.ifEmpty { "Dictation" }} · ${relativeTime(item.createdAt)}",
                style = HamsType.small, color = c.muted, modifier = Modifier.weight(1f),
            )
            if (item.pinned) Pill("Pinned")
        }
        Spacer(Modifier.height(10.dp))
        HeardWritten(item.raw, item.text, compact = !open, summary = open)
        if (open) {
            Spacer(Modifier.height(14.dp))
            DictationActions(model, item)
        }
    }
}
