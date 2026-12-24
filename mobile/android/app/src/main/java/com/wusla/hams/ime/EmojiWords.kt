package com.wusla.hams.ime

/**
 * Emoji found by the word someone has for them, not their official name: "upset",
 * "crying", "laughing emoji". [feelings] is the short hand-written list, good enough to
 * offer for a plain word; [all] is Unicode's keywords, used only when an emoji was asked
 * for. [shows] leaves out emoji this phone can't draw.
 */
class EmojiWords(
    private val feelings: Map<String, List<String>>,
    private val all: Map<String, List<String>>,
    private val shows: (String) -> Boolean = { true },
) {
    class Asked(
        /** How many characters at the end of the text "<words> emoji" takes. */
        val length: Int,
        val choices: List<String>,
    )

    /** For a word typed in an ordinary sentence. */
    fun feeling(word: String): List<String> = feelings[clean(word)].orEmpty().filter(shows)

    /** For "<words> emoji": the closest emoji to what was asked, best first. */
    fun similar(phrase: String, most: Int = MOST): List<String> {
        val asked = clean(phrase)
        if (asked.length < 2) return emptyList()
        for (form in forms(asked)) {
            val found = lookUp(form, most)
            if (found.isNotEmpty()) return found
        }
        // One letter wrong, missing, extra or swapped. Short words are too close to each other for this.
        if (asked.length < TYPO_LENGTH || ' ' in asked) return emptyList()
        val near = feelings.keys.firstOrNull { oneSlip(asked, it) } ?: all.keys.firstOrNull { oneSlip(asked, it) }
        return near?.let { lookUp(it, most) }.orEmpty()
    }

    /**
     * "<words> emoji" at the very end of [text], with or without the space after it, and the
     * emoji that may have been meant. [exact] is the emoji already known by that name.
     */
    fun asked(text: String, exact: (String) -> String? = { null }): Asked? {
        val tail = TAIL.find(text) ?: return null
        var head = text.substring(0, tail.range.first)
        if (head.endsWith(" face", ignoreCase = true)) head = head.dropLast(5)
        // Longest first, so "broken heart" is not read as "heart".
        val starts = WORD.findAll(head).map { it.range.first }.toList().takeLast(MOST_WORDS)
        for (start in starts) {
            val phrase = head.substring(start)
            // "I love emoji" is a sentence about emoji.
            if (phrase.equals("love", ignoreCase = true) && EmojiNames.aboutEmoji(head.substring(0, start))) return null
            val choices = (listOfNotNull(exact(phrase)) + similar(phrase)).distinct().take(MOST)
            if (choices.isNotEmpty()) return Asked(text.length - start, choices)
        }
        return null
    }

    private fun lookUp(word: String, most: Int): List<String> =
        (feelings[word].orEmpty() + all[word].orEmpty()).distinct().filter(shows).take(most)

    private fun clean(word: String) = word.trim().lowercase().replace('’', '\'')

    /** The word, then without its ending: "hugging" is "hug", "smiled" is "smile". */
    private fun forms(word: String): List<String> {
        val forms = mutableListOf(word)
        for (ending in ENDINGS) {
            if (!word.endsWith(ending) || word.length - ending.length < 3) continue
            val stem = word.dropLast(ending.length)
            forms += stem
            forms += stem + "e"
            if (stem.length > 2 && stem[stem.length - 1] == stem[stem.length - 2]) forms += stem.dropLast(1)
            if (stem.endsWith("i")) forms += stem.dropLast(1) + "y"
        }
        return forms
    }

    private fun oneSlip(a: String, b: String): Boolean {
        if (kotlin.math.abs(a.length - b.length) > 1 || a == b) return false
        var i = 0
        while (i < a.length && i < b.length && a[i] == b[i]) i++
        return when {
            a.length > b.length -> a.substring(i + 1) == b.substring(i)
            a.length < b.length -> a.substring(i) == b.substring(i + 1)
            // Same length: one letter changed, or two neighbours swapped.
            else -> a.substring(i + 1) == b.substring(i + 1) ||
                (i + 1 < a.length && a[i] == b[i + 1] && a[i + 1] == b[i] && a.substring(i + 2) == b.substring(i + 2))
        }
    }

    companion object {
        /** As many as fit above the keys. */
        const val MOST = 6
        private const val MOST_WORDS = 3
        private const val TYPO_LENGTH = 4
        private val ENDINGS = listOf("ing", "ed", "es", "s", "ly", "y", "ness")
        private val TAIL = Regex(" emoji ?$", RegexOption.IGNORE_CASE)
        private val WORD = Regex("(?<=^|[\\s(\\[\"“‘])[^\\s(\\[\"“‘]")

        /** "words, words = emoji emoji" lines; blank lines and # comments are skipped. */
        fun parseFeelings(lines: Sequence<String>): Map<String, List<String>> = buildMap {
            lines.filter { !it.startsWith("#") && '=' in it }.forEach { line ->
                val emoji = line.substringAfter('=').trim().split(' ').filter { it.isNotEmpty() }
                line.substringBefore('=').split(',').map { it.trim() }.filter { it.isNotEmpty() }.forEach { put(it, emoji) }
            }
        }

        /** "word<TAB>emoji emoji" lines, as `scripts/build-emoji-words.py` writes them. */
        fun parseAll(lines: Sequence<String>): Map<String, List<String>> = buildMap {
            lines.filter { '\t' in it }.forEach { put(it.substringBefore('\t'), it.substringAfter('\t').split(' ')) }
        }
    }
}
