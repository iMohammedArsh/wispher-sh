package com.wusla.hams.ime

/**
 * The ending shown above the keys for the sentence being typed: when to ask for one, and what
 * is left of it as the person types on. Pure. Off until they turn it on under Tools.
 */
object Finish {
    /**
     * The most endings asked for in a day. Hams cloud counts these with dictation clean-up, so
     * they must not use it all.
     */
    const val DAILY = 20

    private val STOPS = setOf('.', '!', '?', '…', '。', '！', '？', '।', '۔', '؟')

    /**
     * Only after a space: a pause inside a word is someone still thinking of it. A sentence
     * that is already closed needs no ending.
     */
    fun worthAsking(sentence: String): Boolean =
        sentence.lastOrNull()?.isWhitespace() == true && sentence.trimEnd().lastOrNull()?.let { it !in STOPS } == true

    /** Whether another may be asked for, with [used] of them on [usedDay]. */
    fun allowed(today: Long, usedDay: Long, used: Int): Boolean = today != usedDay || used < DAILY

    /** A word of the ending: [label] is shown, and tapping it types [insert], everything up to it. */
    data class Piece(val label: String, val insert: String)

    /**
     * The words of [ending] not typed yet, given it was offered when the sentence read [asked]
     * and it reads [now]. Empty once their words part from it.
     */
    fun pieces(asked: String, ending: String, now: String): List<Piece> {
        val full = asked + ending
        if (now.length < asked.length || !full.startsWith(now)) return emptyList()
        return Regex("\\S+").findAll(full, asked.length)
            .filter { it.range.last >= now.length }
            .map { Piece(it.value, full.substring(now.length, it.range.last + 1)) }
            .toList()
    }
}
