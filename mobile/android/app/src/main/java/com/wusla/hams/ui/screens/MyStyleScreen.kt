package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.AI_PROVIDERS
import com.wusla.hams.core.GuidePrefs
import com.wusla.hams.core.MyStyle
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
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
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.launch

/**
 * What the person reads before saying yes. My style is always written by Hams cloud;
 * [backup] is the person's own AI, asked only once Hams cloud's daily limit is used up.
 */
internal fun styleConsent(backup: String?) =
    "To write your style, Hams shows about 40 of your recent messages to Hams cloud. " +
        "Email addresses, links and long numbers are hidden first. Only a short description is kept, " +
        "and it is saved to your account so your other devices can write like you too. " +
        "After that, each time you use Mine or ✨, a few of your short messages go with it as examples, " +
        "with the same things hidden. " + KEEPS_LEARNING + " You can turn both off under My style. You need no key. " +
        if (backup == null) {
            "After this, words you tap Fix, Polite, Mine or ✨ on are sent to Hams cloud too. Your dictations are not."
        } else {
            "After this, words you tap Mine or ✨ on are sent to Hams cloud too. " + backupNote(backup) +
                " Your dictations are not sent for this."
        }

/** What turning on "Keep learning by itself" means. */
private const val KEEPS_LEARNING =
    "It also keeps learning: once there are about 20 new messages, at most once a day, Hams shows your newest ones " +
        "to Hams cloud again, with rewrites you changed before sending."

/** When the person's own AI is asked instead of Hams cloud. */
internal fun backupNote(backup: String) =
    "Only if Hams cloud's daily limit is used up, your own AI (${providerName(backup)}) gets them instead."

private fun providerName(id: String): String =
    if (id == "hams" || id == "off") "Hams cloud" else AI_PROVIDERS.firstOrNull { it.first == id }?.second?.substringBefore(" (") ?: "your AI"

/** How often a rewrite in their style was good enough to send as it was. */
internal fun keptLine(kept: Int, of: Int) =
    if (of == 1) "You ${if (kept == 1) "sent your last rewrite unchanged" else "changed or undid your last rewrite"}."
    else "You sent $kept of your last $of rewrites unchanged."

