package com.wusla.hams.ime

import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Phase

/** When the keyboard shows letters and when it shows the mic (unit-tested). */
object KeyboardMode {
    /** Boxes where speaking is off or awkward open on the keys; elsewhere the last choice holds. */
    fun startsTyping(kind: FieldKind, saved: Boolean): Boolean = when (kind) {
        FieldKind.PASSWORD, FieldKind.NUMBER, FieldKind.PHONE -> true
        else -> saved
    }

    fun startsOnNumbers(kind: FieldKind): Boolean = kind == FieldKind.NUMBER || kind == FieldKind.PHONE

    /** Hams never listens in a password box. */
    fun micShown(kind: FieldKind): Boolean = kind != FieldKind.PASSWORD

    /**
     * Whether the keyboard has folded into the floating voice bar: from the moment Hams listens
     * until the words are written, so the app behind gets the screen while the person talks.
     * [wasFloating] keeps it up through the writing that follows a recording that floated, and
     * [lingering] is the short "Written" moment after it. Not in a password box (Hams doesn't
     * listen there), and not while the language list or saved snippets are open over the keys.
     */
    fun floats(phase: Phase, wasFloating: Boolean, lingering: Boolean, kind: FieldKind, panelOpen: Boolean): Boolean {
        if (kind == FieldKind.PASSWORD || panelOpen) return false
        return when (phase) {
            Phase.RECORDING -> true
            Phase.TRANSCRIBING, Phase.POLISHING, Phase.DELIVERING -> wasFloating
            Phase.DONE -> wasFloating && lingering
            Phase.IDLE, Phase.ERROR -> false
        }
    }

    /** A choice made in a box that forced the keys is not a choice for every other box. */
    fun remembers(kind: FieldKind): Boolean =
        kind != FieldKind.PASSWORD && kind != FieldKind.NUMBER && kind != FieldKind.PHONE

    /** Passwords, emails and addresses are written in Latin letters. */
    fun wantsLatin(kind: FieldKind): Boolean =
        kind == FieldKind.PASSWORD || kind == FieldKind.EMAIL || kind == FieldKind.URL

    /**
     * The language whose keys to show: one picked under "Type in" (keys only, the speech languages
     * stay as they are), else the one picked on the chip, else the main one.
     */
    fun typingLanguage(picked: String, languages: List<String>, typeIn: String = ""): String =
        typeIn.takeIf { it.isNotEmpty() && it !in Layouts.NO_KEYS }
            ?: picked.takeIf { it.isNotEmpty() && it != "auto" }
            ?: languages.firstOrNull { it != "auto" }
            ?: "en"

    /**
     * The other languages whose words are offered beside the ones on the keys: on Auto the
     * person may write any of theirs. None with a language picked, or keys chosen under "Type in".
     */
    fun beside(picked: String, languages: List<String>, typeIn: String, shown: String): List<String> =
        if (typeIn.isEmpty() && (picked.isEmpty() || picked == "auto")) languages.filter { it != shown && it != "auto" } else emptyList()
}
