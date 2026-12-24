package com.wusla.hams.ime

import android.text.InputType
import android.view.inputmethod.EditorInfo
import com.wusla.hams.core.FieldKind

/** Pure mappings from Android's EditorInfo to what Hams needs (unit-tested). */
object FieldKinds {
    fun kindOf(inputType: Int): FieldKind {
        val variation = inputType and InputType.TYPE_MASK_VARIATION
        return when (inputType and InputType.TYPE_MASK_CLASS) {
            InputType.TYPE_CLASS_NUMBER ->
                if (variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD) FieldKind.PASSWORD else FieldKind.NUMBER
            InputType.TYPE_CLASS_PHONE -> FieldKind.PHONE
            InputType.TYPE_CLASS_DATETIME -> FieldKind.NUMBER
            InputType.TYPE_CLASS_TEXT -> when (variation) {
                InputType.TYPE_TEXT_VARIATION_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD,
                InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD -> FieldKind.PASSWORD
                InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
                InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS -> FieldKind.EMAIL
                InputType.TYPE_TEXT_VARIATION_URI -> FieldKind.URL
                else -> if (inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE != 0) FieldKind.TEXT else FieldKind.SHORT_TEXT
            }
            else -> FieldKind.TEXT
        }
    }

    /**
     * Whether Shift should be on by itself: the field asks for capitals here. Never in a password,
     * email or address box, whatever the app reports.
     */
    fun wantsCapital(inputType: Int, capsMode: Int): Boolean {
        val asked = InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS or InputType.TYPE_TEXT_FLAG_CAP_WORDS or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        // Not the same bit on both sides: at the start of a box Android reports "words" for a box
        // that asked for sentences.
        return !KeyboardMode.wantsLatin(kindOf(inputType)) && inputType and asked != 0 && capsMode and asked != 0
    }

    /**
     * Whether words are offered above the keys: words are written here, not passwords,
     * addresses or numbers. A box that asks for no suggestions still gets them, because many
     * chat apps ask for that; there Hams changes nothing by itself (see [corrects]).
     */
    fun suggests(inputType: Int): Boolean {
        if (inputType and InputType.TYPE_MASK_CLASS != InputType.TYPE_CLASS_TEXT) return false
        val kind = kindOf(inputType)
        if (kind != FieldKind.TEXT && kind != FieldKind.SHORT_TEXT) return false
        return inputType and InputType.TYPE_MASK_VARIATION != InputType.TYPE_TEXT_VARIATION_FILTER
    }

    /** Whether spelling may be fixed here as you type: where words are offered and the field allows it. */
    fun corrects(inputType: Int): Boolean =
        suggests(inputType) && inputType and InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS == 0

    /** The field asks keyboards not to learn from it (private browser tabs do). */
    fun isPrivate(imeOptions: Int): Boolean = imeOptions and EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING != 0

    enum class Enter { NEWLINE, GO, SEARCH, SEND, NEXT, DONE, PREVIOUS }

    /** What the Enter key does in this field. */
    fun enterOf(inputType: Int, imeOptions: Int): Enter {
        // Only the field's own "no action" flag means a new line. A multi-line box that asks for
        // Search (long queries wrap) still gets a Search key, as it does on other keyboards.
        if (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION != 0) return Enter.NEWLINE
        return when (imeOptions and EditorInfo.IME_MASK_ACTION) {
            EditorInfo.IME_ACTION_GO -> Enter.GO
            EditorInfo.IME_ACTION_SEARCH -> Enter.SEARCH
            EditorInfo.IME_ACTION_SEND -> Enter.SEND
            EditorInfo.IME_ACTION_NEXT -> Enter.NEXT
            EditorInfo.IME_ACTION_DONE -> Enter.DONE
            EditorInfo.IME_ACTION_PREVIOUS -> Enter.PREVIOUS
            else -> Enter.NEWLINE
        }
    }

    /** The box holds several lines, so a new line is typed as text; otherwise Enter is a key press. */
    fun typesNewline(inputType: Int): Boolean = inputType and InputType.TYPE_TEXT_FLAG_MULTI_LINE != 0

    fun actionOf(enter: Enter): Int = when (enter) {
        Enter.GO -> EditorInfo.IME_ACTION_GO
        Enter.SEARCH -> EditorInfo.IME_ACTION_SEARCH
        Enter.SEND -> EditorInfo.IME_ACTION_SEND
        Enter.NEXT -> EditorInfo.IME_ACTION_NEXT
        Enter.DONE -> EditorInfo.IME_ACTION_DONE
        Enter.PREVIOUS -> EditorInfo.IME_ACTION_PREVIOUS
        Enter.NEWLINE -> EditorInfo.IME_ACTION_NONE
    }
}
