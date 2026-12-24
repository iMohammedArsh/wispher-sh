package com.wusla.hams.ui.screens

import android.content.Context
import android.content.Intent
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.R
import com.wusla.hams.core.Hams
import com.wusla.hams.core.HistoryItem
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Phase
import com.wusla.hams.core.UsageWords
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.TryField
import com.wusla.hams.ui.TryFieldLifecycle
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.LevelBars
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.RoundIcon
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.UsageLine
import com.wusla.hams.ui.components.VoiceDrag
import com.wusla.hams.ui.components.VoiceHint
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.components.diffOf
import com.wusla.hams.ui.components.liveTail
import com.wusla.hams.ui.components.runs
import com.wusla.hams.ui.holdToTalk
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay

/** Home's pages: the words (what you just said), your numbers, and everything said before. */
enum class HomePage { Words, Numbers, History }

/** Room kept at the bottom for the floating tab bar (above the system's navigation bar). */
private val BAR_CLEARANCE = 108.dp

/**
 * Home is the words: what you said, small, and what Hams wrote, very large, with one wide
 * mic under it. One line above opens your week; "Earlier" opens everything said before.
 */
@Composable
fun HomeScreen(
    model: AppModel,
    page: HomePage,
    setPage: (HomePage) -> Unit,
    requestMic: ((Boolean) -> Unit) -> Unit,
    openSettings: (String) -> Unit,
) {
    TryFieldLifecycle()
    // The Hams cloud meters (only while cloud is in use) are looked at each time Home shows.
    LaunchedEffect(Unit) { model.refreshCloudUsage() }
    when (page) {
        HomePage.Words -> WordsPage(model, setPage, requestMic, openSettings)
        HomePage.Numbers -> NumbersPage(model) { setPage(HomePage.Words) }
        HomePage.History -> HistoryPage(model) { setPage(HomePage.Words) }
    }
}

@Composable
private fun WordsPage(
    model: AppModel,
    setPage: (HomePage) -> Unit,
    requestMic: ((Boolean) -> Unit) -> Unit,
    openSettings: (String) -> Unit,
) {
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
    val last = model.recent.firstOrNull()
    // Said into the app but not in the history (the person keeps none): show it all the same.
    val spoken = tried.trim()
    val unsaved = spoken.isNotEmpty() && (last == null || !spoken.endsWith(last.text.trim()))

    Column(
        Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.navigationBars)
            .padding(start = 24.dp, end = 24.dp, top = 12.dp, bottom = BAR_CLEARANCE),
    ) {
        Header(model, openSettings)
        if (setup.complete) NumbersLine(model) { setPage(HomePage.Numbers) }

        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val room = maxHeight
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                if (!setup.complete) {
                    SectionTitle("Finish setup · ${4 - setup.missing} of 4")
                    SetupChecklist(model, requestMic, openSettings)
                }
                // Centred in the room between the numbers and the mic, so a short sentence
                // doesn't hang at the top of an empty page.
                Column(
                    Modifier.fillMaxWidth().heightIn(min = if (setup.complete) room else 0.dp).padding(vertical = 20.dp),
                    verticalArrangement = Arrangement.Center,
                ) {
                    when {
                        !setup.micAllowed -> Big("Tap the mic to let Hams hear you.")
                        !setup.speechReady -> Big("One step left. Tap the mic to set up speech.")
                        listening -> Listening(partial, level, seconds, status.locked)
                        working -> Big("Just a moment…")
                        else -> {
                            if (phase == Phase.ERROR && !status.message.isNullOrBlank()) {
                                Text(status.message.orEmpty(), style = HamsType.heading, color = Tokens.colors.negative)
                                // The recording is still here: send it again instead of speaking it all again.
                                if (status.canRetry) {
                                    Spacer(Modifier.height(10.dp))
                                    Chip("Try again", onClick = { Hams.engineOrNull?.retry() })
                                }
                                Spacer(Modifier.height(24.dp))
                            }
                            when {
                                hintShown -> Big(VoiceHint.TEXT)
                                unsaved -> Unsaved(spoken)
                                last != null -> LastSaid(model, last) { setPage(HomePage.History) }
                                else -> Big("Hold the mic and talk.")
                            }
                        }
                    }
                }
                // Setup is done and there has been a first dictation: what else Hams can do.
                if (setup.complete && model.recent.isNotEmpty() && !listening) LearnHams(model, openSettings, Modifier.padding(bottom = 12.dp))
                if (model.myStyle?.offer == true && !listening) StyleReadyCard(openSettings, Modifier.padding(bottom = 12.dp))
                // Asked once, after the first dictation. Nothing is sent unless they say yes.
                if (model.usageAvailable && model.settings?.shareUsage == null && model.recent.isNotEmpty() && !listening) {
                    UsageOfferCard(model, Modifier.padding(bottom = 12.dp))
                }
            }
        }

        // Cloud words are only mentioned here once they are nearly used up.
        model.cloudUsage?.takeIf { model.usesCloud && it.tightest.first.percent >= 80 }?.let { usage ->
            UsageLine(usage, { openSettings("cloud") })
        }
        Spacer(Modifier.height(12.dp))
        MicButton(ready, listening, working, status.locked, drag) {
            if (!setup.micAllowed) requestMic { model.refreshSetup() } else openSettings("model")
        }
    }
}

