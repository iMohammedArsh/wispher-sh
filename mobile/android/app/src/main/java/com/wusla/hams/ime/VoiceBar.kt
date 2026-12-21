package com.wusla.hams.ime

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.toAndroidRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.R
import com.wusla.hams.core.DictationKind
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Mic
import com.wusla.hams.core.Phase
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.LevelBars
import com.wusla.hams.ui.components.liveTail
import com.wusla.hams.ui.components.rememberReducedMotion
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlin.math.sqrt

/**
 * The floating voice bar: while Hams listens the keyboard folds away, and this floats at the
 * bottom of the screen instead, so the chat and the box stay in view. A bubble holds the words
 * as they come; under it a pill holds the level bars and the controls, with a soft glow that
 * follows the voice.
 *
 *   ┌ words so far… ─────────────────────────┐
 *   └────────────────────────────────────────┘
 *   (✕)  ▂▃▅▇▅▃▂▃▅  0:07  (❚❚)  (✓)
 *
 * It always has the same height, so the app behind never jumps while it is up. The keyboard
 * service is told where it is, so Android gives the rest of the screen back to the app.
 */
@Composable
fun VoiceBar(
    service: HamsKeyboardService,
    phase: Phase,
    kind: DictationKind,
    locked: Boolean,
    paused: Boolean,
    partial: String,
    liveWords: Boolean,
    showWords: Boolean,
    level: Float,
    seconds: Long,
    copied: Boolean,
    /** Hams cloud is nearly used up: said in the bubble until the first words come. */
    note: String? = null,
    onNotice: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = Tokens.colors
    val view = LocalView.current
    val engine = Hams.engineOrNull
    val still = rememberReducedMotion()

    val recording = phase == Phase.RECORDING
    val working = phase == Phase.TRANSCRIBING || phase == Phase.POLISHING || phase == Phase.DELIVERING
    val wrote = phase == Phase.DONE

    // The words stay in the bubble through the writing that follows, a little dimmer.
    var heard by remember { mutableStateOf("") }
    LaunchedEffect(partial, recording) {
        if (recording && partial.isBlank()) heard = "" else if (partial.isNotBlank()) heard = partial
    }

    // Speech sits low on a 0..1 scale: the root lifts it so quiet talkers still move the glow.
    val voice = if (recording && !paused) sqrt(level.coerceIn(0f, 1f)) else 0f
    val glow by animateFloatAsState(
        if (still && recording) 0.35f else voice,
        spring(stiffness = Spring.StiffnessMediumLow),
        label = "glow",
    )

    DisposableEffect(Unit) { onDispose { service.setFloatingBounds(null) } }

    Column(
        modifier
            .fillMaxWidth()
            .onGloballyPositioned { service.setFloatingBounds(it.boundsInWindow().toAndroidRect()) }
            // The gaps around the bubble and pill belong to the bar: a tap there must not press a key behind.
            .pointerInput(Unit) { detectTapGestures { } }
            .padding(start = 12.dp, end = 12.dp, bottom = 14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        // The words.
        val bubble = RoundedCornerShape(22.dp)
        Box(
            Modifier
                .fillMaxWidth()
                .height(56.dp)
                .clip(bubble)
                .background(c.surface)
                .border(1.dp, c.border, bubble)
                .padding(horizontal = 16.dp),
            contentAlignment = Alignment.CenterStart,
        ) {
            when {
                !showWords -> Text("Listening…", style = HamsType.written.copy(fontSize = 16.sp, lineHeight = 22.sp), color = c.faint)
                heard.isBlank() -> Text(
                    when {
                        note != null && recording -> note
                        kind == DictationKind.COMMAND -> "Say what to change…"
                        liveWords -> "Say something…"
                        else -> "Listening… Each sentence shows once you pause."
                    },
                    style = HamsType.written.copy(fontSize = 16.sp, lineHeight = 22.sp), color = c.faint,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                else -> Text(
                    liveTail(heard, 70),
                    style = HamsType.written.copy(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium),
                    color = if (recording) c.text else c.muted,
                    maxLines = 2, overflow = TextOverflow.Clip,
                )
            }
        }

        // The pill, with the glow behind it.
        val pill = RoundedCornerShape(32.dp)
        Box(
            Modifier
                .fillMaxWidth()
                .height(64.dp)
                .drawBehind {
                    if (recording) {
                        val spread = 3.dp.toPx() + 9.dp.toPx() * glow
                        drawRoundRect(
                            color = c.voice.copy(alpha = 0.10f + 0.24f * glow),
                            topLeft = Offset(-spread, -spread),
                            size = Size(size.width + 2 * spread, size.height + 2 * spread),
                            cornerRadius = CornerRadius(32.dp.toPx() + spread),
                        )
                    }
                }
                .clip(pill)
                .background(c.surface)
                .border(1.dp, c.border, pill)
                .padding(horizontal = 9.dp),
            contentAlignment = Alignment.Center,
        ) {
            when {
                wrote -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    HamsIcon(R.drawable.ic_check, tint = c.data, size = 18.dp)
                    Text(
                        if (copied) "Copied. Paste it anywhere." else "Written",
                        style = HamsType.bodyStrong.copy(fontSize = 16.sp), color = c.text, maxLines = 1,
                    )
                }
                working -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    CircularProgressIndicator(color = c.data, strokeWidth = 2.5.dp, modifier = Modifier.size(22.dp))
                    Text(
                        when (phase) {
                            Phase.POLISHING -> "Polishing…"
                            Phase.DELIVERING -> "Writing…"
                            else -> "Transcribing…"
                        },
                        style = HamsType.bodyStrong.copy(fontSize = 16.sp), color = c.text, maxLines = 1,
                    )
                }
                locked -> Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    RoundButton(R.drawable.ic_close, "Cancel recording", filled = false, size = 46.dp) {
                        view.performHapticFeedback(HapticFeedbackConstants.REJECT)
                        engine?.cancel()
                    }
                    Column(Modifier.weight(1f)) {
                        LevelBars(level, live = !paused, color = c.voice, modifier = Modifier.fillMaxWidth().height(28.dp))
                        Text(
                            (if (paused) "Paused" else "Hands-free") + " · " + clock(seconds),
                            style = HamsType.small.copy(fontSize = 12.sp), color = c.muted, maxLines = 1,
                        )
                    }
                    RoundButton(
                        if (paused) R.drawable.ic_mic else null,
                        if (paused) "Resume recording" else "Pause recording", filled = false, size = 46.dp,
                    ) {
                        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                        if (paused) {
                            if (!Mic.resume()) onNotice("Couldn't reopen the microphone. Another app may be using it.")
                        } else {
                            Mic.pause()
                        }
                    }
                    RoundButton(R.drawable.ic_check, "Stop listening and write", filled = true, size = 46.dp) {
                        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_RELEASE)
                        engine?.stop()
                    }
                }
                else -> Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        LevelBars(level, live = true, color = c.voice, modifier = Modifier.fillMaxWidth().height(28.dp))
                        Text(
                            if (kind == DictationKind.COMMAND) "Release to change it · slide up to lock" else "Release to write · slide up to lock",
                            style = HamsType.small.copy(fontSize = 12.sp), color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Spacer(Modifier.width(10.dp))
                    Text(clock(seconds), style = HamsType.bodyStrong.copy(fontSize = 15.sp), color = c.text, maxLines = 1)
                }
            }
        }
    }
}

private fun clock(seconds: Long) = "%d:%02d".format(seconds / 60, seconds % 60)
