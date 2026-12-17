package com.wusla.hams.ime

import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.min

/**
 * The English word list behind the letter keys: what a mistyped word was meant to be,
 * where the spaces go in words typed together, and how a half-typed word ends.
 * Pure (unit-tested); it reads nothing and keeps nothing that was typed.
 */
class Words private constructor(
    private val counts: Map<String, Long>,
    /** Most common first, for finishing a half-typed word. */
    private val ranked: List<String>,
    private val byLength: List<List<String>>,
    /** Which letters each word of [byLength] has, to skip the ones that can't be it. */
    private val letters: List<IntArray>,
    private val fixes: Map<String, String>,
    /** Words people write that the list doesn't have: left as typed, and never suggested. */
    private val leave: Set<String>,
) {
    /**
     * What [typed] was meant to be, or null to leave it as it is. A capital in the middle of
     * a sentence was typed on purpose (a name), so such a word only gets the sure fixes.
     * [mine] are the words the person has added to Hams themselves.
     */
    fun correct(typed: String, sentenceStart: Boolean, mine: Set<String> = emptySet()): String? {
        if (typed.isEmpty() || typed.length > LONGEST || !typed.all { it.isLetter() || it == '\'' }) return null
        // Acronyms and names like iPhone.
        if (typed.drop(1).any { it.isUpperCase() }) return null
        val word = typed.lowercase()
        if (word in mine || word in leave) return null
        val meant = meant(word, sureOnly = typed[0].isUpperCase() && !sentenceStart) ?: return null
        val fixed = if (typed[0].isUpperCase()) meant.replaceFirstChar { it.uppercase() } else meant
        return fixed.takeIf { it != typed }
    }

    private fun meant(word: String, sureOnly: Boolean): String? {
        fixes[word]?.let { return it }
        if (sureOnly || word.length < 2 || word in counts) return null
        // Somebody's something: the name is theirs to spell.
        if (word.startsWith('\'') || word.endsWith("'s")) return null
        val near = nearest(word)
        // A doubled or missed double letter is the surest slip there is.
        if (near.sure != null) return near.sure
        return split(word) ?: near.best
    }

    /** Up to [limit] words that begin with [typed], the most common first. */
    fun complete(typed: String, limit: Int): List<String> {
        if (typed.isEmpty()) return emptyList()
        val start = typed.lowercase()
        val found = ranked.asSequence().filter { it.length > start.length && it.startsWith(start) }.take(limit).toList()
        return found.map { word ->
            val shown = if (word == "i" || word.startsWith("i'")) word.replaceFirstChar { it.uppercase() } else word
            if (typed[0].isUpperCase()) shown.replaceFirstChar { it.uppercase() } else shown
        }
    }

    // ---- spelling ---------------------------------------------------------------------

    private class Near(val sure: String?, val best: String?)

    private fun nearest(word: String): Near {
        val most = when (word.length) {
            2 -> 0.7f
            3, 4 -> 1.0f
            5, 6 -> 1.5f
            else -> 2.0f
        }
        var sure: String? = null
        var sureCount = 0L
        var best: String? = null
        var bestScore = Double.NEGATIVE_INFINITY
        val rows = Array(3) { FloatArray(LONGEST + 3) }
        // A letter one has and the other lacks costs at least 0.7, so this many at most.
        val strays = (most / 0.7f).toInt()
        val mask = lettersOf(word)
        for (length in (word.length - 2).coerceAtLeast(2)..min(word.length + 2, byLength.lastIndex)) {
            val masks = letters[length]
            byLength[length].forEachIndexed { at, candidate ->
                if (Integer.bitCount(mask and masks[at].inv()) > strays || Integer.bitCount(masks[at] and mask.inv()) > strays) return@forEachIndexed
                val cost = distance(word, candidate, most, rows)
                if (cost > most) return@forEachIndexed
                val count = counts.getValue(candidate)
                val weight = ln(count.toDouble())
                // The further from what was typed, the more common a word has to be.
                if (weight < 9 + 4 * cost) return@forEachIndexed
                if (cost <= SURE && count >= 1_000_000 && count > sureCount) {
                    sure = candidate
                    sureCount = count
                }
                val score = weight - 12 * cost
                if (score > bestScore) {
                    best = candidate
                    bestScore = score
                }
            }
        }
        return Near(sure, best)
    }

    /**
     * How many slips turn [word] into [typed], counting the likely ones as less than one:
     * a neighbouring key, two letters swapped, a double letter, a missing apostrophe.
     * Gives up (returns more than [most]) as soon as it can't stay within it.
     */
    private fun distance(typed: String, word: String, most: Float, rows: Array<FloatArray>): Float {
        var before = rows[0]
        var last = rows[1]
        var row = rows[2]
        for (j in 0..word.length) last[j] = j.toFloat()
        var lastLowest = 0f
        for (i in 1..typed.length) {
            val t = typed[i - 1]
            row[0] = i.toFloat()
            var lowest = row[0]
            for (j in 1..word.length) {
                val w = word[j - 1]
                val swap = last[j - 1] + if (t == w) 0f else if (neighbours(t, w)) 0.7f else 1f
                val extra = last[j] + if (i >= 2 && t == typed[i - 2]) SURE else 1f
                val missed = row[j - 1] + if (w == '\'') 0.2f else if (j >= 2 && w == word[j - 2]) SURE else 1f
                var cost = min(swap, min(extra, missed))
                if (i >= 2 && j >= 2 && t == word[j - 2] && typed[i - 2] == w && t != w) cost = min(cost, before[j - 2] + 0.7f)
                row[j] = cost
                if (cost < lowest) lowest = cost
            }
            // A swap reaches two rows back, so both have to be hopeless.
            if (lowest > most && lastLowest > most) return lowest
            lastLowest = lowest
            val spare = before
            before = last
            last = row
            row = spare
        }
        var total = last[word.length]
        // The first letter is the one people get right.
        if (typed[0] != word[0] && !(typed.length > 1 && typed[1] == word[0] && word.length > 1 && word[1] == typed[0])) total += 0.5f
        return total
    }

    // ---- missing spaces ----------------------------------------------------------------

    private class Cut(val parts: Int, val score: Double, val from: Int, val word: String)

    /** Words typed without their spaces, or null unless every piece is a common word. */
    private fun split(typed: String): String? {
        if (typed.length < 3) return null
        val best = arrayOfNulls<Cut>(typed.length + 1)
        best[0] = Cut(0, 0.0, 0, "")
        for (end in 1..typed.length) {
            for (from in (end - LONGEST_PART).coerceAtLeast(0) until end) {
                val before = best[from] ?: continue
                val piece = typed.substring(from, end)
                val word = part(piece) ?: continue
                if (!follows(before.word, word)) continue
                val parts = before.parts + 1
                val score = before.score + ln((counts[piece] ?: 5_000_000L).toDouble())
                val current = best[end]
                // Fewest words first, then the most likely ones.
                if (current == null || parts < current.parts || parts == current.parts && score > current.score) {
                    best[end] = Cut(parts, score, from, word)
                }
            }
        }
        var cut = best[typed.length] ?: return null
        // "fat him a" is nobody's sentence.
        if (cut.parts !in 2..MOST_PARTS || cut.word == "a" || cut.word == "an") return null
        val words = ArrayDeque<String>()
        while (cut.parts > 0) {
            words.addFirst(cut.word)
            cut = best[cut.from]!!
        }
        return words.joinToString(" ")
    }

    /** Pairs that don't occur, which is how a name gets cut in two ("an and"). */
    private fun follows(before: String, word: String): Boolean = when {
        before == "a" || before == "an" -> word !in setOf("a", "an", "and", "or", "am")
        word == "am" -> before == "i" || before == "I"
        else -> true
    }

    /** A piece that may stand as its own word, written as it should be. Short pieces are held to a list. */
    private fun part(piece: String): String? {
        fixes[piece]?.let { return it }
        val count = counts[piece] ?: return null
        val allowed = when (piece.length) {
            1 -> piece == "a" || piece == "i"
            2 -> piece in TWO_LETTERS
            3 -> count >= 20_000_000
            else -> count >= 3_000_000
        }
        return piece.takeIf { allowed }
    }

    companion object {
        private const val LONGEST = 40
        private const val LONGEST_PART = 18
        private const val MOST_PARTS = 6
        private const val SURE = 0.35f
        private val TWO_LETTERS = setOf(
            "am", "an", "as", "at", "be", "by", "do", "go", "he", "hi", "if", "in", "is", "it",
            "me", "my", "no", "of", "oh", "ok", "on", "or", "so", "to", "up", "us", "we",
        )
        private val QWERTY = listOf("qwertyuiop" to 0f, "asdfghjkl" to 0.25f, "zxcvbnm" to 0.75f)

        /** Where each letter sits, in key widths. */
        private val KEYS: Map<Char, Pair<Float, Int>> = buildMap {
            QWERTY.forEachIndexed { row, (letters, indent) ->
                letters.forEachIndexed { at, letter -> put(letter, at + indent to row) }
            }
        }

        private fun lettersOf(word: String): Int =
            word.fold(0) { mask, c -> if (c in 'a'..'z') mask or (1 shl (c - 'a')) else mask }

        private fun neighbours(a: Char, b: Char): Boolean {
            val one = KEYS[a] ?: return false
            val other = KEYS[b] ?: return false
            return abs(one.first - other.first) <= 1f && abs(one.second - other.second) <= 1
        }

        /**
         * [list] is `word count` lines, most common first. [extra] adds words the same way,
         * `typed>meant` fixes, and words on their own that are to be left as typed.
         */
        fun load(list: Sequence<String>, extra: Sequence<String>): Words {
            val counts = HashMap<String, Long>(120_000)
            val ranked = ArrayList<String>(90_000)
            val fixes = HashMap<String, String>()
            val leave = HashSet<String>()
            fun add(line: String) {
                val space = line.indexOf(' ')
                if (space <= 0) return
                val word = line.substring(0, space)
                val count = line.substring(space + 1).trim().toLongOrNull() ?: return
                if (counts.put(word, count) == null) ranked.add(word)
            }
            list.forEach { add(it.removePrefix("﻿")) }
            for (line in extra) {
                if (line.isBlank() || line.startsWith('#')) continue
                val arrow = line.indexOf('>')
                when {
                    arrow > 0 -> fixes[line.substring(0, arrow)] = line.substring(arrow + 1)
                    ' ' in line -> add(line)
                    else -> leave.add(line.trim())
                }
            }
            // Stable, so words the list already ordered keep their order.
            ranked.sortByDescending { counts.getValue(it) }
            val longest = ranked.maxOfOrNull { it.length } ?: 0
            val byLength = List(longest + 1) { ArrayList<String>() }
            ranked.forEach { byLength[it.length].add(it) }
            val letters = byLength.map { words -> IntArray(words.size) { lettersOf(words[it]) } }
            return Words(counts, ranked, byLength, letters, fixes, leave)
        }
    }
}
