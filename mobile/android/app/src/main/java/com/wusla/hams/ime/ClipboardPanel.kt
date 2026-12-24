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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay

/** What was copied lately, over the whole keyboard: tap one to paste it. */
@Composable
internal fun ClipboardPanel(
    clips: List<Clip>,
    keeps: Boolean,
    onPaste: (String) -> Unit,
    onPin: (Clip) -> Unit,
    onRemove: (String) -> Unit,
    onClear: () -> Unit,
    onKeep: (Boolean) -> Unit,
    onClose: () -> Unit,
) {
    val c = Tokens.colors
    // "Clear" asks once more, since it can't be undone.
    var sure by remember { mutableStateOf(false) }
    LaunchedEffect(sure) {
        if (sure) {
            delay(3_000)
            sure = false
        }
    }
    Column(
        Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(horizontal = 12.dp, vertical = 8.dp),
    ) {
        Row(Modifier.fillMaxWidth().height(40.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Clipboard", style = HamsType.section, color = c.text, modifier = Modifier.weight(1f))
            Box(
                Modifier.size(40.dp).clip(CircleShape).clickable(onClick = onClose).semantics { contentDescription = "Close" },
                contentAlignment = Alignment.Center,
            ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 18.dp) }
        }
        if (clips.isEmpty()) {
            Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                Text(
                    if (keeps) "What you copy shows here for an hour.\nPin one to keep it." else "Hams isn't keeping what you copy.",
                    style = HamsType.small,
                    color = c.muted,
                )
            }
        } else {
            LazyColumn(Modifier.fillMaxWidth().weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                items(clips, key = { it.text }) { clip -> ClipRow(clip, { onPaste(clip.text) }, { onPin(clip) }, { onRemove(clip.text) }) }
            }
        }
        Spacer(Modifier.height(6.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Word(if (keeps) "Stop keeping copies" else "Keep what I copy") { onKeep(!keeps) }
            Spacer(Modifier.weight(1f))
            if (clips.any { !it.pinned }) {
                Word(if (sure) "Tap again to clear" else "Clear unpinned") {
                    if (sure) onClear()
                    sure = !sure
                }
            }
        }
    }
}

@Composable
private fun ClipRow(clip: Clip, onPaste: () -> Unit, onPin: () -> Unit, onRemove: () -> Unit) {
    val c = Tokens.colors
    val shape = RoundedCornerShape(HamsShape.key + 2.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.surface).border(1.dp, c.border, shape),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            clip.text.trim(),
            style = HamsType.small,
            color = c.text,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).clickable(onClick = onPaste).padding(horizontal = 12.dp, vertical = 10.dp),
        )
        Word(if (clip.pinned) "Unpin" else "Pin", onClick = onPin)
        Spacer(Modifier.width(2.dp))
        Box(
            Modifier.size(36.dp).clip(CircleShape).clickable(onClick = onRemove).semantics { contentDescription = "Remove" },
            contentAlignment = Alignment.Center,
        ) { HamsIcon(R.drawable.ic_close, tint = c.muted, size = 14.dp) }
    }
}

/** A quiet word to tap. */
@Composable
private fun Word(text: String, onClick: () -> Unit) {
    val c = Tokens.colors
    Text(
        text,
        style = HamsType.label,
        color = c.muted,
        maxLines = 1,
        modifier = Modifier.clip(CircleShape).clickable(onClick = onClick).padding(horizontal = 10.dp, vertical = 9.dp),
    )
}
