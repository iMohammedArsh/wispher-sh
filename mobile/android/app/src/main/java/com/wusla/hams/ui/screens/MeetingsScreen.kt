package com.wusla.hams.ui.screens

import android.content.Context
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.wusla.hams.R
import com.wusla.hams.core.DownloadListener
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Meeting
import com.wusla.hams.core.MeetingNote
import com.wusla.hams.core.Mic
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Phase
import com.wusla.hams.core.SummarySection
import com.wusla.hams.core.Turn
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.SpeechPlace
import com.wusla.hams.ui.askForNotifications
import com.wusla.hams.ui.components.BackBar
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** Room kept at the bottom for the floating tab bar. */
private val BAR_CLEARANCE = 136.dp

/** The download of the two small models that tell voices apart. It goes on if the screen is left. */
private object VoiceDownload {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val _progress = MutableStateFlow<Float?>(null)
    /** 0..1 while downloading. */
    val progress = _progress.asStateFlow()

    fun start(model: AppModel) {
        if (_progress.value != null) return
        _progress.value = 0f
        scope.launch {
            io {
                downloadVoices(object : DownloadListener {
                    override fun onProgress(fraction: Float) {
                        _progress.value = fraction
                    }
                })
            }.onFailure { model.message = it.message }
            _progress.value = null
        }
    }
}

/**
 * Meetings, one thing at a time: the list, setting one up, recording it, and reading one in
 * layers (summary, to-dos, every word).
 */
@Composable
fun MeetingsScreen(model: AppModel, requestMic: ((Boolean) -> Unit) -> Unit, openSettings: (String) -> Unit) {
    val meeting by Hams.meeting.collectAsState()
    val dataVersion by Hams.dataVersion.collectAsState()
    var notes by remember { mutableStateOf<List<MeetingNote>?>(null) }
    var openId by rememberSaveable { mutableStateOf<Long?>(null) }
    var setting by rememberSaveable { mutableStateOf(false) }

    suspend fun load() {
        io { Parse.notes(notesJson("")) }.onSuccess { notes = it }.onFailure { model.message = it.message }
    }
    LaunchedEffect(dataVersion) { load() }
    // It has just been written up: open it.
    LaunchedEffect(meeting?.phase) {
        val ended = meeting ?: return@LaunchedEffect
        if (ended.phase != Phase.DONE) return@LaunchedEffect
        load()
        openId = notes?.firstOrNull()?.id
        setting = false
        ended.message?.takeIf { it.isNotBlank() }?.let { model.message = it }
        Hams.clearMeeting()
        model.refreshCloudUsage(force = true)
    }

    val phase = meeting?.phase
    when {
        phase == Phase.RECORDING -> RecordingPage(meeting?.startedAt ?: 0L, meeting?.message)
        phase == Phase.TRANSCRIBING || phase == Phase.POLISHING || phase == Phase.DELIVERING ->
            WritingPage(summary = phase == Phase.POLISHING)
        else -> {
            val note = notes?.firstOrNull { it.id == openId }
            BackHandler(enabled = note != null || setting) { openId = null; setting = false }
            val problem = meeting?.takeIf { it.phase == Phase.ERROR }?.message
            when {
                note != null -> DetailPage(model, note, openSettings) { openId = null }
                setting -> SetupPage(model, requestMic, openSettings, problem) { setting = false }
                else -> Library(notes, problem, open = { openId = it }) { Hams.clearMeeting(); setting = true }
            }
        }
    }
}

// ---- the list ----------------------------------------------------------------------------------

@Composable
private fun Library(notes: List<MeetingNote>?, problem: String?, open: (Long) -> Unit, start: () -> Unit) {
    val c = Tokens.colors
    LazyColumn(
        Modifier.fillMaxSize().padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Column(Modifier.padding(top = 12.dp)) {
                ScreenTitle("Meetings", "Who said what, what was decided, and who does what next.")
                PrimaryButton("New meeting", start, Modifier.fillMaxWidth(), icon = R.drawable.ic_mic)
                if (problem != null) Text(problem, style = HamsType.body, color = c.negative, modifier = Modifier.padding(top = 12.dp))
            }
        }
        if (notes != null && notes.isEmpty()) {
            item { Muted("No meetings yet. Put the phone on the table and press New meeting.", Modifier.padding(top = 12.dp)) }
        }
        items(notes.orEmpty(), key = { it.id }) { note ->
            Panel(Modifier.bounceClick { open(note.id) }) {
                Text(
                    note.title.ifBlank { if (note.kind == "meeting") "Untitled meeting" else "Voice note" },
                    style = HamsType.section, color = c.text, maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    note.speakers.take(6).forEach { name ->
                        Dot(voiceColour(name, note.speakers))
                        Spacer(Modifier.width(4.dp))
                    }
                    if (note.speakers.isNotEmpty()) Spacer(Modifier.width(4.dp))
                    Text(metaOf(note), style = HamsType.small, color = c.muted)
                }
            }
        }
        item { Spacer(Modifier.height(BAR_CLEARANCE)) }
    }
}