/** How Hams writes like you: how far it has got, what it learned, and the switches that control it. */
@Composable
fun MyStyleArea(model: AppModel) {
    val c = Tokens.colors
    val s = model.settings ?: return
    val style = model.myStyle ?: return Muted("Reading…")
    val scope = rememberCoroutineScope()
    var working by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }

    fun study(consent: Boolean) {
        scope.launch {
            working = true
            note = null
            if (consent) io {
                useHamsForStyle()
                saveSettingsJson(s.edit { put("style_study", true); put("style_examples", true); put("style_auto", true) }.json.toString())
            }
            io { studyStyle() }.onFailure { note = it.message ?: "That didn't work." }
            working = false
        }
    }

    ScreenTitle("My style", "Hams learns how you write, on this phone, so it can write like you instead of like everyone.")

    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        SwitchRow(
            "Learn how I write",
            "Keeps the messages you send and dictate on this phone for 30 days. Passwords, private boxes and searches are never kept.",
            s.learnStyle, { v -> model.save { edit { put("learn_style", v) } } },
        )
    }
    Spacer(Modifier.height(12.dp))

    val guide = style.guide
    when {
        guide != null -> {
            Panel(padding = PaddingValues(20.dp)) {
                Text("Your style", style = HamsType.section, color = c.text)
                Spacer(Modifier.height(8.dp))
                val draft = editing
                if (draft == null) {
                    Text(guide, style = HamsType.written, color = c.text)
                } else {
                    Field(draft, { editing = it }, "", singleLine = false)
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        PrimaryButton("Save", {
                            scope.launch {
                                io { editStyleGuide(draft) }.onSuccess { editing = null }.onFailure { note = it.message }
                            }
                        })
                        QuietButton("Cancel", { editing = null })
                    }
                }
                if (editing == null) {
                    Spacer(Modifier.height(14.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        QuietButton("Edit", { editing = guide })
                        QuietButton(if (working) "Studying…" else "Study again", { study(false) }, enabled = style.canStudy && !working)
                    }
                    if (!style.canStudy || style.edited) {
                        Spacer(Modifier.height(8.dp))
                        Muted(
                            when {
                                !style.agreed || style.needsYes -> "Say yes below to let Hams study again."
                                s.styleAuto && style.edited -> "You changed this by hand, so Hams leaves it alone until you tap Study again."
                                s.styleAuto -> "Hams studies again by itself once there are about 20 new messages (${style.newMessages} so far), at most once a day."
                                else -> "Hams studies again after a week, once there are about 20 new messages (${style.newMessages} so far)."
                            },
                        )
                    }
                }
            }
            Spacer(Modifier.height(12.dp))
            Panel(padding = PaddingValues(20.dp)) {
                Text("How close it is", style = HamsType.section, color = c.text)
                Spacer(Modifier.height(8.dp))
                if (style.rewrites == 0) {
                    Muted("Use Mine or ✨ on your keyboard and send the message. Hams counts how many you keep unchanged.")
                } else {
                    Text(keptLine(style.kept, style.rewrites), style = HamsType.written, color = c.text)
                }
                if (style.added.isNotEmpty()) {
                    Spacer(Modifier.height(14.dp))
                    Text("New since the last study", style = HamsType.small, color = c.data)
                    style.added.forEach {
                        Spacer(Modifier.height(4.dp))
                        Text(it, style = HamsType.body, color = c.text)
                    }
                }
            }
            Spacer(Modifier.height(12.dp))
            Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
                SwitchRow(
                    "Keep learning by itself",
                    "Once there are about 20 new messages, at most once a day, your newest ones go to Hams cloud again, " +
                        "with rewrites you changed. Email addresses, links and long numbers are hidden.",
                    s.styleAuto, { v -> model.save { edit { put("style_auto", v) } } },
                )
                SwitchRow(
                    "Copy my own messages",
                    "Each time you use Mine or ✨, a few of your short messages go to the AI with your words, " +
                        "as examples of how you write. Email addresses, links and long numbers are hidden.",
                    s.styleExamples, { v -> model.save { edit { put("style_examples", v) } } },
                )
            }
            Spacer(Modifier.height(8.dp))
            Muted("In the keyboard, tap Mine to rewrite what you typed in this style, with the mistakes fixed.")
            // A style made on another device, and no AI on this one: the yes can be said here.
            if (style.needsYes) {
                Spacer(Modifier.height(12.dp))
                Panel(padding = PaddingValues(20.dp)) {
                    Text("Write Mine with Hams cloud", style = HamsType.section, color = c.text)
                    Spacer(Modifier.height(8.dp))
                    Muted(
                        "Hams cloud needs no key. If you say yes, words you tap ${if (style.ownBackup) "Mine or ✨" else "Fix, Polite, Mine or ✨"} on are sent to it, " +
                            "a few of your short messages go with Mine and ✨ as examples of how you write, " +
                            "and when Hams studies your style again it shows it about 40 of your recent messages. " + KEEPS_LEARNING +
                            " Your dictations are not sent on their own." +
                            if (style.ownBackup) " " + backupNote(s.aiProvider) else "",
                    )
                    Spacer(Modifier.height(14.dp))
                    PrimaryButton("Yes, use Hams cloud", {
                        scope.launch {
                            io {
                                useHamsForStyle()
                                saveSettingsJson(s.edit { put("style_study", true); put("style_examples", true); put("style_auto", true) }.json.toString())
                            }.onFailure { note = it.message }
                        }
                    })
                }
            }
        }
        !style.ready -> {
            Panel(padding = PaddingValues(20.dp)) {
                Text(
                    if (style.messages == 0) "Hams hasn't seen your writing yet" else "Learning how you write…",
                    style = HamsType.section, color = c.text,
                )
                Spacer(Modifier.height(10.dp))
                Box(Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(50)).background(c.active)) {
                    Box(Modifier.fillMaxWidth(style.percent.coerceIn(2, 100) / 100f).height(8.dp).clip(RoundedCornerShape(50)).background(c.data))
                }
                Spacer(Modifier.height(10.dp))
                Text(
                    "${style.messages} messages, ${style.words} words so far." +
                        if (style.daysLeft > 0) " About ${style.daysLeft} more ${if (style.daysLeft == 1) "day" else "days"}." else "",
                    style = HamsType.small, color = c.muted,
                )
                Spacer(Modifier.height(8.dp))
                Muted("Hams needs about a week, 60 messages and 1,500 words. Keep typing and talking as you always do.")
            }
        }
        else -> {
            Panel(padding = PaddingValues(20.dp)) {
                Text("Your style is ready", style = HamsType.section, color = c.text)
                Spacer(Modifier.height(8.dp))
                Muted(styleConsent(s.aiProvider.takeIf { style.ownBackup }))
                Spacer(Modifier.height(14.dp))
                PrimaryButton(if (working) "Studying…" else "Make my style", { study(true) }, enabled = !working)
            }
        }
    }
    note?.let {
        Spacer(Modifier.height(10.dp))
        Text(it, style = HamsType.small, color = c.negative)
    }

    if (style.facts.isNotEmpty()) {
        SectionTitle("What Hams noticed")
        Panel(padding = PaddingValues(20.dp)) {
            style.facts.forEach { fact ->
                Text(fact, style = HamsType.small, color = c.muted)
                Spacer(Modifier.height(6.dp))
            }
            Spacer(Modifier.height(4.dp))
            Text("Worked out on this phone from your messages. It never leaves it.", style = HamsType.small, color = c.muted)
        }
    }

    if (style.messages > 0 || guide != null) {
        SectionTitle("Your data")
        Panel(padding = PaddingValues(20.dp)) {
            Muted("Hams keeps ${style.messages} of your messages on this phone. Forgetting removes them, your style and the copy saved to your account.")
            Spacer(Modifier.height(8.dp))
            ConfirmLink("Forget my style", "Tap again to forget") {
                scope.launch { io { forgetStyle() }.onFailure { note = it.message } }
            }
        }
    }
}

/** Home: the style has enough to learn from, and the person hasn't answered yet. */
@Composable
fun StyleReadyCard(openArea: (String) -> Unit, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    val context = LocalContext.current
    var hidden by remember { mutableStateOf(GuidePrefs.styleOfferHidden(context)) }
    if (hidden) return
    Panel(modifier, color = c.dataSoft, padding = PaddingValues(16.dp)) {
        Text("Your style is ready", style = HamsType.section, color = c.text)
        Spacer(Modifier.height(4.dp))
        Muted("Hams has learned how you write. Let it write like you?")
        Spacer(Modifier.height(12.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            PrimaryButton("See my style", { openArea("mystyle") })
            LinkButton("Not now", {
                GuidePrefs.hideStyleOffer(context)
                hidden = true
            }, color = c.muted)
        }
    }
}
