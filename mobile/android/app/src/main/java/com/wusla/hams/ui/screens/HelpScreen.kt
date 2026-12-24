package com.wusla.hams.ui.screens

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.ScreenTitle

/** The contact printed on the privacy page. */
private const val SUPPORT_EMAIL = "wuslateam@gmail.com"

fun appVersion(context: Context): String =
    runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: "unknown"

/**
 * What a bug report needs and nothing more: versions, the phone model and which choices are on.
 * Never dictated text, history, words, keys or the account.
 */
fun diagnosticText(context: Context, model: AppModel): String {
    val s = model.settings
    return listOf(
        "Hams ${appVersion(context)} (Android)",
        "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}, ${Build.SUPPORTED_ABIS.firstOrNull() ?: "?"}",
        "Setup: ${if (model.setup.complete) "complete" else "${model.setup.missing} step(s) missing"}",
        "Speech: ${model.speechPlace}, pack ${s?.model ?: "?"}",
        "Language: ${s?.language ?: "?"} (${s?.languages?.size ?: 0} chosen)",
        "AI polish: ${s?.aiProvider ?: "?"}",
        "Keep history: ${s?.keepHistoryDays?.let { if (it == 0) "no" else "$it days" } ?: "forever"}",
        "Writing rules: ${model.rulesVersion}",
    ).joinToString("\n")
}

/** You → Help: version, a way to report a problem, and where the policies are. */
@Composable
fun HelpArea(model: AppModel, openGuide: () -> Unit) {
    val context = LocalContext.current
    ScreenTitle("Help", "If something isn't working, the report below tells us what we need and nothing you said or wrote.")
    Panel {
        Muted("New here, or lost? A one-minute walk round the app.")
        Spacer(Modifier.height(12.dp))
        PrimaryButton("Show the guide", openGuide, Modifier.fillMaxWidth())
    }
    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("Hams ${appVersion(context)}")
        Spacer(Modifier.height(12.dp))
        QuietButton("Report a problem", { reportProblem(context, model) }, Modifier.fillMaxWidth())
        Spacer(Modifier.height(8.dp))
        QuietButton("Copy diagnostic report", {
            context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("Hams diagnostic report", diagnosticText(context, model)))
            model.message = "Copied. Paste it into your message."
        }, Modifier.fillMaxWidth())
        Spacer(Modifier.height(12.dp))
        Muted("\"Report a problem\" opens an email you read and send yourself. It lists Hams and Android versions, your phone model and which settings are on. Nothing is sent by Hams.")
    }
    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("If dictation doesn't start: check You → Setup check. The keyboard, the microphone and a speech pack all need to be on.")
        Spacer(Modifier.height(10.dp))
        Muted("Privacy policy: hams.wusla.co/privacy")
        Spacer(Modifier.height(10.dp))
        Muted("Typing corrections use word counts from Google Books Ngram (CC BY 3.0) and the SCOWL word lists, as put together by SymSpell.")
        Spacer(Modifier.height(10.dp))
        Muted("Word suggestions in other languages are made from FrequencyWords by Hermit Dave, counted from OpenSubtitles (CC BY-SA 4.0, creativecommons.org/licenses/by-sa/4.0). Hams kept only words in each language's own letters, seen at least three times, at most 30,000 a language.")
    }
}

private fun reportProblem(context: Context, model: AppModel) {
    val body = "What happened? (Please describe it here.)\n\n\n---- Hams diagnostic report ----\n${diagnosticText(context, model)}\n"
    val uri = Uri.parse("mailto:$SUPPORT_EMAIL?subject=${Uri.encode("Hams problem report")}&body=${Uri.encode(body)}")
    try {
        context.startActivity(Intent(Intent.ACTION_SENDTO, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } catch (_: ActivityNotFoundException) {
        model.message = "No email app found. Use \"Copy diagnostic report\" and write to $SUPPORT_EMAIL."
    }
}
