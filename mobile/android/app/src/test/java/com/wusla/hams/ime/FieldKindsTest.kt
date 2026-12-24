package com.wusla.hams.ime

import android.text.InputType
import android.view.inputmethod.EditorInfo
import com.wusla.hams.core.FieldKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FieldKindsTest {
    private val text = InputType.TYPE_CLASS_TEXT

    @Test
    fun passwordsAreRecognisedInEveryForm() {
        listOf(
            text or InputType.TYPE_TEXT_VARIATION_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
            InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD,
        ).forEach { assertEquals(FieldKind.PASSWORD, FieldKinds.kindOf(it)) }
    }

    @Test
    fun addressesAndNumbers() {
        assertEquals(FieldKind.EMAIL, FieldKinds.kindOf(text or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS))
        assertEquals(FieldKind.EMAIL, FieldKinds.kindOf(text or InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS))
        assertEquals(FieldKind.URL, FieldKinds.kindOf(text or InputType.TYPE_TEXT_VARIATION_URI))
        assertEquals(FieldKind.PHONE, FieldKinds.kindOf(InputType.TYPE_CLASS_PHONE))
        assertEquals(FieldKind.NUMBER, FieldKinds.kindOf(InputType.TYPE_CLASS_NUMBER))
    }

    @Test
    fun chatBoxesAreShortTextAndNotesAreText() {
        assertEquals(FieldKind.SHORT_TEXT, FieldKinds.kindOf(text or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES))
        assertEquals(FieldKind.TEXT, FieldKinds.kindOf(text or InputType.TYPE_TEXT_FLAG_MULTI_LINE))
        assertEquals(FieldKind.TEXT, FieldKinds.kindOf(InputType.TYPE_NULL))
    }

    @Test
    fun aFieldThatAsksNotToBeRememberedIsPrivate() {
        assertTrue(FieldKinds.isPrivate(EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING))
        assertFalse(FieldKinds.isPrivate(EditorInfo.IME_ACTION_GO))
    }

    @Test
    fun spellingIsFixedOnlyWhereWordsAreWritten() {
        assertTrue(FieldKinds.corrects(text))
        assertTrue(FieldKinds.corrects(text or InputType.TYPE_TEXT_FLAG_MULTI_LINE))
        listOf(
            text or InputType.TYPE_TEXT_VARIATION_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
            text or InputType.TYPE_TEXT_VARIATION_URI,
            text or InputType.TYPE_TEXT_VARIATION_FILTER,
            text or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS,
            InputType.TYPE_CLASS_NUMBER,
            InputType.TYPE_CLASS_PHONE,
            0,
        ).forEach { assertFalse(it.toString(), FieldKinds.corrects(it)) }
    }

    @Test
    fun aBoxThatAsksForNoSuggestionsStillGetsThemButIsNeverChanged() {
        val box = text or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_FLAG_MULTI_LINE
        assertTrue(FieldKinds.suggests(box))
        assertFalse(FieldKinds.corrects(box))
        listOf(
            text or InputType.TYPE_TEXT_VARIATION_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
            text or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
            text or InputType.TYPE_TEXT_VARIATION_URI,
            text or InputType.TYPE_TEXT_VARIATION_FILTER,
            InputType.TYPE_CLASS_NUMBER,
            InputType.TYPE_CLASS_PHONE,
        ).forEach { assertFalse(it.toString(), FieldKinds.suggests(it or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)) }
    }

    @Test
    fun enterSendsInChatsAndBreaksLinesInNotes() {
        assertEquals(FieldKinds.Enter.SEND, FieldKinds.enterOf(text, EditorInfo.IME_ACTION_SEND))
        assertEquals(FieldKinds.Enter.SEARCH, FieldKinds.enterOf(text, EditorInfo.IME_ACTION_SEARCH))
        assertEquals(FieldKinds.Enter.NEWLINE, FieldKinds.enterOf(text, EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_ENTER_ACTION))
        assertEquals(FieldKinds.Enter.NEWLINE, FieldKinds.enterOf(text, EditorInfo.IME_ACTION_UNSPECIFIED))
    }

    @Test
    fun aMultiLineSearchBoxStillSearches() {
        val wrapping = text or InputType.TYPE_TEXT_FLAG_MULTI_LINE
        assertEquals(FieldKinds.Enter.SEARCH, FieldKinds.enterOf(wrapping, EditorInfo.IME_ACTION_SEARCH))
        assertEquals(FieldKinds.Enter.GO, FieldKinds.enterOf(wrapping, EditorInfo.IME_ACTION_GO))
        assertEquals(FieldKinds.Enter.SEND, FieldKinds.enterOf(wrapping, EditorInfo.IME_ACTION_SEND))
        // A note or message box that wants lines says so, or asks for nothing.
        assertEquals(FieldKinds.Enter.NEWLINE, FieldKinds.enterOf(wrapping, EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_ENTER_ACTION))
        assertEquals(FieldKinds.Enter.NEWLINE, FieldKinds.enterOf(wrapping, EditorInfo.IME_ACTION_UNSPECIFIED))
    }

    @Test
    fun onlyAMultiLineBoxTakesTypedNewlines() {
        assertTrue(FieldKinds.typesNewline(text or InputType.TYPE_TEXT_FLAG_MULTI_LINE))
        assertFalse(FieldKinds.typesNewline(text))
    }
}
