package com.wusla.hams.ime

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EmojiWordsTest {
    /** The lists the keyboard ships with. */
    private val words = File("src/main/assets/emoji").let { dir ->
        EmojiWords(
            EmojiWords.parseFeelings(File(dir, "feelings.txt").readLines().asSequence()),
            EmojiWords.parseAll(File(dir, "words.txt").readLines().asSequence()),
        )
    }

    @Test
    fun a_feeling_has_its_emoji_and_an_ordinary_word_has_none() {
        assertEquals("😢", words.feeling("Sad").first())
        assertEquals("😞", words.feeling("upset").first())
        assertTrue(words.feeling("the").isEmpty())
        assertTrue(words.feeling("table").isEmpty())
    }

    @Test
    fun similar_words_endings_and_one_slip_are_found() {
        assertEquals("😭", words.similar("crying").first())
        assertEquals("🤗", words.similar("hugged").first())
        assertEquals("😠", words.similar("angery").first())
        assertEquals("😂", words.similar("laughign").first())
        assertTrue("🍕" in words.similar("pizza"))
        assertTrue("🇮🇳" in words.similar("india"))
        assertTrue(words.similar("qwertyu").isEmpty())
    }

    @Test
    fun asking_for_an_emoji_gives_choices_for_the_words_before_it() {
        val asked = words.asked("so upset emoji")!!
        assertEquals("upset emoji".length, asked.length)
        assertEquals("😞", asked.choices.first())
        assertEquals("upset face emoji ".length, words.asked("upset face emoji ")!!.length)
        assertNull(words.asked("I love emoji"))
        assertNull(words.asked("send me an emoji"))
        assertNull(words.asked("upset"))
    }

    @Test
    fun emoji_the_phone_cannot_draw_are_left_out() {
        val old = EmojiWords(mapOf("sad" to listOf("😢", "🥲")), emptyMap()) { it != "🥲" }
        assertEquals(listOf("😢"), old.similar("sad"))
    }

    @Test
    fun picking_one_replaces_the_words_and_delete_gives_them_back() {
        val box = object : TextBox {
            val text = StringBuilder("so upset emoji ")
            override fun before(most: Int) = text.takeLast(most).toString()
            override fun after(most: Int) = ""
            override fun replace(delete: Int, insert: String, ahead: Int) {
                text.setLength(text.length - delete)
                text.append(insert)
            }
        }
        val auto = AutoCorrect({ null })
        auto.swapPhrase("😞", "upset emoji ".length, box)
        assertEquals("so 😞 ", box.text.toString())
        assertTrue(auto.backspace(box, learn = false))
        assertEquals("so upset emoji ", box.text.toString())
    }
}
