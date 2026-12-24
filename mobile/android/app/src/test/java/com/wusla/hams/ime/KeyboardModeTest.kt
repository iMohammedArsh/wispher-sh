package com.wusla.hams.ime

import android.text.InputType
import com.wusla.hams.core.FieldKind
import com.wusla.hams.core.Phase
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
    fun theKeyboardFoldsIntoTheBarWhileListeningAndWriting() {
        fun floats(phase: Phase, was: Boolean = false, lingering: Boolean = false, kind: FieldKind = FieldKind.TEXT, panel: Boolean = false) =
            KeyboardMode.floats(phase, was, lingering, kind, panel)
        // Listening floats, whatever came before.
        assertTrue(floats(Phase.RECORDING))
        // The writing that follows stays in the bar only if the recording floated.
        assertTrue(floats(Phase.TRANSCRIBING, was = true))
        assertTrue(floats(Phase.POLISHING, was = true))
        assertTrue(floats(Phase.DELIVERING, was = true))
        assertFalse(floats(Phase.TRANSCRIBING, was = false))
        // "Written" lingers a moment, then the keys come back.
        assertTrue(floats(Phase.DONE, was = true, lingering = true))
        assertFalse(floats(Phase.DONE, was = true, lingering = false))
        assertFalse(floats(Phase.DONE, was = false, lingering = true))
        // Cancelled, failed or at rest: the keyboard is back at once.
        assertFalse(floats(Phase.IDLE, was = true, lingering = true))
        assertFalse(floats(Phase.ERROR, was = true, lingering = true))
    }

    @Test
    fun noBarInAPasswordBoxOrOverAnOpenPanel() {
        assertFalse(KeyboardMode.floats(Phase.RECORDING, false, false, FieldKind.PASSWORD, panelOpen = false))
        assertFalse(KeyboardMode.floats(Phase.TRANSCRIBING, true, false, FieldKind.PASSWORD, panelOpen = false))
        // The language list or the saved snippets open over the keys: the old recorder serves there.
        assertFalse(KeyboardMode.floats(Phase.RECORDING, false, false, FieldKind.TEXT, panelOpen = true))
        // A private box still floats (it just shows no words).
        assertTrue(KeyboardMode.floats(Phase.RECORDING, false, false, FieldKind.SHORT_TEXT, panelOpen = false))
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

    @Test
    fun theTypeInChoiceChangesTheKeysAndNothingElse() {
        // Keys for Hindi while dictating in Malayalam, and back to following the dictation.
        assertEquals("hi", KeyboardMode.typingLanguage("ml", listOf("en", "ml"), typeIn = "hi"))
        assertEquals("ml", KeyboardMode.typingLanguage("ml", listOf("en", "ml"), typeIn = ""))
        // Languages with no keys fall back to the dictation language rather than showing none.
        assertEquals("ml", KeyboardMode.typingLanguage("ml", listOf("en", "ml"), typeIn = "zh"))
    }

    @Test
    fun onAutoTheOtherLanguagesAreOfferedBesideTheOneOnTheKeys() {
        assertEquals(listOf("en"), KeyboardMode.beside("auto", listOf("ms", "en"), "", "ms"))
        assertEquals(listOf("ms"), KeyboardMode.beside("auto", listOf("ms", "en"), "", "en"))
        // A language picked, or keys chosen under "Type in", means that language only.
        assertEquals(emptyList<String>(), KeyboardMode.beside("ms", listOf("ms", "en"), "", "ms"))
        assertEquals(emptyList<String>(), KeyboardMode.beside("auto", listOf("ms", "en"), "fr", "fr"))
    }
}
