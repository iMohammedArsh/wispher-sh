package com.wusla.hams.ime

/** The text box, as much of it as correcting needs. */
interface TextBox {
    /** Up to [most] characters before the cursor. */
    fun before(most: Int): String

    /** Take away [delete] characters before the cursor and put [insert] there. */
    fun replace(delete: Int, insert: String)
}

/**
 * What happens between a key and the box when spelling is being fixed: the word being
 * typed is followed, corrected when it ends, and given back by Delete straight after.
 * It holds the current word only, in memory; nothing typed is saved or logged.
 */
class AutoCorrect(
    private val words: () -> Words?,
    /** The words the person added to Hams. */
    private val mine: () -> Set<String> = { emptySet() },
    /** Off when the person turned spelling fixes off; words are still offered. */
    private val fixing: () -> Boolean = { true },
    /** A word the person insisted on, for the app to remember. Never called for private boxes. */
    private val learned: (String) -> Unit = {},
    /** The emoji names in force, once read. */
    private val emoji: () -> EmojiNames? = { null },
    private val now: () -> Long = System::currentTimeMillis,
) {
    /** The word being typed, as far as the keys have written it. */
    var word = ""
        private set

    /** Whether [word] opened a sentence. */
    var sentenceStart = false
        private set

    private class Change(val written: String, val typed: String, val original: String)

    private var change: Change? = null
    private var spaceAdded = false

    /** When Space was last tapped, or 0: a second tap soon after ends the sentence. */
    private var spacedAt = 0L

    /** Words the person put back after a correction: theirs, until the keyboard is closed. */
    private val kept = LinkedHashSet<String>()

    fun leaves(typed: String): Boolean = typed.lowercase() in kept

    /**
     * A key that types [text]. [correcting] is off in passwords, addresses and other languages.
     * [stop] is what a double Space writes, or null where it writes two spaces.
     */
    fun key(text: String, box: TextBox, correcting: Boolean, stop: String? = null) {
        val space = text == " " && stop != null
        val since = spacedAt
        spacedAt = 0L
        if (space && since != 0L && now() - since <= DOUBLE_SPACE_MS && fullStop(box, stop!!)) return
        if (!correcting) {
            reset()
            box.replace(0, text)
            if (space) spacedAt = now()
            return
        }
        val added = spaceAdded
        spaceAdded = false
        change = null
        when {
            text.all { it.isLetter() || it == '\'' } -> {
                if (word.isEmpty()) sentenceStart = startsSentence(box.before(4))
                box.replace(0, text)
                word += text
            }
            text in ENDS -> {
                // Picking a word or an emoji already put the space in.
                if (added && text == " " && box.before(1) == " ") {
                    word = ""
                    if (space) spacedAt = now()
                    return
                }
                // A space put in by picking a word gives way to the punctuation after it.
                if (added && text in PUNCTUATION && box.before(1) == " ") {
                    box.replace(1, text)
                    word = ""
                    return
                }
                if (!emojify(box, text) && !correct(box, text)) box.replace(0, text)
                word = ""
                if (space) spacedAt = now()
            }
            else -> {
                box.replace(0, text)
                word = ""
            }
        }
    }

    /** The word is over without a key to end it (Send, Search, Go). */
    fun finish(box: TextBox, correcting: Boolean) {
        if (correcting && !emojify(box, "")) correct(box, "")
        reset()
    }

    /** "ok␣␣" becomes "ok. ", and Delete gives the two spaces back. */
    private fun fullStop(box: TextBox, stop: String): Boolean {
        val before = box.before(3)
        if (!before.endsWith(" ") || !endsWords(before.dropLast(1))) return false
        box.replace(1, "$stop ")
        word = ""
        spaceAdded = false
        change = Change("$stop ", "  ", "")
        return true
    }

    /** Whether a sentence could end here: after a word, a number, a bracket, a quote or an emoji. */
    private fun endsWords(head: String): Boolean {
        val last = head.lastOrNull() ?: return false
        return last.isLetterOrDigit() || last in CLOSERS || last.isSurrogate() || last.category in SIGNS
    }

    /** "heart emoji" becomes ❤️ when the word "emoji" ends; Delete gives the words back. */
    private fun emojify(box: TextBox, end: String): Boolean {
        if (!word.equals("emoji", ignoreCase = true)) return false
        val before = box.before(60)
        if (!before.endsWith(word)) return false
        val found = emoji()?.typed(before) ?: return false
        val typed = before.takeLast(found.length)
        box.replace(found.length, found.emoji + end)
        if (end.isNotEmpty()) change = Change(found.emoji + end, typed + end, "")
        return true
    }

    /**
     * An emoji tapped above the keys takes the place of the word it stands for: the one
     * being typed, or the one just finished.
     */
    fun swap(emoji: String, box: TextBox) {
        val typed = if (word.isNotEmpty()) {
            word.takeIf { box.before(it.length) == it }
        } else {
            LAST_WORD.find(box.before(40))?.value
        } ?: return reset()
        box.replace(typed.length, "$emoji ")
        reset()
        change = Change("$emoji ", typed, "")
        spaceAdded = true
    }

    private fun correct(box: TextBox, end: String): Boolean {
        val typed = word
        if (typed.isEmpty() || !fixing() || leaves(typed)) return false
        val before = box.before(typed.length + 60)
        if (!before.endsWith(typed)) return false
        val head = before.dropLast(typed.length)
        // Part of something longer: an address, a handle, a word the cursor was put into.
        if (head.isNotEmpty() && !head.last().isWhitespace() && head.last() !in OPENERS) return false
        // The word before it helps tell "form" from "from", and which of two near words was meant.
        val fixed = words()?.correct(typed, startsSentence(head), mine(), wordBefore(before, typed)) ?: return false
        box.replace(typed.length, fixed + end)
        if (end.isNotEmpty()) change = Change(fixed + end, typed + end, typed)
        return true
    }

    /**
     * Delete was pressed. True when it put back what was typed before the last correction,
     * so nothing else should be deleted. [learn] is off in private boxes.
     */
    fun backspace(box: TextBox, learn: Boolean): Boolean {
        val last = change
        change = null
        spaceAdded = false
        if (last != null && box.before(last.written.length) == last.written) {
            box.replace(last.written.length, last.typed)
            if (learn && last.original.isNotEmpty()) keep(last.original)
            word = ""
            return true
        }
        spacedAt = 0L
        word = word.dropLast(1)
        return false
    }

    /** A word tapped above the keys takes the place of the one being typed. */
    fun pick(choice: String, box: TextBox, learn: Boolean) {
        val typed = word
        if (typed.isEmpty() || !box.before(typed.length).endsWith(typed)) return reset()
        if (choice == typed && learn) keep(typed)
        box.replace(typed.length, "$choice ")
        reset()
        spaceAdded = true
    }

    /** A word offered after a finished one is put in, with its space. */
    fun suggest(choice: String, box: TextBox) {
        reset()
        box.replace(0, "$choice ")
        spaceAdded = true
    }

    /** The cursor moved: forget the word if it is no longer the one before it. */
    fun moved(box: TextBox) {
        if (word.isNotEmpty() && !box.before(word.length).endsWith(word)) word = ""
    }

    fun reset() {
        word = ""
        change = null
        spaceAdded = false
        spacedAt = 0L
    }

    private fun keep(typed: String) {
        learned(typed.lowercase())
        kept.add(typed.lowercase())
        if (kept.size > MOST_KEPT) kept.remove(kept.first())
    }

    private fun startsSentence(head: String): Boolean {
        val text = head.trimEnd(' ')
        return text.isEmpty() || text.last() in ".!?\n"
    }

    companion object {
        /**
         * The word before the one being typed ([typed], possibly empty), lower case, when only
         * spaces lie between them: a full stop, a comma or a new line starts afresh.
         */
        fun wordBefore(text: String, typed: String): String? {
            val head = if (typed.isNotEmpty() && text.endsWith(typed)) text.dropLast(typed.length) else text
            if (head.isEmpty() || head.last() != ' ') return null
            return head.trimEnd(' ').takeLastWhile { it.isLetter() || it == '\'' }.lowercase().takeIf { it.isNotEmpty() }
        }

        private val ENDS = setOf(" ", "\n", ".", ",", "?", "!", ";", ":", ")")
        private val PUNCTUATION = setOf(".", ",", "?", "!", ";", ":")
        private const val OPENERS = "\"'([{“‘"
        private const val MOST_KEPT = 200
        /** The same window Android's own keyboard gives the second tap. */
        const val DOUBLE_SPACE_MS = 1_100L
        private const val CLOSERS = ")]}\"'”’"
        /** Emoji that are one character, the mark that makes ❤ red, and vowel signs. */
        private val SIGNS = setOf(CharCategory.OTHER_SYMBOL, CharCategory.NON_SPACING_MARK, CharCategory.COMBINING_SPACING_MARK)
        private val LAST_WORD = Regex("[\\p{L}']+ $")
    }
}
