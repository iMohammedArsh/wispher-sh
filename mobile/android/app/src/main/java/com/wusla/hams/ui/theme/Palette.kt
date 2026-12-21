package com.wusla.hams.ui.theme

import androidx.compose.ui.graphics.Color
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt

/** Follow the phone, or always light, or always dark. */
enum class ColourMode { AUTO, LIGHT, DARK }

/**
 * What the user chose in You → Colour. `hue == null` is the built-in emerald look
 * exactly as it was designed; any other value builds a whole palette from that one
 * colour, so nobody is limited to a list. `voiceHue` is the mic colour on its own
 * (null keeps the emerald).
 */
data class Appearance(
    val hue: Int? = null,
    /** 0 is nearly grey, 100 is as strong as the palette gets. */
    val vivid: Int = DEFAULT_VIVID,
    val voiceHue: Int? = null,
    val mode: ColourMode = ColourMode.AUTO,
) {
    fun dark(systemDark: Boolean): Boolean = when (mode) {
        ColourMode.AUTO -> systemDark
        ColourMode.LIGHT -> false
        ColourMode.DARK -> true
    }

    companion object {
        const val DEFAULT_VIVID = 62
    }
}

/** Colour maths on plain numbers, so it can be tested without a phone. */
object ColourMath {
    /** `h` in degrees, `s` and `l` in percent. Returns 0xRRGGBB. */
    fun hsl(h: Double, s: Double, l: Double): Int {
        val hue = ((h % 360) + 360) % 360
        val sat = s.coerceIn(0.0, 100.0) / 100
        val light = l.coerceIn(0.0, 100.0) / 100
        val a = sat * min(light, 1 - light)
        fun channel(n: Int): Int {
            val k = (n + hue / 30) % 12
            val v = light - a * max(-1.0, min(min(k - 3, 9 - k), 1.0))
            return (v * 255).roundToInt().coerceIn(0, 255)
        }
        return (channel(0) shl 16) or (channel(8) shl 8) or channel(4)
    }

    /** Relative luminance (WCAG) of 0xRRGGBB. */
    fun luminance(rgb: Int): Double {
        fun lin(v: Int): Double {
            val x = v / 255.0
            return if (x <= 0.03928) x / 12.92 else ((x + 0.055) / 1.055).pow(2.4)
        }
        return 0.2126 * lin((rgb shr 16) and 0xFF) + 0.7152 * lin((rgb shr 8) and 0xFF) + 0.0722 * lin(rgb and 0xFF)
    }

    /** WCAG contrast ratio between two 0xRRGGBB colours, 1.0 to 21.0. */
    fun contrast(a: Int, b: Int): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    /** `#RRGGBB`. */
    fun hex(rgb: Int): String = "#%06X".format(rgb and 0xFFFFFF)

    /** Hue (degrees) and saturation (percent) of `#RRGGBB` or `RRGGBB`, or null if it isn't one. */
    fun parseHex(text: String): Pair<Int, Int>? {
        val body = text.trim().removePrefix("#")
        if (body.length != 6 || body.any { it !in "0123456789abcdefABCDEF" }) return null
        val rgb = body.toInt(16)
        val r = ((rgb shr 16) and 0xFF) / 255.0
        val g = ((rgb shr 8) and 0xFF) / 255.0
        val b = (rgb and 0xFF) / 255.0
        val hi = max(r, max(g, b))
        val lo = min(r, min(g, b))
        val l = (hi + lo) / 2
        if (hi == lo) return 0 to 0
        val d = hi - lo
        val s = if (l > 0.5) d / (2 - hi - lo) else d / (hi + lo)
        val h = when (hi) {
            r -> (g - b) / d + if (g < b) 6 else 0
            g -> (b - r) / d + 2
            else -> (r - g) / d + 4
        } * 60
        return h.roundToInt().mod(360) to (s * 100).roundToInt()
    }
}

/** Builds the app's colours from an [Appearance]. */
object Palette {
    private val NAMES = listOf("Red", "Orange", "Yellow", "Lime", "Green", "Teal", "Cyan", "Blue", "Indigo", "Violet", "Pink", "Rose")

    /** A plain name for a hue, shown next to the slider. */
    fun nameOf(hue: Int): String = NAMES[(((hue % 360) + 360) % 360 + 15) % 360 / 30]

