package com.wusla.hams.ui.screens

import com.wusla.hams.ime.HamsKeyboardService
import androidx.compose.ui.platform.LocalContext
import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.AI_PROVIDERS
import com.wusla.hams.core.Parse
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.SpeechPlace
import com.wusla.hams.ui.components.BackBar
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.Rule
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.components.Tone
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.launch
import org.json.JSONObject

/** You and its settings areas, one at a time: pick an area, change it, go back. */
@Composable
fun SettingsScreen(model: AppModel, area: String?, requestMic: ((Boolean) -> Unit) -> Unit, setArea: (String?) -> Unit) {
    Column(
        Modifier
            .fillMaxSize()
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 136.dp),
    ) {
        when (area) {
            null -> YouIndex(model, setArea)
            else -> {
                BackBar({ setArea(null) }, "You")
                Spacer(Modifier.height(8.dp))
                when (area) {
                    "account" -> AccountArea(model)
                    "languages" -> LanguagesArea(model) { setArea("model") }
                    "model" -> ModelArea(model)
                    "speech" -> CleanUpArea(model)
                    "ai" -> AiArea(model)
                    "engine" -> EngineArea(model)
                    "colour" -> ColourArea()
                    "privacy" -> PrivacyArea(model)
                    "insights" -> InsightsArea(model)
                    "mystyle" -> MyStyleArea(model)
                    "cloud" -> CloudArea(model)
                    "backup" -> BackupArea(model)
                    "help" -> HelpArea(model) { setArea("guide") }
                    "setup" -> {
                        ScreenTitle("Setup check", "Everything Hams needs to type for you. Tap a row that isn't done to fix it.")
                        SetupChecklist(model, requestMic, openArea = { setArea(it) })
                        SectionTitle("Speech check")
                        Muted("Is the speech model here, is your server awake, and can it write Malayalam?")
                        Spacer(Modifier.height(8.dp))
                        SpeechCheckCard()
                        Spacer(Modifier.height(12.dp))
                        SpeechTestCard(model)
                        if (model.rulesVersion > 0) {
                            Muted("Writing rules ${model.rulesVersion}. Hams fetches newer emoji names and voice commands by itself.")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ModelArea(model: AppModel) {
    val c = Tokens.colors
    val s = model.settings ?: return
    ScreenTitle("Speech packs", "Whisper runs on this phone, so your voice never leaves it. Bigger packs are more accurate, especially for languages other than English.")
    // Changed the pack? Say a sentence here to see that it works and how fast it is.
    SpeechTestCard(model, Modifier.padding(bottom = 12.dp))
    if (model.speechPlace == SpeechPlace.Cloud) {
        Panel(modifier = Modifier.padding(bottom = 12.dp)) {
            Muted("You're on Hams cloud, so no pack is needed. A downloaded one takes over when the cloud can't be reached.")
        }
    } else if (!model.setup.speechReady) {
        Panel(modifier = Modifier.padding(bottom = 12.dp)) {
            Muted("Rather not download? Hams cloud writes your recordings on Hams' server instead.")
            Spacer(Modifier.height(8.dp))
            QuietButton("Use Hams cloud", { model.useCloud(true) })
        }
    }
    model.models.forEach { m ->
        val selected = m.id == s.model
        val progress = model.downloads[m.id]
        Panel(modifier = Modifier.padding(bottom = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(m.label, style = HamsType.section, color = c.text)
                Spacer(Modifier.width(8.dp))
                Text("${m.sizeMb} MB", style = HamsType.small, color = c.muted)
                Spacer(Modifier.weight(1f))
                when {
                    selected && m.installed -> Pill("In use", Tone.Positive)
                    selected -> Pill("Selected", Tone.Warning)
                    m.installed -> Pill("Downloaded")
                }
            }
            if (m.recommended || !m.multilingual) {
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (m.recommended) Pill("Best for your languages", Tone.Positive)
                    if (!m.multilingual) Pill("English only")
                }
            }
            Spacer(Modifier.height(6.dp))
            Muted(m.note)
            Spacer(Modifier.height(10.dp))
            if (progress != null) {
                LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth().height(6.dp), color = c.data, trackColor = c.active, strokeCap = androidx.compose.ui.graphics.StrokeCap.Round, gapSize = 0.dp, drawStopIndicator = {})
                Spacer(Modifier.height(4.dp))
                Muted("Downloading… ${(progress * 100).toInt()}%")
            } else {
                model.downloadFailures[m.id]?.let { why ->
                    Text(why, style = HamsType.small, color = c.negative)
                    Spacer(Modifier.height(8.dp))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (!m.installed) PrimaryButton("Download", { model.download(m.id) })
                    if (!selected) QuietButton("Use this", { model.save { edit { put("model", m.id) } } })
                    if (m.installed && !selected) ConfirmLink("Delete", "Delete?") { model.run { deleteModel(m.id) } }
                }
            }
        }
    }
}

@Composable
private fun CleanUpArea(model: AppModel) {
    val s = model.settings ?: return
    val context = LocalContext.current
    val keyboard = remember { context.getSharedPreferences(HamsKeyboardService.PREFS, Context.MODE_PRIVATE) }
    var fixSpelling by remember { mutableStateOf(keyboard.getBoolean(HamsKeyboardService.FIX_SPELLING, true)) }
    ScreenTitle("Clean-up", "What Hams tidies on this phone before anything else.")
    Panel {
        SwitchRow("Fix spelling as I type", "English keys: the right word and missing spaces when you press space. Delete right after brings yours back.", fixSpelling, { v ->
            fixSpelling = v
            keyboard.edit().putBoolean(HamsKeyboardService.FIX_SPELLING, v).apply()
        })
        Rule()
        SwitchRow("Remove filler words", "um, uh, you know, repeated words", s.removeFillers, { v -> model.save { edit { put("remove_fillers", v) } } })
        Rule()
        SwitchRow("Voice commands", "\"new line\", \"new paragraph\", \"scratch that\", \"fire emoji\" → 🔥", s.voiceCommands, { v -> model.save { edit { put("voice_commands", v) } } })
        Rule()
        SwitchRow("Live preview", "See your words appear while you speak. Uses more battery; off if you prefer.", s.livePreview, { v -> model.save { edit { put("live_preview", v) } } })
        Rule()
        SwitchRow("Double-tap for hands-free", "Tap the mic twice to keep recording without holding", s.doubleTapLock, { v -> model.save { edit { put("double_tap_lock", v) } } })
        Rule()
        SwitchRow("Learn from my edits", "Suggest dictionary fixes when you correct a dictation in History", s.learnFromEdits, { v -> model.save { edit { put("learn_from_edits", v) } } })
        Rule()
        SwitchRow("Learn from fixes in the app", "Re-read the field for a minute after inserting and suggest fixes for words you correct there", s.learnFromFields, { v -> model.save { edit { put("learn_from_fields", v) } } })
    }
}

/** Where the speech is turned into text: this phone, Hams cloud, or a server of your own. */
@Composable
private fun EngineArea(model: AppModel) {
    val c = Tokens.colors
    val scope = rememberCoroutineScope()
    var url by remember { mutableStateOf("") }
    var token by remember { mutableStateOf("") }
    var enabled by remember { mutableStateOf(false) }
    var cloud by remember { mutableStateOf(false) }
    // The address and token fields show once "My server" is picked.
    var showServer by remember { mutableStateOf(false) }
    var hasToken by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var result by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }

    fun load() {
        scope.launch {
            io { speechServerJson() }.onSuccess {
                val j = JSONObject(it)
                enabled = j.getBoolean("enabled")
                cloud = j.getBoolean("cloud")
                showServer = enabled
                url = j.optString("url")
                hasToken = j.optBoolean("has_token")
                note = if (j.isNull("fallback_note")) null else j.getString("fallback_note")
            }
        }
    }
    LaunchedEffect(Unit) { load() }

    /** The choice changed: reload this screen and the setup state. */
    fun changed() {
        result = null
        load()
        model.reload()
    }

    ScreenTitle("Speech engine", "Where your voice is turned into text.")
    Panel {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Chip("This phone", {
                scope.launch { io { setCloudSpeech(false) }.onSuccess { changed() } }
            }, selected = !enabled && !cloud && !showServer)
            Chip("Hams cloud", {
                scope.launch { io { setCloudSpeech(true) }.onSuccess { changed() } }
            }, selected = cloud && !showServer)
            Chip("My server", {
                showServer = true
                if (url.isNotBlank()) scope.launch {
                    io { setSpeechServer(url, token) }.fold({ token = ""; changed() }, { result = it.message })
                }
            }, selected = showServer)
        }
        Spacer(Modifier.height(12.dp))
        Muted(
            when {
                showServer -> "Each recording is sent to your server over HTTPS and the server does the work."
                cloud -> "Nothing to download. Each recording is sent to Hams' server over HTTPS, written there and not saved. Needs internet, and has a daily limit. A downloaded speech pack takes over when the cloud can't."
                model.setup.speechReady -> "Your voice never leaves this phone. Works offline."
                else -> "Your voice never leaves this phone. Download a speech pack first (You → Speech pack)."
            },
        )
        if (!showServer) return@Panel
        Spacer(Modifier.height(16.dp))
        Text("Server address", style = HamsType.bodyStrong, color = c.text)
        Spacer(Modifier.height(6.dp))
        Field(url, { url = it }, "Address", placeholder = "https://…")
        Spacer(Modifier.height(12.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Access token", style = HamsType.bodyStrong, color = c.text, modifier = Modifier.weight(1f))
            if (hasToken) Pill("Saved", Tone.Positive)
        }
        Spacer(Modifier.height(6.dp))
        Field(token, { token = it }, if (hasToken) "Replace token" else "Paste the token", secret = true)
        Spacer(Modifier.height(4.dp))
        Muted("Stored encrypted with a key held by Android's secure hardware. It is only ever sent to this address.")
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PrimaryButton("Use this server", {
                scope.launch {
                    io { setSpeechServer(url, token) }.fold({ token = ""; changed(); result = "Saved. Dictations now go to your server." }, { result = it.message })
                }
            }, enabled = url.isNotBlank())
            QuietButton(if (busy) "Testing…" else "Test", {
                busy = true
                result = null
                scope.launch {
                    result = io { testSpeechServer(url, token) }.fold({ it }, { it.message ?: "Failed" })
                    busy = false
                }
            }, enabled = !busy && url.isNotBlank())
        }
        result?.let {
            Spacer(Modifier.height(8.dp))
            Muted(it)
        }
    }
    note?.let {
        Spacer(Modifier.height(12.dp))
        Panel {
            Text("The last one ran on this phone", style = HamsType.bodyStrong, color = c.text)
            Muted(it)
        }
    }
}

@Composable
private fun AiArea(model: AppModel) {
    val c = Tokens.colors
    val s = model.settings ?: return
    val scope = rememberCoroutineScope()
    var menu by remember { mutableStateOf(false) }
    var key by remember { mutableStateOf("") }
    var testResult by remember { mutableStateOf<String?>(null) }
    var testing by remember { mutableStateOf(false) }
    var aiModel by remember(s.aiProvider) { mutableStateOf(s.aiModel) }
    var baseUrl by remember(s.aiProvider) { mutableStateOf(s.aiBaseUrl) }
    var defaultModel by remember { mutableStateOf("") }
    val provider = AI_PROVIDERS.firstOrNull { it.first == s.aiProvider } ?: AI_PROVIDERS.first()

    LaunchedEffect(s.aiProvider) {
        io { defaultAiModel(s.aiProvider) }.onSuccess { defaultModel = it }
    }

    ScreenTitle("AI polish", "Off by default. When on, the cleaned-up text (never audio) is sent to the one you choose. Hams cloud needs no key; the others use your own.")
    Panel {
        Text("Provider", style = HamsType.bodyStrong, color = c.text)
        Spacer(Modifier.height(8.dp))
        Column {
            QuietButton(provider.second, { menu = true })
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                AI_PROVIDERS.forEach { (id, label, _) ->
                    DropdownMenuItem(text = { Text(label) }, onClick = {
                        menu = false
                        model.save { editAi { put("provider", id); put("model", "") } }
                    })
                }
            }
        }
        if (provider.first != "off") {
            if (provider.third) {
                Spacer(Modifier.height(16.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("API key", style = HamsType.bodyStrong, color = c.text, modifier = Modifier.weight(1f))
                    if (s.hasApiKey) Pill("Saved", Tone.Positive) else Pill("Needed", Tone.Warning)
                }
                Spacer(Modifier.height(6.dp))
                Field(key, { key = it }, if (s.hasApiKey) "Replace key" else "Paste your key", secret = true)
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PrimaryButton("Save key", { model.setApiKey(provider.first, key); key = "" }, enabled = key.isNotBlank())
                    if (s.hasApiKey) ConfirmLink("Remove key", "Remove?") { model.setApiKey(provider.first, "") }
                }
                Spacer(Modifier.height(4.dp))
                Muted("Stored encrypted with a key held by Android's secure hardware.")
            }
            if (provider.first == "custom" || provider.first == "ollama") {
                Spacer(Modifier.height(12.dp))
                Field(baseUrl, { baseUrl = it }, "Server URL", placeholder = "http://192.168.1.10:11434/v1")
            }
            Spacer(Modifier.height(12.dp))
            // Hams cloud chooses its own model.
            if (provider.first != "hams") {
                Field(aiModel, { aiModel = it }, "Model", placeholder = defaultModel.ifEmpty { "Recommended" })
                Spacer(Modifier.height(8.dp))
            } else {
                Muted("Nothing to set up. There is a daily limit.")
                Spacer(Modifier.height(8.dp))
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (provider.first != "hams") QuietButton("Save", { model.save { editAi { put("model", aiModel.trim()); put("base_url", baseUrl.trim()) } } })
                QuietButton(if (testing) "Testing…" else "Test", {
                    testing = true
                    testResult = null
                    scope.launch {
                        testResult = io { testAi() }.fold({ "Works: $it" }, { it.message ?: "Failed" })
                        testing = false
                    }
                }, enabled = !testing)
            }
            testResult?.let {
                Spacer(Modifier.height(8.dp))
                Muted(it)
            }
        }
    }
    if (provider.first != "off") {
        Spacer(Modifier.height(12.dp))
        Panel {
            Text("Skip AI for short dictations", style = HamsType.bodyStrong, color = c.text)
            Muted("Dictations under ${s.smartSkipWords} words are only cleaned up locally: instant, and nothing is sent.")
            Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(0, 4, 8, 15).forEach { n ->
                    Chip(if (n == 0) "Never" else "$n words", { model.save { editAi { put("smart_skip_words", n) } } }, selected = s.smartSkipWords == n)
                }
            }
        }
    }
}

