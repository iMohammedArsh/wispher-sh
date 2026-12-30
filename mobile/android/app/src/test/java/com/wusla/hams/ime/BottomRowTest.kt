package com.wusla.hams.ime

import com.wusla.hams.core.FieldKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BottomRowTest {
    @Test
    fun writingHasOneKeyWithTheFullStopFirstUnderIt() {
        val marks = BottomRow.marks(FieldKind.TEXT, numbers = false, comma = ",", stop = ".")
        assertEquals(",", marks.before)
        assertEquals(".", marks.hold.first())
        assertNull(marks.after)
    }

    @Test
    fun emailAndWebAddressesKeepTheirSignAndTheDot() {
        assertEquals(BottomRow.Marks("@", emptyList(), "."), BottomRow.marks(FieldKind.EMAIL, false, "،", "۔"))
        assertEquals(BottomRow.Marks("/", emptyList(), "."), BottomRow.marks(FieldKind.URL, false, ",", "."))
    }

    @Test
    fun numbersAndPasswordsKeepBothMarks() {
        assertEquals(".", BottomRow.marks(FieldKind.TEXT, numbers = true, comma = ",", stop = ".").after)
        assertEquals(".", BottomRow.marks(FieldKind.PASSWORD, numbers = false, comma = ",", stop = ".").after)
    }

    @Test
    fun anotherScriptKeepsItsOwnMarks() {
        val marks = BottomRow.marks(FieldKind.TEXT, numbers = false, comma = "،", stop = "۔")
        assertEquals("،", marks.before)
        assertEquals(listOf("۔", "؟"), marks.hold.take(2))
    }

    @Test
    fun theKeysMoveUpOnlyWhereThereAreButtonsUnderThem() {
        // Arrow and globe: a 48 strip where Android asks for only 24. Back and home: 48 and 48.
        assertEquals(32f, BottomRow.lift(24f, 48f), 0f)
        assertEquals(8f, BottomRow.lift(48f, 48f), 0f)
        // The thin gesture line, or nothing at all.
        assertEquals(0f, BottomRow.lift(24f, 0f), 0f)
        assertEquals(0f, BottomRow.lift(0f, 0f), 0f)
    }
}
