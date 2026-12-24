package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.core.AI_PROVIDERS
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Stats
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.components.UsageMeters
import com.wusla.hams.ui.components.ValueRow
import com.wusla.hams.ui.openKeyboardSettings
import com.wusla.hams.ui.theme.AppearanceStore
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Palette
import com.wusla.hams.ui.theme.Tokens
import java.text.NumberFormat
import java.time.LocalDate

/** You: what Hams has written for you, your words, and every setting, one tap deep. */
@Composable
fun YouIndex(model: AppModel, setArea: (String) -> Unit) {
    val context = LocalContext.current
    val c = Tokens.colors
    val s = model.settings ?: return
    val modelLabel = model.models.firstOrNull { it.id == s.model }?.let { if (it.installed) it.label else "${it.label} · not downloaded" } ?: s.model
    val mine = s.languages.mapNotNull { model.lang(it)?.native }
    val languages = when {
        mine.isEmpty() -> "Add yours"
        mine.size <= 2 -> mine.joinToString(" · ")
        else -> mine.take(2).joinToString(" · ") + " +${mine.size - 2}"
    }
    val provider = AI_PROVIDERS.firstOrNull { it.first == s.aiProvider }?.second?.substringBefore(" (") ?: s.aiProvider

    Text("You", style = HamsType.display.copy(fontSize = HamsType.title.fontSize * 1.15f), color = c.text, modifier = Modifier.padding(top = 12.dp, bottom = 16.dp))

    val account by Hams.account.collectAsState()
    account?.let {
        Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
            ValueRow("Account", "", { setArea("account") }, it.email, icon = R.drawable.ic_person)
        }
        Spacer(Modifier.height(12.dp))
    }

    // Hams cloud has limits, so the person can see where they are. Only while cloud is in use.
    LaunchedEffect(Unit) { model.refreshCloudUsage() }
    val usage = model.cloudUsage
    if (model.usesCloud && usage != null) {
        CloudCard(usage)
        Spacer(Modifier.height(12.dp))
    }

    model.stats?.let { StatsCard(it) }

    Spacer(Modifier.height(12.dp))
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        ValueRow(
            "My style", if (model.myStyle?.guide != null) "Learned" else if (model.myStyle?.ready == true) "Ready" else "",
            { setArea("mystyle") }, "Hams learns how you write, so it can write like you", icon = R.drawable.ic_wand,
        )
        ValueRow("Weekly wrap", "", { setArea("insights") }, "Last week's top words, languages and styles", icon = R.drawable.ic_sparkle)
        ValueRow("Backup", "", { setArea("backup") }, "Save your dictations and streak to a file, or restore them", icon = R.drawable.ic_shield)
    }

    // The switch people look for first: words appearing while you speak.
    Spacer(Modifier.height(12.dp))
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        SwitchRow(
            "Show words while I speak", "Live words on the talk card and the keyboard. Uses more battery.",
            s.livePreview, { v -> model.save { edit { put("live_preview", v) } } },
        )
        SwitchRow(
            "Type as I speak",
            if (s.speechEngine == "local") "Each sentence appears in the box while you talk, then Hams tidies it. Needs Hams cloud or your server: turn one on under Speech engine."
            else "Each sentence appears in the box while you talk, then Hams tidies it when you stop.",
            s.typeWhileSpeaking, { v -> model.save { edit { put("type_while_speaking", v) } } },
        )
    }

    SectionTitle("Make it yours")
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        ValueRow("AI polish", if (s.aiProvider == "off") "Off" else provider, { setArea("ai") }, icon = R.drawable.ic_sparkle)
        val look by AppearanceStore.state.collectAsState()
        ValueRow(
            "Colour", look.hue?.let { Palette.nameOf(it) } ?: "Forest", { setArea("colour") },
            "Any colour you like, for the app and the keyboard", icon = R.drawable.ic_mark,
        )
    }

    SectionTitle("Speech")
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        ValueRow("Languages", languages, { setArea("languages") }, icon = R.drawable.ic_globe)
        ValueRow("Speech pack", modelLabel, { setArea("model") }, "For dictating on this phone", icon = R.drawable.ic_mic)
        ValueRow("Speech engine", "", { setArea("engine") }, "This phone, Hams cloud, or your server", icon = R.drawable.ic_globe)
        ValueRow("Clean-up", "", { setArea("speech") }, "Fillers, voice commands, hands-free", icon = R.drawable.ic_wand)
    }

    SectionTitle("Phone")
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        ValueRow(
            "Setup check", if (model.setup.complete) "All good" else "${model.setup.missing} to fix", { setArea("setup") },
            "Keyboard, mic and speech pack", icon = R.drawable.ic_shield,
        )
        ValueRow("Keyboard", "", { openKeyboardSettings(context) }, "Turn Hams on or off in Android settings", icon = R.drawable.ic_keyboard)
        ValueRow("Privacy", "", { setArea("privacy") }, "What stays on this phone, and your data", icon = R.drawable.ic_shield)
        ValueRow("Help", "", { setArea("help") }, "Report a problem", icon = R.drawable.ic_sparkle)
    }

    Text(
        "Hams by Wusla", style = HamsType.small, color = c.faint,
        modifier = Modifier.fillMaxWidth().padding(top = 28.dp), textAlign = androidx.compose.ui.text.style.TextAlign.Center,
    )
}

