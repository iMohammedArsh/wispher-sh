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
import androidx.compose.foundation.layout.width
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
import androidx.compose.ui.text.style.TextAlign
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

/** What the AI is told before it studies, in the words the person sees. */
internal fun styleConsent(provider: String) =
    "To write your style, Hams shows about 40 of your recent messages to $provider, once. " +
        "Email addresses, links and long numbers are hidden first. Only a short description is kept, " +
        "and it is saved to your account so your other devices can write like you too. Your messages stay on this phone."

internal fun providerName(id: String): String =
    if (id == "hams") "Hams cloud" else AI_PROVIDERS.firstOrNull { it.first == id }?.second?.substringBefore(" (") ?: "your AI"

/** How Hams writes like you: how far it has got, what it learned, and the switches that control it. */
@Composable
fun MyStyleArea(model: AppModel, openArea: (String) -> Unit) {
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
            if (consent) io { saveSettingsJson(s.edit { put("style_study", true) }.json.toString()) }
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
                    if (!style.canStudy) {
                        Spacer(Modifier.height(8.dp))
                        Muted(
                            when {
                                !style.agreed -> "Say yes below to let Hams study again."
                                !style.aiReady -> "Set up AI to study again."
                                else -> "Hams studies again after a week, once there are about 20 new messages (${style.newMessages} so far)."
                            },
                        )
                    }
                }
            }
            Spacer(Modifier.height(8.dp))
            Muted("In the keyboard, tap Mine to rewrite what you typed in this style, with the mistakes fixed.")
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
                Muted(styleConsent(providerName(s.aiProvider)))
                Spacer(Modifier.height(14.dp))
                if (style.aiReady) {
                    PrimaryButton(if (working) "Studying…" else "Make my style", { study(true) }, enabled = !working)
                } else {
                    PrimaryButton("Set up AI first", { openArea("ai") })
                }
            }
        }
    }
    note?.let {
        Spacer(Modifier.height(10.dp))
        Text(it, style = HamsType.small, color = c.negative)
    }

    if (style.monthWords.isNotEmpty() || style.facts.isNotEmpty()) {
        SectionTitle("What Hams noticed")
        Panel(padding = PaddingValues(20.dp)) {
            if (style.monthWords.isNotEmpty()) {
                var month by remember { mutableStateOf(false) }
                // The month, when the week has nothing repeated yet.
                val words = if (month || style.weekWords.isEmpty()) style.monthWords else style.weekWords
                val top = words.maxOf { it.count }.coerceAtLeast(1)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("Your words", style = HamsType.section, color = c.text)
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        QuietButton("Week", { month = false }, enabled = month && style.weekWords.isNotEmpty())
                        QuietButton("Month", { month = true }, enabled = !month)
                    }
                }
                Spacer(Modifier.height(8.dp))
                words.forEach { w ->
                    Row(Modifier.fillMaxWidth().padding(vertical = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(w.word, style = HamsType.body, color = c.text, maxLines = 1, modifier = Modifier.width(112.dp))
                        Box(Modifier.weight(1f).height(6.dp).clip(RoundedCornerShape(50)).background(c.active)) {
                            Box(Modifier.fillMaxWidth(w.count / top.toFloat()).height(6.dp).clip(RoundedCornerShape(50)).background(c.data))
                        }
                        Text("${w.count}", style = HamsType.small, color = c.muted, modifier = Modifier.width(36.dp), textAlign = TextAlign.End)
                    }
                }
                if (style.freshWords.isNotEmpty()) {
                    Spacer(Modifier.height(8.dp))
                    Text("New this week: ${style.freshWords.joinToString(", ")}", style = HamsType.small, color = c.muted)
                }
            }
            style.facts.forEach { fact ->
                Spacer(Modifier.height(6.dp))
                Text(fact, style = HamsType.small, color = c.muted)
            }
            Spacer(Modifier.height(10.dp))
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
