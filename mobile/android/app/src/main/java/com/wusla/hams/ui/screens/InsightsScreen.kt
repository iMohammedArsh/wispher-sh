package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.core.LanguageUse
import com.wusla.hams.core.Wrap
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import java.text.NumberFormat
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale

/** The weekly wrap: the words said most, the languages and the styles. Counted on this phone. */
@Composable
fun InsightsArea(model: AppModel) {
    ScreenTitle("Your week", "What you said most last week, new every Saturday. Counted on this phone; your words are never sent for it.")
    InsightsBody(model)
}

/** Shown in You → Weekly wrap, and behind the line on Home. */
@Composable
fun InsightsBody(model: AppModel) {
    val data = model.insights ?: return Muted("Counting…")
    val wrap = data.wrap
    if (!wrap.empty) {
        WrapView(model, wrap)
        return
    }
    // No wrap yet (a new install, or a week off): how much so far, and when one comes.
    Total(data.weekWords, "words in the last 7 days")
    Spacer(Modifier.height(20.dp))
    WeekBars(data.weekDays)
    Spacer(Modifier.height(20.dp))
    Panel {
        Muted("Your wrap comes out on Saturday: the words you said most, your languages and your styles.")
    }
}

@Composable
private fun Total(words: Long, label: String) {
    val c = Tokens.colors
    val number = remember { NumberFormat.getIntegerInstance() }
    Text(number.format(words), style = HamsType.display.copy(fontSize = 68.sp, lineHeight = 74.sp, letterSpacing = (-2.5).sp), color = c.text, maxLines = 1)
    Text(label, style = HamsType.written, color = c.muted)
}

@Composable
private fun WrapView(model: AppModel, wrap: Wrap) {
    val c = Tokens.colors
    Text("Last week · ${weekRange(wrap.from, wrap.to)}", style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.data)
    Spacer(Modifier.height(4.dp))
    Total(wrap.words, "words spoken")

    if (wrap.languages.isNotEmpty()) {
        SectionTitle("Words you said most")
        wrap.languages.forEach { language ->
            LanguageCard(model, language)
            Spacer(Modifier.height(10.dp))
        }
    }

    SectionTitle("Styles you used")
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
        wrap.styleRows.forEach { style ->
            val name = when (style.name) {
                "mine" -> "My style"
                else -> model.styles.firstOrNull { it.id == style.name }?.label ?: style.name.replaceFirstChar { it.uppercase() }
            }
            Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    name, style = if (style.name == "mine") HamsType.written.copy(fontWeight = FontWeight.Bold) else HamsType.written,
                    color = c.text, maxLines = 1, modifier = Modifier.weight(1f),
                )
                Text(timesLabel(style.count), style = HamsType.small.copy(fontWeight = FontWeight.SemiBold), color = c.muted)
            }
        }
    }
}

/** One language: how often, and its words with the most used one large. */
@Composable
private fun LanguageCard(model: AppModel, language: LanguageUse) {
    val c = Tokens.colors
    Panel(padding = PaddingValues(18.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            val name = language.codes.joinToString(" or ") { code -> model.lang(code)?.name ?: code }
            Text(name, style = HamsType.label, color = c.text, modifier = Modifier.weight(1f))
            Text(timesLabel(language.times), style = HamsType.small, color = c.muted)
        }
        Spacer(Modifier.height(8.dp))
        val top = language.words.firstOrNull()
        if (top == null) {
            Muted("No word came up twice.")
        } else {
            Text(top, style = HamsType.title.copy(fontSize = 34.sp, lineHeight = 42.sp), color = c.data)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                language.words.drop(1).forEach { Text(it, style = HamsType.written, color = c.text) }
            }
        }
    }
}

internal fun timesLabel(count: Long): String = when (count) {
    0L -> "Not used"
    1L -> "Once"
    else -> "${NumberFormat.getIntegerInstance().format(count)} times"
}

/** "19 Dec – 25 Dec". */
internal fun weekRange(from: String, to: String, locale: Locale = Locale.getDefault()): String {
    val format = DateTimeFormatter.ofPattern("d MMM", locale)
    fun day(iso: String) = runCatching { LocalDate.parse(iso).format(format) }.getOrDefault(iso)
    return "${day(from)} – ${day(to)}"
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
