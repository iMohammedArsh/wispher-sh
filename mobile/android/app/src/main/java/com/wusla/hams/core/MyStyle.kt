package com.wusla.hams.core

import org.json.JSONArray
import org.json.JSONObject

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
    val facts: List<String>,
) {
    companion object {
        fun parse(json: String): MyStyle {
            val o = JSONObject(json)
            val r = o.getJSONObject("readiness")
            val stats = o.optJSONObject("stats") ?: JSONObject()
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
                facts = facts(stats),
            )
        }

        /** What the numbers say, in plain words. Empty until a style has been studied. */
        fun facts(stats: JSONObject): List<String> {
            if (stats.optInt("messages") == 0) return emptyList()
            val list = mutableListOf<String>()
            list += "Your messages are about ${stats.optInt("avg_words")} words long."
            if (stats.optInt("capital_start_pct") <= 30) list += "You mostly start with a small letter."
            else if (stats.optInt("capital_start_pct") >= 80) list += "You start with a capital letter."
            if (stats.optInt("final_period_pct") <= 20) list += "You rarely end with a full stop."
            if (stats.optInt("exclaim_pct") >= 25) list += "You use \"!\" in ${stats.optInt("exclaim_pct")}% of messages."
            if (stats.optInt("emoji_pct") >= 10) {
                val top = stats.optJSONArray("top_emoji")?.let { a -> (0 until minOf(a.length(), 3)).joinToString(" ") { a.getString(it) } }.orEmpty()
                list += "You add an emoji to ${stats.optInt("emoji_pct")}% of messages" + if (top.isNotEmpty()) " ($top)." else "."
            }
            if (stats.optInt("contraction_pct") >= 50) list += "You write \"don't\" and \"I'm\", not the long forms."
            if (stats.optInt("other_script_pct") >= 5) list += "You mix in another language."
            val openers = stats.optJSONArray("top_openers")?.strings().orEmpty()
            if (openers.isNotEmpty()) list += "You often start with \"${openers.first()}\"."
            return list
        }

        private fun JSONArray.strings(): List<String> = (0 until length()).map { getString(it) }
    }
}
