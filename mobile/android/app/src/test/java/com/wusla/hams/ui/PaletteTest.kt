package com.wusla.hams.ui

import com.wusla.hams.ui.theme.Appearance
import com.wusla.hams.ui.theme.AppearanceStore
import com.wusla.hams.ui.theme.ColourMath
import com.wusla.hams.ui.theme.ColourMode
import com.wusla.hams.ui.theme.DarkColors
import com.wusla.hams.ui.theme.LightColors
import com.wusla.hams.ui.theme.Palette
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteTest {
    @Test
    fun theBuiltInLookIsKeptExactlyAsDesigned() {
        assertEquals(LightColors, Palette.build(Appearance(), dark = false))
        assertEquals(DarkColors, Palette.build(Appearance(), dark = true))
    }

    @Test
    fun anyColourGivesReadableTextAndButtonsInLightAndDark() {
        for (hue in 0 until 360 step 15) {
            for (vivid in listOf(0, 25, 62, 100)) {
                for (dark in listOf(false, true)) {
                    val colors = Palette.build(Appearance(hue = hue, vivid = vivid), dark)
                    val (text, button) = Palette.readability(colors)
                    assertTrue("text $hue/$vivid dark=$dark is $text", text >= 7.0)
                    assertTrue("button $hue/$vivid dark=$dark is $button", button >= 4.5)
                    assertEquals(dark, colors.dark)
                }
            }
        }
    }

    @Test
    fun theMicColourHasItsOwnReadableInk() {
        for (voice in 0 until 360 step 20) {
            for (dark in listOf(false, true)) {
                val colors = Palette.build(Appearance(voiceHue = voice), dark)
                val ratio = ColourMath.contrast(rgbOf(colors.voiceInk), rgbOf(colors.voice))
                assertTrue("mic $voice dark=$dark is $ratio", ratio >= 4.5)
            }
        }
    }

    @Test
    fun theMicColourChangesOnlyTheMic() {
        val plain = Palette.build(Appearance(hue = 262), dark = false)
        val teal = Palette.build(Appearance(hue = 262, voiceHue = 175), dark = false)
        assertNotEquals(plain.voice, teal.voice)
        assertEquals(plain.ground, teal.ground)
        assertEquals(plain.primary, teal.primary)
        assertEquals(LightColors.voice, plain.voice)
    }

    @Test
    fun hslMatchesKnownColours() {
        assertEquals(0xFF0000, ColourMath.hsl(0.0, 100.0, 50.0))
        assertEquals(0x00FF00, ColourMath.hsl(120.0, 100.0, 50.0))
        assertEquals(0xFFFFFF, ColourMath.hsl(200.0, 50.0, 100.0))
        assertEquals(0x000000, ColourMath.hsl(200.0, 50.0, 0.0))
        // Hues wrap around.
        assertEquals(ColourMath.hsl(10.0, 80.0, 50.0), ColourMath.hsl(370.0, 80.0, 50.0))
    }

    @Test
    fun contrastIsTheWcagRatio() {
        assertEquals(21.0, ColourMath.contrast(0xFFFFFF, 0x000000), 0.01)
        assertEquals(1.0, ColourMath.contrast(0x123456, 0x123456), 0.0001)
    }

    @Test
    fun aHexCodeIsReadBackAsColourAndVividness() {
        assertEquals(0 to 100, ColourMath.parseHex("#FF0000"))
        assertEquals(120 to 100, ColourMath.parseHex("00ff00"))
        assertEquals(0 to 0, ColourMath.parseHex("#808080"))
        assertNull(ColourMath.parseHex("#12345"))
        assertNull(ColourMath.parseHex("#GGGGGG"))
        assertNull(ColourMath.parseHex(""))
    }

    @Test
    fun theSwatchRoundTripsThroughItsHex() {
        val seed = Palette.seed(Appearance(hue = 262, vivid = 70))
        val (hue, vivid) = ColourMath.parseHex(ColourMath.hex(seed))!!
        assertTrue("hue $hue", kotlin.math.abs(hue - 262) <= 2)
        assertTrue("vivid $vivid", kotlin.math.abs(vivid - 70) <= 3)
    }

    @Test
    fun storedValuesOutOfRangeFallBackToTheDefaultLook() {
        assertEquals(Appearance(), AppearanceStore.decode(-1, 62, -1, null))
        assertEquals(Appearance(hue = 359, vivid = 100, voiceHue = 0, mode = ColourMode.DARK), AppearanceStore.decode(359, 400, 0, "DARK"))
        assertEquals(Appearance(), AppearanceStore.decode(360, -5, 999, "nonsense").copy(vivid = 62))
    }

    @Test
    fun autoFollowsThePhoneAndTheOthersDoNot() {
        assertTrue(Appearance(mode = ColourMode.AUTO).dark(true))
        assertTrue(!Appearance(mode = ColourMode.AUTO).dark(false))
        assertTrue(!Appearance(mode = ColourMode.LIGHT).dark(true))
        assertTrue(Appearance(mode = ColourMode.DARK).dark(false))
    }

    private fun rgbOf(c: androidx.compose.ui.graphics.Color): Int =
        (Math.round(c.red * 255) shl 16) or (Math.round(c.green * 255) shl 8) or Math.round(c.blue * 255)
}
