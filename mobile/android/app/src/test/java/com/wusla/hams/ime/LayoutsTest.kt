package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class LayoutsTest {
    private val files = File("src/main/assets/layouts").listFiles()!!.sortedBy { it.name }
    private val layouts = files.associate { it.nameWithoutExtension to Layouts.parse(it.readText()) }

    /** Every code on the engine's Languages list. */
    private val languages = Regex("""\bl\("([a-z]+)",""")
        .findAll(File("../../../crates/hams-core/src/stt/languages.rs").readText())
        .map { it.groupValues[1] }.toList()

    @Test
    fun everyLanguageHasItsOwnScriptOrIsNamedAsHavingNone() {
        assertTrue(languages.size > 90)
        for (code in languages) assertTrue("$code has no layout file", Layouts.idFor(code) in layouts)
        assertEquals(listOf("zh", "ko", "ja"), languages.filter { it in Layouts.NO_KEYS })
        // Languages not written in Latin letters must not fall back to QWERTY by accident.
        val notLatin = listOf("ru", "uk", "be", "bg", "sr", "mk", "kk", "mn", "tg", "tt", "ba", "el", "hy", "ka", "he", "yi", "ar", "fa", "ur",
            "ps", "sd", "hi", "mr", "ne", "sa", "bn", "as", "pa", "gu", "ta", "te", "kn", "ml", "si", "th", "lo", "km", "my", "bo", "am")
        for (code in notLatin) assertTrue("$code fell back to English letters", Layouts.idFor(code) != "qwerty")
    }

    @Test
    fun rowsFitThePhoneAndKeysAreInTheirScript() {
        for ((id, layout) in layouts) {
            assertTrue("$id has no name", layout.name.isNotBlank())
            assertTrue("$id has too many pages", layout.pages.size in 1..2)
            for (page in layout.pages) {
                assertTrue("$id has too many rows", page.size in 3..5)
                page.forEachIndexed { i, row ->
                    // The last row also holds Shift or the page key, and Delete.
                    val limit = if (i == page.lastIndex) 10 else 12
                    assertTrue("$id row ${i + 1} has ${row.size} keys", row.size in 1..limit)
                }
            }
            if (id == "symbols") continue
            val allowed = layout.scripts.map { Character.UnicodeScript.valueOf(it) } +
                listOf(Character.UnicodeScript.COMMON, Character.UnicodeScript.INHERITED)
            for (key in layout.pages.flatten().flatten()) {
                key.text.codePoints().forEach {
                    assertTrue("$id types ${key.text}, which is ${Character.UnicodeScript.of(it)}", Character.UnicodeScript.of(it) in allowed)
                }
            }
        }
    }

    @Test
    fun everyLongPressBelongsToAKey() {
        for (file in files) {
            val keys = layouts.getValue(file.nameWithoutExtension).pages.flatten().flatten().map { it.text }.toSet()
            val named = file.readLines().filter { it.startsWith("alt ") }.map { it.split(" ")[1] }
            // Latin layouts share one accent list, so a key a layout lacks is simply unused there.
            if (file.nameWithoutExtension in listOf("qwerty", "azerty", "qwertz")) continue
            for (key in named) assertTrue("${file.name}: no key $key for its long press", key in keys)
        }
    }

    @Test
    fun noKeyIsTypedTwiceOnAPage() {
        for ((id, layout) in layouts) {
            for (page in layout.pages) {
                val texts = page.flatten().map { it.text }
                assertEquals("$id repeats a key", texts.distinct(), texts)
            }
        }
    }

    @Test
    fun everySymbolAPasswordCanUseIsOnTheKeys() {
        val symbols = layouts.getValue("symbols").pages.flatten().flatten().map { it.text }.toSet() + "," + "."
        for (c in '!'..'~') {
            if (!c.isLetter()) assertTrue("no key for $c", c.toString() in symbols)
        }
    }

    @Test
    fun capitalsFollowTheLanguage() {
        assertEquals("İ", Layouts.capital("i", "tr"))
        assertEquals("I", Layouts.capital("i", "en"))
        assertEquals("ß", Layouts.capital("ß", "de"))
        assertEquals("É", Layouts.capital("é", "fr"))
    }

    @Test
    fun aVowelSignIsShownOnACircle() {
        assertEquals("◌ा", Layouts.labelOf("ा"))
        assertEquals("क", Layouts.labelOf("क"))
    }
}
