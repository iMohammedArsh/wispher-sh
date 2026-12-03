package com.wusla.hams.core

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeepHistoryTest {
    private fun doc(json: String) = SettingsDoc(JSONObject(json), hasApiKey = false)

    @Test
    fun noValueOrNullMeansForever() {
        assertNull(doc("{}").keepHistoryDays)
        assertNull(doc("""{"keep_history_days": null}""").keepHistoryDays)
    }

    @Test
    fun zeroMeansDontKeepAndNumbersAreDays() {
        assertEquals(0, doc("""{"keep_history_days": 0}""").keepHistoryDays)
        assertEquals(30, doc("""{"keep_history_days": 30}""").keepHistoryDays)
    }

    @Test
    fun savingForeverWritesAnExplicitNull() {
        val saved = doc("""{"keep_history_days": 7}""").edit { put("keep_history_days", JSONObject.NULL) }
        assertNull(saved.keepHistoryDays)
    }
}
