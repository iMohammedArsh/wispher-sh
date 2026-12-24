package com.wusla.hams.ime

import android.view.ContextThemeWrapper
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.emoji2.emojipicker.EmojiPickerView
import androidx.emoji2.emojipicker.RecentEmojiProvider
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/**
 * Emoji over the whole keyboard: Google's picker (categories, skin tones, recent), with
 * the way back to the letters and Delete underneath. It stays open for the next one.
 */
@Composable
internal fun EmojiPanel(
    recent: () -> List<String>,
    onPick: (String) -> Unit,
    onBackspace: () -> Unit,
    onDeleteWord: () -> Unit,
    onClose: () -> Unit,
) {
    val c = Tokens.colors
    val dark = c.ground.luminance() < 0.5f
    val pick by rememberUpdatedState(onPick)
    val recentNow by rememberUpdatedState(recent)
    Column(
        Modifier.fillMaxSize().background(c.ground).pointerInput(Unit) { detectTapGestures { } }.padding(start = 4.dp, end = 4.dp, top = 4.dp, bottom = 8.dp),
    ) {
        // The picker takes its ink from the theme it was made with, so a change of looks makes a new one.
        key(dark) {
            AndroidView(
                modifier = Modifier.fillMaxWidth().weight(1f),
                factory = { context ->
                    val theme = if (dark) android.R.style.Theme_DeviceDefault else android.R.style.Theme_DeviceDefault_Light
                    EmojiPickerView(ContextThemeWrapper(context, theme)).apply {
                        emojiGridColumns = 8
                        setRecentEmojiProvider(object : RecentEmojiProvider {
                            // Saved by whoever types it, which knows what a private box is.
                            override fun recordSelection(emoji: String) = Unit
                            override suspend fun getRecentEmojiList(): List<String> = recentNow()
                        })
                        setOnEmojiPickedListener { pick(it.emoji) }
                    }
                },
            )
        }
        Row(Modifier.fillMaxWidth().height(44.dp).padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Box(
                Modifier.weight(1.4f).fillMaxHeight().clip(RoundedCornerShape(HamsShape.key + 2.dp)).background(c.active)
                    .clickable(onClick = onClose).semantics { contentDescription = "Back to the letters" },
                contentAlignment = Alignment.Center,
            ) { Text("ABC", style = HamsType.label, color = c.text) }
            Box(Modifier.weight(5f))
            RepeatKey(Modifier.weight(1.4f), description = "Delete", onLongPress = onDeleteWord, onTap = onBackspace)
        }
    }
}
