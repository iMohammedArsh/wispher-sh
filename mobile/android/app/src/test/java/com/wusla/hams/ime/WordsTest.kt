package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** Against the word list the app ships. */
class WordsTest {
    private val words = shipped

    private fun fix(typed: String, start: Boolean = false) = words.correct(typed, start)

    private fun expect(cases: Map<String, String>) {
        val got = cases.keys.associateWith { fix(it) ?: it }
        assertEquals(cases, got)
    }

    @Test
    fun common_slips_are_put_right() = expect(
        mapOf(
            "teh" to "the", "hte" to "the", "adn" to "and", "becuase" to "because", "recieve" to "receive",
            "wierd" to "weird", "helo" to "hello", "tommorow" to "tomorrow", "seperate" to "separate",
            "goverment" to "government", "occured" to "occurred", "untill" to "until", "thier" to "their",
            "frined" to "friend", "messgae" to "message", "wirk" to "work", "tomorow" to "tomorrow",
        ),
    )

    @Test
    fun words_typed_together_get_their_spaces() = expect(
        mapOf(
            "howareyou" to "how are you", "thankyou" to "thank you", "iamgoing" to "I am going",
            "seeyoutomorrow" to "see you tomorrow", "thisis" to "this is", "inthe" to "in the",
            "alot" to "a lot", "idontknow" to "I don't know", "letmeknow" to "let me know",
            "whatareyoudoing" to "what are you doing", "ofcourse" to "of course",
        ),
    )

    @Test
    fun apostrophes_and_i_are_filled_in() = expect(
        mapOf("i" to "I", "im" to "I'm", "dont" to "don't", "cant" to "can't", "thats" to "that's", "youre" to "you're", "doesnt" to "doesn't"),
    )

    @Test
    fun real_words_are_left_alone() {
        val fine = listOf(
            "the", "its", "were", "well", "ill", "id", "nowadays", "something", "another", "together",
            "ok", "okay", "pls", "yaar", "bro", "whatsapp", "hams", "kerala", "a", "john's", "xqzvkj",
        )
        assertEquals(emptyList<String>(), fine.filter { fix(it) != null })
    }

    @Test
    fun capitals_are_kept_and_names_are_not_touched() {
        assertEquals("The", fix("Teh", start = true))
        assertEquals("How are you", fix("Howareyou", start = true))
        assertEquals("Don't", fix("Dont"))
        // Typed with a capital in the middle of a sentence: a name.
        assertNull(fix("Anand"))
        assertNull(fix("NASA"))
        assertNull(fix("iPhone"))
    }

    @Test
    fun names_and_malayalam_in_english_letters_are_left_alone() {
        val fine = listOf(
            "pinne", "chechi", "chetta", "poda", "alle", "aanu", "varam", "machane", "enthaa", "sugamano",
            "acha", "nahi", "gud", "btw", "anand", "kochi", "ashwin", "nihal",
        )
        assertEquals(emptyList<String>(), fine.filter { fix(it) != null })
        // Never cut into words that don't go together.
        assertTrue(fix("fathima").orEmpty(), ' ' !in fix("fathima").orEmpty())
    }

    @Test
    fun a_word_added_to_hams_is_left_alone() {
        assertEquals("raul", words.correct("rahul", false))
        assertNull(words.correct("Rahul", true, mine = setOf("rahul")))
    }

    @Test
    fun a_half_typed_word_can_be_finished() {
        val endings = words.complete("Tomo", 3)
        assertTrue(endings.toString(), "Tomorrow" in endings)
        assertTrue(endings.all { it.startsWith("Tomo") })
        assertEquals(emptyList<String>(), words.complete("", 3))
    }

    companion object {
        /** Read once for every test that needs it. */
        val shipped: Words by lazy {
            fun lines(name: String) = File("src/main/assets/words/$name").readLines().asSequence()
            Words.load(lines("en.txt"), lines("en_extra.txt"))
        }
    }
}
