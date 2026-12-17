package com.wusla.hams.ime

import android.text.InputType
import com.wusla.hams.core.FieldKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KeyboardModeTest {
    @Test
    fun aPasswordBoxStartsOnLettersWithNoMic() {
        assertTrue(KeyboardMode.startsTyping(FieldKind.PASSWORD, saved = false))
        assertFalse(KeyboardMode.micShown(FieldKind.PASSWORD))
        assertFalse(KeyboardMode.remembers(FieldKind.PASSWORD))
        assertTrue(KeyboardMode.wantsLatin(FieldKind.PASSWORD))
    }

    @Test
    fun aNumberBoxStartsOnNumbers() {
        assertTrue(KeyboardMode.startsTyping(FieldKind.NUMBER, saved = false))
        assertTrue(KeyboardMode.startsOnNumbers(FieldKind.NUMBER))
        assertTrue(KeyboardMode.startsOnNumbers(FieldKind.PHONE))
    }

    @Test
    fun elsewhereTheLastChoiceHolds() {
        assertFalse(KeyboardMode.startsTyping(FieldKind.TEXT, saved = false))
        assertTrue(KeyboardMode.startsTyping(FieldKind.TEXT, saved = true))
        assertTrue(KeyboardMode.micShown(FieldKind.TEXT))
        assertTrue(KeyboardMode.remembers(FieldKind.SHORT_TEXT))
    }

    @Test
    fun aPasswordBoxNeverCapitalisesByItself() {
        val sentences = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        val password = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        assertTrue(FieldKinds.wantsCapital(sentences, InputType.TYPE_TEXT_FLAG_CAP_SENTENCES))
        assertFalse(FieldKinds.wantsCapital(sentences, 0))
        // What Android reports at the very start of such a box.
        assertTrue(FieldKinds.wantsCapital(sentences, InputType.TYPE_TEXT_FLAG_CAP_WORDS))
        assertFalse(FieldKinds.wantsCapital(password, InputType.TYPE_TEXT_FLAG_CAP_SENTENCES))
        assertFalse(FieldKinds.wantsCapital(InputType.TYPE_CLASS_TEXT, InputType.TYPE_TEXT_FLAG_CAP_SENTENCES))
    }

    @Test
    fun theChipPicksTheLettersElseTheMainLanguage() {
        assertEquals("ml", KeyboardMode.typingLanguage("ml", listOf("en", "ml")))
        assertEquals("ml", KeyboardMode.typingLanguage("auto", listOf("ml", "en")))
        assertEquals("en", KeyboardMode.typingLanguage("auto", emptyList()))
    }
}
