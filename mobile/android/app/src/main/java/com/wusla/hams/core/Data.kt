package com.wusla.hams.core

import org.json.JSONArray
import org.json.JSONObject

// Kotlin shapes of the engine's JSON (the same types the desktop app gets in
// src/lib/bindings.ts). Parsed with org.json, which ships with Android.

data class HistoryItem(
    val id: Long,
    val createdAt: Long,
    val text: String,
    /** What Whisper heard. */
    val raw: String,
    val app: String,
    val style: String,
    val delivery: String,
    val durationMs: Long,
    val words: Long,
    val pinned: Boolean,
)

data class DictionaryEntry(val id: Long, val term: String, val replacement: String?, val source: String)
data class Snippet(val id: Long, val trigger: String, val expansion: String)
data class Suggestion(val id: Long, val heard: String, val correct: String, val count: Long)

data class ModelStatus(
    val id: String,
    val label: String,
    val sizeMb: Int,
    val multilingual: Boolean,
    val note: String,
    val installed: Boolean,
    /** The pack that suits the user's languages. */
    val recommended: Boolean = false,
)

/** A language Whisper can write: its code, English name and own name. */
data class Lang(val code: String, val name: String, val native: String) {
    /** "മലയാളം" for Malayalam, just "English" when both names are the same. */
    val title get() = native
    val subtitle get() = if (native == name) null else name
}

data class StyleInfo(val id: String, val label: String, val prompt: String, val polish: Boolean)

data class Restyled(val text: String, val polished: Boolean)

enum class RunKind { KEEP, DROP, ADD }
data class Run(val kind: RunKind, val words: List<String>)
data class WordDiff(val heard: List<Run>, val written: List<Run>, val dropped: Int, val added: Int)

data class Stats(
    val totalWords: Long,
    val minutesSaved: Long,
    val currentStreak: Long,
    /** Local date "YYYY-MM-DD" → words, for days with activity (last 120). */
    val activity: Map<String, Long> = emptyMap(),
)

data class Counted(val name: String, val count: Long)

/** Dictations in one language, or in several that share their letters, and the words said most. */
data class LanguageUse(val codes: List<String>, val times: Long, val words: List<String>)

/** The week that just ended, Saturday to Friday. */
data class Wrap(
    /** Local dates "YYYY-MM-DD". */
    val from: String,
    val to: String,
    val words: Long,
    val dictations: Long,
    /** Style id and times used; "mine" is My style, the keyboard's Mine button included. */
    val styles: List<Counted>,
    val languages: List<LanguageUse>,
) {
    val empty get() = dictations == 0L && styles.isEmpty()

    /** My style first, listed even when it wasn't used. */
    val styleRows: List<Counted>
        get() = listOf(styles.firstOrNull { it.name == "mine" } ?: Counted("mine", 0)) + styles.filter { it.name != "mine" }
}

data class Insights(
    /** Words written in the last seven days, today included. */
    val weekWords: Long,
    /** Those seven days, oldest first: local date "YYYY-MM-DD" → words. */
    val weekDays: List<Pair<String, Long>>,
    val wrap: Wrap,
)

/** What a restored backup added. */
data class Restored(val dictations: Long, val notes: Long, val words: Long, val snippets: Long, val skipped: Long) {
    val added get() = dictations + notes + words + snippets
}

private inline fun <T> JSONArray.map(transform: (JSONObject) -> T): List<T> =
    (0 until length()).map { transform(getJSONObject(it)) }

private fun JSONObject.optStringOrNull(name: String): String? = if (isNull(name)) null else optString(name)

object Parse {
    fun history(json: String): List<HistoryItem> = JSONArray(json).map {
        HistoryItem(
            id = it.getLong("id"), createdAt = it.getLong("created_at"), text = it.getString("text"),
            raw = it.optString("raw", it.getString("text")), app = it.optString("app"), style = it.optString("style"),
            delivery = it.optString("delivery"), durationMs = it.optLong("duration_ms"), words = it.optLong("words"),
            pinned = it.optBoolean("pinned"),
        )
    }

    fun notes(json: String): List<MeetingNote> = JSONArray(json).map {
        val speakers = it.optJSONArray("speakers")
        MeetingNote(
            id = it.getLong("id"), createdAt = it.getLong("created_at"), durationMs = it.optLong("duration_ms"),
            title = it.optString("title"), transcript = it.optString("transcript"), summary = it.optString("summary"),
            words = it.optLong("words"), kind = it.optString("kind", "voice"),
            speakers = List(speakers?.length() ?: 0) { i -> speakers!!.getString(i) },
        )
    }

