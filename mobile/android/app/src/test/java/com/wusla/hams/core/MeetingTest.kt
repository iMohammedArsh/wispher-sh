package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Test

/** The same cases as the Mac app's `meeting.test.ts`. */
class MeetingTest {
    private val speakers = listOf("Ravi", "Voice 2")

    @Test
    fun a_transcript_is_split_by_who_said_it() {
        val turns = Meeting.turns("Ravi: can we ship\n\nVoice 2: not yet\n\n[unclear]", speakers)
        assertEquals(listOf(Turn("Ravi", "can we ship"), Turn("Voice 2", "not yet"), Turn(null, "[unclear]")), turns)
        assertEquals(listOf(Share("Ravi", 60), Share("Voice 2", 40)), Meeting.shares(turns, speakers))
    }

    @Test
    fun live_voices_are_listed_in_number_order() {
        assertEquals(listOf("Voice 2", "Voice 10"), Meeting.liveSpeakers("Voice 10: a\n\nVoice 2: b\n\nVoice 10: c"))
    }

    @Test
    fun to_dos_and_decisions_are_their_own_layer() {
        val (read, act) = Meeting.layers(Meeting.sections("Overview:\n- shipping\nDecisions\n- Monday\nAction items\n- Ravi: send the build"))
        assertEquals(listOf("Overview"), read.map { it.heading })
        assertEquals(listOf("Action items", "Decisions"), act.map { it.heading })
        assertEquals("Ravi" to "send the build", Meeting.ownerOf(act[0].items[0].text, speakers))
    }

    @Test
    fun times_read_as_people_say_them() {
        assertEquals("4:05", Meeting.clock(245_000))
        assertEquals("1:02:09", Meeting.clock(3_729_000))
        assertEquals("under a minute", Meeting.length(20_000))
        assertEquals("32 min", Meeting.length(32 * 60_000))
        assertEquals("1 h 5 min", Meeting.length(65 * 60_000))
    }
}
