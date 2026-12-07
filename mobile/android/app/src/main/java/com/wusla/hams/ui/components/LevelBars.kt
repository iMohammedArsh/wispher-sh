package com.wusla.hams.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlin.math.max
import kotlin.math.sqrt

private const val BARS = 46
private const val TICK_MS = 60L

/**
 * The voice as a row of bars, newest on the right: each one is how loud you were at
 * that moment, so it reads like a tape of what you just said. While `live` is false
 * (paused) it stands still. It only draws.
 */
@Composable
fun LevelBars(level: Float, live: Boolean, color: Color, modifier: Modifier = Modifier) {
    val latest by rememberUpdatedState(level)
    val ring = remember { FloatArray(BARS) }
    var tick by remember { mutableIntStateOf(0) }

    LaunchedEffect(live) {
        var smooth = 0f
        while (isActive) {
            if (live) {
                // Speech sits low on a 0..1 scale: a square root lifts it so quiet talkers still move the bars.
                val target = (sqrt(latest.coerceIn(0f, 1f)) * 1.25f).coerceAtMost(1f)
                smooth += (target - smooth) * if (target > smooth) 0.75f else 0.35f
                System.arraycopy(ring, 1, ring, 0, BARS - 1)
                ring[BARS - 1] = smooth
                tick++
            }
            delay(TICK_MS)
        }
    }

    Canvas(modifier) {
        @Suppress("UNUSED_VARIABLE") val redraw = tick
        val barWidth = 4.dp.toPx()
        val gap = ((size.width - BARS * barWidth) / (BARS - 1)).coerceAtLeast(1.dp.toPx())
        val used = BARS * barWidth + (BARS - 1) * gap
        val left = (size.width - used) / 2f
        val minHeight = 6.dp.toPx()
        for (i in 0 until BARS) {
            val h = max(minHeight, ring[i] * size.height)
            val alpha = 0.3f + 0.7f * (i.toFloat() / (BARS - 1))
            drawRoundRect(
                color = color.copy(alpha = alpha),
                topLeft = Offset(left + i * (barWidth + gap), (size.height - h) / 2f),
                size = Size(barWidth, h),
                cornerRadius = CornerRadius(barWidth / 2f),
            )
        }
    }
}
