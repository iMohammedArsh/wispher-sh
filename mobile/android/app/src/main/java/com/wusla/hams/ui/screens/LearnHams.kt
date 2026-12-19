package com.wusla.hams.ui.screens

import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.GuidePrefs
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Parse
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.GuideEvidence
import com.wusla.hams.ui.LessonId
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.Rule
import com.wusla.hams.ui.components.StepDot
import com.wusla.hams.ui.components.Tone
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.guideProgress
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/**
 * "Learn Hams": what to try once Hams works, one row each. A row ticks itself when the
 * person has done it (see GuideLogic.kt); it is worked out from this phone's history,
 * dictionary and one flag, and nothing is sent anywhere. "Hide" puts it away, and a small
 * link brings it back.
 */
@Composable
fun LearnHams(model: AppModel, openArea: (String) -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val c = Tokens.colors
    val version by Hams.dataVersion.collectAsState()
    val status by Hams.status.collectAsState()
    var hidden by remember { mutableStateOf(GuidePrefs.hidden(context)) }
    var history by remember { mutableStateOf<List<Pair<String, String>>?>(null) }

    // Newest 300 dictations: enough to see what was tried, and the same read the search uses.
    LaunchedEffect(version) {
        io { Parse.history(historyJson("", 300)) }.onSuccess { list -> history = list.map { it.text to it.app } }
    }
    val rows = history ?: return
    // Read again whenever a recording starts or ends: that is when the flag may have been set.
    val handsFree = remember(status.phase, status.locked, version) { GuidePrefs.handsFreeSeen(context) }
    val guide = guideProgress(
        GuideEvidence(
            dictations = rows.size,
            handsFreeUsed = handsFree,
            texts = rows.map { it.first },
            apps = rows.map { it.second },
            dictionaryCount = model.dictionary.size,
        ),
    )

    if (hidden) {
        if (!guide.finished) {
            LinkButton("Show the Hams guide (${guide.done} of ${guide.total} done)", {
                GuidePrefs.setHidden(context, false)
                hidden = false
            }, modifier, color = c.muted)
        }
        return
    }

    Panel(modifier, padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                if (guide.finished) "You know Hams" else "Learn Hams · ${guide.done} of ${guide.total}",
                style = HamsType.section, color = c.text, modifier = Modifier.weight(1f),
            )
            LinkButton(if (guide.finished) "Close" else "Hide", {
                GuidePrefs.setHidden(context, true)
                hidden = true
            }, color = c.muted)
        }
        if (guide.finished) {
            Muted("You have tried everything on the list.")
            return@Panel
        }
        guide.lessons.forEachIndexed { index, lesson ->
            Rule()
            val go = lesson.id == LessonId.Teach && !lesson.done
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(16.dp))
                    .bounceClick(enabled = go) { openArea("words") },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(Modifier.weight(1f).padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    StepDot(index + 1, lesson.done)
                    Spacer(Modifier.width(14.dp))
                    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(lesson.title, style = HamsType.written.copy(fontWeight = FontWeight.Medium), color = if (lesson.done) c.muted else c.text)
                        if (!lesson.done) Text(lesson.how, style = HamsType.small, color = c.muted)
                    }
                }
                if (go) Pill("Open Words", Tone.Neutral)
            }
        }
    }
}
