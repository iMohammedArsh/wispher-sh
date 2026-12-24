package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MyWayTest {
    private fun at(before: String, after: String = "") = MyWay.sentence(before, after)

    @Test
    fun onlyTheLastSentenceAsItStandsInTheBox() {
        assertEquals("i will come tomorrow morning", at("i will come tomorrow morning"))
        assertEquals("i will come tomorrow. ", at("Hi Sam. i will come tomorrow. "))
        assertEquals("can you send it today??", at("thanks for that! can you send it today??"))
        assertEquals("see you at the gate", at("running a bit late\nsee you at the gate"))
    }

    @Test
    fun aDecimalPointDoesNotEndASentence() {
        assertEquals("the bill is 3.5 thousand today", at("the bill is 3.5 thousand today"))
    }

    @Test
    fun otherScriptsEndSentencesToo() {
        assertEquals("मैं कल सुबह आऊंगा", at("नमस्ते। मैं कल सुबह आऊंगा"))
    }

    @Test
    fun nothingForShortLongOrMiddleOfTextCases() {
        assertNull(at("see you soon"))
        assertNull(at("That was a long day for us. ok bye"))
        assertNull(at("i will come tomorrow morning", after = " and more"))
        assertNull(at("word ".repeat(100)))
        assertNull(at("1 2 3 4 5 6"))
        assertNull(at(""))
    }
}
