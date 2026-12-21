package com.wusla.hams.core

import org.json.JSONObject
import java.util.Locale

/** One window of Hams cloud use: words used out of the limit, and when it ends (unix seconds). */
data class CloudMeter(val used: Int, val limit: Int, val resetsAt: Long?) {
    /** Whole percent used, 0 to 100. A window with no words allowed reads as full. */
    val percent: Int get() = if (limit <= 0) 100 else (used.toLong() * 100 / limit).toInt().coerceIn(0, 100)
    val left: Int get() = (limit - used).coerceAtLeast(0)
    val full: Boolean get() = used >= limit

    /** The window opens with the first words, so there is no end to show before that. */
    val started: Boolean get() = resetsAt != null

    /** Under a tenth left: time to say so. */
    val low: Boolean get() = !full && limit > 0 && left * 10 < limit
}

/** Words used in a 5-hour session and in a week (`cloudUsageJson`), shared by every device on the account. */
data class CloudUsage(val plan: String, val session: CloudMeter, val week: CloudMeter, val fetchedAt: Long) {
    /** The window that is fuller, which is the one to mention first. */
    val tightest: Pair<CloudMeter, Boolean>
        get() = if (week.percent > session.percent) week to true else session to false

    companion object {
        /** `null` for "null" (nothing asked yet, or signed out). */
        fun parse(json: String): CloudUsage? {
            if (json.isBlank() || json == "null") return null
            val o = JSONObject(json)
            fun meter(name: String): CloudMeter {
                val m = o.getJSONObject(name)
                return CloudMeter(
                    used = m.optLong("used").coerceIn(0, Int.MAX_VALUE.toLong()).toInt(),
                    limit = m.optLong("limit").coerceIn(0, Int.MAX_VALUE.toLong()).toInt(),
                    resetsAt = if (m.isNull("resets_at")) null else m.optLong("resets_at"),
                )
            }
            return CloudUsage(o.optString("plan", "free"), meter("session"), meter("week"), o.optLong("fetched_at"))
        }
    }
}

/** What the meters say, in plain words (unit-tested). */
object UsageWords {
    /** 1240 → "1,240" (the same style the server uses in its own messages). */
    fun count(n: Int): String = "%,d".format(Locale.US, n)

    /** "less than a minute", "45 min", "2 h 10 min", "5 days": the same wording the server uses. */
    fun wait(seconds: Long): String {
        if (seconds < 60) return "less than a minute"
        val minutes = (seconds + 59) / 60
        if (minutes < 60) return "$minutes min"
        val hours = minutes / 60
        val rest = minutes % 60
        if (hours < 48) return if (rest > 0) "$hours h $rest min" else "$hours h"
        return "${hours / 24} days"
    }

    /** "1,240 of 3,000 words". */
    fun amount(meter: CloudMeter): String = "${count(meter.used)} of ${count(meter.limit)} words"

    /** When it ends, or that it hasn't started. */
    fun resets(meter: CloudMeter, nowSeconds: Long): String {
        val end = meter.resetsAt ?: return "Starts when you next use Hams cloud"
        val left = end - nowSeconds
        return if (meter.full) {
            "Full · more in ${wait(left)}"
        } else if (left <= 0) {
            "Resetting"
        } else {
            "Resets in ${wait(left)}"
        }
    }

    /** A short line for the Home screen: the fuller window. */
    fun home(usage: CloudUsage): String {
        val (meter, week) = usage.tightest
        val which = if (week) "this week" else "this session"
        return if (meter.full) "Hams cloud · $which is full" else "Hams cloud · ${meter.percent}% of $which used"
    }

    /** What the keyboard says in its words bubble when little is left, or null. */
    fun keyboard(usage: CloudUsage, nowSeconds: Long): String? {
        val (meter, week) = usage.tightest
        val which = if (week) "this week" else "this session"
        return when {
            meter.full -> "Hams cloud words used up · more in ${wait((meter.resetsAt ?: nowSeconds) - nowSeconds)}"
            meter.low -> "${count(meter.left)} Hams cloud words left $which"
            else -> null
        }
    }
}