@Composable
private fun Header(model: AppModel, openSettings: (String) -> Unit) {
    val c = Tokens.colors
    val st = model.settings
    val label = st?.let {
        val code = if (it.language == "auto") it.languages.firstOrNull() else it.language
        val name = code?.let { k -> model.lang(k)?.native } ?: "Language"
        if (it.language == "auto") "$name · Auto" else name
    } ?: ""
    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text("Hams", style = HamsType.heading.copy(fontSize = 24.sp, lineHeight = 30.sp, fontWeight = FontWeight.Bold), color = c.text, modifier = Modifier.weight(1f))
        if (label.isNotEmpty()) {
            val shape = RoundedCornerShape(22.dp)
            Box(
                Modifier.height(44.dp).clip(shape).background(c.surface)
                    .semantics { contentDescription = "Language: $label" }
                    .bounceClick { openSettings("languages") }.padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center,
            ) { Text(label, style = HamsType.label, color = c.text) }
        }
        Spacer(Modifier.width(8.dp))
        // The walk round the app, always one tap away.
        Box(
            Modifier.size(44.dp).clip(CircleShape).background(c.dataSoft)
                .semantics { contentDescription = "How Hams works" }
                .bounceClick { openSettings("guide") },
            contentAlignment = Alignment.Center,
        ) { Text("?", style = HamsType.hand.copy(fontSize = 28.sp, lineHeight = 30.sp), color = c.data) }
    }
}

@Composable
private fun UsageOfferCard(model: AppModel, modifier: Modifier) {
    val c = Tokens.colors
    Panel(modifier, color = c.dataSoft, padding = PaddingValues(16.dp)) {
        Text("Help improve Hams?", style = HamsType.section, color = c.text)
        Spacer(Modifier.height(4.dp))
        Muted("Send anonymous counts, such as how often you dictate and in which language. Never what you say or type.")
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
            Action("Share") { model.save { edit { put("share_usage", true) } } }
            Action("No thanks") { model.save { edit { put("share_usage", false) } } }
        }
    }
}

/** One line: the words of the last seven days, with a bar for each. Tap for the rest. */
@Composable
private fun NumbersLine(model: AppModel, open: () -> Unit) {
    val c = Tokens.colors
    val insights = model.insights ?: return
    val words = UsageWords.count(insights.weekWords.coerceAtMost(Int.MAX_VALUE.toLong()).toInt())
    val busiest = (insights.weekDays.maxOfOrNull { it.second } ?: 0L).coerceAtLeast(1L)
    Row(
        Modifier.fillMaxWidth().padding(top = 16.dp).height(84.dp).clip(RoundedCornerShape(24.dp)).background(c.surface)
            .semantics(mergeDescendants = true) { contentDescription = "$words words this week. Open your week" }
            .bounceClick(onClick = open).padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(words, style = HamsType.number.copy(fontSize = 30.sp, lineHeight = 34.sp), color = c.text, maxLines = 1)
            Text("words this week", style = HamsType.small, color = c.muted)
        }
        Row(Modifier.height(36.dp), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.Bottom) {
            insights.weekDays.forEachIndexed { index, (_, day) ->
                val height = if (day == 0L) 4.dp else (36 * (day.toFloat() / busiest).coerceIn(0.2f, 1f)).dp
                Box(
                    Modifier.width(6.dp).height(height).clip(RoundedCornerShape(3.dp))
                        .background(if (index == insights.weekDays.lastIndex) c.voice else c.control),
                )
            }
        }
        Spacer(Modifier.width(14.dp))
        HamsIcon(R.drawable.ic_chevron, tint = c.muted, size = 20.dp)
    }
}

