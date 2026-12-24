package com.wusla.hams.ime

/** Something the user copied, offered on the keyboard strip as a one-tap Paste chip. */
data class ClipOffer(
    val text: String,
    val stamp: Long,
    /** Shown as dots: the box is a password box. */
    val masked: Boolean = false,
)

/**
 * The rules for the Paste chip (what Gboard calls a clipboard suggestion). Pure, so they are unit-tested.
 * The clipboard text is never logged. What is kept for later is [ClipHistory]'s business.
 */
object ClipSuggestions {
    /** A copy older than this is no longer "what I just copied". */
    const val FRESH_MS = 60L * 60 * 1000

    /** Longer clips are left to the normal paste menu; the chip is for quick snippets. */
    const val MAX_CHARS = 20_000

    private const val PREVIEW_CHARS = 22

    /** What a masked chip reads. The same for every length, so it gives nothing away. */
    const val DOTS = "••••••••"

    /**
     * The chip to show, or null. Nothing shows for a copy that is old, empty, too long, or one
     * the user already pasted or dismissed (`handledStamp`). A password box shows it as dots,
     * including what a password manager copied. Elsewhere a clip the source app marked
     * sensitive is not offered, and neither is anything in a private box.
     */
    fun offer(
        text: String?,
        stamp: Long,
        sensitive: Boolean,
        password: Boolean,
        private: Boolean,
        handledStamp: Long,
        now: Long,
    ): ClipOffer? {
        if (text.isNullOrBlank() || (!password && (sensitive || private))) return null
        if (text.length > MAX_CHARS) return null
        if (stamp <= 0 || stamp == handledStamp) return null
        if (now - stamp > FRESH_MS || stamp > now + 60_000) return null
        return ClipOffer(text, stamp, masked = password)
    }

    /** One short line for the chip: whitespace collapsed, cut with an ellipsis. */
    fun preview(text: String): String {
        val line = text.trim().replace(Regex("\\s+"), " ")
        if (line.length <= PREVIEW_CHARS) return line
        // Don't cut a surrogate pair in half.
        var end = PREVIEW_CHARS
        if (Character.isHighSurrogate(line[end - 1])) end--
        return line.substring(0, end).trimEnd() + "…"
    }
}
