package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AutoCorrectTest {
    private class Box(start: String = "") : TextBox {
        val text = StringBuilder(start)
        /** Where the cursor was tapped, or null for the end. */
        var at: Int? = null
        private val cursor get() = at ?: text.length
        override fun before(most: Int) = text.substring(0, cursor).takeLast(most)
        override fun after(most: Int) = text.substring(cursor).take(most)
        override fun replace(delete: Int, insert: String, ahead: Int) {
            val from = cursor - delete
            text.replace(from, cursor + ahead, insert)
            if (at != null) at = from + insert.length
        }
    }

    private val auto = AutoCorrect({ WordsTest.shipped })

    private fun type(box: Box, keys: String, correcting: Boolean = true) =
        keys.forEach { auto.key(it.toString(), box, correcting) }

    @Test
    fun a_word_is_fixed_when_it_ends() {
        val box = Box()
        type(box, "i cant recieve it, ")
        assertEquals("I can't receive it, ", box.text.toString())
    }

    @Test
    fun missing_spaces_come_back_with_the_one_that_is_typed() {
        val box = Box()
        type(box, "howareyou ")
        assertEquals("how are you ", box.text.toString())
    }

    @Test
    fun delete_straight_after_gives_back_what_was_typed_and_it_stays() {
        val box = Box()
        type(box, "teh ")
        assertEquals("the ", box.text.toString())
        assertTrue(auto.backspace(box, learn = true))
        assertEquals("teh ", box.text.toString())
        type(box, "teh ")
        assertEquals("teh teh ", box.text.toString())
    }

    @Test
    fun chat_shorthand_is_left_as_typed() {
        val box = Box()
        type(box, "sry sis pls bro tmrw u ur frnd ")
        assertEquals("sry sis pls bro tmrw u ur frnd ", box.text.toString())
    }

    @Test
    fun a_short_word_only_changes_when_its_letters_are_swapped() {
        val box = Box()
        type(box, "teh adn xqz ")
        assertEquals("the and xqz ", box.text.toString())
    }

    @Test
    fun a_word_you_put_back_is_handed_on_to_be_remembered() {
        val remembered = mutableListOf<String>()
        val remembering = AutoCorrect({ WordsTest.shipped }, learned = { remembered.add(it) })
        val box = Box()
        "teh ".forEach { remembering.key(it.toString(), box, true) }
        remembering.backspace(box, learn = true)
        assertEquals(listOf("teh"), remembered)
    }

    @Test
    fun a_private_box_teaches_nothing() {
        val box = Box()
        type(box, "teh ")
        auto.backspace(box, learn = false)
        assertFalse(auto.leaves("teh"))
    }

    @Test
    fun delete_later_is_an_ordinary_delete() {
        val box = Box()
        type(box, "teh a")
        assertFalse(auto.backspace(box, learn = true))
    }

    @Test
    fun nothing_changes_where_correcting_is_off() {
        val box = Box()
        type(box, "teh ", correcting = false)
        assertEquals("teh ", box.text.toString())
    }

    @Test
    fun addresses_and_longer_things_are_left_alone() {
        for (start in listOf("name@", "www.", "#", "abc1", "wor")) {
            val box = Box(start)
            auto.reset()
            type(box, "teh ")
            assertEquals("${start}teh ", box.text.toString())
        }
    }

    @Test
    fun a_word_the_cursor_left_is_forgotten() {
        val box = Box()
        type(box, "teh")
        box.text.append(" and ")
        auto.moved(box)
        assertEquals("", auto.word)
    }

    /** Delete as the keyboard does it: the box loses a letter, then says the cursor moved. */
    private fun delete(box: Box) {
        if (!auto.backspace(box, learn = true)) box.replace(1, "")
        auto.moved(box)
    }

    @Test
    fun deleting_back_to_a_word_takes_it_up_again() {
        val box = Box()
        type(box, "lie ")
        delete(box)
        assertEquals("lie", auto.whole)
        assertTrue(auto.returned)
        auto.pick("like", box, learn = true)
        assertEquals("like ", box.text.toString())
    }

    @Test
    fun space_after_going_back_changes_nothing() {
        val box = Box("liek")
        auto.moved(box)
        type(box, " ")
        assertEquals("liek ", box.text.toString())
    }

    @Test
    fun a_word_gone_back_to_and_typed_on_is_fixed_as_usual() {
        val box = Box()
        type(box, "rec ")
        delete(box)
        type(box, "ieve ")
        assertEquals("receive ", box.text.toString())
    }

    @Test
    fun tapping_inside_a_word_offers_the_whole_of_it_and_picking_replaces_it() {
        val box = Box("i liek it")
        box.at = 4
        auto.moved(box)
        assertEquals("liek", auto.whole)
        assertEquals("li", auto.word)
        auto.pick("like", box, learn = true)
        assertEquals("i like it", box.text.toString())
        auto.moved(box)
        assertEquals("like", auto.whole)
    }

    @Test
    fun a_new_word_typed_in_front_of_another_is_not_joined_to_it() {
        val box = Box("it")
        box.at = 0
        "teh".forEach {
            auto.key(it.toString(), box, true)
            auto.moved(box)
        }
        assertEquals("teh", auto.whole)
        auto.key(" ", box, true)
        assertEquals("the it", box.text.toString())
    }

    @Test
    fun addresses_gone_back_to_are_not_taken_up() {
        for (text in listOf("name@liek", "www.liek", "#liek", "4th")) {
            auto.reset()
            auto.moved(Box(text))
            assertEquals("", auto.whole)
        }
    }

    @Test
    fun a_picked_word_replaces_the_typed_one_and_punctuation_closes_up() {
        val box = Box()
        type(box, "tomo")
        auto.pick("tomorrow", box, learn = true)
        assertEquals("tomorrow ", box.text.toString())
        type(box, "?")
        assertEquals("tomorrow?", box.text.toString())
    }

    @Test
    fun picking_your_own_spelling_keeps_it() {
        val box = Box()
        type(box, "teh")
        auto.pick("teh", box, learn = true)
        type(box, "teh ")
        assertEquals("teh teh ", box.text.toString())
    }

    @Test
    fun with_fixing_off_words_are_typed_as_they_are_but_still_followed() {
        val off = AutoCorrect({ WordsTest.shipped }, fixing = { false })
        val box = Box()
        "teh".forEach { off.key(it.toString(), box, true) }
        assertEquals("teh", off.word)
        off.key(" ", box, true)
        assertEquals("teh ", box.text.toString())
    }

    @Test
    fun send_fixes_the_last_word() {
        val box = Box()
        type(box, "see you tomorow")
        auto.finish(box, correcting = true)
        assertEquals("see you tomorrow", box.text.toString())
    }

    @Test
    fun a_word_offered_after_a_word_is_put_in_with_its_space() {
        val box = Box()
        type(box, "thank ")
        auto.suggest("you", box)
        assertEquals("thank you ", box.text.toString())
        // Punctuation after it takes the space's place.
        auto.key("!", box, true)
        assertEquals("thank you!", box.text.toString())
    }

    @Test
    fun the_word_before_is_found_inside_one_sentence_only() {
        assertEquals("thank", AutoCorrect.wordBefore("hello thank ", ""))
        assertEquals("thank", AutoCorrect.wordBefore("hello thank yo", "yo"))
        assertEquals("i'm", AutoCorrect.wordBefore("I'm  ", ""))
        assertEquals(null, AutoCorrect.wordBefore("hello. ", ""))
        assertEquals(null, AutoCorrect.wordBefore("hello,", ""))
        assertEquals(null, AutoCorrect.wordBefore("hello\n", ""))
        assertEquals(null, AutoCorrect.wordBefore("", ""))
        assertEquals(null, AutoCorrect.wordBefore("yo", "yo"))
    }

    @Test
    fun a_slip_after_a_word_is_put_right_with_that_word_in_mind() {
        val box = Box()
        type(box, "i am sirry ")
        assertEquals("I am sorry ", box.text.toString())
    }

    @Test
    fun aWordWithVowelSignsIsFollowedWhole() {
        val box = Box()
        val auto = AutoCorrect({ null }, fixing = { false })
        listOf("न", "ह", "ी", "ं").forEach { auto.key(it, box, true) }
        assertEquals("नहीं", auto.word)
        // The cursor coming back to it takes all of it up again, not the letters after the last sign.
        auto.reset()
        auto.moved(box)
        assertEquals("नहीं", auto.word)
    }

    @Test
    fun aWordOfAnotherOfYourLanguagesIsNotTurnedIntoEnglish() {
        val box = Box()
        val auto = AutoCorrect({ WordsTest.shipped }, theirs = { it == "teh" })
        "teh ".forEach { auto.key(it.toString(), box, true) }
        assertEquals("teh ", box.before(10))
    }
}
