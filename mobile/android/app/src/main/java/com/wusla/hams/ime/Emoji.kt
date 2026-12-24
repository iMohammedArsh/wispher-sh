package com.wusla.hams.ime

import org.json.JSONObject

/**
 * Names and the emoji they stand for, from the writing rules (the same list speaking
 * uses). [typed] is the typing side of `text/emoji.rs`.
 */
class EmojiNames(private val names: Map<String, String>) {
    class Typed(
        /** How many characters at the end of the text the phrase takes. */
        val length: Int,
        val emoji: String,
    )

    /** The emoji a single word stands for, offered above the keys. */
    fun of(word: String): String? = names[word.lowercase()]

    /** "<name> emoji" or "<name> face emoji" at the very end of [text]. */
    fun typed(text: String): Typed? {
        val tail = TAIL.find(text) ?: return null
        var head = text.substring(0, tail.range.first)
        if (head.endsWith(" face", ignoreCase = true)) head = head.dropLast(5)
        // Longest first, so "broken heart" is not read as "heart".
        val starts = WORD.findAll(head).map { it.range.first }.toList().takeLast(MOST_WORDS)
        for (start in starts) {
            val name = head.substring(start).lowercase()
            val emoji = names[name] ?: continue
            if (name == "love" && aboutEmoji(head.substring(0, start))) return null
            return Typed(text.length - start, emoji)
        }
        return null
    }

    companion object {
        /** "I love emoji" is a sentence about emoji, not a request for a heart. */
        internal fun aboutEmoji(before: String): Boolean =
            before.trimEnd().takeLastWhile { !it.isWhitespace() }.lowercase().replace('’', '\'') in LOVES

        fun parse(json: String): EmojiNames {
            val doc = JSONObject(json)
            return EmojiNames(doc.keys().asSequence().associateWith { doc.getString(it) })
        }

        private val TAIL = Regex(" emoji$", RegexOption.IGNORE_CASE)
        /** Where a name may start: at the beginning, or after a space, a bracket or a quote. */
        private val WORD = Regex("(?<=^|[\\s(\\[\"“‘])[^\\s(\\[\"“‘]")
        private const val MOST_WORDS = 5
        private val LOVES = setOf(
            "i", "we", "you", "they", "people", "to", "do", "does", "not", "don't", "dont", "really", "also", "absolutely",
            "totally", "still", "would",
        )
    }
}
