package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ClipHistoryTest {
    private val now = 10 * ClipHistory.KEEP_MS

    private fun texts(clips: List<Clip>) = clips.map { it.text }

    @Test
    fun newest_first_and_the_same_text_only_once() {
        var clips = ClipHistory.add(emptyList(), "one", now)
        clips = ClipHistory.add(clips, "two", now + 1)
        clips = ClipHistory.add(clips, "one", now + 2)
        assertEquals(listOf("one", "two"), texts(clips))
        assertEquals(clips, ClipHistory.add(clips, "  ", now))
    }

    @Test
    fun a_copy_stays_an_hour_unless_pinned() {
        val clips = listOf(Clip("new", now), Clip("old", now - ClipHistory.KEEP_MS - 1), Clip("kept", 0, pinned = true))
        assertEquals(listOf("new", "kept"), texts(ClipHistory.prune(clips, now)))
        assertEquals(listOf("kept", "new"), texts(ClipHistory.listed(ClipHistory.prune(clips, now))))
    }

    @Test
    fun only_so_many_are_kept() {
        val clips = (1..ClipHistory.MOST + 5).map { Clip("$it", now) } + Clip("pinned", now, pinned = true)
        val kept = ClipHistory.prune(clips, now)
        assertEquals(ClipHistory.MOST + 1, kept.size)
        assertEquals("pinned", kept.last().text)
    }

    @Test
    fun a_pin_stays_when_copied_again_and_unpinning_starts_the_hour_again() {
        var clips = ClipHistory.pin(listOf(Clip("address", 0)), "address", true, now)
        clips = ClipHistory.add(clips, "address", now)
        assertTrue(clips.single().pinned)
        clips = ClipHistory.pin(clips.map { it.copy(at = 0) }, "address", false, now)
        assertEquals(listOf("address"), texts(ClipHistory.prune(clips, now)))
    }

    @Test
    fun survives_being_written_down() {
        val clips = listOf(Clip("two\nlines \"quoted\" 😂", 5, pinned = true), Clip("plain", 6))
        assertEquals(clips, ClipHistory.decode(ClipHistory.encode(clips)))
        assertEquals(emptyList<Clip>(), ClipHistory.decode("not json"))
    }
}
