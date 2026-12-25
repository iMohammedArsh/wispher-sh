package com.wusla.hams.core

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
}
