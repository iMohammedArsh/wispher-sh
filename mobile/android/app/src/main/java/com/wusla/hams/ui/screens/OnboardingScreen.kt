package com.wusla.hams.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.wusla.hams.core.Hams
import com.wusla.hams.core.POPULAR_LANGUAGES
import com.wusla.hams.core.Phase
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.TryField
import com.wusla.hams.ui.TryFieldLifecycle
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.Drawing
import com.wusla.hams.ui.components.Drawings
import com.wusla.hams.ui.components.LevelBars
import com.wusla.hams.ui.components.Sketch
import com.wusla.hams.ui.components.VoiceDrag
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.MicAsk
import com.wusla.hams.ui.micAskAfterRefusal
import com.wusla.hams.ui.micPromptCanBeShownAgain
import com.wusla.hams.ui.openAppSettings
import com.wusla.hams.ui.openKeyboardSettings
import com.wusla.hams.ui.showKeyboardPicker
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

private enum class Step(val counted: String?) {
    Welcome(null), Share(null), Language("language"), Keyboard("keyboard"), Select("keyboard_choose"),
    Mic("microphone"), Model("speech"), Try("try"),
}

/**
 * First run, one thing per screen: hello, the usage-counts question, the languages you speak, turn on
 * the keyboard, switch to it, allow the mic, get the speech pack that suits
 * your languages, then dictate and see what Hams wrote. Steps that are already
 * done are skipped; coming back from Android settings moves on by itself.
 */
