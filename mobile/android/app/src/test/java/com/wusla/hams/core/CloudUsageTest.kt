package com.wusla.hams.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CloudUsageTest {
    private val json = """{"plan":"free","session":{"used":1240,"limit":3000,"resets_at":1800007800},"week":{"used":5000,"limit":25000,"resets_at":null},"fetched_at":1800000000}"""

    @Test
    fun theNumbersAreRead() {
        val usage = CloudUsage.parse(json)!!
        assertEquals("free", usage.plan)
        assertEquals(CloudMeter(1240, 3000, 1800007800L), usage.session)
        assertNull(usage.week.resetsAt)
        assertFalse(usage.week.started)
        assertEquals(1800000000L, usage.fetchedAt)
    }

    @Test
    fun nothingAskedYetIsNotAMeter() {
        assertNull(CloudUsage.parse("null"))
        assertNull(CloudUsage.parse(""))
    }

    @Test
    fun percentAndWhatIsLeft() {
        val m = CloudMeter(1240, 3000, null)
        assertEquals(41, m.percent)
        assertEquals(1760, m.left)
        assertFalse(m.full)
        assertFalse(m.low)
        // Under a tenth left is "low"; at the limit it is full, not low.
        assertTrue(CloudMeter(2750, 3000, 1).low)
        assertTrue(CloudMeter(3000, 3000, 1).full)
        assertFalse(CloudMeter(3000, 3000, 1).low)
        assertEquals(100, CloudMeter(3100, 3000, 1).percent)
        assertEquals(100, CloudMeter(0, 0, null).percent)
    }

    @Test
    fun theFullerWindowComesFirst() {
        val usage = CloudUsage.parse(json)!!
        assertEquals(false, usage.tightest.second)
        val week = usage.copy(week = CloudMeter(24000, 25000, 5))
        assertEquals(true, week.tightest.second)
    }

    @Test
    fun waitsReadTheWayAPersonSaysThem() {
        assertEquals("less than a minute", UsageWords.wait(10))
        assertEquals("45 min", UsageWords.wait(45 * 60))
        assertEquals("2 h 10 min", UsageWords.wait(2 * 3600 + 600))
        assertEquals("3 h", UsageWords.wait(3 * 3600))
        assertEquals("5 days", UsageWords.wait(5 * 24 * 3600L))
    }

    @Test
    fun theLinesSayWhatAndWhen() {
        val usage = CloudUsage.parse(json)!!
        val now = 1800000000L
        assertEquals("1,240 of 3,000 words", UsageWords.amount(usage.session))
        assertEquals("Resets in 2 h 10 min", UsageWords.resets(usage.session, now))
        assertEquals("Starts when you next use Hams cloud", UsageWords.resets(usage.week, now))
        assertEquals("Full · more in 45 min", UsageWords.resets(CloudMeter(3000, 3000, now + 45 * 60), now))
        assertEquals("Hams cloud · 41% of this session used", UsageWords.home(usage))
        assertEquals("Hams cloud · this session is full", UsageWords.home(usage.copy(session = CloudMeter(3000, 3000, now + 60))))
    }

    @Test
    fun theKeyboardSpeaksOnlyWhenLittleIsLeft() {
        val now = 1800000000L
        val usage = CloudUsage.parse(json)!!
        assertNull(UsageWords.keyboard(usage, now))
        val low = usage.copy(session = CloudMeter(2760, 3000, now + 3600))
        assertEquals("240 Hams cloud words left this session", UsageWords.keyboard(low, now))
        val full = usage.copy(session = CloudMeter(3000, 3000, now + 2 * 3600 + 600))
        assertEquals("Hams cloud words used up · more in 2 h 10 min", UsageWords.keyboard(full, now))
        val weekLow = usage.copy(week = CloudMeter(24000, 25000, now + 3 * 24 * 3600))
        assertEquals("1,000 Hams cloud words left this week", UsageWords.keyboard(weekLow, now))
    }
}