/** The large type shrinks as the text grows, so a long message still fits. */
private fun bigFor(length: Int): TextStyle = when {
    length <= 70 -> HamsType.display.copy(fontSize = 40.sp, lineHeight = 45.sp)
    length <= 160 -> HamsType.title.copy(fontSize = 28.sp, lineHeight = 35.sp)
    else -> HamsType.heading.copy(fontWeight = FontWeight.Medium, lineHeight = 29.sp)
}

@Composable
private fun Big(text: String) {
    Text(text, style = bigFor(text.length), color = Tokens.colors.text)
}

/** The newest dictation: what was said, what Hams wrote, and what to do with it. */
@Composable
private fun LastSaid(model: AppModel, item: HistoryItem, earlier: () -> Unit) {
    val context = LocalContext.current
    val c = Tokens.colors
    var menu by remember { mutableStateOf(false) }
    val diff = remember(item.raw, item.text) { diffOf(item.raw, item.text) }
    val changed = item.raw.isNotBlank() && (diff.dropped > 0 || diff.added > 0)
    Column(Modifier.animateContentSize()) {
        if (changed) {
            Text(
                runs(diff.heard, c), style = HamsType.written, color = c.muted,
                maxLines = 4, overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(18.dp))
        }
        Text(item.text, style = bigFor(item.text.length), color = c.text, maxLines = 12, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(16.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
            Action("Copy") { copyText(context, item.text); model.message = "Copied" }
            Box {
                Action("Rewrite") { menu = true }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = c.surface) {
                    model.styles.forEach { style ->
                        DropdownMenuItem(
                            text = { Text(style.label, style = HamsType.body, color = c.text) },
                            onClick = {
                                menu = false
                                model.run("Rewritten as ${style.label}") { historyRestyle(item.id, style.id) }
                            },
                        )
                    }
                }
            }
            Action("Share") { shareText(context, item.text) }
            Action("Earlier", earlier)
        }
    }
}

/** What was said into the app when there is no history entry to show it from. */
@Composable
private fun Unsaved(text: String) {
    val context = LocalContext.current
    val c = Tokens.colors
    Column {
        Text(text, style = bigFor(text.length), color = c.text, maxLines = 12, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
            Action("Copy") { copyText(context, text) }
            Action("Share") { shareText(context, text) }
            Action("Clear") { TryField.clear() }
        }
    }
}

/** A text action under the words, with a full-size place to tap. */
@Composable
private fun Action(label: String, onClick: () -> Unit) {
    Box(Modifier.heightIn(min = 48.dp).bounceClick(onClick = onClick), contentAlignment = Alignment.CenterStart) {
        Text(label, style = HamsType.bodyStrong.copy(fontSize = 16.sp, fontWeight = FontWeight.SemiBold), color = Tokens.colors.data)
    }
}

private fun shareText(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, null))
}

/** While the mic is open: the words as they come, the level, and how to finish. */
@Composable
private fun Listening(partial: String, level: Float, seconds: Long, locked: Boolean) {
    val c = Tokens.colors
    val clock = "${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}"
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(9.dp).clip(CircleShape).background(c.live))
            Spacer(Modifier.width(8.dp))
            Text(if (locked) "Hands-free · $clock" else "Listening · $clock", style = HamsType.label, color = c.muted)
        }
        Spacer(Modifier.height(16.dp))
        val words = if (partial.isNotBlank()) liveTail(partial, 120) else "Go on, I'm listening."
        Text(words, style = bigFor(words.length), color = c.text, maxLines = 5, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(20.dp))
        LevelBars(level, true, c.voice, Modifier.fillMaxWidth().height(40.dp))
        Spacer(Modifier.height(16.dp))
        Text(
            if (locked) "Hands-free is on. Tap the mic to finish." else "Release to write it · slide up to lock · slide left to cancel",
            style = HamsType.small, color = c.muted,
        )
        if (locked) {
            Spacer(Modifier.height(12.dp))
            Chip("Cancel", onClick = { Hams.engineOrNull?.cancel() })
        }
    }
}