private fun metaOf(note: MeetingNote): String {
    val people = when (note.speakers.size) {
        0 -> ""
        1 -> " · 1 voice"
        else -> " · ${note.speakers.size} voices"
    }
    return "${relativeTime(note.createdAt)} · ${Meeting.length(note.durationMs)}$people"
}

// ---- setting one up ----------------------------------------------------------------------------

@Composable
private fun SetupPage(
    model: AppModel,
    requestMic: ((Boolean) -> Unit) -> Unit,
    openSettings: (String) -> Unit,
    problem: String?,
    back: () -> Unit,
) {
    val context = LocalContext.current
    val c = Tokens.colors
    val prefs = remember { context.getSharedPreferences("hams_meetings", Context.MODE_PRIVATE) }
    var labels by remember { mutableStateOf(prefs.getBoolean("labels", true)) }
    val downloading by VoiceDownload.progress.collectAsState()
    var installed by remember { mutableStateOf<Boolean?>(null) }
    var size by remember { mutableStateOf(34) }
    LaunchedEffect(downloading == null) {
        io { voicesInstalled() to voicesDownloadMb().toInt() }.onSuccess { installed = it.first; size = it.second }
    }
    val setup = model.setup

    fun begin() {
        Hams.warmUpOnce()
        Hams.engineOrNull?.startNote(true, labels && installed == true)
    }

    Column(
        Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.navigationBars).padding(start = 20.dp, end = 20.dp, top = 8.dp),
    ) {
        LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item { BackBar(back, "Meetings") }
            item { ScreenTitle("New meeting", "Put the phone in the middle, where it can hear everyone.") }
            item {
                Panel {
                    if (installed == true) {
                        SwitchRow(
                            "Label who speaks", "Voice 1, Voice 2… worked out on this phone. You can name them afterwards.",
                            labels, { labels = it; prefs.edit().putBoolean("labels", it).apply() },
                        )
                    } else {
                        Text("Label who speaks", style = HamsType.section, color = c.text)
                        Spacer(Modifier.height(4.dp))
                        Muted("Needs a $size MB download, once. It runs on this phone; no audio is saved.")
                        Spacer(Modifier.height(12.dp))
                        val so = downloading
                        if (so != null) {
                            Meter(so, c.data)
                            Spacer(Modifier.height(6.dp))
                            Muted("Downloading ${(so * 100).toInt()}%")
                        } else {
                            QuietButton("Download", { VoiceDownload.start(model) }, enabled = installed != null)
                        }
                    }
                }
            }
            if (model.speechPlace == SpeechPlace.Cloud) {
                item {
                    Panel(color = c.warningBg) {
                        Text(
                            "Speech is on Hams cloud. The free limit is about 20 minutes of talking, so a longer meeting would stop being written. Speech on this phone has no limit.",
                            style = HamsType.body, color = c.warningInk,
                        )
                        LinkButton("Change speech", { openSettings("engine") }, color = c.warningInk)
                    }
                }
            }
            if (!setup.notificationsAllowed) {
                item {
                    Panel {
                        Muted("Allow notifications to see the meeting is recording, and to finish it, from any screen.")
                        LinkButton("Allow notifications", { askForNotifications(context) })
                    }
                }
            }
            if (problem != null) item { Text(problem, style = HamsType.body, color = c.negative) }
            item { Muted("For people in the room: a phone call can't be recorded. Tell people before you record them.") }
        }
        Column(Modifier.padding(top = 12.dp, bottom = 108.dp)) {
            when {
                !setup.speechReady -> PrimaryButton("Set up speech first", { openSettings("model") }, Modifier.fillMaxWidth())
                else -> PrimaryButton(
                    "Start meeting",
                    { if (setup.micAllowed) begin() else requestMic { allowed -> model.refreshSetup(); if (allowed) begin() } },
                    Modifier.fillMaxWidth(), enabled = downloading == null, icon = R.drawable.ic_mic,
                )
            }
        }
    }
}

