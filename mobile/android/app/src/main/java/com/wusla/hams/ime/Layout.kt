package com.wusla.hams.ime

import java.util.Locale

/** One letter key: what it shows, what it types, and what a long press offers. */
data class KeyDef(val label: String, val text: String, val alts: List<String> = emptyList())

/** A typing layout, read from `assets/layouts/<id>.txt`. Layouts are data: a language is a file. */
data class Layout(
    /** The language's own name, shown on the space bar. */
    val name: String,
    /** The `Character.UnicodeScript` names its keys are written in. */
    val scripts: List<String>,
    /** Whether letters have capitals (Shift). */
    val shift: Boolean,
    /** One or two pages of rows. */
    val pages: List<List<List<KeyDef>>>,
    /** What the comma and full-stop keys type, where the script has its own. */
    val comma: String,
    val stop: String,
)

object Layouts {
    /** Languages typed by picking characters from sounds, which needs a conversion engine Hams doesn't have. */
    val NO_KEYS = setOf("zh", "ja", "ko")

    private val OWN = mapOf(
        "fr" to "azerty", "de" to "qwertz",
        "ru" to "russian", "be" to "russian", "bg" to "russian", "kk" to "russian", "mn" to "russian",
        "tg" to "russian", "tt" to "russian", "ba" to "russian", "mk" to "russian", "sr" to "russian", "uk" to "ukrainian",
        "el" to "greek", "hy" to "armenian", "ka" to "georgian", "he" to "hebrew", "yi" to "hebrew",
        "ar" to "arabic", "fa" to "persian", "ur" to "urdu", "ps" to "pashto", "sd" to "sindhi",
        "hi" to "devanagari", "mr" to "devanagari", "ne" to "devanagari", "sa" to "devanagari",
        "bn" to "bengali", "as" to "bengali", "pa" to "gurmukhi", "gu" to "gujarati", "ta" to "tamil",
        "te" to "telugu", "kn" to "kannada", "ml" to "malayalam", "si" to "sinhala",
        "th" to "thai", "lo" to "lao", "km" to "khmer", "my" to "burmese", "bo" to "tibetan", "am" to "amharic",
    )

    /** The layout file for a language code. Everything else is written in Latin letters. */
    fun idFor(code: String): String = OWN[code] ?: "qwerty"

    /** Read a layout file. Lines: `name`, `script`, `shift yes`, `comma`, `stop`, `row …`, `page`, `alt <key> …`. */
    fun parse(source: String): Layout {
        var name = ""
        var scripts = emptyList<String>()
        var shift = false
        var comma = ","
        var stop = "."
        val pages = mutableListOf(mutableListOf<List<String>>())
        val alts = mutableMapOf<String, List<String>>()
        for (line in source.lineSequence().map { it.trim() }.filter { it.isNotEmpty() }) {
            val words = line.split(Regex("\\s+"))
            val rest = words.drop(1)
            when (words.first()) {
                "name" -> name = rest.joinToString(" ")
                "script" -> scripts = rest
                "shift" -> shift = rest == listOf("yes")
                "comma" -> comma = rest.first()
                "stop" -> stop = rest.first()
                "row" -> pages.last().add(rest)
                "page" -> pages.add(mutableListOf())
                "alt" -> alts[rest.first()] = rest.drop(1)
                else -> error("Unknown layout line: $line")
            }
        }
        return Layout(name, scripts, shift, pages.map { page -> page.map { row -> row.map { key(it, alts[it].orEmpty()) } } }, comma, stop)
    }

    /** `U+200C:نیم` types an invisible character under a readable label. */
    private fun key(token: String, alts: List<String>): KeyDef {
        if (token.startsWith("U+")) {
            val code = token.substring(2).substringBefore(':').toInt(16)
            return KeyDef(token.substringAfter(':'), String(Character.toChars(code)), alts)
        }
        return KeyDef(labelOf(token), token, alts)
    }

    /** A vowel sign on its own has nothing to sit on, so it is shown on a dotted circle. */
    fun labelOf(text: String): String {
        if (text.startsWith("U+")) return text.substringAfter(':')
        val type = Character.getType(text.codePointAt(0)).toByte()
        val mark = type == Character.NON_SPACING_MARK || type == Character.COMBINING_SPACING_MARK
        return if (mark) "◌$text" else text
    }

    /** What an alternative types (the same `U+…:label` form as a key). */
    fun textOf(token: String): String =
        if (token.startsWith("U+")) String(Character.toChars(token.substring(2).substringBefore(':').toInt(16))) else token

    /** Shifted text in the language's own rules (Turkish i → İ). Kept as is when capitals would add letters (ß). */
    fun capital(text: String, language: String): String {
        val upper = text.uppercase(Locale.forLanguageTag(language))
        return if (upper.length == text.length) upper else text
    }
}
