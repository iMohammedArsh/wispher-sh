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

    @Test
    fun shorthand_is_kept_and_offers_what_it_stands_for() {
        assertNull(fix("sry"))
        assertEquals("sorry", words.meaning("sry"))
        assertEquals("Sorry", words.meaning("Sry"))
        assertNull(words.meaning("sorry"))
    }

    private fun expect(cases: Map<String, String>) {
        val got = cases.keys.associateWith { fix(it) ?: it }
        assertEquals(cases, got)
    }

    @Test
    fun a_word_gone_back_to_gets_near_ones_even_when_it_is_a_word() {
        assertEquals("like", words.guesses("liek", false).first())
        assertTrue("like" in words.guesses("lie", false))
        assertEquals("Like", words.guesses("Liek", true).first())
        assertTrue(words.guesses("l", false).isEmpty())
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

    @Test
    fun slips_that_a_far_key_or_a_missing_letter_made_are_put_right() = expect(
        mapOf(
            "wich" to "which", "wuld" to "would", "diffrent" to "different", "rhe" to "the", "ghe" to "the",
            "helli" to "hello", "importent" to "important", "beleive" to "believe", "yesterady" to "yesterday",
        ),
    )

    @Test
    fun a_real_word_with_a_slip_is_not_cut_into_two() {
        assertEquals("different", fix("diffrent"))
        // Still two words when nothing close is one.
        assertEquals("a lot", fix("alot"))
    }

    @Test
    fun the_word_before_helps_choose() {
        // Both are one slip away; only one of them goes with what came before.
        assertEquals("their", words.correct("thier", false, previous = "in"))
        assertEquals("sorry", words.correct("sirry", false, previous = "i'm"))
        assertNull(words.correct("form", false, previous = "from"))
    }

    @Test
    fun what_comes_next_after_a_word() {
        assertEquals("you", words.next("thank", 3).first())
        assertEquals("me", words.next("let", 3).first())
        assertTrue(words.next("good", 4).containsAll(listOf("morning", "night")))
        assertEquals(listOf("going", "not"), words.next("i'm", 4).take(2))
        // "i" is always a capital.
        assertTrue(words.next("and", 8).none { it == "i" })
        assertEquals(emptyList<String>(), words.next("zzzzz", 3))
        assertEquals(emptyList<String>(), words.next(null, 3))
    }

    @Test
    fun endings_follow_the_word_before() {
        assertEquals("think", words.complete("th", 3, previous = "i").first())
        assertEquals("the", words.complete("th", 3).first())
        assertEquals("what", words.complete("wh", 3, previous = "see").first())
        assertTrue(words.complete("th", 3, previous = "i").none { it == "th" })
        // Names keep their capital.
        assertTrue(words.complete("Tom", 3).all { it[0].isUpperCase() })
    }

    @Test
    fun the_next_letter_is_guessed_from_what_was_typed() {
        val th = words.letterOdds("th")!!
        assertEquals(1f, th.sum(), 0.01f)
        assertTrue("e is the likeliest after th", th['e' - 'a'] > th['a' - 'a'] && th['e' - 'a'] > 0.4f)
        assertTrue("q is nearly always followed by u", words.letterOdds("q")!!['u' - 'a'] > 0.9f)
        // The word before changes the guess.
        val after = words.letterOdds("th", "i")!!
        assertTrue(after['i' - 'a'] > th['i' - 'a'])
        // The start of a word: how words begin, and how they begin after "thank".
        assertEquals(1f, words.letterOdds("")!!.sum(), 0.01f)
        assertTrue(words.letterOdds("", "thank")!!['y' - 'a'] > 0.3f)
        // A slip, or something that is not a word, makes no guess.
        assertNull(words.letterOdds("xqz"))
        assertNull(words.letterOdds("a1"))
    }

    companion object {
        /** Read once for every test that needs it. */
        val shipped: Words by lazy {
            fun lines(name: String) = File("src/main/assets/words/$name").readLines().asSequence()
            Words.load(lines("en.txt"), lines("en_extra.txt"), lines("en_next.txt") + lines("en_next_extra.txt"))
        }
    }
}
