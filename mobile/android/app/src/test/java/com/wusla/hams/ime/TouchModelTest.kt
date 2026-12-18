package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchModelTest {
    // A phone's three rows, 40 wide and 50 high; the second row is a half key in, the third a key in.
    private val spots: List<TouchModel.Spot> = buildList {
        listOf("qwertyuiop" to 0f, "asdfghjkl" to 20f, "zxcvbnm" to 60f).forEachIndexed { row, (letters, indent) ->
            letters.forEachIndexed { at, letter -> add(TouchModel.Spot(letter, indent + at * 40f, row * 50f, 40f, 50f)) }
        }
    }

    private fun odds(vararg likely: Pair<Char, Float>) = FloatArray(26).also { o -> likely.forEach { (c, p) -> o[c - 'a'] = p } }

    private fun key(x: Float, y: Float, odds: FloatArray?) = spots[TouchModel.pick(x, y, spots, odds)].letter

    @Test
    fun without_a_guess_the_key_under_the_finger_wins() {
        assertEquals('w', key(79f, 10f, null))
        assertEquals('e', key(81f, 10f, null))
    }

    @Test
    fun the_middle_of_a_key_is_always_that_key() {
        val sure = odds('e' to 0.95f)
        // Dead centre of w, and a little off it.
        assertEquals('w', key(60f, 25f, sure))
        assertEquals('w', key(67f, 30f, sure))
    }

    @Test
    fun an_edge_goes_to_the_likelier_neighbour() {
        val afterTh = odds('e' to 0.6f, 'a' to 0.15f, 'i' to 0.1f)
        // Just inside w, on the side of e: w is nearly impossible after "th", e is nearly sure.
        assertEquals('e', key(74f, 25f, afterTh))
        // The other way round: just inside e, on the side of w, when w is the likely one.
        assertEquals('w', key(86f, 25f, odds('w' to 0.6f)))
        // And it works down a row too: s is likelier than the w above it.
        assertEquals('s', key(70f, 46f, odds('s' to 0.6f)))
    }

    @Test
    fun a_guess_cannot_pull_in_a_key_far_away() {
        val sure = odds('p' to 0.9f)
        assertEquals('q', key(20f, 25f, sure))
        assertEquals('w', key(55f, 10f, sure))
        // Touches off every key's own side by more than a quarter key stay put.
        assertEquals('e', key(100f, 20f, odds('w' to 0.9f)))
    }

    @Test
    fun a_mild_guess_does_not_change_much() {
        val mild = odds('e' to 0.12f, 'w' to 0.1f)
        assertEquals('w', key(78f, 25f, mild))
        assertEquals('e', key(82f, 25f, mild))
    }

    @Test
    fun a_touch_outside_every_key_goes_to_the_nearest() {
        assertEquals('q', key(-5f, 25f, null))
        assertEquals('p', key(500f, 25f, odds('q' to 0.9f)))
    }

    @Test
    fun likely_keys_are_drawn_a_little_bigger() {
        assertEquals(1f, TouchModel.grow(0.02f), 0f)
        assertTrue(TouchModel.grow(0.2f) > 1.03f)
        assertTrue(TouchModel.grow(0.6f) <= 1.1f + 1e-6f)
        assertTrue(TouchModel.grow(0.3f) < TouchModel.grow(0.5f))
    }
}
