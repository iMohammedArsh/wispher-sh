package com.wusla.hams.core

import org.json.JSONArray
import org.json.JSONObject

/** How far Hams has got with learning how the person writes (`myStyleJson()`). */
data class MyStyle(
    /** Messages are being kept on this phone. */
    val learning: Boolean,
    /** They said Hams may show a handful of them to their AI. */
    val agreed: Boolean,
    /** No AI of their own is set up, so Hams cloud writes. It needs no key. */
    val ownBackup: Boolean,
    /** Ask for a yes to Hams cloud writing in their style and studying it. */
    val needsYes: Boolean,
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
    /** They changed the guide by hand, so Hams doesn't study it again by itself. */
    val edited: Boolean,
    /** Of the last [rewrites] rewrites in their style, [kept] were sent unchanged. */
    val rewrites: Int,
    val kept: Int,
    /** What the last study added to the guide. */
    val added: List<String>,
) {
    companion object {
        fun parse(json: String): MyStyle {
            val o = JSONObject(json)
            val r = o.getJSONObject("readiness")
            return MyStyle(
                learning = o.optBoolean("learning", true),
                agreed = o.optBoolean("agreed"),
                ownBackup = o.optBoolean("own_backup"),
                needsYes = o.optBoolean("needs_yes"),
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
                edited = o.optBoolean("edited"),
                rewrites = o.optInt("rewrites"),
                kept = o.optInt("kept"),
                added = o.optJSONArray("added")?.strings().orEmpty(),
            )
        }

        private fun JSONArray.strings(): List<String> = (0 until length()).map { getString(it) }

    }
}