    fun dictionary(json: String): List<DictionaryEntry> = JSONArray(json).map {
        DictionaryEntry(it.getLong("id"), it.getString("term"), it.optStringOrNull("replacement"), it.optString("source"))
    }

    fun snippets(json: String): List<Snippet> = JSONArray(json).map {
        Snippet(it.getLong("id"), it.getString("trigger"), it.getString("expansion"))
    }

    fun suggestions(json: String): List<Suggestion> = JSONArray(json).map {
        Suggestion(it.getLong("id"), it.getString("heard"), it.getString("correct"), it.optLong("count"))
    }

    fun models(json: String): List<ModelStatus> = JSONArray(json).map {
        ModelStatus(
            it.getString("id"), it.getString("label"), it.optInt("size_mb"), it.optBoolean("multilingual"),
            it.optString("note"), it.optBoolean("installed"), it.optBoolean("recommended"),
        )
    }

    fun languages(json: String): List<Lang> = JSONArray(json).map {
        Lang(it.getString("code"), it.getString("name"), it.optString("native", it.getString("name")))
    }

    fun styles(json: String): List<StyleInfo> = JSONArray(json).map {
        StyleInfo(it.getString("id"), it.getString("label"), it.optString("prompt"), it.optBoolean("polish"))
    }

    fun restyled(json: String): Restyled = JSONObject(json).let { Restyled(it.getString("text"), it.optBoolean("polished")) }

    fun stats(json: String): Stats = JSONObject(json).let {
        val days = it.optJSONArray("activity")
        val activity = buildMap {
            if (days != null) for (i in 0 until days.length()) {
                val day = days.optJSONArray(i) ?: continue
                put(day.optString(0), day.optLong(1))
            }
        }
        Stats(
            it.optLong("total_words"),
            it.optLong("minutes_saved"), it.optLong("current_streak"), activity,
        )
    }

    private fun counted(array: JSONArray?): List<Counted> =
        array?.map { Counted(it.getString("name"), it.getLong("count")) } ?: emptyList()

    private fun strings(array: JSONArray?): List<String> =
        (0 until (array?.length() ?: 0)).map { array!!.getString(it) }

    private fun wrap(o: JSONObject) = Wrap(
        o.optString("from"), o.optString("to"), o.optLong("words"), o.optLong("dictations"),
        counted(o.optJSONArray("styles")),
        o.optJSONArray("languages")?.map { LanguageUse(strings(it.optJSONArray("codes")), it.optLong("times"), strings(it.optJSONArray("words"))) }
            ?: emptyList(),
    )

    fun insights(json: String): Insights = JSONObject(json).let {
        val days = it.optJSONArray("week_days")
        Insights(
            it.optLong("week_words"),
            (0 until (days?.length() ?: 0)).mapNotNull { i -> days?.optJSONArray(i)?.let { d -> d.optString(0) to d.optLong(1) } },
            wrap(it.getJSONObject("wrap")),
        )
    }

    fun restored(json: String): Restored = JSONObject(json).let {
        Restored(it.optLong("dictations"), it.optLong("notes"), it.optLong("words"), it.optLong("snippets"), it.optLong("skipped"))
    }

    fun diff(json: String): WordDiff {
        val o = JSONObject(json)
        fun runs(name: String) = o.optJSONArray(name)?.map { r ->
            val words = r.getJSONArray("words")
            Run(RunKind.valueOf(r.getString("kind").uppercase()), (0 until words.length()).map { words.getString(it) })
        } ?: emptyList()
        return WordDiff(runs("heard"), runs("written"), o.optInt("dropped"), o.optInt("added"))
    }
}

/** The signed-in account, as the engine caches it. */
data class Account(
    val email: String,
    val name: String,
    val plan: String,
    val news: Boolean,
    val devices: List<SignedInDevice>,
)

/** [lastUsedAt] is Unix seconds; [current] is this phone. */
data class SignedInDevice(
    val id: String,
    val platform: String,
    val name: String,
    val appVersion: String,
    val lastUsedAt: Long,
    val current: Boolean,
)

/** `accountJson()`: the account, or "null" when signed out. */
fun parseAccount(json: String): Account? {
    if (json == "null") return null
    val o = JSONObject(json)
    val devices = o.optJSONArray("devices")
    return Account(
        email = o.getString("email"),
        name = o.optString("name"),
        plan = o.optString("plan", "free"),
        news = o.optJSONObject("prefs")?.optBoolean("news") == true,
        devices = (0 until (devices?.length() ?: 0)).map { i ->
            val d = devices!!.getJSONObject(i)
            SignedInDevice(
                d.getString("id"), d.optString("platform"), d.optString("name"), d.optString("app_version"),
                d.optLong("last_used_at"), d.optBoolean("current"),
            )
        },
    )
}

