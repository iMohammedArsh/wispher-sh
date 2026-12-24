package com.wusla.hams.ime

import org.json.JSONArray
import org.json.JSONObject

/** One thing the user copied. [at] is when it was copied. */
data class Clip(val text: String, val at: Long, val pinned: Boolean = false)

/**
 * The keyboard's clipboard: what was copied lately, newest first. A copy stays for an
 * hour unless it is pinned. Kept on this phone only and never logged. Pure, so it is
 * unit-tested; [HamsKeyboardService] decides what may come in here (never a password).
 */
object ClipHistory {
    const val KEEP_MS = 60L * 60 * 1000
    const val MOST = 20

    /** The same text copied again moves to the top and stays pinned. */
    fun add(clips: List<Clip>, text: String, at: Long): List<Clip> {
        if (text.isBlank() || text.length > ClipSuggestions.MAX_CHARS) return clips
        val pinned = clips.any { it.text == text && it.pinned }
        return listOf(Clip(text, at, pinned)) + clips.filter { it.text != text }
    }

    /** Without the copies whose hour is over, and at most [MOST] that aren't pinned. */
    fun prune(clips: List<Clip>, now: Long): List<Clip> {
        var loose = 0
        return clips.filter { it.pinned || (now - it.at <= KEEP_MS && ++loose <= MOST) }
    }

    fun remove(clips: List<Clip>, text: String): List<Clip> = clips.filter { it.text != text }

    /** Unpinning starts the hour again, so a clip doesn't vanish the moment its pin comes off. */
    fun pin(clips: List<Clip>, text: String, pinned: Boolean, now: Long): List<Clip> =
        clips.map { if (it.text != text) it else it.copy(pinned = pinned, at = if (pinned) it.at else now) }

    /** Pinned ones first, the way they are listed. */
    fun listed(clips: List<Clip>): List<Clip> = clips.sortedByDescending { it.pinned }

    fun encode(clips: List<Clip>): String =
        JSONArray(clips.map { JSONObject().put("text", it.text).put("at", it.at).put("pinned", it.pinned) }).toString()

    fun decode(json: String): List<Clip> = try {
        val list = JSONArray(json)
        (0 until list.length()).map { list.getJSONObject(it) }.map { Clip(it.getString("text"), it.getLong("at"), it.optBoolean("pinned")) }
    } catch (_: Exception) {
        emptyList()
    }
}
