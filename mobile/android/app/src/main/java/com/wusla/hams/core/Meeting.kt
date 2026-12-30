package com.wusla.hams.core

/**
 * A meeting, organised for reading: who said what, how much each spoke, and the summary
 * split into "what it was about" and "what has to happen". The twin of the Mac app's
 * `src/lib/meeting.ts` and `summary.ts`: change both.
 */
data class MeetingNote(
    val id: Long,
    val createdAt: Long,
    val durationMs: Long,
    val title: String,
    val transcript: String,
    val summary: String,
    val words: Long,
    /** "voice" or "meeting". */
    val kind: String,
    /** "Voice 1", or the name it was given: the transcript's paragraphs start with these. */
    val speakers: List<String>,
)

data class Turn(val speaker: String?, val text: String)

data class Share(val name: String, val percent: Int)

data class SummaryItem(val point: Boolean, val text: String)

data class SummarySection(val heading: String?, val items: List<SummaryItem>)

object Meeting {
    private val HEADINGS = listOf("overview", "key points", "decisions", "action items", "open questions")
    private val TO_DO = listOf("action items", "decisions")
    private val BULLET = Regex("^[-•*]\\s+")
    private val VOICE = Regex("^(Voice (\\d+)): ")

    /** The transcript's paragraphs, each with the speaker it starts with. */
    fun turns(transcript: String, speakers: List<String>): List<Turn> =
        transcript.split("\n\n").filter { it.isNotBlank() }.map { paragraph ->
            val speaker = speakers.firstOrNull { paragraph.startsWith("$it: ") }
            Turn(speaker, if (speaker != null) paragraph.substring(speaker.length + 2) else paragraph)
        }

    /** The speakers in a live transcript, where the labels are still "Voice 1", "Voice 2"… */
    fun liveSpeakers(transcript: String): List<String> =
        transcript.split("\n\n").mapNotNull { VOICE.find(it) }
            .map { it.groupValues[2].toInt() to it.groupValues[1] }
            .distinct().sortedBy { it.first }.map { it.second }

    /** Each speaker's part of the words said, in whole per cent. */
    fun shares(turns: List<Turn>, speakers: List<String>): List<Share> {
        val words = speakers.map { name ->
            turns.filter { it.speaker == name }.sumOf { turn -> turn.text.split(Regex("\\s+")).count { it.isNotEmpty() } }
        }
        val total = words.sum()
        return speakers.mapIndexed { i, name -> Share(name, if (total > 0) Math.round(words[i] * 100f / total) else 0) }
    }

    /** A summary is plain text with headings and "- " bullets. */
    fun sections(summary: String): List<SummarySection> {
        val lines = summary.split("\n").map { it.trim() }.filter { it.isNotEmpty() }
        val out = mutableListOf<Pair<String?, MutableList<SummaryItem>>>(null to mutableListOf())
        lines.forEachIndexed { i, line ->
            val point = BULLET.containsMatchIn(line)
            val bare = line.removeSuffix(":")
            // The known headings, or any short line that introduces bullets (a model
            // writing in another language may translate them).
            val heading = !point && (
                bare.lowercase() in HEADINGS ||
                    (bare.length <= 40 && line.last() !in ".!?。" && BULLET.containsMatchIn(lines.getOrElse(i + 1) { "" }))
                )
            if (heading) out.add(bare to mutableListOf())
            else out.last().second.add(SummaryItem(point, line.replaceFirst(BULLET, "")))
        }
        return out.filter { it.second.isNotEmpty() }.map { SummarySection(it.first, it.second) }
    }

    /** The sections to read, and the ones to act on (to-dos first). */
    fun layers(sections: List<SummarySection>): Pair<List<SummarySection>, List<SummarySection>> {
        fun rank(section: SummarySection) = TO_DO.indexOf(section.heading.orEmpty().lowercase())
        return sections.filter { rank(it) < 0 } to sections.filter { rank(it) >= 0 }.sortedBy { rank(it) }
    }

    /** "Ravi: send the build" is Ravi's, when Ravi is one of the people in the meeting. */
    fun ownerOf(item: String, speakers: List<String>): Pair<String?, String> {
        val owner = speakers.firstOrNull { item.startsWith("$it: ") }
        return owner to if (owner != null) item.substring(owner.length + 2) else item
    }

    /** Which of six quiet colours a speaker is drawn in (1 to 6), or 0 for nobody. */
    fun colour(name: String?, speakers: List<String>): Int {
        val at = if (name == null) -1 else speakers.indexOf(name)
        return if (at < 0) 0 else at % 6 + 1
    }

    /** The running clock: "4:05", or "1:02:09" past an hour. */
    fun clock(ms: Long): String {
        val s = (ms / 1000).coerceAtLeast(0)
        val minutes = (s / 60) % 60
        val seconds = "%02d".format(java.util.Locale.US, s % 60)
        return if (s >= 3600) "${s / 3600}:${"%02d".format(java.util.Locale.US, minutes)}:$seconds" else "$minutes:$seconds"
    }

    /** "32 min", "1 h 5 min". */
    fun length(ms: Long): String {
        val minutes = Math.round(ms / 60_000.0)
        return when {
            ms < 45_000 -> "under a minute"
            minutes < 60 -> "$minutes min"
            minutes % 60 == 0L -> "${minutes / 60} h"
            else -> "${minutes / 60} h ${minutes % 60} min"
        }
    }

    /** Everything about one meeting, for copying or sharing. */
    fun markdown(note: MeetingNote, meta: String): String {
        val parts = mutableListOf("# ${note.title.ifBlank { "Untitled meeting" }}", meta)
        for (section in sections(note.summary)) {
            parts.add("## ${section.heading ?: "Key points"}")
            parts.add(section.items.joinToString("\n") { if (it.point) "- ${it.text}" else it.text })
        }
        parts.add("## Transcript")
        parts.add(note.transcript)
        return parts.joinToString("\n\n")
    }
}
