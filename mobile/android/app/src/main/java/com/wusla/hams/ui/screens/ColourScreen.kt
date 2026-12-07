package com.wusla.hams.ui.screens

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.wusla.hams.R
import com.wusla.hams.ui.components.Chip
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.GradientSlider
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.Tone
import com.wusla.hams.ui.theme.Appearance
import com.wusla.hams.ui.theme.AppearanceStore
import com.wusla.hams.ui.theme.ColourMath
import com.wusla.hams.ui.theme.ColourMode
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Palette
import com.wusla.hams.ui.theme.Tokens

private const val FOREST = 158
private const val CORAL = 11

/**
 * You → Colour. Two sliders (colour and vividness) build the whole palette, a
 * hex code or the wallpaper can set them, and the mic has a colour of its own.
 * Every change applies at once, to this screen and to the keyboard.
 */
@Composable
fun ColourArea() {
    val c = Tokens.colors
    val appearance by AppearanceStore.state.collectAsState()
    var typed by remember { mutableStateOf<String?>(null) }
    val hue = appearance.hue ?: FOREST
    val seedHex = ColourMath.hex(Palette.seed(appearance))

    fun change(next: Appearance) {
        typed = null
        AppearanceStore.set(next)
    }

    ScreenTitle("Colour", "Pick any colour. Hams builds the rest of the look from it, and keeps the words easy to read.")

    ColourPreview()
    Spacer(Modifier.height(16.dp))

    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        Chip("Auto", { change(appearance.copy(mode = ColourMode.AUTO)) }, selected = appearance.mode == ColourMode.AUTO)
        Chip("Light", { change(appearance.copy(mode = ColourMode.LIGHT)) }, selected = appearance.mode == ColourMode.LIGHT)
        Chip("Dark", { change(appearance.copy(mode = ColourMode.DARK)) }, selected = appearance.mode == ColourMode.DARK)
    }
    if (appearance.mode == ColourMode.AUTO) {
        Spacer(Modifier.height(6.dp))
        Text("Follows your phone's light and dark setting.", style = HamsType.small, color = c.muted)
    }

    Spacer(Modifier.height(20.dp))
    Panel {
        SliderHeader("Colour", if (appearance.hue == null) "Forest · built in" else "${Palette.nameOf(hue)} · $hue°")
        GradientSlider(
            value = hue, range = 0..359, track = hueTrack(), description = "Colour",
            onChange = { change(appearance.copy(hue = it)) },
        )
        Spacer(Modifier.height(20.dp))
        SliderHeader("Vividness", "${appearance.vivid}%")
        GradientSlider(
            value = appearance.vivid, range = 0..100, track = vividTrack(hue), description = "Vividness",
            onChange = { change(appearance.copy(hue = appearance.hue ?: FOREST, vivid = it)) },
        )
        Spacer(Modifier.height(20.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(
                Modifier.size(44.dp).clip(CircleShape).background(Color(0xFF000000.toInt() or Palette.seed(appearance)))
                    .border(1.dp, c.border, CircleShape),
            )
            Field(
                value = typed ?: seedHex,
                onChange = { text ->
                    typed = text
                    ColourMath.parseHex(text)?.let { (h, s) -> AppearanceStore.set(appearance.copy(hue = h, vivid = s.coerceAtLeast(8))) }
                },
                label = "", modifier = Modifier.weight(1f),
                placeholder = "#RRGGBB",
            )
        }
        if (Build.VERSION.SDK_INT >= 31) {
            Spacer(Modifier.height(12.dp))
            val context = LocalContext.current
            QuietButton("Use my wallpaper's colour", {
                val primary = dynamicLightColorScheme(context).primary
                val rgb = (Math.round(primary.red * 255) shl 16) or (Math.round(primary.green * 255) shl 8) or Math.round(primary.blue * 255)
                ColourMath.parseHex(ColourMath.hex(rgb))?.let { (h, s) -> change(appearance.copy(hue = h, vivid = s.coerceIn(8, 100))) }
            })
        }
    }

    Spacer(Modifier.height(12.dp))
    Panel {
        SliderHeader("Mic colour", if (appearance.voiceHue == null) "Coral · built in" else "${Palette.nameOf(appearance.voiceHue!!)} · ${appearance.voiceHue}°")
        GradientSlider(
            value = appearance.voiceHue ?: CORAL, range = 0..359, track = hueTrack(saturation = 92.0, lightness = 62.0),
            description = "Mic colour", onChange = { change(appearance.copy(voiceHue = it)) },
        )
        Spacer(Modifier.height(8.dp))
        Muted("The mic and the recording pad. It can be a different colour from the rest.")
    }

    Spacer(Modifier.height(12.dp))
    val (textRatio, buttonRatio) = Palette.readability(c)
    Pill("Readable: text ${"%.1f".format(textRatio)}:1 · buttons ${"%.1f".format(buttonRatio)}:1", Tone.Positive)

    if (!appearance.isStock()) {
        Spacer(Modifier.height(16.dp))
        LinkButton("Back to the built-in look", { change(Appearance()) })
    }
}