// ---- recording ---------------------------------------------------------------------------------

@Composable
private fun RecordingPage(startedAt: Long, problem: String?) {
    val c = Tokens.colors
    val level by Hams.level.collectAsState()
    val transcript by Hams.transcript.collectAsState()
    val paused by Mic.paused.collectAsState()
    var elapsed by remember { mutableLongStateOf(0L) }
    LaunchedEffect(startedAt, paused) {
        while (true) {
            val now = if (paused && Mic.pausedSince > 0) Mic.pausedSince else System.currentTimeMillis()
            elapsed = now - startedAt - Mic.pausedTotalMs
            delay(500)
        }
    }
    val speakers = remember(transcript) { Meeting.liveSpeakers(transcript) }
    val turns = remember(transcript) { Meeting.turns(transcript, speakers) }
    val list = rememberLazyListState()
    // Follow the newest words, unless they've scrolled up to read something.
    LaunchedEffect(turns.size) {
        val seen = list.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
        if (turns.isNotEmpty() && seen >= turns.size - 4) list.animateScrollToItem(turns.lastIndex)
    }

    Column(
        Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.navigationBars).padding(horizontal = 20.dp, vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Dot(if (paused) c.faint else c.live)
            Spacer(Modifier.width(8.dp))
            Text(if (paused) "Paused" else "Meeting", style = HamsType.heading, color = c.text)
            Spacer(Modifier.weight(1f))
            Text(Meeting.clock(elapsed), style = HamsType.title, color = c.text)
        }
        Meter(if (paused) 0f else level, c.live)
        if (problem != null) Text(problem, style = HamsType.body, color = c.negative)
        if (speakers.isNotEmpty()) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                speakers.forEach { Speaker(it, speakers) }
            }
        }
        Panel(Modifier.weight(1f)) {
            if (turns.isEmpty()) {
                Muted("The first words appear after about 10 seconds of talking.")
            } else {
                LazyColumn(Modifier.fillMaxWidth(), state = list, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(turns) { TurnView(it, speakers) }
                }
            }
        }
        Text(
            "Saved as you go. You can lock the phone or use other apps.",
            style = HamsType.small, color = c.muted, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth(),
        )
        PrimaryButton("Finish meeting", { Hams.engineOrNull?.finishNote() }, Modifier.fillMaxWidth(), icon = R.drawable.ic_check)
        Row(verticalAlignment = Alignment.CenterVertically) {
            QuietButton(if (paused) "Resume" else "Pause", { if (paused) Mic.resume() else Mic.pause() })
            Spacer(Modifier.weight(1f))
            ConfirmLink("Discard", "Discard the recording?") { Hams.engineOrNull?.discardNote() }
        }
    }
}

@Composable
private fun WritingPage(summary: Boolean) {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            if (summary) "Writing the summary…" else "Finishing the transcript…",
            style = HamsType.heading, color = c.text, textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(8.dp))
        Text("You can leave this screen. A notification says when it's saved.", style = HamsType.body, color = c.muted, textAlign = TextAlign.Center)
    }
}

// ---- reading one -------------------------------------------------------------------------------

private enum class Layer { Summary, ToDos, Transcript }

