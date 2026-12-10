package com.wusla.hams.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.wusla.hams.core.io
import org.json.JSONObject
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.SpeechPlace
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.Rule
import com.wusla.hams.ui.components.StepDot
import com.wusla.hams.ui.components.Tone
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.askForNotifications
import com.wusla.hams.ui.micPromptCanBeShownAgain
import com.wusla.hams.ui.openAppSettings
import com.wusla.hams.ui.openKeyboardSettings
import com.wusla.hams.ui.showKeyboardPicker
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

private class Check(val title: String, val hint: String, val done: Boolean, val fix: () -> Unit)

/**
 * Everything Hams needs to type for you, one row each. A row that isn't done
 * says what to do and fixes it when tapped: Home shows this while setup is
 * unfinished, and You → Setup check always does, for when something stops working.
 */
@Composable
fun SetupChecklist(
    model: AppModel,
    requestMic: ((Boolean) -> Unit) -> Unit,
    openArea: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val c = Tokens.colors
    val setup = model.setup
    val pack = model.models.firstOrNull { it.id == model.settings?.model }
    val checks = listOf(
        Check("The Hams keyboard is on", "Turn it on in Android's keyboard settings.", setup.keyboardEnabled) { openKeyboardSettings(context) },
        Check(
            "Hams is the keyboard in use",
            if (setup.keyboardEnabled) "Choose Hams from the list." else "Turn the keyboard on first.",
            setup.keyboardSelected,
        ) { if (setup.keyboardEnabled) showKeyboardPicker(context) else openKeyboardSettings(context) },
        Check("Microphone allowed", "It's only on while you dictate.", setup.micAllowed) {
            requestMic { granted ->
                model.refreshSetup()
                // Refused for good: Android won't show the prompt, so go where it can be turned on.
                if (!granted && !micPromptCanBeShownAgain(context)) openAppSettings(context)
            }
        },
        Check(
            "Notifications allowed",
            "Lets Hams show that it is still listening, with Stop, if the keyboard goes away.",
            setup.notificationsAllowed,
        ) { askForNotifications(context) },
        Check(
            when (model.speechPlace) {
                SpeechPlace.Cloud -> "Speech: Hams cloud"
                SpeechPlace.Server -> "Speech: your server"
                SpeechPlace.Phone -> "Speech pack downloaded"
            },
            (pack?.let { "${it.label}, ${it.sizeMb} MB" } ?: "A speech pack") + ", or Hams cloud with no download.",
            setup.speechReady,
        ) { openArea("model") },
    )
    Panel(modifier, padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        checks.forEachIndexed { index, check ->
            if (index > 0) Rule()
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).bounceClick(enabled = !check.done, onClick = check.fix).padding(vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                StepDot(index + 1, check.done)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(check.title, style = HamsType.written.copy(fontWeight = FontWeight.Medium), color = c.text)
                    if (!check.done) Text(check.hint, style = HamsType.small, color = c.muted)
                }
                if (!check.done) Pill("Fix", Tone.Warning)
            }
        }
    }
}


/** What the Speech check found: three lines, each saying what is ready or what is missing. */
private class SpeechLine(val title: String, val detail: String, val ok: Boolean)

private fun speechLines(json: JSONObject): List<SpeechLine> {
    val engine = json.optString("engine")
    val phone = json.optJSONObject("phone_model")
    val server = json.optJSONObject("server")
    val phoneReady = phone?.optBoolean("installed") == true
    val label = phone?.optString("label").orEmpty()
    val lines = mutableListOf<SpeechLine>()
    lines += SpeechLine(
        "Phone model",
        if (phoneReady) "$label is installed. Live words come from it, and it writes your dictation when no server is set."
        else "$label isn't downloaded. Without it there are no live words. Open Speech pack to download it.",
        phoneReady,
    )
    lines += when {
        engine == "phone" -> SpeechLine("Your server", "Not used: dictation runs on this phone. Set one in Speech engine for Malayalam.", true)
        engine == "cloud" -> SpeechLine("Your server", "Hams cloud is selected.", true)
        server?.optBoolean("reachable") == true && server.optBoolean("hams") -> SpeechLine("Your server", "Reachable, and it is a Hams server.", true)
        server?.optBoolean("reachable") == true -> SpeechLine("Your server", "Reachable, but it isn't a Hams server, so it can't write Malayalam.", false)
        else -> SpeechLine("Your server", server?.optString("error").orEmpty().ifBlank { "Not answering." } + " Is the Mac awake and the server running?", false)
    }
    val languages = json.optJSONArray("languages")
    val speaksMalayalam = (0 until (languages?.length() ?: 0)).any { languages?.optString(it) == "ml" }
    val malayalam = when (json.optString("malayalam")) {
        "ready" -> SpeechLine("Malayalam", "Ready.", true)
        "server_has_no_pack" -> SpeechLine("Malayalam", "Your server has no Malayalam model. Run scripts/get-malayalam-model.sh on the Mac and restart the server.", false)
        "server_unreachable" -> SpeechLine("Malayalam", "Needs your server, which isn't answering. Nothing wrong is written; use Try again when it is back.", false)
        "server_refused" -> SpeechLine("Malayalam", "Your server refused the token. Check it in Speech engine.", false)
        else -> SpeechLine("Malayalam", "This phone can't write Malayalam by itself. Set your server in Speech engine.", false)
    }
    // Only a problem for someone who speaks it; otherwise just information.
    lines += if (speaksMalayalam) malayalam else SpeechLine(malayalam.title, malayalam.detail + " (Add it in Languages to use it.)", true)
    return lines
}

/**
 * Asks the engine what is installed and reachable, and shows it. The server is asked
 * (a network call), so this runs off the main thread and shows "Checking…" first.
 */
@Composable
fun SpeechCheckCard(modifier: Modifier = Modifier) {
    val c = Tokens.colors
    var lines by remember { mutableStateOf<List<SpeechLine>?>(null) }
    var failed by remember { mutableStateOf<String?>(null) }
    var round by remember { mutableStateOf(0) }
    LaunchedEffect(round) {
        lines = null
        failed = null
        io { speechCheck() }
            .onSuccess { lines = speechLines(JSONObject(it)) }
            .onFailure { failed = it.message ?: "The check didn't run." }
    }
    Panel(modifier, padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        when {
            failed != null -> Text(failed.orEmpty(), style = HamsType.small, color = c.muted, modifier = Modifier.padding(vertical = 12.dp))
            lines == null -> Text("Checking…", style = HamsType.small, color = c.muted, modifier = Modifier.padding(vertical = 12.dp))
            else -> lines.orEmpty().forEachIndexed { index, line ->
                if (index > 0) Rule()
                Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    StepDot(index + 1, line.ok)
                    Spacer(Modifier.width(14.dp))
                    Column(Modifier.weight(1f)) {
                        Text(line.title, style = HamsType.written.copy(fontWeight = FontWeight.Medium), color = c.text)
                        Text(line.detail, style = HamsType.small, color = c.muted)
                    }
                    if (!line.ok) Pill("Fix", Tone.Warning)
                }
            }
        }
        Rule()
        Text(
            "Check again", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.text,
            modifier = Modifier.fillMaxWidth().bounceClick { round++ }.padding(vertical = 12.dp),
        )
    }
}