/** Words used on Hams cloud in this session and this week: the same for every device on the account. */
@Composable
fun CloudCard(usage: com.wusla.hams.core.CloudUsage) {
    val c = Tokens.colors
    Panel(padding = PaddingValues(20.dp)) {
        Text("Hams cloud", style = HamsType.bodyStrong, color = c.text)
        Spacer(Modifier.height(14.dp))
        UsageMeters(usage)
        Spacer(Modifier.height(14.dp))
        Text("Speech on this phone and your own AI key are unlimited.", style = HamsType.small, color = c.faint)
    }
}

/** Three numbers and the last sixteen weeks, one square a day. */
@Composable
private fun StatsCard(stats: Stats) {
    val c = Tokens.colors
    val number = remember { NumberFormat.getIntegerInstance() }
    Panel(color = c.primary.takeIf { !c.dark } ?: c.surface, padding = PaddingValues(20.dp)) {
        val ink = if (c.dark) c.text else c.primaryInk
        val soft = if (c.dark) c.muted else c.primaryInk.copy(alpha = 0.7f)
        Row(Modifier.fillMaxWidth()) {
            Figure(number.format(stats.totalWords), "words written", ink, soft, Modifier.weight(1f))
            Figure("${stats.minutesSaved}", "minutes saved", ink, soft, Modifier.weight(1f))
            Figure("${stats.currentStreak}", "day streak", ink, soft, Modifier.weight(1f))
        }
        Spacer(Modifier.height(18.dp))
        Activity(stats.activity)
    }
}

@Composable
private fun Figure(value: String, label: String, ink: androidx.compose.ui.graphics.Color, soft: androidx.compose.ui.graphics.Color, modifier: Modifier) {
    Column(modifier) {
        Text(value, style = HamsType.number, color = ink)
        Text(label, style = HamsType.small, color = soft)
    }
}

/** 16 weeks × 7 days. Empty days are faint; busier days glow mint. */
@Composable
private fun Activity(activity: Map<String, Long>) {
    val c = Tokens.colors
    val today = remember { LocalDate.now() }
    // Align columns to weeks starting Monday, ending with this week.
    val start = remember(today) { today.minusDays((today.dayOfWeek.value - 1).toLong()).minusWeeks(WEEKS - 1L) }
    val busiest = (activity.values.maxOrNull() ?: 0L).coerceAtLeast(1L)
    val empty = if (c.dark) c.active else c.primaryInk.copy(alpha = 0.12f)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        for (week in 0 until WEEKS) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for (day in 0 until 7) {
                    val date = start.plusDays((week * 7 + day).toLong())
                    val words = activity[date.toString()] ?: 0L
                    val color = when {
                        date.isAfter(today) -> empty.copy(alpha = empty.alpha * 0.4f)
                        words == 0L -> empty
                        else -> lerp(c.mint.copy(alpha = 0.45f), c.mint, (words.toFloat() / busiest).coerceIn(0f, 1f))
                    }
                    Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(3.dp)).background(color))
                }
            }
        }
    }
    Spacer(Modifier.height(4.dp))
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
        Text("Last $WEEKS weeks", style = HamsType.small, color = if (c.dark) c.faint else c.primaryInk.copy(alpha = 0.6f))
    }
}

private const val WEEKS = 16
