package com.wusla.hams.ui.theme

import android.app.Activity
import android.content.ContextWrapper
import android.inputmethodservice.InputMethodService
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.R

/**
 * The app's colours. Emerald is the company colour: it marks the mic, the current tab, the main
 * buttons and what was counted. The rest is plain ink on a plain page, so the words stand out.
 *  - voice / primary / data (emerald): talking to Hams, the main action, what was written.
 *  - live (red): the mic is open, or something is nearly used up.
 * Dark mode is the same on a near-black page, with a lighter emerald that stays readable.
 */
@Immutable
data class HamsColors(
    val ground: Color,
    val surface: Color,
    /** A slightly lifted surface (cards on cards, inputs). */
    val raised: Color,
    /** One step from the ground: tonal buttons, chips, keys, tracks. */
    val active: Color,
    val border: Color,
    val rule: Color,
    val control: Color,
    val text: Color,
    val muted: Color,
    val faint: Color,
    val primary: Color,
    val primaryInk: Color,
    val data: Color,
    val dataSoft: Color,
    val mint: Color,
    val voice: Color,
    val voiceDeep: Color,
    val voiceLight: Color,
    val voiceSoft: Color,
    val voiceInk: Color,
    val live: Color,
    val liveSoft: Color,
    val negative: Color,
    val warningBg: Color,
    val warningInk: Color,
    val dark: Boolean,
)

val LightColors = HamsColors(
    ground = Color(0xFFFFFFFF), surface = Color(0xFFF3F6F4), raised = Color(0xFFF8FAF9), active = Color(0xFFE6ECE9),
    border = Color(0xFFE2E8E5), rule = Color(0xFFE6EBE8), control = Color(0xFFC3CCC7),
    text = Color(0xFF0A0F0D), muted = Color(0xFF4A534F), faint = Color(0xFF6A736E),
    primary = Color(0xFF047857), primaryInk = Color(0xFFFFFFFF),
    data = Color(0xFF047857), dataSoft = Color(0xFFD5F3E5), mint = Color(0xFF6EE7B7),
    voice = Color(0xFF047857), voiceDeep = Color(0xFF065F46), voiceLight = Color(0xFF34D399),
    voiceSoft = Color(0xFFE2F6ED), voiceInk = Color(0xFFFFFFFF),
    live = Color(0xFFD63A3F), liveSoft = Color(0xFFFFE9E7),
    negative = Color(0xFFB4232A), warningBg = Color(0xFFFFF4E0), warningInk = Color(0xFF8A4200),
    dark = false,
)

val DarkColors = HamsColors(
    ground = Color(0xFF0B0E0D), surface = Color(0xFF161B19), raised = Color(0xFF1B211E), active = Color(0xFF242B28),
    border = Color(0xFF2A322E), rule = Color(0xFF212825), control = Color(0xFF3B4641),
    text = Color(0xFFF1F5F3), muted = Color(0xFFB2BDB8), faint = Color(0xFF8B9691),
    primary = Color(0xFF34D399), primaryInk = Color(0xFF03140D),
    data = Color(0xFF34D399), dataSoft = Color(0xFF103B2C), mint = Color(0xFF6EE7B7),
    voice = Color(0xFF34D399), voiceDeep = Color(0xFF10B981), voiceLight = Color(0xFF6EE7B7),
    voiceSoft = Color(0xFF10291F), voiceInk = Color(0xFF03140D),
    live = Color(0xFFFF6B6F), liveSoft = Color(0xFF3A1A1A),
    negative = Color(0xFFFF8A85), warningBg = Color(0xFF2E2510), warningInk = Color(0xFFF3C766),
    dark = true,
)

