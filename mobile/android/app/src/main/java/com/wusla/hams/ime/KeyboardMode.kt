package com.wusla.hams.ime

import com.wusla.hams.core.FieldKind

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

    /** A choice made in a box that forced the keys is not a choice for every other box. */
    fun remembers(kind: FieldKind): Boolean =
        kind != FieldKind.PASSWORD && kind != FieldKind.NUMBER && kind != FieldKind.PHONE

    /** Passwords, emails and addresses are written in Latin letters. */
    fun wantsLatin(kind: FieldKind): Boolean =
        kind == FieldKind.PASSWORD || kind == FieldKind.EMAIL || kind == FieldKind.URL

    /** The language whose keys to show: the one picked on the chip, else the main one. */
    fun typingLanguage(picked: String, languages: List<String>): String =
        picked.takeIf { it.isNotEmpty() && it != "auto" } ?: languages.firstOrNull { it != "auto" } ?: "en"
}
