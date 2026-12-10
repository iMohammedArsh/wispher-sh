package com.wusla.hams.ui.screens

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Phase
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.SpeechPlace
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.Tone
import com.wusla.hams.ui.holdToTalk
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/** Slower than this after letting go and the speech setup is worth changing. */
private const val SLOW_MS = 6_000L
private const val FAST_MS = 2_500L

/**
 * "Does my speech setup work, and how fast?" Hold the mic, say a sentence, and see what was
 * heard, what was written, and how long it took after you let go. It uses the speech pack,
 * engine and languages as they are now, so it is the test to run after changing any of them.
 */
@Composable
fun SpeechTestCard(model: AppModel, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    val status by Hams.status.collectAsState()
    val partial by Hams.partial.collectAsState()
    val ready = model.setup.micAllowed && model.setup.speechReady
    var letGoAt by remember { mutableLongStateOf(0L) }
    var tookMs by remember { mutableStateOf<Long?>(null) }
    var written by remember { mutableStateOf<String?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var before by remember { mutableStateOf(Phase.IDLE) }

    LaunchedEffect(status.phase) {
        val phase = status.phase
        when {
            phase == Phase.RECORDING -> {
                tookMs = null
                written = null
                problem = null
            }
            before == Phase.RECORDING && phase == Phase.TRANSCRIBING -> letGoAt = SystemClock.elapsedRealtime()
            phase == Phase.DONE && letGoAt != 0L -> {
                tookMs = SystemClock.elapsedRealtime() - letGoAt
                written = status.text.orEmpty()
                letGoAt = 0L
            }
            phase == Phase.ERROR -> {
                problem = status.message ?: "That didn't work."
                letGoAt = 0L
            }
        }
        before = phase
    }

    val listening = status.phase == Phase.RECORDING
    val working = status.phase == Phase.TRANSCRIBING || status.phase == Phase.POLISHING || status.phase == Phase.DELIVERING
    val engine = when (model.speechPlace) {
        SpeechPlace.Cloud -> "Hams cloud"
        SpeechPlace.Server -> "your server"
        SpeechPlace.Phone -> model.models.firstOrNull { it.id == model.settings?.model }?.label?.let { "this phone · $it" } ?: "this phone"
    }

    Panel(modifier) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text("Try it", style = HamsType.section, color = c.text)
                Muted("Hold the mic and say a sentence. Writing with $engine.")
            }
            Spacer(Modifier.width(12.dp))
            Box(Modifier.size(64.dp).holdToTalk(ready), contentAlignment = Alignment.Center) {
                Box(
                    Modifier.size(56.dp).clip(CircleShape).background(if (listening) c.voice else c.voice.copy(alpha = if (ready) 0.8f else 0.4f)),
                    contentAlignment = Alignment.Center,
                ) { HamsIcon(R.drawable.ic_mic, tint = c.voiceInk, size = 26.dp) }
            }
        }
        when {
            !ready -> {
                Spacer(Modifier.height(8.dp))
                Muted("Finish the setup above first: this needs the microphone and a speech pack (or Hams cloud).")
            }
            listening -> {
                Spacer(Modifier.height(10.dp))
                Text(partial.ifBlank { "Listening…" }, style = HamsType.written, color = if (partial.isBlank()) c.muted else c.text)
            }
            working -> {
                Spacer(Modifier.height(10.dp))
                Muted("Writing it…")
            }
            problem != null -> {
                Spacer(Modifier.height(10.dp))
                Text(problem.orEmpty(), style = HamsType.small, color = c.negative)
            }
            written != null -> {
                Spacer(Modifier.height(12.dp))
                val spoken = written.orEmpty()
                if (spoken.isBlank()) {
                    Text("Nothing was heard. Hold the mic closer and speak a little longer.", style = HamsType.small, color = c.negative)
                } else {
                    val last = model.recent.firstOrNull()?.takeIf { it.text.trim() == spoken.trim() }
                    if (last != null) HeardWritten(last.raw, last.text) else Text(spoken, style = HamsType.written, color = c.text)
                    tookMs?.let { ms ->
                        Spacer(Modifier.height(10.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Pill(
                                when {
                                    ms <= FAST_MS -> "Fast"
                                    ms <= SLOW_MS -> "OK"
                                    else -> "Slow"
                                },
                                if (ms <= FAST_MS) Tone.Positive else if (ms <= SLOW_MS) Tone.Neutral else Tone.Warning,
                            )
                            Text("%.1f s after you let go".format(ms / 1000f), style = HamsType.small, color = c.muted)
                        }
                        if (ms > SLOW_MS) {
                            Spacer(Modifier.height(6.dp))
                            Muted("That's slow. A smaller speech pack, or Hams cloud, would be quicker; a longer sentence also takes longer.")
                        }
                    }
                }
            }
        }
    }
}
