package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MyStyleTest {
    private val json = """
        {"learning":true,"agreed":false,"ai_ready":true,"offer":false,"can_study":false,"guide":null,
         "facts":["Your messages are about 11 words long."],
         "words":{"week":[{"word":"meeting","count":7}],"month":[{"word":"meeting","count":21},{"word":"deploy","count":9}],"fresh":["lunch"]},
         "studied_at":null,"new_messages":0,
         "readiness":{"ready":false,"days_left":3,"samples":20,"words":400,"need_samples":40,"need_words":1100,"percent":30}}
    """

    @Test
    fun readsTheWordsAndFacts() {
        val style = MyStyle.parse(json)
        assertEquals(listOf(WordCount("meeting", 7)), style.weekWords)
        assertEquals(listOf(WordCount("meeting", 21), WordCount("deploy", 9)), style.monthWords)
        assertEquals(listOf("lunch"), style.freshWords)
        assertEquals(listOf("Your messages are about 11 words long."), style.facts)
        assertNull(style.guide)
    }

    @Test
    fun anOlderCoreWithoutWordsStillParses() {
        val style = MyStyle.parse("""{"readiness":{"ready":false}}""")
        assertEquals(emptyList<WordCount>(), style.monthWords)
        assertEquals(emptyList<String>(), style.facts)
    }
}
