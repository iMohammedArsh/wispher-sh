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

    /** Words the person put back after a correction: theirs, until the keyboard is closed. */
    private val kept = LinkedHashSet<String>()

    fun leaves(typed: String): Boolean = typed.lowercase() in kept

    /** A key that types [text]. [correcting] is off in passwords, addresses and other languages. */
    fun key(text: String, box: TextBox, correcting: Boolean) {
        if (!correcting) {
            reset()
            box.replace(0, text)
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
                // A space put in by picking a word gives way to the punctuation after it.
                if (added && text in PUNCTUATION && box.before(1) == " ") {
                    box.replace(1, text)
                    word = ""
                    return
                }
                if (!correct(box, text)) box.replace(0, text)
                word = ""
            }
            else -> {
                box.replace(0, text)
                word = ""
            }
        }
    }

    /** The word is over without a key to end it (Send, Search, Go). */
    fun finish(box: TextBox, correcting: Boolean) {
        if (correcting) correct(box, "")
        reset()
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
            if (learn) keep(last.original)
            word = ""
            return true
        }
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
    }
}
