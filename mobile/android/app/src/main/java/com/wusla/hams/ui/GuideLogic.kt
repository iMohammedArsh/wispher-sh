package com.wusla.hams.ui

/**
 * "Learn Hams": a short list of things to try once setup is done. Each lesson ticks itself
 * when the person has really done it, judged only from what is already on the phone
 * (dictation history, the dictionary and one local flag). Nothing here is sent anywhere
 * or logged. The Mac app has the same five lessons (src/lib/guide.ts).
 */
enum class LessonId { Talk, HandsFree, Say, Anywhere, Teach }

/** What the phone already knows about what the person has done. */
data class GuideEvidence(
    /** Dictations in history (any number counts). */
    val dictations: Int,
    /** A hands-free (locked) recording has been seen on this phone. */
    val handsFreeUsed: Boolean,
    /** The written text of recent dictations. */
    val texts: List<String>,
    /** The app each recent dictation went into ("" when unknown). */
    val apps: List<String>,
    val dictionaryCount: Int,
)

data class Lesson(val id: LessonId, val title: String, val how: String, val done: Boolean)

data class Guide(val lessons: List<Lesson>) {
    val done get() = lessons.count { it.done }
    val total get() = lessons.size
    val finished get() = done == total
}

/** A line break or an emoji in what Hams wrote: the person used a spoken command. */
fun usedSpokenCommand(texts: List<String>): Boolean = texts.any { text ->
    text.contains('\n') || text.codePoints().anyMatch { it in 0x1F300..0x1FAFF || it in 0x2600..0x27BF }
}

/** Dictated into some other app than Hams itself. */
fun usedOtherApp(apps: List<String>): Boolean = apps.any { it.isNotBlank() && !it.trim().equals("hams", ignoreCase = true) }

fun guideProgress(e: GuideEvidence): Guide = Guide(
    listOf(
        Lesson(LessonId.Talk, "Talk and let go", "Hold the mic on Home, say a sentence, let go.", e.dictations > 0),
        Lesson(
            LessonId.HandsFree, "Go hands-free",
            "Hold the mic and slide up to lock it. Talk as long as you like, then tap Stop.",
            e.handsFreeUsed,
        ),
        Lesson(
            LessonId.Say, "Say punctuation and emoji",
            "Say “new line”, “question mark” or “fire emoji” in the middle of a sentence.",
            usedSpokenCommand(e.texts),
        ),
        Lesson(
            LessonId.Anywhere, "Use it in another app",
            "Open WhatsApp or Messages, tap a message box and hold the space bar on the Hams keyboard.",
            usedOtherApp(e.apps),
        ),
        Lesson(LessonId.Teach, "Teach it a name", "Add a name or a word Hams gets wrong, so it is right every time.", e.dictionaryCount > 0),
    ),
)
