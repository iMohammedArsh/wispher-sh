package com.wusla.hams.core

import org.json.JSONArray
import org.json.JSONObject

/** A word and how many times it was written. */
data class WordCount(val word: String, val count: Int)

/** How far Hams has got with learning how the person writes (`myStyleJson()`). */
data class MyStyle(
    /** Messages are being kept on this phone. */
    val learning: Boolean,
    /** They said Hams may show a handful of them to their AI. */
    val agreed: Boolean,
    val aiReady: Boolean,
    /** Ask them now. */
    val offer: Boolean,
    /** Studying can run now. */
    val canStudy: Boolean,
    val guide: String?,
    val studiedAt: Long?,
    val newMessages: Int,
    val messages: Int,
    val words: Int,
    val daysLeft: Int,
    val percent: Int,
    val ready: Boolean,
    /** What the numbers say, in plain words. */
    val facts: List<String>,
    /** The words they use most. They never leave this phone. */
    val weekWords: List<WordCount>,
    val monthWords: List<WordCount>,
    val freshWords: List<String>,
) {
    companion object {
        fun parse(json: String): MyStyle {
            val o = JSONObject(json)
            val r = o.getJSONObject("readiness")
            val words = o.optJSONObject("words") ?: JSONObject()
            return MyStyle(
                learning = o.optBoolean("learning", true),
                agreed = o.optBoolean("agreed"),
                aiReady = o.optBoolean("ai_ready"),
                offer = o.optBoolean("offer"),
                canStudy = o.optBoolean("can_study"),
                guide = if (o.isNull("guide")) null else o.optString("guide").ifBlank { null },
                studiedAt = if (o.isNull("studied_at")) null else o.optLong("studied_at"),
                newMessages = o.optInt("new_messages"),
                messages = r.optInt("samples"),
                words = r.optInt("words"),
                daysLeft = r.optInt("days_left"),
                percent = r.optInt("percent"),
                ready = r.optBoolean("ready"),
                facts = o.optJSONArray("facts")?.strings().orEmpty(),
                weekWords = words.optJSONArray("week")?.counts().orEmpty(),
                monthWords = words.optJSONArray("month")?.counts().orEmpty(),
                freshWords = words.optJSONArray("fresh")?.strings().orEmpty(),
            )
        }

        private fun JSONArray.strings(): List<String> = (0 until length()).map { getString(it) }

        private fun JSONArray.counts(): List<WordCount> =
            (0 until length()).map { getJSONObject(it).let { w -> WordCount(w.getString("word"), w.getInt("count")) } }
    }
}
