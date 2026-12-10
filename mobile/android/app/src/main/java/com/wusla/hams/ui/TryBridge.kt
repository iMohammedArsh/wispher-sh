package com.wusla.hams.ui

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import com.wusla.hams.core.FieldBridge
import com.wusla.hams.core.FieldInfo
import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Hams
import com.wusla.hams.core.Pad
import com.wusla.hams.core.Phase
import com.wusla.hams.ui.components.VoiceDrag
import com.wusla.hams.ui.components.VoiceEnd
import com.wusla.hams.ui.components.VoiceHint
import com.wusla.hams.ui.components.voiceGesture
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * A text field inside the app that the engine can type into, so the orb on
 * Home and in onboarding dictates right there, without switching keyboards.
 * It goes through the normal pipeline (clean-up, dictionary, polish, history);
 * only the "field" is ours instead of another app's.
 */
object TryField : FieldBridge {
    // Far above the keyboard's tokens (which count up from 1), so the two never collide.
    private var nextToken = 1L shl 40
    @Volatile private var info = FieldInfo(0uL, "", "Hams", FieldKind.TEXT)

    private val _text = MutableStateFlow("")
    /** Everything dictated into the in-app field since it was last cleared. */
    val text: StateFlow<String> = _text.asStateFlow()

    /** Point the engine at this field (on press, before recording starts). */
    fun attach(packageName: String) {
        if (Hams.field !== this || info.token == 0uL) {
            info = FieldInfo((nextToken++).toULong(), packageName, "Hams", FieldKind.TEXT)
        }
        Hams.field = this
    }

    /** Stop being the engine's field (the screen with the orb went away). */
    fun detach() {
        if (Hams.field === this) Hams.field = null
        info = info.copy(token = 0uL)
    }

    fun clear() {
        _text.value = ""
    }

    override fun info(): FieldInfo = info
    override fun textBeforeCursor(max: Int): String = _text.value.takeLast(max)
    override fun selectedText(): String = ""
    override fun fieldText(): String = _text.value

    override fun commit(token: Long, text: String): Boolean {
        if (token.toULong() != info.token || info.token == 0uL) return false
        _text.value += text
        return true
    }

    override fun deleteBeforeCursor(token: Long, count: Int): Boolean {
        if (token.toULong() != info.token || info.token == 0uL) return false
        val current = _text.value
        if (count > current.length) return false
        _text.value = current.dropLast(count)
        return true
    }
}

/** Detach the in-app field when the screen showing the orb leaves. */
@Composable
fun TryFieldLifecycle() {
    DisposableEffect(Unit) { onDispose { TryField.detach() } }
}

/**
 * Hold to talk into [TryField]: press starts, lifting the finger stops. Sliding up locks
 * hands-free (tap the mic again to finish) and sliding left cancels, exactly like the
 * keyboard's mic pad ([voiceGesture]).
 */
fun Modifier.holdToTalk(enabled: Boolean, drag: VoiceDrag? = null, onBlocked: () -> Unit = {}): Modifier = composed {
    val view = LocalView.current
    val focus = LocalFocusManager.current
    val packageName = view.context.packageName
    // TalkBack can't hold a finger on the orb, so it gets the same thing as one action:
    // double-tap starts listening, double-tap again stops and writes.
    val toggle: () -> Boolean = toggle@{
        val engine = Hams.engineOrNull
        if (!enabled || engine == null) {
            onBlocked()
            return@toggle true
        }
        if (Hams.status.value.phase == Phase.RECORDING) {
            engine.release(Pad.DICTATE)
        } else {
            focus.clearFocus()
            TryField.attach(packageName)
            engine.press(Pad.DICTATE)
        }
        true
    }
    semantics(mergeDescendants = true) {
        role = Role.Button
        contentDescription = when {
            !enabled -> "Dictation. Not ready yet. Double-tap to finish setup."
            Hams.status.value.phase == Phase.RECORDING -> "Listening. Double-tap to stop and write."
            else -> "Dictation. Hold to talk, or double-tap to start."
        }
        onClick(label = if (Hams.status.value.phase == Phase.RECORDING) "Stop and write" else "Start listening") { toggle() }
    }.pointerInput(enabled) {
        val lockPx = 72.dp.toPx()
        val cancelPx = 96.dp.toPx()
        awaitEachGesture {
            val engine = Hams.engineOrNull
            if (!enabled || engine == null) {
                awaitFirstDown(requireUnconsumed = false)
                waitUntilUp()
                onBlocked()
                return@awaitEachGesture
            }
            // A press while hands-free is on finishes it (the engine's rule); it is not a new hold.
            val wasRecording = Hams.status.value.phase == Phase.RECORDING
            val end = voiceGesture(engine, Pad.DICTATE, view, lockPx, cancelPx, drag) {
                focus.clearFocus()
                TryField.attach(packageName)
            }
            if (end == VoiceEnd.Tap && !wasRecording) VoiceHint.tapped()
        }
    }
}

private suspend fun androidx.compose.ui.input.pointer.AwaitPointerEventScope.waitUntilUp() {
    while (true) {
        if (awaitPointerEvent().changes.none { it.pressed }) return
    }
}
