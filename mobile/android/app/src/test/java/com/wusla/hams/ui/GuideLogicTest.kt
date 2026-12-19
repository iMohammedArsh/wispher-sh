package com.wusla.hams.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GuideLogicTest {
    private val none = GuideEvidence(dictations = 0, handsFreeUsed = false, texts = emptyList(), apps = emptyList(), dictionaryCount = 0)
    private fun done(e: GuideEvidence) = guideProgress(e).lessons.filter { it.done }.map { it.id }

    @Test
    fun startsWithNothingTicked() {
        val g = guideProgress(none)
        assertEquals(0, g.done)
        assertEquals(5, g.total)
        assertFalse(g.finished)
    }

    @Test
    fun talkTicksAfterAnyDictation() {
        assertEquals(listOf(LessonId.Talk), done(none.copy(dictations = 1)))
    }

    @Test
    fun handsFreeTicksOnlyOnceALockedRecordingWasSeen() {
        assertEquals(listOf(LessonId.HandsFree), done(none.copy(handsFreeUsed = true)))
    }

    @Test
    fun teachTicksWhenTheDictionaryHasAnEntry() {
        assertEquals(listOf(LessonId.Teach), done(none.copy(dictionaryCount = 1)))
    }

    @Test
    fun everythingDoneIsFinished() {
        val all = GuideEvidence(9, true, listOf("Hi\nthere"), listOf("WhatsApp"), 2)
        val g = guideProgress(all)
        assertTrue(g.finished)
        assertEquals(5, g.done)
    }

    @Test
    fun aLineBreakOrAnEmojiCountsAsASpokenCommand() {
        assertTrue(usedSpokenCommand(listOf("First line\nSecond line")))
        assertTrue(usedSpokenCommand(listOf("Ship it 🔥")))
        assertTrue(usedSpokenCommand(listOf("Ship it ✅")))
    }

    @Test
    fun plainTextDigitsAndTradeMarksDoNot() {
        assertFalse(usedSpokenCommand(listOf("Just a sentence, with 123 and © 2026™.")))
        assertFalse(usedSpokenCommand(emptyList()))
    }

    @Test
    fun anyAppButHamsItselfCounts() {
        assertTrue(usedOtherApp(listOf("WhatsApp")))
        assertFalse(usedOtherApp(listOf("Hams", " ", "")))
        assertTrue(usedOtherApp(listOf("hams", "Messages")))
    }
}
