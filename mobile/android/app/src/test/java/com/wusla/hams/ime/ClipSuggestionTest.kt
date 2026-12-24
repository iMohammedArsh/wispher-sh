package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class ClipSuggestionTest {
    private val now = 10_000_000_000L
    private fun offer(
        text: String? = "hello there",
        stamp: Long = now - 5_000,
        sensitive: Boolean = false,
        password: Boolean = false,
        private: Boolean = false,
        handled: Long = 0,
        at: Long = now,
    ) = ClipSuggestions.offer(text, stamp, sensitive, password, private, handled, at)

    @Test
    fun aFreshPlainCopyIsOffered() {
        assertEquals("hello there", offer()?.text)
    }

    @Test
    fun nothingIsOfferedInPrivateFields() {
        assertNull(offer(private = true))
    }

    @Test
    fun aPasswordBoxOffersItAsDots() {
        assertEquals(true, offer(password = true)?.masked)
        assertEquals(false, offer()?.masked)
        // What a password manager copied is exactly what goes there.
        assertEquals(true, offer(password = true, sensitive = true, private = true)?.masked)
    }

    @Test
    fun sensitiveClipsAreNotOfferedOutsidePasswordBoxes() {
        assertNull(offer(sensitive = true))
    }

    @Test
    fun emptyOrBlankCopiesAreSkipped() {
        assertNull(offer(text = null))
        assertNull(offer(text = ""))
        assertNull(offer(text = "  \n "))
    }

    @Test
    fun oldCopiesFadeAfterAnHour() {
        assertNotNull(offer(stamp = now - ClipSuggestions.FRESH_MS))
        assertNull(offer(stamp = now - ClipSuggestions.FRESH_MS - 1))
    }

    @Test
    fun anUnknownOrFutureTimestampIsNotTrusted() {
        assertNull(offer(stamp = 0))
        assertNull(offer(stamp = now + 10 * 60_000))
    }

    @Test
    fun aPastedOrDismissedCopyDoesNotComeBack() {
        val stamp = now - 1_000
        assertNull(offer(stamp = stamp, handled = stamp))
        // A newer copy is a different clip.
        assertNotNull(offer(stamp = stamp + 500, handled = stamp))
    }

    @Test
    fun hugeClipsAreLeftToTheNormalPasteMenu() {
        assertNull(offer(text = "a".repeat(ClipSuggestions.MAX_CHARS + 1)))
        assertNotNull(offer(text = "a".repeat(ClipSuggestions.MAX_CHARS)))
    }

    @Test
    fun previewIsOneShortLine() {
        assertEquals("hello there", ClipSuggestions.preview("  hello   there \n"))
        assertEquals("line one line two", ClipSuggestions.preview("line one\nline two"))
        val cut = ClipSuggestions.preview("the quick brown fox jumps over the lazy dog")
        assertEquals("the quick brown fox ju…", cut)
    }

    @Test
    fun previewNeverSplitsAnEmoji() {
        val text = "a".repeat(21) + "😀😀😀"
        val cut = ClipSuggestions.preview(text)
        assertEquals("a".repeat(21) + "…", cut)
    }
}