    /** The colour of the swatch the user sees for this hue and vividness. */
    fun seed(appearance: Appearance): Int =
        ColourMath.hsl((appearance.hue ?: EMERALD_HUE).toDouble(), max(appearance.vivid, 8).toDouble(), 46.0)

    fun build(appearance: Appearance, dark: Boolean): HamsColors {
        val base = if (appearance.hue == null) {
            if (dark) DarkColors else LightColors
        } else {
            generate(appearance.hue, appearance.vivid, dark)
        }
        return appearance.voiceHue?.let { withVoice(base, it, dark) } ?: base
    }

    /** Text on the page, and the writing on the main buttons: the two pairs that must stay readable. */
    fun readability(colors: HamsColors): Pair<Double, Double> =
        ratio(colors.text, colors.ground) to ratio(colors.primaryInk, colors.primary)

    private const val EMERALD_HUE = 163

    private fun ratio(a: Color, b: Color): Double = ColourMath.contrast(rgb(a), rgb(b))

    private fun rgb(c: Color): Int = (c.red * 255).roundToInt() shl 16 or ((c.green * 255).roundToInt() shl 8) or (c.blue * 255).roundToInt()

    private fun color(h: Int, s: Double, l: Double): Color = Color(0xFF000000.toInt() or ColourMath.hsl(h.toDouble(), s, l))

    /** White or a near-black of the same hue, whichever reads better on `rgb`. */
    private fun inkOn(h: Int, rgb: Int): Color {
        val white = ColourMath.contrast(0xFFFFFF, rgb)
        val dark = ColourMath.hsl(h.toDouble(), 40.0, 7.0)
        return if (white >= ColourMath.contrast(dark, rgb)) Color.White else Color(0xFF000000.toInt() or dark)
    }

    private fun generate(h: Int, vivid: Int, dark: Boolean): HamsColors {
        val k = vivid.coerceIn(0, 100) / 100.0
        val fallback = if (dark) DarkColors else LightColors
        fun c(s: Double, l: Double) = color(h, s, l)
        val primarySat = if (dark) 35 + k * 40 else 25 + k * 40
        val primaryLight = if (dark) 72.0 else 20.0
        val primary = c(primarySat, primaryLight)
        return if (dark) {
            fallback.copy(
                ground = c(22 + k * 20, 7.0), surface = c(20 + k * 18, 11.0), raised = c(20 + k * 18, 13.0), active = c(20 + k * 14, 17.0),
                border = c(20 + k * 14, 21.0), rule = c(20 + k * 14, 15.0), control = c(20 + k * 14, 29.0),
                text = c(30 + k * 20, 94.0), muted = c(16 + k * 16, 72.0), faint = c(14 + k * 12, 62.0),
                primary = primary, primaryInk = inkOn(h, ColourMath.hsl(h.toDouble(), primarySat, primaryLight)),
                data = c(55 + k * 25, 70.0), dataSoft = c(30 + k * 25, 18.0), mint = c(55 + k * 30, 68.0),
                dark = true,
            )
        } else {
            fallback.copy(
                ground = c(14 + k * 22, 94.0), surface = c(10 + k * 20, 99.0), raised = c(12 + k * 20, 97.0), active = c(14 + k * 22, 86.0),
                border = c(14 + k * 20, 82.0), rule = c(14 + k * 20, 90.0), control = c(14 + k * 20, 72.0),
                text = c(35 + k * 20, 9.0), muted = c(16 + k * 14, 32.0), faint = c(12 + k * 12, 38.0),
                primary = primary, primaryInk = inkOn(h, ColourMath.hsl(h.toDouble(), primarySat, primaryLight)),
                data = c(30 + k * 40, 28.0), dataSoft = c(40 + k * 35, 88.0), mint = c(45 + k * 40, 74.0),
                dark = false,
            )
        }
    }

    /** The mic colour on its own: its tints and the ink that reads on it. */
    private fun withVoice(base: HamsColors, h: Int, dark: Boolean): HamsColors {
        val voiceRgb = ColourMath.hsl(h.toDouble(), 92.0, if (dark) 68.0 else 62.0)
        return base.copy(
            voice = color(h, 92.0, if (dark) 68.0 else 62.0),
            voiceDeep = color(h, 92.0, if (dark) 62.0 else 54.0),
            voiceLight = color(h, 92.0, if (dark) 78.0 else 76.0),
            voiceSoft = if (dark) color(h, 35.0, 16.0) else color(h, 92.0, 92.0),
            voiceInk = inkOn(h, voiceRgb),
        )
    }
}
