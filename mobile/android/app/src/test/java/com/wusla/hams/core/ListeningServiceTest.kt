package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ListeningServiceTest {
    @Test
    fun shortWordsAreShownWhole() {
        assertEquals("Send it to Anna", ListeningService.liveTail("  Send it to Anna "))
    }

    @Test
    fun longWordsKeepTheEndAndMarkTheCut() {
        val text = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen"
        val tail = ListeningService.liveTail(text, max = 40)
        assertTrue(tail, tail.startsWith("…"))
        assertTrue(tail, tail.endsWith("sixteen"))
        assertTrue(tail, tail.length <= 41)
        assertTrue("starts on a whole word: $tail", !tail.drop(1).startsWith("e ") && text.contains(tail.drop(1)))
    }
}
