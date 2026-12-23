package com.wusla.hams.ime

import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min

/**
 * Which key a finger meant. A thumb rarely lands in the middle of a key, and the next
 * letter is mostly predictable ("th" is followed by e, a, i, o, r), so a touch near the
 * edge of two keys goes to the likelier one. The middle of a key is always that key.
 * Pure (unit-tested); it keeps nothing.
 */
object TouchModel {
    /** A letter key and where it is, in the same units as the touch. */
    class Spot(val letter: Char, val left: Float, val top: Float, val width: Float, val height: Float) {
        val centreX: Float get() = left + width / 2
        val centreY: Float get() = top + height / 2

        /** Squared distance of a touch from the key's centre, in key widths and heights. */
        fun away(x: Float, y: Float): Float {
            val dx = (x - centreX) / width
            val dy = (y - centreY) / height
            return dx * dx + dy * dy
        }

        fun holds(x: Float, y: Float) = x >= left && x < left + width && y >= top && y < top + height
    }

    /** How loosely a touch lands around the key it meant, squared, in key sizes. */
    private const val SPREAD = 0.1f

    /** The most a likely letter can pull a touch in: the edge moves under a fifth of a key. Further turned "sis" into "sos". */
    private const val MOST = 1.8f

    /** A letter that nothing says is likely still gets this, so a wrong guess is never fatal. */
    private const val FLOOR = 0.01f

    /** Keys further than this (squared, in key sizes) are never candidates. */
    private const val REACH = 2.25f

    /** The middle of a key (this far from its centre, in key sizes) is always that key. */
    private const val CORE = 0.22f

    /**
     * The index in [spots] of the key a touch at ([x], [y]) meant. [odds] is how likely each
     * letter a to z is next, or null when nothing is known (the key under the finger wins).
     */
    fun pick(x: Float, y: Float, spots: List<Spot>, odds: FloatArray?): Int {
        if (spots.isEmpty()) return -1
        var under = spots.indexOfFirst { it.holds(x, y) }
        if (under < 0) under = spots.indices.minBy { spots[it].away(x, y) }
        if (odds == null) return under
        val own = spots[under]
        val dx = (x - own.centreX) / own.width
        val dy = (y - own.centreY) / own.height
        if (dx * dx <= CORE * CORE && dy * dy <= CORE * CORE) return under
        // Likelier than the likeliest nearby, by no more than MOST in the end.
        var top = FLOOR
        for (spot in spots) if (spot.away(x, y) <= REACH) top = max(top, likelihood(spot, odds))
        var best = under
        var bestScore = Float.NEGATIVE_INFINITY
        for (index in spots.indices) {
            val spot = spots[index]
            val away = spot.away(x, y)
            if (away > REACH) continue
            val prior = max(ln(likelihood(spot, odds)), ln(top) - MOST)
            val score = prior - away / (2 * SPREAD)
            if (score > bestScore) {
                bestScore = score
                best = index
            }
        }
        return best
    }

    private fun likelihood(spot: Spot, odds: FloatArray): Float {
        val at = spot.letter - 'a'
        return max(FLOOR, if (at in odds.indices) odds[at] else FLOOR)
    }

    /**
     * How much bigger a key is drawn, as a factor, so the likely keys are the ones that look
     * easy to hit. Below a few in a hundred it isn't drawn bigger at all.
     */
    fun grow(chance: Float): Float = if (chance < 0.05f) 1f else 1f + 0.1f * min(1f, chance * 2.5f)
}
