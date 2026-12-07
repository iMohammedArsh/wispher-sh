package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class DownloadFailureTextTest {
    @Test
    fun theEnginesSentenceIsShownOnceAndAsItIs() {
        val engine = "The download stopped. Check your internet and try again: it carries on where it left off."
        assertEquals(engine, Downloads.failureText(engine))
    }

    @Test
    fun otherReasonsGetALeadInAndTheResumeHint() {
        val text = Downloads.failureText("Not enough space on this phone.")
        assertTrue(text.startsWith("The download stopped. Not enough space"))
        assertTrue(text.contains("carries on"))
    }

    @Test
    fun noReasonStillSaysWhatToDo() {
        val text = Downloads.failureText(null)
        assertTrue(text.startsWith("The download stopped."))
        assertFalse(text.contains("null"))
    }
}
