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
    private val byLength: List<List<String>>,
    /** Which letters each word of [byLength] has, to skip the ones that can't be it. */
    private val letters: List<IntArray>,
    private val fixes: Map<String, String>,
    /** Words people write that the list doesn't have: left as typed, and never suggested. */
    private val leave: Set<String>,
    /** Chat shorthand and what it stands for: offered, never put in by itself. */
    private val meanings: Map<String, String>,
    /** For each word, the words that most often come after it. */
    private val after: Map<String, Follow>,
    /** The same words in alphabetical order, so everything that starts with some letters is one stretch. */
    private val alpha: Array<String>,
    private val alphaCounts: LongArray,
    private val lnTotal: Double,
    private val total: Double,
) {
    /** The words that follow one word, most often first. */
    internal class Follow(val words: Array<String>, val counts: LongArray) {
        val total: Double = counts.sum().toDouble()
        private val at: Map<String, Int> = words.withIndex().associate { it.value to it.index }
        fun countOf(word: String): Long? = at[word]?.let { counts[it] }
    }

    /**
     * What [typed] was meant to be, or null to leave it as it is. A capital in the middle of
     * a sentence was typed on purpose (a name), so such a word only gets the sure fixes.
     * [mine] are the words the person has added to Hams themselves.
     */
    fun correct(typed: String, sentenceStart: Boolean, mine: Set<String> = emptySet(), previous: String? = null): String? {
        if (typed.isEmpty() || typed.length > LONGEST || !typed.all { it.isLetter() || it == '\'' }) return null
        // Acronyms and names like iPhone.
        if (typed.drop(1).any { it.isUpperCase() }) return null
        val word = typed.lowercase()
        if (word in mine || word in leave) return null
        val meant = meant(word, sureOnly = typed[0].isUpperCase() && !sentenceStart, follow = followOf(previous)) ?: return null
        val fixed = if (typed[0].isUpperCase()) meant.replaceFirstChar { it.uppercase() } else meant
        return fixed.takeIf { it != typed }
    }

    /**
     * Words [typed] may have been meant to be, likeliest first. Unlike [correct] these are
     * only offered, so a real word gets its near ones too ("lie" may be "like").
     */
    fun guesses(typed: String, sentenceStart: Boolean, previous: String? = null, limit: Int = 3): List<String> {
        if (typed.length < 2 || typed.length > LONGEST || !typed.all { it.isLetter() || it == '\'' }) return emptyList()
        val word = typed.lowercase()
        val sure = correct(typed, sentenceStart, previous = previous)
        val near = ArrayList<Pair<String, Double>>()
        nearest(word, followOf(previous)) { candidate, _, _, score -> if (candidate != word) near.add(candidate to score) }
        near.sortByDescending { it.second }
        return (listOfNotNull(sure) + near.take(limit).map { shown(it.first, typed) }).distinct().take(limit)
    }

    /** What a piece of chat shorthand stands for ("sry"), written the way [typed] was. */
    fun meaning(typed: String): String? = meanings[typed.lowercase()]?.let { shown(it, typed) }

    private fun followOf(previous: String?): Follow? = previous?.lowercase()?.let { after[it] }

    private fun meant(word: String, sureOnly: Boolean, follow: Follow?): String? {
        fixes[word]?.let { return it }
        if (sureOnly || word.length < 2 || word in counts) return null
        // Somebody's something: the name is theirs to spell.
        if (word.startsWith('\'') || word.endsWith("'s")) return null
        val near = nearest(word, follow)
        // A short word the list lacks is more often chat shorthand than a slip ("sry" is not
        // "dry"), so it only changes when the letters are the same (swapped or doubled), or into
        // one of the very commonest words ("rhe" is "the").
        if (word.length <= SHORT) {
            return (near.sure ?: near.best)?.takeIf { lettersOf(it) == lettersOf(word) || counts.getValue(it) >= VERY_COMMON }
        }
        // A doubled or missed double letter is the surest slip there is.
        if (near.sure != null) return near.sure
        val cut = split(word) ?: return near.best
        // Words run together, or one word with a slip in it ("diffrent" is not "diff rent").
        return if (near.best != null && near.bestScore >= cut.second) near.best else cut.first
    }

    /**
     * Up to [limit] words that begin with [typed], the likeliest first: the common ones, and
     * the ones that tend to come after [previous].
     */
    fun complete(typed: String, limit: Int, previous: String? = null): List<String> {
        if (typed.isEmpty()) return emptyList()
        val start = typed.lowercase()
        val follow = followOf(previous)
        val best = arrayOfNulls<String>(limit)
        val scores = DoubleArray(limit)
        var held = 0
        for (at in from(start) until to(start)) {
            val word = alpha[at]
            if (word.length <= start.length) continue
            val score = weight(alphaCounts[at], word, follow)
            if (held == limit && score <= scores[limit - 1]) continue
            var i = if (held < limit) held++ else limit - 1
            while (i > 0 && scores[i - 1] < score) {
                best[i] = best[i - 1]
                scores[i] = scores[i - 1]
                i--
            }
            best[i] = word
            scores[i] = score
        }
        return (0 until held).map { shown(best[it]!!, typed) }
    }

    /** The words most likely to come next after [previous], for the choices once a word is finished. */
    fun next(previous: String?, limit: Int): List<String> {
        val follow = followOf(previous) ?: return emptyList()
        return follow.words.take(limit).map { shown(it, "") }
    }

    /**
     * How likely each letter a to z is to come next after [typed] (the letters of a word being
     * typed, which may be empty), after the word [previous]. Adds up to 1; null when [typed]
     * doesn't begin any word, which is how a slip shows, so nothing is assumed.
     */
    fun letterOdds(typed: String, previous: String? = null): FloatArray? {
        val start = typed.lowercase()
        if (start.any { it !in 'a'..'z' && it != '\'' }) return null
        val follow = followOf(previous)
        val odds = DoubleArray(26)
        if (start.isEmpty()) {
            // A new word: how words begin, and how they begin after this one.
            for (i in odds.indices) odds[i] = firstLetters[i] * (if (follow != null) 0.4 else 1.0)
            if (follow != null) {
                for (i in follow.words.indices) {
                    val letter = follow.words[i][0]
                    if (letter in 'a'..'z') odds[letter - 'a'] += follow.counts[i] / follow.total * 0.6
                }
            }
        } else {
            for (at in from(start) until to(start)) {
                val word = alpha[at]
                if (word.length <= start.length) continue
                val letter = word[start.length]
                if (letter in 'a'..'z') odds[letter - 'a'] += weight(alphaCounts[at], word, follow)
            }
        }
        val sum = odds.sum()
        if (sum <= 0.0) return null
        return FloatArray(26) { (odds[it] / sum).toFloat() }
    }

    private val firstLetters: DoubleArray by lazy {
        DoubleArray(26).also { odds ->
            for (at in alpha.indices) {
                val letter = alpha[at][0]
                if (letter in 'a'..'z') odds[letter - 'a'] += alphaCounts[at] / total
            }
        }
    }

    /** How likely [word] is here: how common it is, and how often it follows the word before. */
    private fun weight(count: Long, word: String, follow: Follow?): Double {
        val common = count / total
        val together = follow?.countOf(word) ?: return common
        return common * 0.4 + together / follow.total * 0.6
    }

    private fun shown(word: String, typed: String): String {
        val fixed = if (word == "i" || word.startsWith("i'")) word.replaceFirstChar { it.uppercase() } else word
        return if (typed.isNotEmpty() && typed[0].isUpperCase()) fixed.replaceFirstChar { it.uppercase() } else fixed
    }

    /** The stretch of [alpha] that begins with [start]: its first place, and the one after its last. */
    private fun from(start: String): Int = bound(start, false)
    private fun to(start: String): Int = bound(start, true)

    private fun bound(start: String, past: Boolean): Int {
        var low = 0
        var high = alpha.size
        while (low < high) {
            val mid = (low + high) ushr 1
            val word = alpha[mid]
            val before = if (past) word.startsWith(start) || word < start else word < start
            if (before) low = mid + 1 else high = mid
        }
        return low
    }

    // ---- spelling ---------------------------------------------------------------------

    private class Near(val sure: String?, val best: String?, val bestScore: Double)

    private fun nearest(
        word: String,
        follow: Follow?,
        each: (word: String, cost: Float, count: Long, score: Double) -> Unit = { _, _, _, _ -> },
    ): Near {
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
                // A word that goes with the one before it is likelier, however rare.
                val context = follow?.countOf(candidate)?.let { 2.0 + ln(it / 1e7).coerceIn(0.0, 2.0) } ?: 0.0
                val weight = ln(count.toDouble()) + context
                // The further from what was typed, the more common a word has to be.
                if (weight < 9 + 4 * cost) return@forEachIndexed
                if (cost <= SURE && count >= 1_000_000 && count > sureCount) {
                    sure = candidate
                    sureCount = count
                }
                val score = weight - 12 * cost
                each(candidate, cost, count, score)
                if (score > bestScore) {
                    best = candidate
                    bestScore = score
                }
            }
        }
        return Near(sure, best, bestScore)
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
                val swap = last[j - 1] + if (t == w) 0f else if (neighbours(t, w)) 0.7f else FAR
                val extra = last[j] + if (i >= 2 && t == typed[i - 2]) SURE else 1f
                val missed = row[j - 1] + if (w == '\'') 0.2f else if (j >= 2 && w == word[j - 2]) SURE else OMITTED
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
        if (typed[0] != word[0] && !(typed.length > 1 && typed[1] == word[0] && word.length > 1 && word[1] == typed[0])) {
            total += if (neighbours(typed[0], word[0])) 0.2f else 0.5f
        }
        return total
    }

    // ---- missing spaces ----------------------------------------------------------------

    private class Cut(val parts: Int, val score: Double, val from: Int, val word: String)

    /** Words typed without their spaces and how likely that is, or null unless every piece is a common word. */
    private fun split(typed: String): Pair<String, Double>? {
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
        val score = cut.score
        val words = ArrayDeque<String>()
        while (cut.parts > 0) {
            words.addFirst(cut.word)
            cut = best[cut.from]!!
        }
        // Each missing space is a slip too, and each word a split makes is one more to be right about.
        return words.joinToString(" ") to score - (words.size - 1) * (lnTotal + MISSING_SPACE)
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
        private const val SHORT = 3
        private const val VERY_COMMON = 2_000_000_000L
        private const val MOST_FOLLOWERS = 8
        private const val LONGEST_PART = 18
        private const val MOST_PARTS = 6
        private const val SURE = 0.35f
        private const val MISSING_SPACE = 1.5

        /** A letter left out is the commonest slip; a far-off key the rarest. */
        private const val OMITTED = 0.9f
        private const val FAR = 1.05f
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
         * `typed>meant` fixes, `short~meant` shorthand, and words on their own that are to be left as typed.
         */
        fun load(list: Sequence<String>, extra: Sequence<String>, next: Sequence<String> = emptySequence()): Words {
            val counts = HashMap<String, Long>(120_000)
            val ranked = ArrayList<String>(90_000)
            val fixes = HashMap<String, String>()
            val leave = HashSet<String>()
            val meanings = HashMap<String, String>()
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
                val short = line.indexOf('~')
                when {
                    short > 0 -> {
                        leave.add(line.substring(0, short))
                        meanings[line.substring(0, short)] = line.substring(short + 1)
                    }
                    arrow > 0 -> fixes[line.substring(0, arrow)] = line.substring(arrow + 1)
                    ' ' in line -> add(line)
                    else -> leave.add(line.trim())
                }
            }
            // `first second count`: how often one word comes after another.
            val pairs = HashMap<String, HashMap<String, Long>>(20_000)
            for (line in next) {
                if (line.isBlank() || line.startsWith('#')) continue
                val parts = line.trim().split(' ')
                if (parts.size != 3) continue
                val count = parts[2].toLongOrNull() ?: continue
                if (parts[0] !in counts || parts[1] !in counts) continue
                val now = pairs.getOrPut(parts[0]) { HashMap() }
                // A later line (the hand-written ones) wins.
                now[parts[1]] = maxOf(now[parts[1]] ?: 0L, count)
            }
            val after = pairs.mapValues { (_, followers) ->
                val order = followers.entries.sortedByDescending { it.value }.take(MOST_FOLLOWERS)
                Follow(order.map { it.key }.toTypedArray(), order.map { it.value }.toLongArray())
            }
            // Stable, so words the list already ordered keep their order.
            ranked.sortByDescending { counts.getValue(it) }
            val longest = ranked.maxOfOrNull { it.length } ?: 0
            val byLength = List(longest + 1) { ArrayList<String>() }
            ranked.forEach { byLength[it.length].add(it) }
            val letters = byLength.map { words -> IntArray(words.size) { lettersOf(words[it]) } }
            val alpha = ranked.filter { word -> word.all { it in 'a'..'z' || it == '\'' } }.sorted().toTypedArray()
            val total = counts.values.sumOf { it.toDouble() }
            return Words(counts, byLength, letters, fixes, leave, meanings, after, alpha, LongArray(alpha.size) { counts.getValue(alpha[it]) }, ln(total), total)
        }
    }
}
