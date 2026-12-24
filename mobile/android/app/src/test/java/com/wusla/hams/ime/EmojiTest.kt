package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EmojiTest {
    private class Box(start: String = "") : TextBox {
        val text = StringBuilder(start)
        override fun before(most: Int) = text.takeLast(most).toString()
        override fun after(most: Int) = ""
        override fun replace(delete: Int, insert: String, ahead: Int) {
            text.setLength(text.length - delete)
            text.append(insert)
        }
    }

    private val names = EmojiNames(
        mapOf("love" to "❤️", "heart" to "❤️", "broken heart" to "💔", "sad" to "😢", "thumbs up" to "👍"),
    )
    private var clock = 10_000L
    private val auto = AutoCorrect({ WordsTest.shipped }, emoji = { names }, now = { clock })
    private val box = Box()

    private fun type(keys: String, correcting: Boolean = true, stop: String? = ".") =
        keys.forEach { auto.key(it.toString(), box, correcting, stop) }

    private fun written() = box.text.toString()

    @Test
    fun a_name_and_the_word_emoji_become_the_emoji() {
        type("love emoji ")
        assertEquals("❤️ ", written())
    }

    @Test
    fun the_longest_name_wins_and_punctuation_follows() {
        type("so sad, broken heart emoji.")
        assertEquals("so sad, 💔.", written())
    }

    @Test
    fun a_face_in_the_middle_is_fine() {
        type("Thumbs up face emoji ")
        assertEquals("👍 ", written())
    }

    @Test
    fun delete_straight_after_gives_the_words_back() {
        type("heart emoji ")
        assertTrue(auto.backspace(box, learn = true))
        assertEquals("heart emoji ", written())
    }

    @Test
    fun a_sentence_about_emoji_is_left_alone() {
        type("We love emoji and love emojis ")
        assertEquals("We love emoji and love emojis ", written())
    }

    @Test
    fun sending_finishes_it_too() {
        type("heart emoji")
        auto.finish(box, correcting = true)
        assertEquals("❤️", written())
    }

    @Test
    fun passwords_and_addresses_keep_the_words() {
        type("heart emoji  ", correcting = false, stop = null)
        assertEquals("heart emoji  ", written())
    }

    @Test
    fun two_spaces_end_the_sentence() {
        type("ok  ")
        assertEquals("ok. ", written())
        type(" ")
        assertEquals("ok.  ", written())
    }

    @Test
    fun delete_gives_the_two_spaces_back() {
        type("ok  ")
        assertTrue(auto.backspace(box, learn = true))
        assertEquals("ok  ", written())
    }

    @Test
    fun a_slow_second_space_is_only_a_space() {
        type("ok ")
        clock += AutoCorrect.DOUBLE_SPACE_MS + 1
        type(" ")
        assertEquals("ok  ", written())
    }

    @Test
    fun no_stop_after_punctuation_or_at_the_start() {
        type("  wait,  ")
        assertEquals("  wait,  ", written())
    }

    @Test
    fun a_stop_can_follow_an_emoji_and_use_the_language_own_mark() {
        type("heart emoji  ", stop = "।")
        assertEquals("❤️। ", written())
    }

    @Test
    fun languages_without_spelling_fixes_still_get_the_stop() {
        type("नमस्ते  ", correcting = false, stop = "।")
        assertEquals("नमस्ते। ", written())
    }

    @Test
    fun a_tapped_emoji_takes_the_place_of_the_word_being_typed() {
        type("so sad")
        auto.swap("😢", box)
        assertEquals("so 😢 ", written())
        // The space is there already: one more does not double it, two more end the sentence.
        type(" ")
        assertEquals("so 😢 ", written())
        type(" ")
        assertEquals("so 😢. ", written())
    }

    @Test
    fun a_tapped_emoji_takes_the_place_of_the_word_just_finished() {
        type("so sad ")
        auto.swap("😢", box)
        assertEquals("so 😢 ", written())
        assertTrue(auto.backspace(box, learn = true))
        assertEquals("so sad ", written())
    }

    @Test
    fun only_whole_names_count() {
        assertNull(names.typed("sweetheart emoji"))
        assertNull(names.typed("emoji"))
        assertEquals("😢", names.of("Sad"))
    }
}
