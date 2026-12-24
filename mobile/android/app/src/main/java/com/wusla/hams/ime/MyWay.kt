package com.wusla.hams.ime

/**
 * The "My way" button that comes up when typing pauses: which part of the box it would
 * rewrite. Pure. Nothing is sent anywhere until the button is tapped.
 */
object MyWay {
    /** How long typing rests before the button is offered. */
    const val PAUSE_MS = 1_000L
    private const val MIN_WORDS = 4
    private const val MAX_CHARS = 400

    /** How much of the box to read: enough to tell that a sentence is too long. */
    const val READ = MAX_CHARS + 100

    /** Marks that end a sentence when a space follows; a decimal point has none. */
    private val SPACED = setOf('.', '!', '?', '…', '।', '۔', '؟')

    /** Marks that end a sentence on their own, in writing with no spaces. */
    private val UNSPACED = setOf('。', '！', '？')

    /**
     * The sentence that ends at the cursor, exactly as it stands in the box (closing mark and
     * spaces included), or null when there is none worth rewriting: the cursor is inside other
     * text, or the sentence is very short or very long.
     */
    fun sentence(before: String, after: String): String? {
        if (after.isNotBlank()) return null
        // Where the sentence's own closing marks begin; a break there doesn't count.
        var end = before.trimEnd().length
        while (end > 0 && before[end - 1].let { it in SPACED || it in UNSPACED }) end--
        var start = 0
        for (i in end - 1 downTo 0) {
            val c = before[i]
            if (c == '\n' || c in UNSPACED || c in SPACED && before.getOrNull(i + 1)?.isWhitespace() == true) {
                start = i + 1
                break
            }
        }
        while (start < end && before[start].isWhitespace()) start++
        val sentence = before.substring(start)
        val words = sentence.split(Regex("\\s+")).count { word -> word.any(Char::isLetter) }
        return sentence.takeIf { words >= MIN_WORDS && it.trim().length <= MAX_CHARS }
    }
}