/** The one wide mic. It is pinned above the tab bar, so it never moves under the finger. */
@Composable
internal fun MicButton(ready: Boolean, listening: Boolean, working: Boolean, locked: Boolean, drag: VoiceDrag, onBlocked: () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(50)
    Box(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().height(76.dp).clip(shape)
                .background(if (ready) c.voice else c.voice.copy(alpha = 0.45f))
                .holdToTalk(ready, drag, onBlocked),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            HamsIcon(R.drawable.ic_mic, tint = c.voiceInk, size = 26.dp)
            Spacer(Modifier.width(12.dp))
            Text(
                when {
                    listening && locked -> "Tap to finish"
                    listening -> "Release to write"
                    working -> "Writing…"
                    else -> "Hold to talk"
                },
                style = HamsType.heading.copy(fontSize = 18.sp), color = c.voiceInk,
            )
        }
        // Drawn above the mic without taking room.
        LockHint(listening, locked, drag, Modifier.align(Alignment.TopCenter).offset(y = (-42).dp))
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
            Text("Cancel", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.muted.copy(alpha = 0.4f + 0.6f * drag.left))
        }
        Box(
            Modifier.clip(shape).background(lerp(c.active, c.primary, up)).border(1.dp, c.border, shape).padding(horizontal = 14.dp, vertical = 6.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                if (locked) "Locked" else "↑ Lock",
                style = HamsType.small.copy(fontWeight = FontWeight.SemiBold),
                color = if (up > 0.5f) c.primaryInk else c.text,
            )
        }
    }
}

/** Behind the numbers line: back, then the week. */
@Composable
private fun NumbersPage(model: AppModel, back: () -> Unit) {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 136.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            RoundIcon(R.drawable.ic_back, back, description = "Back to home", size = 48.dp, container = c.surface)
            Spacer(Modifier.width(12.dp))
            Text("Your week", style = HamsType.heading, color = c.text)
        }
        Spacer(Modifier.height(20.dp))
        InsightsBody(model)
    }
}

/** Everything said before, newest first (pinned on top), with a search over all of it. */
@Composable
private fun HistoryPage(model: AppModel, back: () -> Unit) {
    val c = Tokens.colors
    var query by rememberSaveable { mutableStateOf("") }
    var found by remember { mutableStateOf<List<HistoryItem>?>(null) }
    var expanded by remember { mutableLongStateOf(-1L) }
    val version by Hams.dataVersion.collectAsState()

    LaunchedEffect(query, version) {
        delay(if (query.isEmpty()) 0 else 200)
        io { Parse.history(historyJson(query, 300)) }.onSuccess { found = it }
    }

    Column(Modifier.fillMaxSize().padding(start = 20.dp, end = 20.dp, top = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            RoundIcon(R.drawable.ic_back, back, description = "Back to home", size = 48.dp, container = c.surface)
            Spacer(Modifier.width(10.dp))
            Field(query, { query = it }, "", modifier = Modifier.weight(1f), placeholder = "Search what you've said")
        }
        Spacer(Modifier.height(12.dp))
        val list = found.orEmpty()
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 136.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (found != null && list.isEmpty()) {
                item { Muted(if (query.isEmpty()) "Nothing here yet." else "Nothing matches \"$query\".", Modifier.padding(8.dp)) }
            }
            items(list, key = { it.id }) { item ->
                DictationCard(model, item, open = expanded == item.id) { expanded = if (expanded == item.id) -1L else item.id }
            }
            if (query.isEmpty() && list.isNotEmpty()) {
                item {
                    Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                        ConfirmLink("Clear history (keeps pinned)", "Tap again to clear") { model.run("History cleared") { historyClear() } }
                    }
                }
            }
        }
    }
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
