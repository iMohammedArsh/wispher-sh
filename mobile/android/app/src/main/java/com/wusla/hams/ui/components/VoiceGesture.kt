package com.wusla.hams.ui.components

import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.foundation.gestures.awaitFirstDown
import com.wusla.hams.core.HamsEngine
import com.wusla.hams.core.Pad
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Where the finger is while holding the mic, as 0..1 of the way to each action, so the screen
 * can draw "slide up to lock" and "slide left to cancel" following the finger.
 */
class VoiceDrag {
    /** 0 at the press, 1 when sliding up has locked the recording. */
    var up by mutableFloatStateOf(0f)

    /** 0 at the press, 1 when sliding left has cancelled the recording. */
    var left by mutableFloatStateOf(0f)

    fun reset() {
        up = 0f
        left = 0f
    }
}

/** A tap that was too short to be a hold: the screen tells how the mic works instead of flashing. */
object VoiceHint {
    private val _tappedAt = MutableStateFlow(0L)
    val tappedAt: StateFlow<Long> = _tappedAt.asStateFlow()

    fun tapped() {
        _tappedAt.value = System.currentTimeMillis()
    }

    const val TEXT = "Hold the mic and talk. Slide up to lock it hands-free."
    const val VISIBLE_MS = 3_000L
}

/** What the mic's press ended in. */
enum class VoiceEnd { Released, Locked, Cancelled, Tap }

/**
 * One press on a mic: hold to talk, slide up to lock it hands-free (the finger can lift),
 * slide left to cancel. The finger's own events are consumed so a scrolling screen under it
 * (Home) doesn't take the slide for a scroll.
 *
 * It only sends engine calls; the engine's controller owns the recording state. A quick tap
 * that isn't a hold is [VoiceEnd.Tap]: the engine throws that recording away, and the caller
 * explains how the mic works.
 */
suspend fun AwaitPointerEventScope.voiceGesture(
    engine: HamsEngine,
    pad: Pad,
    view: View,
    lockPx: Float,
    cancelPx: Float,
    drag: VoiceDrag?,
    /** The finger, when the caller has already waited on it (the space bar). */
    held: PointerInputChange? = null,
    onPressed: () -> Unit = {},
): VoiceEnd {
    val down = held ?: awaitFirstDown(requireUnconsumed = false)
    val began = System.currentTimeMillis()
    onPressed()
    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    engine.press(pad)
    var end = VoiceEnd.Released
    while (true) {
        val event = awaitPointerEvent()
        val change = event.changes.firstOrNull { it.id == down.id }
        if (change != null && end == VoiceEnd.Released) {
            val dx = change.position.x - down.position.x
            val dy = down.position.y - change.position.y
            drag?.up = (dy / lockPx).coerceIn(0f, 1f)
            drag?.left = (-dx / cancelPx).coerceIn(0f, 1f)
            if (-dx > cancelPx && -dx > dy) {
                end = VoiceEnd.Cancelled
                view.performHapticFeedback(HapticFeedbackConstants.REJECT)
                engine.cancel()
            } else if (dy > lockPx && dy > -dx) {
                end = VoiceEnd.Locked
                view.performHapticFeedback(HapticFeedbackConstants.CONFIRM)
                engine.lock()
            }
        }
        event.changes.forEach { it.consume() }
        if (event.changes.none { it.pressed }) break
    }
    drag?.reset()
    if (end == VoiceEnd.Released) {
        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_RELEASE)
        // The engine reads the same thing: under 220 ms is a tap, not a hold.
        if (System.currentTimeMillis() - began < 220) end = VoiceEnd.Tap
    }
    // After a lock the engine ignores this release; after a cancel there is nothing left to release.
    engine.release(pad)
    return end
}
