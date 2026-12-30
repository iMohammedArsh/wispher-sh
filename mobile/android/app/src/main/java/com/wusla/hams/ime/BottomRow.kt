package com.wusla.hams.ime

import com.wusla.hams.core.FieldKind

/** Which punctuation sits beside the space bar. Pure. */
object BottomRow {
    /**
     * [before] is the key left of the space bar and [hold] what holding it offers. [after] is the
     * key on the right, or null where the space bar takes its room.
     */
    data class Marks(val before: String, val hold: List<String>, val after: String?)

    /**
     * The extra room to leave under the keys, in dp. Some phones put buttons under the keyboard (an
     * arrow and a globe, or back and home), and a thumb on the space bar catches them: the keys
     * move up there. [navigation] is the room Android asks for at the bottom, already left free;
     * [buttons] is the strip that takes taps. The arrow and globe take a taller strip than the
     * room asked for, and a phone with only the thin gesture line has no strip at all.
     */
    fun lift(navigation: Float, buttons: Float): Float =
        if (buttons >= BUTTONS) (buttons - navigation).coerceAtLeast(0f) + GAP else 0f

    private const val BUTTONS = 40f
    private const val GAP = 8f

    /**
     * Ordinary writing gets one key, so the space bar is wide: the comma, with the full stop (also
     * two spaces) and the rest under a long press. The number page types numbers with both marks,
     * and an email or web address needs its own sign and dots but hardly any spaces, so those keep
     * two. [comma] and [stop] are the script's own.
     */
    fun marks(kind: FieldKind, numbers: Boolean, comma: String, stop: String): Marks {
        val after = if (KeyboardMode.wantsLatin(kind)) "." else stop
        return when {
            kind == FieldKind.EMAIL -> Marks("@", emptyList(), after)
            kind == FieldKind.URL -> Marks("/", emptyList(), after)
            numbers || KeyboardMode.wantsLatin(kind) -> Marks(comma, emptyList(), after)
            else -> {
                val question = if (comma == "،") "؟" else "?"
                Marks(comma, listOf(stop, question, "!", "'", "\"", ":", "-"), null)
            }
        }
    }
}