@Composable
fun OnboardingScreen(model: AppModel, requestMic: ((Boolean) -> Unit) -> Unit, onDone: () -> Unit) {
    val setup = model.setup
    var step by rememberSaveable { mutableStateOf(Step.Welcome) }
    var micAsk by rememberSaveable { mutableStateOf(MicAsk.Fresh) }
    var confirmSkip by remember { mutableStateOf(false) }
    TryFieldLifecycle()

    fun nextAfter(current: Step): Step = when {
        current < Step.Share && model.usageAvailable && model.settings?.shareUsage == null -> Step.Share
        current < Step.Language && model.settings?.languages.isNullOrEmpty() -> Step.Language
        current < Step.Keyboard && !setup.keyboardEnabled -> Step.Keyboard
        current < Step.Select && !setup.keyboardSelected -> Step.Select
        current < Step.Mic && !setup.micAllowed -> Step.Mic
        current < Step.Model && !setup.speechReady -> Step.Model
        else -> Step.Try
    }

    // Which screens people reach, so we can see where setup loses them. Sent only after a yes.
    LaunchedEffect(step) { step.counted?.let(model::setupStep) }
    fun finish(how: String) {
        model.setupStep(how)
        onDone()
    }

    // A step got done (often in Android settings): move on.
    LaunchedEffect(setup, step) {
        val done = when (step) {
            Step.Keyboard -> setup.keyboardEnabled
            Step.Select -> setup.keyboardSelected
            Step.Mic -> setup.micAllowed
            Step.Model -> setup.speechReady
            else -> false
        }
        if (done) step = nextAfter(step)
    }

    val c = Tokens.colors
    Column(
        Modifier
            .fillMaxSize()
            .background(c.ground)
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .padding(horizontal = 24.dp, vertical = 12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth().height(48.dp)) {
            val dots = Step.entries.filter { it != Step.Share || model.usageAvailable }
            Dots(dots.indexOf(step), dots.size, Modifier.weight(1f))
            // Skipping with things missing leaves a keyboard that can't type: say so first.
            // The question has its own two answers, so no Skip beside them.
            if (step != Step.Try && step != Step.Share) LinkButton("Skip", { if (setup.complete) finish("skipped") else confirmSkip = true }, color = c.muted)
        }

        AnimatedContent(
            step,
            transitionSpec = {
                (slideInHorizontally(tween(320)) { it / 6 } + fadeIn(tween(320))) togetherWith
                    (slideOutHorizontally(tween(200)) { -it / 6 } + fadeOut(tween(160)))
            },
            modifier = Modifier.weight(1f),
            label = "step",
        ) { current ->
            when (current) {
                Step.Welcome -> Page(
                    visual = { Art(Drawings.hello) },
                    title = "Talk, and it's written.",
                    body = "Hold the green button and speak like you normally would. Hams takes out the ums, fixes the punctuation and types it for you. It can all run on this phone, so your voice never has to leave it.",
                ) { PrimaryButton("Get started", { step = nextAfter(Step.Welcome) }, Modifier.fillMaxWidth()) }

                Step.Share -> Page(
                    visual = { Art(Drawings.hello) },
                    title = "Help improve Hams?",
                    body = "Share anonymous counts, so we can see where Hams works and where people get stuck: which setup screen you reach, how often you dictate and in which language, and which features you use.\n\nNever your voice, what you say or type, or your email. You can change this under You, Privacy.",
                ) {
                    QuietButton("Share", { model.answerUsage(true) { step = nextAfter(Step.Share) } }, Modifier.fillMaxWidth())
                    Spacer(Modifier.height(8.dp))
                    QuietButton("No thanks", { model.answerUsage(false) { step = nextAfter(Step.Share) } }, Modifier.fillMaxWidth())
                }

                Step.Language -> LanguagePage(model) { step = nextAfter(Step.Language) }

                Step.Keyboard -> Page(
                    visual = { Art(Drawings.keyboard) },
                    title = "Turn on the Hams keyboard",
                    body = "Android asks you to confirm, because any keyboard can see what you type. Hams reads a few letters around your cursor, to space words properly. To learn how you write, it also keeps the messages you send, on this phone only. You can turn that off under You, My style.",
                ) {
                    val context = LocalContext.current
                    HowTo(
                        "Tap the button below. Android opens its keyboard list.",
                        "Find Hams and switch it on.",
                        "Tap OK on Android's warning.",
                        "Press Back to come here. This screen moves on by itself.",
                    )
                    PrimaryButton("Open keyboard settings", { openKeyboardSettings(context) }, Modifier.fillMaxWidth())
                }

                Step.Select -> Page(
                    visual = { Art(Drawings.choose) },
                    title = "Switch to Hams",
                    body = "Turning it on isn't enough: Android types with one keyboard at a time. Pick Hams from the list. You can switch back any time with the globe key.",
                ) {
                    val context = LocalContext.current
                    HowTo(
                        "Tap the button below. A list of keyboards appears.",
                        "Tap Hams in the list.",
                        "Later, the globe key on any keyboard switches back.",
                    )
                    PrimaryButton("Choose Hams", { showKeyboardPicker(context) }, Modifier.fillMaxWidth())
                }

                Step.Mic -> Page(
                    visual = { Art(Drawings.mic) },
                    title = "Let Hams hear you",
                    body = "The microphone is on only while you hold the button. Nothing is recorded in the background.",
                ) {
                    val context = LocalContext.current
                    if (micAsk == MicAsk.Blocked) {
                        Text("Android won't ask again. Allow it in Hams's app settings → Permissions.", style = HamsType.body, color = c.muted, textAlign = TextAlign.Center)
                        Spacer(Modifier.height(12.dp))
                        PrimaryButton("Open app settings", { openAppSettings(context) }, Modifier.fillMaxWidth())
                    } else {
                        if (micAsk == MicAsk.Retry) {
                            Text("Hams can't hear you without it. It only listens while you hold the button.", style = HamsType.body, color = c.muted, textAlign = TextAlign.Center)
                            Spacer(Modifier.height(12.dp))
                        }
                        PrimaryButton("Allow microphone", {
                            requestMic { granted ->
                                // Read the rationale now, right after the refusal: before the first prompt it is also false.
                                micAsk = if (granted) MicAsk.Fresh else micAskAfterRefusal(micPromptCanBeShownAgain(context))
                                model.refreshSetup()
                            }
                        }, Modifier.fillMaxWidth())
                    }
                }

                Step.Model -> ModelPage(model)

                Step.Try -> TryPage(model) { finish("done") }
            }
        }
    }
    if (confirmSkip) SkipDialog(onSkip = { finish("skipped") }, onStay = { confirmSkip = false })
}

