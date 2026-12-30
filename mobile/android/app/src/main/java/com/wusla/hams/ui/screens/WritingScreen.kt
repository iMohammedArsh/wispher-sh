package com.wusla.hams.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/** The two halves of the Writing tab: what Hams should spell right, and how it should sound. */
enum class WritingPart(val label: String) { Words("Words"), Styles("Styles") }

/**
 * Writing (a tab): words and styles on one screen, with a switch at the top that stays put while
 * the part under it scrolls. Each part keeps what was typed and where it was scrolled to.
 */
@Composable
fun WritingScreen(model: AppModel, part: WritingPart, onPart: (WritingPart) -> Unit) {
    val parts = rememberSaveableStateHolder()
    Column(Modifier.fillMaxSize()) {
        Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 4.dp)) {
            Text("Writing", style = HamsType.title, color = Tokens.colors.text)
            Spacer(Modifier.height(14.dp))
            PartSwitch(part, waiting = model.suggestions.isNotEmpty(), onPart)
        }
        Box(Modifier.weight(1f)) {
            parts.SaveableStateProvider(part.name) {
                when (part) {
                    WritingPart.Words -> WordsScreen(model)
                    WritingPart.Styles -> StylesScreen(model)
                }
            }
        }
    }
}

/** A track with the chosen half lifted. A dot on Words says fixes are waiting there. */
@Composable
private fun PartSwitch(selected: WritingPart, waiting: Boolean, onSelect: (WritingPart) -> Unit) {
    val c = Tokens.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(c.active).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        WritingPart.entries.forEach { part ->
            val on = part == selected
            val fill by animateColorAsState(if (on) c.surface else Color.Transparent, label = "part")
            Row(
                Modifier
                    .weight(1f).height(48.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(fill)
                    .semantics { role = Role.Tab; this.selected = on }
                    .bounceClick { onSelect(part) },
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(part.label, style = HamsType.label, color = if (on) c.text else c.muted)
                if (waiting && part == WritingPart.Words) {
                    Spacer(Modifier.width(6.dp))
                    Box(Modifier.size(8.dp).clip(CircleShape).background(c.live))
                }
            }
        }
    }
}