@Composable
private fun PrivacyArea(model: AppModel) {
    ScreenTitle("Privacy")
    Panel {
        Muted("By default your voice is transcribed on this phone by Whisper. Audio is kept in memory only while you dictate and is never saved. It leaves the phone only if you choose Hams cloud or your own server (You → Speech engine): then each recording is sent there over HTTPS. Hams cloud writes it and doesn't save it. In a meeting, who is speaking is worked out on this phone; only the words and the voice names are kept.")
        Spacer(Modifier.height(10.dp))
        Muted("History, your dictionary and snippets are stored only on this phone and excluded from backups.")
        Spacer(Modifier.height(10.dp))
        Muted("Your account holds your email, your name if you give one, your signed-in devices and whether you want product news. Nothing you say or type is part of it.")
        Spacer(Modifier.height(10.dp))
        Muted("AI polish is off unless you turn it on. Then only the cleaned-up text goes to the provider you picked, using your key.")
        Spacer(Modifier.height(10.dp))
        Muted("The keyboard reads the few characters before the cursor to space words correctly, and never works in password fields.")
    }
    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("Full policy: hams.wusla.co/privacy")
    }
    val s = model.settings
    if (s != null && model.usageAvailable) {
        Spacer(Modifier.height(12.dp))
        Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
            SwitchRow(
                "Share anonymous usage counts",
                "Which setup screens you reached, that you dictated, roughly how long, the style, languages, speech engine and which features you use. Never what you said or typed, and not linked to your account.",
                s.shareUsage == true, { v -> model.save { edit { put("share_usage", v) } } },
            )
        }
    }
    YourDataSection(model)
}

