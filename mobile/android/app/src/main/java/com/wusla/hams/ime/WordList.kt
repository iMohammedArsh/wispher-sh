package com.wusla.hams.ime

import java.text.Normalizer
import java.util.Locale
import kotlin.math.abs
import kotlin.math.min

/**
 * Words of a language other than English, for the choices above the keys: how a half-typed
 * word ends and what a slip may have meant. Nothing is ever changed from this list.
 * Pure (unit-tested); it reads nothing and keeps nothing that was typed.
 */
class WordList private constructor(
    private val locale: Locale,
    /** The words, ordered by [keys]. */
    private val words: Array<String>,
    /** Each word as it is matched: lower case, without Latin and Greek accents. */
    private val keys: Array<String>,
    private val counts: LongArray,
    /** A word seen at least this often is one of the common ones. */
    private val commonCount: Long,
) {
    /** Whether [typed] is a common word of this language, as written. */
    fun common(typed: String): Boolean {
        val word = typed.lowercase(locale)
        val key = fold(word, locale)
        var at = from(key)
        while (at < keys.size && keys[at] == key) {
            if (words[at] == word) return counts[at] >= commonCount
            at++
        }
        return false
    }

    /**
     * Up to [limit] words for [typed]: the same word with its accents, then how it may end,
     * and what may have been meant. A word the list lacks gets the near ones first.
     */
    fun suggest(typed: String, limit: Int = 3): List<String> {
        if (typed.isEmpty() || typed.length > LONGEST) return emptyList()
        val word = typed.lowercase(locale)
        val key = fold(word, locale)
        val accented = ArrayList<Int>()
        val longer = ArrayList<Int>()
        var known = false
        var at = from(key)
        while (at < keys.size && keys[at].startsWith(key)) {
            when {
                words[at] == word -> known = true
                keys[at] == key -> accented.add(at)
                else -> longer.add(at)
            }
            at++
        }
        val near = if (key.length < 2) emptyList() else near(key, limit)
        val endings = longer.sortedByDescending { counts[it] }.take(limit)
        val order = accented.sortedByDescending { counts[it] } + if (known) endings + near else near.take(limit - 1) + endings + near
        return order.map { shown(words[it], typed) }.filter { it != typed }.distinct().take(limit)
    }

    /** Words one slip away (two in a long word), the closest and commonest first. */
    private fun near(key: String, limit: Int): List<Int> {
        val most = if (key.length >= 6) 2 else 1
        val found = ArrayList<Pair<Int, Int>>()
        val rows = Array(3) { IntArray(LONGEST + 4) }
        for (at in keys.indices) {
            val other = keys[at]
            if (abs(other.length - key.length) > most || other.length > LONGEST || other == key) continue
            // The first letter is the one people get right, unless the first two were swapped.
            if (other[0] != key[0] && !(key.length > 1 && other.length > 1 && key[1] == other[0] && key[0] == other[1])) continue
            val cost = distance(key, other, most, rows)
            if (cost <= most) found.add(at to cost)
        }
        return found.sortedWith(compareBy<Pair<Int, Int>> { it.second }.thenByDescending { counts[it.first] }).take(limit).map { it.first }
    }

    private fun distance(typed: String, word: String, most: Int, rows: Array<IntArray>): Int {
        var before = rows[0]
        var last = rows[1]
        var row = rows[2]
        for (j in 0..word.length) last[j] = j
        for (i in 1..typed.length) {
            row[0] = i
            var lowest = i
            for (j in 1..word.length) {
                var cost = min(last[j - 1] + if (typed[i - 1] == word[j - 1]) 0 else 1, min(last[j], row[j - 1]) + 1)
                if (i > 1 && j > 1 && typed[i - 1] == word[j - 2] && typed[i - 2] == word[j - 1]) cost = min(cost, before[j - 2] + 1)
                row[j] = cost
                lowest = min(lowest, cost)
            }
            if (lowest > most) return lowest
            val spare = before
            before = last
            last = row
            row = spare
        }
        return last[word.length]
    }

    private fun from(key: String): Int {
        var low = 0
        var high = keys.size
        while (low < high) {
            val mid = (low + high) ushr 1
            if (keys[mid] < key) low = mid + 1 else high = mid
        }
        return low
    }

    private fun shown(word: String, typed: String): String =
        if (typed[0].isUpperCase()) word.replaceFirstChar { it.toString().uppercase(locale) } else word

    companion object {
        private const val LONGEST = 30
        private const val COMMON_WORDS = 8_000

        private val ACCENTS = Regex("[\\u0300-\\u036F]")

        fun fold(word: String, locale: Locale): String =
            Normalizer.normalize(word.lowercase(locale), Normalizer.Form.NFD).replace(ACCENTS, "")

        /** [lines] are `word count`, commonest first; [language] is its code. */
        fun load(lines: Sequence<String>, language: String): WordList {
            val locale = Locale.forLanguageTag(language)
            class Entry(val word: String, val key: String, val count: Long)
            val all = ArrayList<Entry>(30_000)
            for (line in lines) {
                val space = line.indexOf(' ')
                if (space <= 0) continue
                val count = line.substring(space + 1).trim().toLongOrNull() ?: continue
                val word = line.substring(0, space)
                all.add(Entry(word, fold(word, locale), count))
            }
            val common = if (all.size > COMMON_WORDS) all[COMMON_WORDS - 1].count else 0L
            all.sortBy { it.key }
            return WordList(locale, Array(all.size) { all[it].word }, Array(all.size) { all[it].key }, LongArray(all.size) { all[it].count }, common)
        }
    }
}