@Composable
private fun SkipDialog(onSkip: () -> Unit, onStay: () -> Unit) {
    val c = Tokens.colors
    Dialog(onDismissRequest = onStay) {
        Panel {
            Text("Skip setup?", style = HamsType.heading, color = c.text)
            Spacer(Modifier.height(8.dp))
            Text(
                "Hams won't type anything until its keyboard is on and chosen, the microphone is allowed and speech is set up. Home keeps a checklist, so you can finish later.",
                style = HamsType.body, color = c.muted,
            )
            Spacer(Modifier.height(20.dp))
            PrimaryButton("Keep going", onStay, Modifier.fillMaxWidth())
            Spacer(Modifier.height(4.dp))
            QuietButton("Skip anyway", onSkip, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun Dots(current: Int, count: Int, modifier: Modifier) {
    val c = Tokens.colors
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        for (i in 0 until count) {
            val width by animateDpAsState(if (i == current) 24.dp else 8.dp, label = "dot")
            Box(Modifier.size(width, 8.dp).clip(RoundedCornerShape(50)).background(if (i <= current) c.primary else c.active))
        }
    }
}

/** A pencil drawing in whatever room the page leaves it. */
@Composable
private fun Art(drawing: Drawing) {
    Sketch(drawing, Modifier.fillMaxSize().padding(vertical = 8.dp))
}

/** Visual on top, a big line and a sentence, the action at the bottom. */
@Composable
private fun Page(
    visual: @Composable () -> Unit,
    title: String,
    body: String,
    actions: @Composable () -> Unit,
) {
    val c = Tokens.colors
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) { visual() }
        Text(title, style = HamsType.hand, color = c.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(14.dp))
        Text(body, style = HamsType.written, color = c.muted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(32.dp))
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) { actions() }
        Spacer(Modifier.height(12.dp))
    }
}

/** "What do you speak?": the phone's languages are picked already; more from the full list. */
@Composable
private fun LanguagePage(model: AppModel, onNext: () -> Unit) {
    val c = Tokens.colors
    var picked by remember { mutableStateOf<List<String>>(emptyList()) }
    var more by remember { mutableStateOf(false) }
    LaunchedEffect(model.languages) {
        if (picked.isEmpty() && model.languages.isNotEmpty()) {
            picked = model.settings?.languages.orEmpty().ifEmpty { model.deviceLanguages().take(2).ifEmpty { listOf("en") } }
        }
    }
    val shown = (picked + model.deviceLanguages() + POPULAR_LANGUAGES).distinct().take(maxOf(12, picked.size))
    Page(
        visual = {
            FlowRow(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                shown.forEach { code ->
                    val on = code in picked
                    Chip(model.lang(code)?.native ?: code, { picked = if (on) picked - code else picked + code }, selected = on)
                }
            }
        },
        title = "What do you speak?",
        body = "Pick every language you dictate in. Hams gets the speech pack that suits them, and writes in the one you use.",
    ) {
        PrimaryButton("Continue", {
            model.saveLanguagesAndGetPack(picked)
            onNext()
        }, Modifier.fillMaxWidth(), enabled = picked.isNotEmpty())
        Spacer(Modifier.height(4.dp))
        LinkButton("More languages", { more = true }, color = c.muted)
    }
    if (more) {
        AddLanguageSheet(model, picked, onPick = { picked = picked + it; more = false }, onDismiss = { more = false })
    }
}

