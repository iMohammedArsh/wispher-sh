package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class WrapTest {
    private val json = """
        {"week_words":120,"week_days":[["2026-12-26",120]],
         "wrap":{"from":"2026-12-19","to":"2026-12-25","words":900,"dictations":30,
          "styles":[{"name":"email","count":20},{"name":"mine","count":4}],
          "languages":[{"codes":["en","ms"],"times":30,"words":["meeting","esok"]}]}}
    """

    @Test
    fun readsTheWeekAndItsWrap() {
        val insights = Parse.insights(json)
        assertEquals(120L, insights.weekWords)
        assertEquals(LanguageUse(listOf("en", "ms"), 30, listOf("meeting", "esok")), insights.wrap.languages.single())
        assertEquals(listOf(Counted("mine", 4), Counted("email", 20)), insights.wrap.styleRows)
        assertFalse(insights.wrap.empty)
    }

    @Test
    fun myStyleIsListedEvenWhenUnused() {
        val wrap = Parse.insights("""{"wrap":{"styles":[{"name":"email","count":2}]}}""").wrap
        assertEquals(Counted("mine", 0), wrap.styleRows.first())
    }
}
