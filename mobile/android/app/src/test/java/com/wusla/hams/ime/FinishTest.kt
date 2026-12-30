package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FinishTest {
    private val asked = "I will send the report"
    private val ending = " by tomorrow morning."

    @Test
    fun eachWordAddsEverythingUpToIt() {
        val pieces = Finish.pieces(asked, ending, asked)
        assertEquals(listOf("by", "tomorrow", "morning."), pieces.map { it.label })
        assertEquals(" by tomorrow", pieces[1].insert)
    }

    @Test
    fun typingAlongShortensIt() {
        val pieces = Finish.pieces(asked, ending, "$asked by tom")
        assertEquals(listOf("tomorrow", "morning."), pieces.map { it.label })
        assertEquals("orrow", pieces.first().insert)
    }

    @Test
    fun otherWordsOrDeletingPutItAway() {
        assertTrue(Finish.pieces(asked, ending, "$asked to").isEmpty())
        assertTrue(Finish.pieces(asked, ending, "I will send").isEmpty())
        assertTrue(Finish.pieces(asked, ending, asked + ending).isEmpty())
    }

    @Test
    fun closedSentencesAndASpentDayAskNothing() {
        assertTrue(Finish.worthAsking("I will send it "))
        assertFalse(Finish.worthAsking("I will send it. "))
        assertFalse(Finish.worthAsking("I will send the rep"))
        assertFalse(Finish.allowed(today = 5, usedDay = 5, used = Finish.DAILY))
        assertTrue(Finish.allowed(today = 6, usedDay = 5, used = Finish.DAILY))
    }
}
