package com.wusla.hams.ui

import com.wusla.hams.ui.components.liveTail
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LiveWordsTest {
    @Test
    fun shortTextIsShownAsItIs() {
        assertEquals("Hello there", liveTail("  Hello there "))
    }

    @Test
    fun longTextKeepsTheNewestWordsAndMarksTheCut() {
        val text = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen"
        val tail = liveTail(text, 30)
        assertTrue(tail.startsWith("…"))
        assertTrue(tail.endsWith("fourteen"))
        assertTrue("fits: $tail", tail.length <= 31)
    }

    @Test
    fun aWordIsNeverCutInHalf() {
        val tail = liveTail("alpha beta gamma delta epsilon", 14)
        // Every word after the mark is a whole word from the text.
        tail.removePrefix("…").split(' ').forEach { assertTrue(it, it in "alpha beta gamma delta epsilon".split(' ')) }
    }

    @Test
    fun oneVeryLongWordStillShowsItsEnd() {
        val tail = liveTail("x".repeat(200), 20)
        assertEquals("…" + "x".repeat(20), tail)
    }
}