private val KEEP_CHOICES = listOf<Pair<String, Int?>>("Forever" to null, "90 days" to 90, "30 days" to 30, "7 days" to 7, "Don't keep" to 0)

/** Keep history for how long, take a copy, or delete everything. */
@Composable
private fun YourDataSection(model: AppModel) {
    val s = model.settings ?: return
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    var exporting by remember { mutableStateOf(false) }
    // Where the file goes is the person's choice: the system's "save as" screen, no storage permission.
    fun write(json: Boolean, uri: android.net.Uri?) {
        if (uri == null) return
        exporting = true
        scope.launch {
            val done = io { exportData(json) }.mapCatching { text ->
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                    context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray()) } ?: error("Couldn't save the file.")
                }
            }
            model.message = if (done.isSuccess) "Exported" else (done.exceptionOrNull()?.message ?: "Couldn't export")
            exporting = false
        }
    }
    val saveMarkdown = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.CreateDocument("text/markdown"),
    ) { write(false, it) }
    val saveJson = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.CreateDocument("application/json"),
    ) { write(true, it) }

    SectionTitle("Your data")
    Panel {
        Text("Keep history", style = HamsType.written, color = Tokens.colors.text)
        Spacer(Modifier.height(8.dp))
        androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            KEEP_CHOICES.forEach { (label, days) ->
                Chip(label, { model.save { edit { put("keep_history_days", days ?: JSONObject.NULL) } } }, selected = s.keepHistoryDays == days)
            }
        }
        Spacer(Modifier.height(8.dp))
        Muted(
            when (s.keepHistoryDays) {
                null -> "Dictations stay until you delete them."
                0 -> "Nothing is saved to History, and what is there now was deleted. Hams still types what you say."
                else -> "Dictations older than ${s.keepHistoryDays} days are deleted. Pinned ones and notes stay."
            },
        )
    }
    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("A copy of your dictations, notes, words and snippets. You choose where it is saved.")
        Spacer(Modifier.height(10.dp))
        QuietButton(if (exporting) "Exporting…" else "Export as text", {
            scope.launch { saveMarkdown.launch("Hams export ${io { today() }.getOrDefault("")}.md") }
        }, Modifier.fillMaxWidth(), enabled = !exporting)
        Spacer(Modifier.height(8.dp))
        QuietButton("Export as JSON", {
            scope.launch { saveJson.launch("Hams export ${io { today() }.getOrDefault("")}.json") }
        }, Modifier.fillMaxWidth(), enabled = !exporting)
    }
    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("Delete everything on this phone: history, notes, words, snippets, copied text, saved keys and downloaded speech packs. Your settings and sign-in stay.")
        Spacer(Modifier.height(10.dp))
        ConfirmLink("Delete everything", "Tap again to delete for good") {
            context.getSharedPreferences(HamsKeyboardService.PREFS, Context.MODE_PRIVATE).edit()
                .remove(HamsKeyboardService.KEPT_WORDS).remove(HamsKeyboardService.RECENT_EMOJI)
                .remove(HamsKeyboardService.CLIPS).apply()
            model.run("Everything deleted") { eraseEverything() }
        }
    }
}

/** The Hams cloud meters on a screen of their own (Home's line opens it). */
@Composable
private fun CloudArea(model: AppModel) {
    LaunchedEffect(Unit) { model.refreshCloudUsage(force = true) }
    ScreenTitle("Hams cloud", "Words Hams cloud has written from your voice. It is one pool for your phone and your Mac.")
    val usage = model.cloudUsage
    if (usage != null && model.usesCloud) {
        CloudCard(usage)
    } else {
        Muted("Nothing to show. These meters appear while Hams cloud is your speech engine or your AI polish.")
    }
    Spacer(Modifier.height(12.dp))
    Muted("The session starts with the words you say and lasts 5 hours; the week lasts 7 days. Speech on this phone, your own server and your own AI key never count.")
}