@Composable
private fun DetailPage(model: AppModel, note: MeetingNote, openSettings: (String) -> Unit, back: () -> Unit) {
    val context = LocalContext.current
    val c = Tokens.colors
    var layer by rememberSaveable(note.id) { mutableStateOf(if (note.summary.isBlank()) Layer.Transcript else Layer.Summary) }
    /** Only this person's lines, in the transcript. */
    var only by rememberSaveable(note.id) { mutableStateOf<String?>(null) }
    var naming by remember(note.id) { mutableStateOf<String?>(null) }
    var writing by remember(note.id) { mutableStateOf(false) }
    var canSummarize by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { io { summariesAvailable() }.onSuccess { canSummarize = it } }
    // A renamed or joined voice is no longer there to filter by.
    if (only != null && only !in note.speakers) only = null

    val turns = remember(note.transcript, note.speakers) { Meeting.turns(note.transcript, note.speakers) }
    val (read, act) = remember(note.summary) { Meeting.layers(Meeting.sections(note.summary)) }
    val toDos = act.sumOf { it.items.size }
    val meta = "${relativeTime(note.createdAt)} · ${Meeting.length(note.durationMs)} · ${note.words} words"

    LazyColumn(
        Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.ime).padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { Box(Modifier.padding(top = 8.dp)) { BackBar(back, "Meetings") } }
        item(key = "title-${note.id}") {
            Column {
                Title(model, note)
                Spacer(Modifier.height(4.dp))
                Text(meta, style = HamsType.small, color = c.muted)
            }
        }
        if (note.speakers.isNotEmpty()) {
            item {
                People(turns, note.speakers, only, pick = { name ->
                    only = if (only == name) null else name
                    if (only != null) layer = Layer.Transcript
                }, rename = { naming = it })
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Chip("Summary", { layer = Layer.Summary }, selected = layer == Layer.Summary)
                Chip(if (toDos > 0) "To-dos · $toDos" else "To-dos", { layer = Layer.ToDos }, selected = layer == Layer.ToDos)
                Chip("Transcript", { layer = Layer.Transcript }, selected = layer == Layer.Transcript)
            }
        }
        when {
            layer == Layer.Transcript -> {
                only?.let { name -> item { LinkButton("Showing only $name · show everyone", { only = null }) } }
                items(turns.filter { only == null || it.speaker == only }) { TurnView(it, note.speakers) }
            }
            note.summary.isBlank() -> item {
                if (canSummarize) {
                    Muted("No summary yet.")
                } else {
                    Column {
                        Muted("A summary and to-dos are written by AI. Turn on AI polish to get them.")
                        LinkButton("Set up AI", { openSettings("ai") })
                    }
                }
            }
            layer == Layer.Summary -> {
                if (read.isEmpty()) item { Muted("Everything from this one is under To-dos.") }
                items(read) { SectionView(it, note.speakers) }
            }
            else -> {
                if (toDos == 0) item { Muted("Nothing to do came out of this one.") }
                items(act) { SectionView(it, note.speakers) }
            }
        }
        item {
            Column(Modifier.padding(top = 8.dp, bottom = BAR_CLEARANCE), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (canSummarize) {
                    QuietButton(
                        if (writing) "Writing…" else if (note.summary.isBlank()) "Write summary" else "Rewrite summary",
                        {
                            writing = true
                            model.run("Summary written") {
                                try {
                                    noteSummarize(note.id)
                                } finally {
                                    writing = false
                                }
                            }
                        },
                        enabled = !writing, icon = R.drawable.ic_wand,
                    )
                    if (model.settings?.aiProvider == "hams") {
                        Muted("Hams cloud writes it. This meeting's words and voice names are sent there when you tap, and aren't saved.")
                    }
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    QuietButton("Copy", { copyText(context, Meeting.markdown(note, meta)); model.message = "Copied" }, icon = R.drawable.ic_copy)
                    QuietButton("Share", { share(context, Meeting.markdown(note, meta)) })
                    ConfirmLink("Delete", "Delete this meeting?") {
                        back()
                        model.run("Meeting deleted") { noteDelete(note.id) }
                    }
                }
            }
        }
    }

    naming?.let { from ->
        NameDialog(from, note.speakers, dismiss = { naming = null }) { to ->
            naming = null
            model.run("Renamed") { noteRenameSpeaker(note.id, from, to) }
        }
    }
}

private fun share(context: Context, text: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    context.startActivity(Intent.createChooser(send, "Share the meeting"))
}

/** The title, changed where it is. Saved on Done, and on leaving. */
@Composable
private fun Title(model: AppModel, note: MeetingNote) {
    val c = Tokens.colors
    val focus = LocalFocusManager.current
    var title by remember(note.id, note.title) { mutableStateOf(note.title) }
    val save by rememberUpdatedState {
        val clean = title.trim()
        if (clean.isNotEmpty() && clean != note.title) model.run { noteRename(note.id, clean) }
    }
    DisposableEffect(note.id) { onDispose { save() } }
    BasicTextField(
        title, { title = it },
        textStyle = HamsType.title.copy(color = c.text),
        cursorBrush = SolidColor(c.text),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { save(); focus.clearFocus() }),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Meeting title" },
        decorationBox = { inner ->
            Box {
                if (title.isEmpty()) Text("Untitled meeting", style = HamsType.title, color = c.faint)
                inner()
            }
        },
    )
}

