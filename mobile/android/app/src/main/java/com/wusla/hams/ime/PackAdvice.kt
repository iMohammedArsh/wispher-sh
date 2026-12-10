package com.wusla.hams.ime

/** Whether the speech pack on the phone suits the languages the user speaks. Pure, so it is unit-tested. */
object PackAdvice {
    enum class Need { NONE, BETTER, MULTILINGUAL }

    /** An English-only pack (`base.en-q5_1`, `small.en-q5_1`). */
    fun englishOnly(model: String): Boolean = model.contains(".en")

    /**
     * MULTILINGUAL: the pack only writes English but the user speaks something else, so every
     * dictation comes out in English or fails until they get an all-language pack. This one can't
     * be dismissed for good. BETTER: Small would suit their languages better than what they have.
     */
    fun need(model: String, languages: List<String>, suggested: String): Need {
        val others = languages.filter { it.isNotBlank() && it != "auto" && it != "en" }
        return when {
            englishOnly(model) && others.isNotEmpty() -> Need.MULTILINGUAL
            suggested.startsWith("small") && !model.startsWith("small") -> Need.BETTER
            else -> Need.NONE
        }
    }
}
