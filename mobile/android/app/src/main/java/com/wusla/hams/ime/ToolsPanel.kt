package com.wusla.hams.ime

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.core.BoxAction
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/** Everything the keyboard can do, by name, over the whole keyboard. */
@Composable
internal fun ToolsPanel(
    groups: List<Tools.Group>,
    /** The rewrite that can still be undone: its button says so. */
    changed: BoxAction?,
    /** Whether sentence endings are suggested: that button says on or off. */
    endings: Boolean,
    onPick: (Tools.Tool) -> Unit,
    onClose: () -> Unit,
) {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(36.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Tools", style = HamsType.section, color = c.text, modifier = Modifier.weight(1f))
            Box(
                Modifier.size(36.dp).clip(CircleShape).clickable(onClick = onClose).semantics { contentDescription = "Close" },
                contentAlignment = Alignment.Center,
            ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 18.dp) }
        }
        // The groups share the height, so a password box with one group doesn't stretch it.
        repeat(MOST_GROUPS) { row ->
            val group = groups.getOrNull(row)
            Column(Modifier.fillMaxWidth().weight(1f).padding(top = 4.dp)) {
                if (group == null) return@Column
                Text(group.title, style = HamsType.small, color = c.muted)
                Spacer(Modifier.height(4.dp))
                Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    group.tools.forEach { tool ->
                        val undo = tool.action != null && tool.action == changed
                        Column(
                            Modifier
                                .weight(1f)
                                .fillMaxHeight()
                                .clip(RoundedCornerShape(HamsShape.key))
                                .background(c.surface)
                                .border(1.dp, c.border, RoundedCornerShape(HamsShape.key))
                                .clickable { onPick(tool) },
                            verticalArrangement = Arrangement.Center,
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            HamsIcon(if (undo) R.drawable.ic_undo else icon(tool), tint = c.text, size = 20.dp)
                            Spacer(Modifier.height(2.dp))
                            val label = when {
                                undo -> "Undo ${tool.label}"
                                tool == Tools.Tool.ENDINGS -> if (endings) "Endings on" else "Endings off"
                                else -> tool.label
                            }
                            Text(label, style = HamsType.label, color = c.text, maxLines = 1)
                        }
                    }
                }
            }
        }
    }
}

private const val MOST_GROUPS = 3

private fun icon(tool: Tools.Tool): Int = when (tool) {
    Tools.Tool.FIX -> R.drawable.ic_wand
    Tools.Tool.POLITE -> R.drawable.ic_person
    Tools.Tool.MINE -> R.drawable.ic_sparkle
    Tools.Tool.CLIPBOARD -> R.drawable.ic_paste
    Tools.Tool.SAVED -> R.drawable.ic_book
    Tools.Tool.LANGUAGES -> R.drawable.ic_globe
    Tools.Tool.EMOJI -> R.drawable.ic_emoji
    Tools.Tool.ENDINGS -> R.drawable.ic_sparkle
    Tools.Tool.SETTINGS -> R.drawable.ic_styles
}