@Composable
private fun ModelPage(model: AppModel) {
    val c = Tokens.colors
    val chosen = model.settings?.model
    val progress = chosen?.let { model.downloads[it] }
    val failure = chosen?.let { model.downloadFailures[it] }
    val info = model.models.firstOrNull { it.id == chosen }
    Page(
        visual = { Art(Drawings.speech) },
        title = "Choose how to start",
        body = "Offline: " + (info?.let { "${it.sizeMb} MB, downloaded once. " } ?: "one download. ") +
            "Your voice never leaves this phone.\n\nHams cloud: nothing to download. Each recording is sent to Hams' server " +
            "to be written and isn't saved there. Needs internet.",
    ) {
        if (progress != null) {
            Text("Downloading… ${(progress * 100).toInt()}%", style = HamsType.section, color = c.text)
            Spacer(Modifier.height(8.dp))
            LinearProgressIndicator(
                progress = { progress }, modifier = Modifier.fillMaxWidth().height(8.dp),
                color = c.data, trackColor = c.active, strokeCap = StrokeCap.Round, gapSize = 0.dp,
                drawStopIndicator = {},
            )
            Spacer(Modifier.height(4.dp))
            Text("You can leave this screen. It keeps going.", style = HamsType.small, color = c.muted)
        } else if (chosen != null) {
            if (failure != null) {
                // Stays until tried again, unlike a toast: someone away from the screen would miss it.
                Text(failure, style = HamsType.body, color = c.negative, textAlign = TextAlign.Center)
                Spacer(Modifier.height(12.dp))
            }
            PrimaryButton(if (failure != null) "Try again" else "Download for offline", { model.download(chosen) }, Modifier.fillMaxWidth())
            Spacer(Modifier.height(4.dp))
            QuietButton("Use Hams cloud, no download", { model.useCloud(true) }, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun TryPage(model: AppModel, onDone: () -> Unit) {
    val c = Tokens.colors
    val status by Hams.status.collectAsState()
    val level by Hams.level.collectAsState()
    val drag = remember { VoiceDrag() }
    val listening = status.phase == Phase.RECORDING
    val working = status.phase == Phase.TRANSCRIBING || status.phase == Phase.POLISHING || status.phase == Phase.DELIVERING
    val ready = model.setup.micAllowed && model.setup.speechReady
    // A dictation counts once it's newer than this page (or than the last "Try again"),
    // whichever way it was made: the orb here, or the keyboard in the field below.
    var since by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var typed by remember { mutableStateOf("") }
    val last = model.recent.firstOrNull { it.createdAt >= since }

    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            if (listening) LevelBars(level, true, c.voice, Modifier.fillMaxWidth().height(64.dp)) else Art(Drawings.hello)
        }
        Text(if (last == null) "Now say something" else "That's Hams.", style = HamsType.hand, color = c.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(14.dp))
        AnimatedVisibility(last == null) {
            val failed = status.message?.takeIf { status.phase == Phase.ERROR && it.isNotBlank() }
            Text(
                failed
                    ?: if (ready) "Hold the green button and talk. Let go when you're done. Try \"um so I'll send it over tomorrow morning\"."
                    else "Finish the steps before to try it.",
                style = HamsType.written, color = if (failed != null) c.negative else c.muted, textAlign = TextAlign.Center,
            )
        }
        if (last != null) {
            Panel(modifier = Modifier.animateContentSize(), padding = PaddingValues(18.dp)) {
                HeardWritten(last.raw, last.text, summary = true)
            }
        } else if (ready && model.setup.keyboardSelected) {
            // The real thing: the same keyboard, in a field, as in any other app.
            Spacer(Modifier.height(16.dp))
            Field(typed, { typed = it }, label = "", placeholder = "Or tap here and use the Hams keyboard")
        }
        Spacer(Modifier.height(24.dp))
        // The same button as on Home, so it is already familiar there.
        if (last == null) {
            MicButton(ready, listening, working, status.locked, drag) {}
            Spacer(Modifier.height(8.dp))
        }
        if (last != null) {
            PrimaryButton("Start using Hams", onDone, Modifier.fillMaxWidth())
            Spacer(Modifier.height(4.dp))
            QuietButton("Try again", {
                since = System.currentTimeMillis()
                typed = ""
                TryField.clear()
            })
        } else {
            LinkButton("Skip for now", onDone, color = c.muted)
        }
        Spacer(Modifier.height(12.dp))
    }
}

/** A short numbered list of what to do on a system screen Hams can't draw on. */
@Composable
private fun HowTo(vararg steps: String) {
    val c = Tokens.colors
    Column(Modifier.fillMaxWidth().padding(bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        steps.forEachIndexed { index, text ->
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("${index + 1}", style = HamsType.small, color = c.data, modifier = Modifier.width(14.dp))
                Text(text, style = HamsType.body, color = c.muted)
            }
        }
    }
}
