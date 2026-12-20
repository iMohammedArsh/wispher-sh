package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Test

class SampleCatcherTest {
    private var clock = 10_000L
    private val kept = mutableListOf<String>()
    private val catcher = SampleCatcher({ clock }, { kept.add(it) })

    private val message = "see you at the usual place at six"

    @Test
    fun aMessageIsKeptOnceWhenTheAppEmptiesTheBox() {
        catcher.look(message)
        catcher.moved(message.length, 0, 0)
        assertEquals(listOf(message), kept)
        // Nothing is left to hand over twice.
        catcher.moved(message.length, 0, 0)
        assertEquals(1, kept.size)
    }

    @Test
    fun aSelectionThatWasDeletedIsNotAMessage() {
        catcher.look(message)
        catcher.moved(0, 0, message.length)
        catcher.moved(message.length, 0, 0)
        assertEquals(emptyList<String>(), kept)
    }

    @Test
    fun onlyAPieceOfALongerMessageIsNotKept() {
        catcher.look(message)
        catcher.moved(message.length * 3, 0, 0)
        assertEquals(emptyList<String>(), kept)
    }

    @Test
    fun deletingLetterByLetterOrTypingNothingKeepsNothing() {
        catcher.look(message)
        catcher.moved(1, 0, 0)
        catcher.moved(5, 3, 3)
        assertEquals(emptyList<String>(), kept)
        catcher.look("short")
        catcher.moved(5, 0, 0)
        assertEquals(emptyList<String>(), kept)
    }

    @Test
    fun theSendKeyHandsOverTheText() {
        catcher.sent("  $message ")
        assertEquals(listOf(message), kept)
        catcher.moved(message.length, 0, 0)
        assertEquals("the box emptying afterwards is not a second message", 1, kept.size)
    }

    @Test
    fun changesHamsMakesItselfAreNotMessages() {
        catcher.look(message)
        catcher.quiet()
        catcher.moved(message.length, 0, 0)
        catcher.sent(message)
        assertEquals(emptyList<String>(), kept)
        clock += SampleCatcher.QUIET_MS + 1
        catcher.sent(message)
        assertEquals(listOf(message), kept)
    }

    @Test
    fun aNewBoxStartsEmpty() {
        catcher.look(message)
        catcher.forget()
        catcher.moved(message.length, 0, 0)
        assertEquals(emptyList<String>(), kept)
    }

    @Test
    fun veryShortOrVeryLongTextIsIgnored() {
        catcher.sent("ok")
        catcher.sent("a".repeat(SampleCatcher.MAX_CHARS + 1))
        catcher.look("a".repeat(SampleCatcher.MAX_CHARS + 1))
        catcher.moved(SampleCatcher.MAX_CHARS + 1, 0, 0)
        assertEquals(emptyList<String>(), kept)
    }
}
