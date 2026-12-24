package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class WordListTest {
    private fun shipped(language: String) =
        WordList.load(File("src/main/assets/words/lang/$language.txt").readLines().asSequence(), language)

    private val small = WordList.load(sequenceOf("école 90", "ecran 50", "elle 40", "été 30"), "fr")

    @Test
    fun aWordTypedWithoutItsAccentsIsOfferedWithThem() {
        assertEquals("école", small.suggest("ecole").first())
        assertEquals("École", small.suggest("Ecole").first())
    }

    @Test
    fun aHalfTypedWordIsFinishedAndASlipGetsTheNearWord() {
        assertEquals(listOf("saya"), shipped("ms").suggest("say").filter { it == "saya" })
        assertTrue("saya" in shipped("ms").suggest("syaa"))
        assertTrue("नहीं" in shipped("hi").suggest("नही"))
        assertTrue("مرحبا" in shipped("ar").suggest("مرحب"))
    }

    @Test
    fun onlyCommonWordsCountAsKnown() {
        val malay = shipped("ms")
        assertTrue(malay.common("awak"))
        assertFalse(malay.common("qqqq"))
    }

    @Test
    fun everyShippedListReadsAndHasALayout() {
        val lists = File("src/main/assets/words/lang").listFiles().orEmpty()
        assertTrue(lists.size >= 40)
        lists.forEach { file ->
            val code = file.nameWithoutExtension
            assertFalse(code, code in Layouts.NO_KEYS)
            assertTrue(code, File("src/main/assets/layouts/${Layouts.idFor(code)}.txt").exists())
            assertTrue(code, file.useLines { it.first().split(' ').size == 2 })
        }
    }
}
