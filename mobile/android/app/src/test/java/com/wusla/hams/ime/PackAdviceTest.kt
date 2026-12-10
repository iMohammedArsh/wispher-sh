package com.wusla.hams.ime

import com.wusla.hams.ime.PackAdvice.Need
import org.junit.Assert.assertEquals
import org.junit.Test

class PackAdviceTest {
    @Test
    fun anEnglishOnlyPackWithAnotherLanguageNeedsAMultilingualOne() {
        // Spanish and French suit Base, so the old hint (Small only) never showed for them.
        assertEquals(Need.MULTILINGUAL, PackAdvice.need("base.en-q5_1", listOf("en", "es"), "base-q5_1"))
        assertEquals(Need.MULTILINGUAL, PackAdvice.need("base.en-q5_1", listOf("hi"), "small-q5_1"))
        assertEquals(Need.MULTILINGUAL, PackAdvice.need("small.en-q5_1", listOf("en", "ar"), "small-q5_1"))
    }

    @Test
    fun englishOnlyIsFineForEnglish() {
        assertEquals(Need.NONE, PackAdvice.need("base.en-q5_1", listOf("en"), "base.en-q5_1"))
        assertEquals(Need.NONE, PackAdvice.need("base.en-q5_1", emptyList(), "base.en-q5_1"))
        assertEquals(Need.NONE, PackAdvice.need("base.en-q5_1", listOf("en", "auto"), "base.en-q5_1"))
    }

    @Test
    fun smallSuitsHardLanguagesBetterThanBase() {
        assertEquals(Need.BETTER, PackAdvice.need("base-q5_1", listOf("en", "hi"), "small-q5_1"))
        assertEquals(Need.NONE, PackAdvice.need("small-q5_1", listOf("en", "hi"), "small-q5_1"))
        assertEquals(Need.NONE, PackAdvice.need("base-q5_1", listOf("en", "es"), "base-q5_1"))
    }
}
