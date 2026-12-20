package com.wusla.hams.ime

/**
 * Notices when the person has finished writing a message, so Hams can learn how they write
 * (My style). It keeps the latest text of the box in memory only, and never logs it. A message is
 * handed over once, when the Send key is pressed or when the app's own Send button empties the box.
 *
 * Text that goes away for another reason is not a message: a selection that was deleted, text that
 * Hams itself is replacing (Fix, Polite, a dictation), or only a piece of what was in the box.
 */
class SampleCatcher(
    private val now: () -> Long,
    private val keep: (String) -> Unit,
) {
    private var snapshot = ""
    private var selecting = false
    private var quietUntil = 0L

    /** The text before the cursor, as it is now. Called after a pause in typing, not on every key. */
    fun look(text: String) {
        snapshot = if (text.length in MIN_CHARS..MAX_CHARS) text else ""
    }

    /** The cursor moved from [oldStart] to [newStart]..[newEnd] (a range when something is selected). */
    fun moved(oldStart: Int, newStart: Int, newEnd: Int) {
        val wasSelecting = selecting
        selecting = newStart != newEnd
        if (now() < quietUntil) {
            snapshot = ""
            return
        }
        // The box was emptied from somewhere well inside it.
        if (newStart != 0 || newEnd != 0 || oldStart < MIN_CHARS) return
        val text = snapshot.trim()
        snapshot = ""
        if (wasSelecting) return
        // What was seen must be most of what was there, or it is only the start of a longer message.
        if (text.length * 10 < oldStart * 7) return
        keep(text)
    }

    /** The Send key was pressed with [text] in the box. */
    fun sent(text: String) {
        snapshot = ""
        if (now() >= quietUntil && text.length in MIN_CHARS..MAX_CHARS) keep(text.trim())
    }

    /** Hams is about to change the text itself: what happens to the box next says nothing about a send. */
    fun quiet() {
        quietUntil = now() + QUIET_MS
        snapshot = ""
    }

    /** A different box, or learning was turned off. */
    fun forget() {
        snapshot = ""
        selecting = false
    }

    companion object {
        const val MIN_CHARS = 12
        const val MAX_CHARS = 2_000
        const val QUIET_MS = 1_500L
    }
}
