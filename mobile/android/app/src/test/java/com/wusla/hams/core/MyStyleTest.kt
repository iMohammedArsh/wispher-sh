package com.wusla.hams.core

import com.wusla.hams.ui.screens.keptLine
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MyStyleTest {
    private val json = """
        {"learning":true,"agreed":false,"with_hams":true,"needs_yes":true,"offer":false,"can_study":false,"guide":null,
         "facts":["Your messages are about 11 words long."],
         "studied_at":null,"new_messages":0,
         "readiness":{"ready":false,"days_left":3,"samples":20,"words":400,"need_samples":40,"need_words":1100,"percent":30}}
    """

    @Test
    fun readsTheFacts() {
        val style = MyStyle.parse(json)
        assertEquals(listOf("Your messages are about 11 words long."), style.facts)
        assertNull(style.guide)
    }

    @Test
    fun aBareReadingStillParses() {
        val style = MyStyle.parse("""{"readiness":{"ready":false}}""")
        assertEquals(emptyList<String>(), style.facts)
    }

    @Test
    fun readsTheScoreAndWhatIsNew() {
        val style = MyStyle.parse("""{"rewrites":10,"kept":7,"added":["Cuts words short."],"edited":true,"readiness":{"ready":true}}""")
        assertEquals(10, style.rewrites)
        assertEquals(7, style.kept)
        assertEquals(listOf("Cuts words short."), style.added)
        assertEquals(true, style.edited)
        assertEquals("You sent 7 of your last 10 rewrites unchanged.", keptLine(style.kept, style.rewrites))
        assertEquals("You sent your last rewrite unchanged.", keptLine(1, 1))
    }
}