/**
 * The settings object, kept as JSON so fields this app doesn't show (desktop
 * shortcuts, style overrides) survive a save untouched.
 */
class SettingsDoc(val json: JSONObject, val hasApiKey: Boolean) {
    val model get() = json.optString("model")
    val language get() = json.optString("language", "auto")
    val languages: List<String>
        get() = json.optJSONArray("languages")?.let { a -> (0 until a.length()).map { a.getString(it) } } ?: emptyList()
    val removeFillers get() = json.optBoolean("remove_fillers", true)
    val voiceCommands get() = json.optBoolean("voice_commands", true)
    val livePreview get() = json.optBoolean("live_preview", false)
    /** Type each finished sentence into the field while speaking, then tidy it in place (needs Hams cloud or a server). */
    val typeWhileSpeaking get() = json.optBoolean("type_while_speaking", false)
    /** Where speech is turned into text: "local" (this phone), "cloud" (Hams cloud) or "remote" (a server). */
    val speechEngine: String get() = json.optJSONObject("speech")?.optString("engine").orEmpty()
    val appStyles get() = json.optBoolean("app_styles", true)
    val learnFromEdits get() = json.optBoolean("learn_from_edits", true)
    val learnFromFields get() = json.optBoolean("learn_from_fields", false)
    /** Keep finished messages on this phone so Hams can learn how you write (My style). */
    val learnStyle get() = json.optBoolean("learn_style", true)
    /** Hams may show a handful of those messages to your AI to write your style guide. */
    val styleStudy get() = json.optBoolean("style_study", false)
    val styleExamples get() = json.optBoolean("style_examples", false)
    val styleAuto get() = json.optBoolean("style_auto", false)
    /** null keeps history forever, 0 saves none, otherwise the days dictations are kept. */
    val keepHistoryDays: Int? get() = if (json.isNull("keep_history_days")) null else json.optInt("keep_history_days")
    val doubleTapLock get() = json.optBoolean("double_tap_lock", true)
    val onboardingDone get() = json.optBoolean("onboarding_done", false)
    /** Anonymous usage counts: null until the person answers. */
    val shareUsage: Boolean? get() = if (json.isNull("share_usage")) null else json.optBoolean("share_usage")
    val ai: JSONObject get() = json.optJSONObject("ai") ?: JSONObject()
    val aiProvider get() = ai.optString("provider", "off")
    val aiModel get() = ai.optString("model")
    val aiBaseUrl get() = ai.optString("base_url")
    val smartSkipWords get() = ai.optInt("smart_skip_words", 4)

    /** A copy with `change` applied to the JSON. */
    fun edit(change: JSONObject.() -> Unit): SettingsDoc =
        SettingsDoc(JSONObject(json.toString()).apply(change), hasApiKey)

    fun editAi(change: JSONObject.() -> Unit): SettingsDoc = edit {
        put("ai", (optJSONObject("ai") ?: JSONObject()).apply(change))
    }

    companion object {
        fun parse(view: String): SettingsDoc {
            val o = JSONObject(view)
            return SettingsDoc(o.getJSONObject("settings"), o.optBoolean("has_api_key"))
        }
    }
}

/** AI providers the engine knows, as (id, label, needs a key). */
val AI_PROVIDERS = listOf(
    Triple("off", "Off (local clean-up only)", false),
    Triple("hams", "Hams cloud (free, no key)", false),
    Triple("gemini", "Google Gemini", true),
    Triple("anthropic", "Anthropic Claude", true),
    Triple("open_ai", "OpenAI", true),
    Triple("groq", "Groq", true),
    Triple("open_router", "OpenRouter", true),
    Triple("ollama", "Ollama (your own server)", false),
    Triple("custom", "Other OpenAI-compatible", true),
)

/**
 * Whisper language codes for the phone's languages (Settings → Languages),
 * most preferred first. Android tags are BCP 47; a few old ISO codes differ
 * from Whisper's.
 */
fun whisperCodes(localeLanguages: List<String>, known: Set<String>): List<String> =
    localeLanguages.map { tag ->
        when (val base = tag.substringBefore('-').substringBefore('_').lowercase()) {
            "iw" -> "he"
            "in" -> "id"
            "ji" -> "yi"
            "nb" -> "no"
            "fil" -> "tl"
            "jv" -> "jw"
            else -> base
        }
    }.filter { it in known }.distinct()

/** Languages most Hams users speak, suggested after the phone's own. */
val POPULAR_LANGUAGES = listOf("en", "hi", "ml", "ar", "ta", "ur", "bn", "es", "fr", "id", "ms", "pt", "de", "zh")
