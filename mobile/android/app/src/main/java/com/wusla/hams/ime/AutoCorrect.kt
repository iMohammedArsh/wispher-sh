package com.wusla.hams.ime

/** The text box, as much of it as correcting needs. */
interface TextBox {
    /** Up to [most] characters before the cursor. */
    fun before(most: Int): String

    /** Up to [most] characters after the cursor. */
    fun after(most: Int): String

    /** Take away [delete] characters before the cursor and [ahead] after it, and put [insert] there. */
    fun replace(delete: Int, insert: String, ahead: Int = 0)
}

/**
 * What happens between a key and the box when spelling is being fixed: the word being
 * typed is followed, corrected when it ends, and given back by Delete straight after.
 * A word the cursor goes back to is taken up again, so it gets its choices too.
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
    /** A word of another of the person's languages, which English spelling must not change. */
    private val theirs: (String) -> Boolean = { false },
    private val now: () -> Long = System::currentTimeMillis,
) {
    /** The word being typed, or gone back to: as far as the cursor. */
    var word = ""
        private set

    /** The rest of a word gone back to, after the cursor. */
    private var tail = ""

    /** The whole of the word under way. */
    val whole: String get() = word + tail

    /** The cursor went back to [word] and nothing has been typed into it since. */
    var returned = false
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
        // Space just after going back to a word changes nothing in it.
        val asItIs = returned || tail.isNotEmpty()
        returned = false
        when {
            text.all(::inWord) -> {
                if (word.isEmpty()) sentenceStart = startsSentence(box.before(4))
                box.replace(0, text)
                word += text
            }
            text in ENDS -> {
                // Picking a word or an emoji already put the space in.
                if (added && text == " " && box.before(1) == " ") {
                    forget()
                    if (space) spacedAt = now()
                    return
                }
                // A space put in by picking a word gives way to the punctuation after it.
                if (added && text in PUNCTUATION && box.before(1) == " ") {
                    box.replace(1, text)
                    forget()
                    return
                }
                if (asItIs || !emojify(box, text) && !correct(box, text)) box.replace(0, text)
                forget()
                if (space) spacedAt = now()
            }
            else -> {
                box.replace(0, text)
                forget()
            }
        }
    }

    /** The word is over without a key to end it (Send, Search, Go). */
    fun finish(box: TextBox, correcting: Boolean) {
        if (correcting && !returned && tail.isEmpty() && !emojify(box, "")) correct(box, "")
        reset()
    }

    /** "ok␣␣" becomes "ok. ", and Delete gives the two spaces back. */
    private fun fullStop(box: TextBox, stop: String): Boolean {
        val before = box.before(3)
        if (!before.endsWith(" ") || !endsWords(before.dropLast(1))) return false
        box.replace(1, "$stop ")
        forget()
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
        val typed: String
        val written: String
        if (word.isNotEmpty()) {
            typed = whole
            if (!stands(box)) return reset()
            written = emoji + gap(box)
            box.replace(word.length, written, tail.length)
        } else {
            typed = LAST_WORD.find(box.before(40))?.value ?: return reset()
            written = "$emoji "
            box.replace(typed.length, written)
        }
        reset()
        change = Change(written, typed, "")
        spaceAdded = written.endsWith(' ')
    }

    /**
     * An emoji picked for "<words> emoji" takes the place of the last [length] characters,
     * which are that phrase (and the space after it, if typed). Delete gives the words back.
     */
    fun swapPhrase(emoji: String, length: Int, box: TextBox) {
        val typed = box.before(length)
        if (typed.length != length || !typed.trimEnd().endsWith("emoji", ignoreCase = true)) return reset()
        box.replace(length, "$emoji ")
        reset()
        change = Change("$emoji ", typed, "")
        spaceAdded = true
    }

    private fun correct(box: TextBox, end: String): Boolean {
        val typed = word
        if (typed.isEmpty() || !fixing() || leaves(typed) || theirs(typed)) return false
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
            forget()
            return true
        }
        spacedAt = 0L
        returned = false
        word = word.dropLast(1)
        if (word.isEmpty()) tail = ""
        return false
    }

    /** A word tapped above the keys takes the place of the one being typed. */
    fun pick(choice: String, box: TextBox, learn: Boolean) {
        if (word.isEmpty() || !stands(box)) return reset()
        if (choice == whole && learn) keep(choice)
        val gap = gap(box)
        box.replace(word.length, choice + gap, tail.length)
        reset()
        spaceAdded = gap.isNotEmpty()
    }

    /** A word offered after a finished one is put in, with its space. */
    fun suggest(choice: String, box: TextBox) {
        reset()
        box.replace(0, "$choice ")
        spaceAdded = true
    }

    /**
     * The cursor moved, or Delete took something: the word it is now at the end of, or
     * inside, is the one under way. [takeUp] is off where spelling isn't looked at.
     */
    fun moved(box: TextBox, takeUp: Boolean = true) {
        if (!takeUp) {
            if (word.isNotEmpty() && !box.before(word.length).endsWith(word)) forget()
            return
        }
        val before = box.before(MOST_READ)
        var head = before.takeLastWhile(::inWord)
        // As it was: the keys wrote it.
        if (head == word && (tail.isEmpty() || box.after(tail.length) == tail)) return
        head = head.trimStart('\'')
        forget()
        // Part of something longer (an address, a handle, "4th") is left alone.
        val opening = before.dropLast(head.length).lastOrNull()
        if (head.isEmpty() || opening != null && !opening.isWhitespace() && opening !in OPENERS) return
        word = head
        tail = box.after(MOST_READ).takeWhile(::inWord)
        returned = true
        sentenceStart = startsSentence(before.dropLast(head.length))
        spaceAdded = false
    }

    fun reset() {
        forget()
        change = null
        spaceAdded = false
        spacedAt = 0L
    }

    private fun forget() {
        word = ""
        tail = ""
        returned = false
    }

    /** Whether the word is still where it was. */
    private fun stands(box: TextBox): Boolean =
        box.before(word.length).endsWith(word) && box.after(tail.length) == tail

    /** The space to put after a word taking this one's place: none where one, or a mark, follows. */
    private fun gap(box: TextBox): String {
        val next = box.after(tail.length + 1).drop(tail.length).firstOrNull()
        return if (next == null || next.isLetterOrDigit()) " " else ""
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
            return head.trimEnd(' ').takeLastWhile(::inWord).lowercase().takeIf { it.isNotEmpty() }
        }

        /**
         * A letter, an apostrophe, or a mark or joiner that belongs inside a word: Hindi and
         * Arabic vowel signs, Persian's zero-width non-joiner. Not the marks that shape emoji.
         */
        private fun inWord(c: Char): Boolean = c.isLetter() || c == '\'' || c == '\u200C' || c == '\u200D' ||
            (c.category == CharCategory.NON_SPACING_MARK || c.category == CharCategory.COMBINING_SPACING_MARK) &&
            c !in '\uFE00'..'\uFE0F' && c !in '\u20D0'..'\u20FF'

        private val ENDS = setOf(" ", "\n", ".", ",", "?", "!", ";", ":", ")")
        private val PUNCTUATION = setOf(".", ",", "?", "!", ";", ":")
        private const val OPENERS = "\"'([{“‘"
        private const val MOST_KEPT = 200
        /** As much of the box as is read to find the word the cursor is on. */
        private const val MOST_READ = 60
        /** The same window Android's own keyboard gives the second tap. */
        const val DOUBLE_SPACE_MS = 1_100L
        private const val CLOSERS = ")]}\"'”’"
        /** Emoji that are one character, the mark that makes ❤ red, and vowel signs. */
        private val SIGNS = setOf(CharCategory.OTHER_SYMBOL, CharCategory.NON_SPACING_MARK, CharCategory.COMBINING_SPACING_MARK)
        private val LAST_WORD = Regex("[\\p{L}'][\\p{L}\\p{Mn}\\p{Mc}\u200C\u200D']* $")
    }
}