private fun Appearance.isStock() = hue == null && voiceHue == null && mode == ColourMode.AUTO && vivid == Appearance.DEFAULT_VIVID

@Composable
private fun SliderHeader(title: String, value: String) {
    val c = Tokens.colors
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = HamsType.bodyStrong, color = c.text, modifier = Modifier.weight(1f))
        Text(value, style = HamsType.small, color = c.muted)
    }
    Spacer(Modifier.height(8.dp))
}

private fun hueTrack(saturation: Double = 85.0, lightness: Double = 55.0): Brush =
    Brush.horizontalGradient((0..360 step 30).map { Color(0xFF000000.toInt() or ColourMath.hsl(it.toDouble(), saturation, lightness)) })

private fun vividTrack(hue: Int): Brush = Brush.horizontalGradient(
    listOf(
        Color(0xFF000000.toInt() or ColourMath.hsl(hue.toDouble(), 4.0, 60.0)),
        Color(0xFF000000.toInt() or ColourMath.hsl(hue.toDouble(), 100.0, 45.0)),
    ),
)

/** What the keyboard will look like, drawn from the live colours. */
@Composable
private fun ColourPreview() {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.surface).border(1.dp, c.border, RoundedCornerShape(24.dp)).padding(12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
            PreviewChip("Undo", selected = false, ink = c.text)
            PreviewChip("Casual", selected = true, ink = c.data)
            PreviewChip("Formal", selected = false, ink = c.text)
        }
        Row(
            Modifier.fillMaxWidth().height(84.dp).clip(RoundedCornerShape(20.dp)).background(c.ground).border(1.dp, c.border, RoundedCornerShape(20.dp))
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text("Hold to talk", style = HamsType.section, color = c.text)
                Text("Heard, then written", style = HamsType.small, color = c.muted)
            }
            Box(Modifier.size(56.dp).clip(CircleShape).background(c.voice), contentAlignment = Alignment.Center) {
                HamsIcon(R.drawable.ic_mic, tint = c.voiceInk, size = 26.dp)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Box(Modifier.weight(1f).height(30.dp).clip(RoundedCornerShape(10.dp)).background(c.active))
            Box(Modifier.weight(1f).height(30.dp).clip(RoundedCornerShape(10.dp)).background(c.surface).border(1.dp, c.border, RoundedCornerShape(10.dp)))
            Box(Modifier.weight(3f).height(30.dp).clip(RoundedCornerShape(10.dp)).background(c.surface).border(1.dp, c.border, RoundedCornerShape(10.dp)))
            Box(Modifier.weight(1f).height(30.dp).clip(CircleShape).background(c.primary))
        }
    }
}

@Composable
private fun PreviewChip(text: String, selected: Boolean, ink: Color) {
    val c = Tokens.colors
    Text(
        text, style = HamsType.small.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = ink,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(if (selected) c.dataSoft else c.active)
            .padding(horizontal = 12.dp, vertical = 6.dp),
    )
}
