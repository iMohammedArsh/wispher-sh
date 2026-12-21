package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.core.Counted
import com.wusla.hams.core.InsightPeriod
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import java.text.NumberFormat
import java.time.LocalDate
import java.time.format.TextStyle
import java.util.Locale

/** What you use most: words, styles and apps, this week or all time. Counted on this phone. */
@Composable
fun InsightsArea(model: AppModel) {
    ScreenTitle("Insights", "The words, styles and apps you use most. Counted on this phone; nothing is sent anywhere.")
    InsightsBody(model, openCloud = null)
}

/** The numbers themselves: shown in You → Insights, and behind the line on Home. */
@Composable
fun InsightsBody(model: AppModel, openCloud: (() -> Unit)?) {
    val c = Tokens.colors
    var week by rememberSaveable { mutableStateOf(true) }
    val data = model.insights ?: return Muted("Counting…")
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Chip("This week", { week = true }, selected = week)
        Chip("All time", { week = false }, selected = !week)
    }
    Spacer(Modifier.height(16.dp))
    val period = if (week) data.week else data.allTime
    if (period.dictations == 0L) {
        Panel {
            Muted(if (week) "Nothing dictated in the last 7 days. Say a few things and they show up here." else "Nothing here yet. Dictate a few times and your words show up here.")
        }
        return
    }

    val number = remember { NumberFormat.getIntegerInstance() }
    Text(number.format(period.words), style = HamsType.display.copy(fontSize = 68.sp, lineHeight = 74.sp, letterSpacing = (-2.5).sp), color = c.text, maxLines = 1)
    Text(if (week) "words spoken this week" else "words spoken", style = HamsType.written, color = c.muted)
    if (week) {
        trend(period.words, data.previousWeekWords)?.let {
            Spacer(Modifier.height(6.dp))
            Text(it, style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.data)
        }
        Spacer(Modifier.height(20.dp))
        WeekBars(data.weekDays)
    }

    Spacer(Modifier.height(20.dp))
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).padding(vertical = 16.dp),
    ) {
        Stat(number.format(period.dictations), "dictations", Modifier.weight(1f))
        if (week) Stat("${period.activeDays} of 7", "days you spoke", Modifier.weight(1f))
        model.cloudUsage?.takeIf { model.usesCloud }?.let { usage ->
            Stat(
                number.format(usage.tightest.first.left), "cloud words left",
                Modifier.weight(1f).then(if (openCloud != null) Modifier.bounceClick(onClick = openCloud) else Modifier),
            )
        }
    }
    period.busiestHour?.let {
        Spacer(Modifier.height(12.dp))
        Muted("You talk to Hams most around ${hourLabel(it)}.")
    }

    if (period.topApps.isNotEmpty()) {
        SectionTitle("Where you talk")
        period.topApps.forEach { app ->
            Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(app.name, style = HamsType.written, color = c.text, maxLines = 1, modifier = Modifier.weight(1f))
                Text("${app.count}", style = HamsType.written.copy(fontWeight = FontWeight.Bold), color = c.text)
            }
        }
    }

    SectionTitle(if (week) "Words you said most this week" else "Words you say most")
    Ranking(period.topWords, "Say a word a couple of times and it will show here.") { it }

    SectionTitle("Styles you use most")
    Ranking(period.topStyles, "No styles used yet.") { id ->
        if (id.isEmpty()) "Plain" else model.styles.firstOrNull { it.id == id }?.label ?: id.replaceFirstChar { it.uppercase() }
    }
}

@Composable
private fun Stat(value: String, label: String, modifier: Modifier) {
    val c = Tokens.colors
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, style = HamsType.number.copy(fontSize = 24.sp), color = c.text, maxLines = 1)
        Text(label, style = HamsType.small, color = c.muted)
    }
}

/** "Up 12% on last week", or nothing when last week has nothing to compare with. */
private fun trend(now: Long, before: Long): String? = when {
    before <= 0L -> null
    now == before -> "Same as last week"
    now > before -> "Up ${((now - before) * 100 / before)}% on last week"
    else -> "Down ${((before - now) * 100 / before)}% on last week"
}

private fun hourLabel(hour: Int): String = when {
    hour == 0 -> "12 am"
    hour < 12 -> "$hour am"
    hour == 12 -> "12 pm"
    else -> "${hour - 12} pm"
}

/** Seven bars, oldest to today, each as tall as that day's words. */
@Composable
private fun WeekBars(days: List<Pair<String, Long>>) {
    val c = Tokens.colors
    val busiest = (days.maxOfOrNull { it.second } ?: 0L).coerceAtLeast(1L)
    Row(Modifier.fillMaxWidth().height(130.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
        days.forEachIndexed { index, (date, words) ->
            val name = runCatching { LocalDate.parse(date).dayOfWeek.getDisplayName(TextStyle.SHORT, Locale.getDefault()) }.getOrDefault("")
            Column(Modifier.weight(1f).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Bottom) {
                Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.BottomCenter) {
                    val fraction = if (words == 0L) 0.06f else (words.toFloat() / busiest).coerceIn(0.12f, 1f)
                    Box(
                        Modifier.fillMaxWidth().fillMaxHeight(fraction).clip(RoundedCornerShape(6.dp))
                            .background(if (words == 0L) c.active else if (index == days.lastIndex) c.voice else c.control),
                    )
                }
                Spacer(Modifier.height(4.dp))
                Text(name, maxLines = 1, style = HamsType.small, color = if (index == days.lastIndex) c.text else c.muted)
            }
        }
    }
}

/** A ranked list: the name, a bar as long as its share of the top one, and the count. */
@Composable
private fun Ranking(items: List<Counted>, empty: String, label: (String) -> String) {
    val c = Tokens.colors
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
        if (items.isEmpty()) {
            Muted(empty)
            return@Panel
        }
        val top = items.first().count.coerceAtLeast(1L)
        items.forEach { item ->
            Column(Modifier.fillMaxWidth().padding(vertical = 7.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(label(item.name), style = HamsType.written, color = c.text, maxLines = 1, modifier = Modifier.weight(1f))
                    Spacer(Modifier.width(12.dp))
                    Text("${item.count}", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.muted)
                }
                Spacer(Modifier.height(5.dp))
                Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(c.active)) {
                    Box(Modifier.fillMaxWidth((item.count.toFloat() / top).coerceIn(0.04f, 1f)).fillMaxHeight().clip(RoundedCornerShape(3.dp)).background(c.data))
                }
            }
        }
    }
}