@OptIn(ExperimentalTextApi::class)
private fun hanken(weight: Int) = Font(
    R.font.hanken_grotesk, FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

/** Hanken Grotesk, for everything: the big lines are the same face, heavier. */
val TextFont = FontFamily(hanken(400), hanken(500), hanken(600), hanken(700))

@OptIn(ExperimentalTextApi::class)
private fun caveat(weight: Int) = Font(
    R.font.caveat, FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

/** Caveat, a handwriting face: only beside the pencil drawings (the guide and setup). */
val HandFont = FontFamily(caveat(500), caveat(700))

/** Type scale 13/15/17/20/24 + display 30/40. */
object HamsType {
    val small = TextStyle(fontFamily = TextFont, fontSize = 13.sp, lineHeight = 18.sp)
    val label = TextStyle(fontFamily = TextFont, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
    val body = TextStyle(fontFamily = TextFont, fontSize = 15.sp, lineHeight = 22.sp)
    val bodyStrong = TextStyle(fontFamily = TextFont, fontSize = 15.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium)
    val written = TextStyle(fontFamily = TextFont, fontSize = 17.sp, lineHeight = 25.sp)
    val section = TextStyle(fontFamily = TextFont, fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold)
    val heading = TextStyle(fontFamily = TextFont, fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold)
    val title = TextStyle(fontFamily = TextFont, fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.6).sp)
    val display = TextStyle(fontFamily = TextFont, fontSize = 40.sp, lineHeight = 44.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.2).sp)
    /** Handwritten headings and notes, next to the drawings. */
    val hand = TextStyle(fontFamily = HandFont, fontSize = 40.sp, lineHeight = 42.sp, fontWeight = FontWeight.Bold)
    val note = TextStyle(fontFamily = HandFont, fontSize = 22.sp, lineHeight = 26.sp, fontWeight = FontWeight.Medium)
    val number = TextStyle(fontFamily = TextFont, fontSize = 28.sp, lineHeight = 32.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp)
}

object HamsShape {
    val card = 24.dp
    val control = 16.dp
    val key = 12.dp
    val pad = 20.dp
    val gap = 16.dp
}

val LocalHamsColors = staticCompositionLocalOf { LightColors }

object Tokens {
    val colors: HamsColors
        @Composable get() = LocalHamsColors.current
}

/**
 * Dark icons on a light look and light icons on a dark one, whatever the phone is set to:
 * the user can choose Light or Dark here, and the clock must stay readable either way.
 */
@Composable
fun SystemBarsFollowTheme() {
    val view = LocalView.current
    val dark = Tokens.colors.dark
    if (!view.isInEditMode) {
        SideEffect {
            var context = view.context
            while (context is ContextWrapper && context !is Activity && context !is InputMethodService) context = context.baseContext
            // The keyboard too: left alone, the phone's arrow and globe under it are white on white.
            val window = (context as? Activity)?.window ?: (context as? InputMethodService)?.window?.window ?: return@SideEffect
            val controller = WindowCompat.getInsetsController(window, view)
            controller.isAppearanceLightStatusBars = !dark
            controller.isAppearanceLightNavigationBars = !dark
        }
    }
}

/** The app's look: the user's colour (You → Colour), or the built-in emerald one. */
@Composable
fun HamsTheme(
    appearance: Appearance = AppearanceStore.state.collectAsState().value,
    systemDark: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    val dark = appearance.dark(systemDark)
    val colors = remember(appearance, dark) { Palette.build(appearance, dark) }
    // Material components (menus, text fields, switches) pick up the same palette and font.
    val scheme = (if (dark) darkColorScheme() else lightColorScheme()).copy(
        primary = colors.primary, onPrimary = colors.primaryInk, background = colors.ground, onBackground = colors.text,
        surface = colors.surface, onSurface = colors.text, surfaceVariant = colors.raised, onSurfaceVariant = colors.muted,
        outline = colors.control, outlineVariant = colors.border, error = colors.negative, secondary = colors.data,
        surfaceContainer = colors.surface, surfaceContainerHigh = colors.raised, surfaceContainerHighest = colors.active,
        surfaceContainerLow = colors.surface, surfaceContainerLowest = colors.surface,
    )
    val base = Typography()
    val typography = Typography(
        bodyLarge = base.bodyLarge.copy(fontFamily = TextFont),
        bodyMedium = base.bodyMedium.copy(fontFamily = TextFont),
        bodySmall = base.bodySmall.copy(fontFamily = TextFont),
        labelLarge = base.labelLarge.copy(fontFamily = TextFont),
        labelMedium = base.labelMedium.copy(fontFamily = TextFont),
        labelSmall = base.labelSmall.copy(fontFamily = TextFont),
        titleMedium = base.titleMedium.copy(fontFamily = TextFont),
    )
    CompositionLocalProvider(LocalHamsColors provides colors) {
        MaterialTheme(colorScheme = scheme, typography = typography, content = content)
    }
}