/** Who spoke, and how much: tap a person to read only them, or give them a name. */
@Composable
private fun People(turns: List<Turn>, speakers: List<String>, only: String?, pick: (String) -> Unit, rename: (String) -> Unit) {
    val c = Tokens.colors
    val shares = remember(turns, speakers) { Meeting.shares(turns, speakers) }
    Panel {
        Row(Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(50)).background(c.active)) {
            shares.filter { it.percent > 0 }.forEach { share ->
                Box(Modifier.weight(share.percent.toFloat()).fillMaxHeight().background(voiceColour(share.name, speakers)))
            }
        }
        Spacer(Modifier.height(8.dp))
        shares.forEach { share ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Row(
                    Modifier.weight(1f).clip(RoundedCornerShape(10.dp))
                        .background(if (only == share.name) c.active else Color.Transparent)
                        .bounceClick { pick(share.name) }
                        .padding(horizontal = 4.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Dot(voiceColour(share.name, speakers))
                    Spacer(Modifier.width(8.dp))
                    Text(share.name, style = HamsType.bodyStrong, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    Spacer(Modifier.width(8.dp))
                    Text("${share.percent}%", style = HamsType.small, color = c.muted)
                }
                LinkButton("Name", { rename(share.name) })
            }
        }
    }
}

@Composable
private fun NameDialog(from: String, speakers: List<String>, dismiss: () -> Unit, save: (String) -> Unit) {
    val c = Tokens.colors
    var name by remember { mutableStateOf(if (from.startsWith("Voice ")) "" else from) }
    Dialog(onDismissRequest = dismiss) {
        Panel {
            Text("Who is $from?", style = HamsType.heading, color = c.text)
            Spacer(Modifier.height(12.dp))
            Field(name, { name = it }, "Name")
            val others = speakers.filter { it != from }
            if (others.isNotEmpty()) {
                SectionTitle("Or the same person as")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    others.forEach { other -> Chip(other, { save(other) }) }
                }
            }
            Spacer(Modifier.height(20.dp))
            PrimaryButton("Save", { save(name.trim()) }, Modifier.fillMaxWidth(), enabled = name.isNotBlank())
            Spacer(Modifier.height(4.dp))
            QuietButton("Cancel", dismiss, Modifier.fillMaxWidth())
        }
    }
}

// ---- small pieces ------------------------------------------------------------------------------

/** One paragraph of the transcript, under the name of who said it. */
@Composable
private fun TurnView(turn: Turn, speakers: List<String>) {
    Column(Modifier.fillMaxWidth()) {
        turn.speaker?.let {
            Speaker(it, speakers)
            Spacer(Modifier.height(2.dp))
        }
        Text(turn.text, style = HamsType.written, color = Tokens.colors.text)
    }
}

@Composable
private fun SectionView(section: SummarySection, speakers: List<String>) {
    val c = Tokens.colors
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(section.heading ?: "Key points", style = HamsType.label, color = c.muted)
        section.items.forEach { item ->
            val (owner, text) = Meeting.ownerOf(item.text, speakers)
            Row {
                if (item.point) {
                    Box(Modifier.padding(top = 8.dp)) { Dot(if (owner != null) voiceColour(owner, speakers) else c.faint, 6) }
                    Spacer(Modifier.width(10.dp))
                }
                Column {
                    if (owner != null) Text(owner, style = HamsType.small, color = voiceColour(owner, speakers))
                    Text(text, style = HamsType.written, color = c.text)
                }
            }
        }
    }
}

@Composable
private fun Speaker(name: String, speakers: List<String>) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Dot(voiceColour(name, speakers))
        Spacer(Modifier.width(6.dp))
        Text(name, style = HamsType.label, color = voiceColour(name, speakers))
    }
}

@Composable
private fun Dot(colour: Color, size: Int = 8) {
    Box(Modifier.size(size.dp).clip(CircleShape).background(colour))
}

@Composable
private fun Meter(fraction: Float, colour: Color) {
    Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(50)).background(Tokens.colors.active)) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).fillMaxHeight().background(colour))
    }
}

/** The six quiet speaker colours, the same as on the Mac. */
@Composable
private fun voiceColour(name: String, speakers: List<String>): Color {
    val colours = if (Tokens.colors.dark) DARK_VOICES else LIGHT_VOICES
    val at = Meeting.colour(name, speakers)
    return if (at == 0) Tokens.colors.muted else colours[at - 1]
}

private val LIGHT_VOICES = listOf(Color(0xFF1F7A50), Color(0xFF2F6FBD), Color(0xFFA8620C), Color(0xFF7A4BB5), Color(0xFFB23A68), Color(0xFF0F7A80))
private val DARK_VOICES = listOf(Color(0xFF5FCF96), Color(0xFF7FB2F0), Color(0xFFE3A85A), Color(0xFFBC9BEA), Color(0xFFEC87AE), Color(0xFF5CC6CC))
