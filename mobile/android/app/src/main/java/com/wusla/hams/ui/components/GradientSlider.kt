package com.wusla.hams.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

private val Thumb = 28.dp

/**
 * A slider whose track is the thing being chosen: a rainbow for the colour, grey
 * to full colour for vividness. Drag it, tap it, or use the accessibility
 * actions, which step by one.
 */
@Composable
fun GradientSlider(
    value: Int,
    range: IntRange,
    track: Brush,
    description: String,
    onChange: (Int) -> Unit,
    modifier: Modifier = Modifier,
    thumbColor: Color = Color.White,
) {
    val latest by rememberUpdatedState(onChange)
    val span = (range.last - range.first).coerceAtLeast(1)
    val fraction = ((value - range.first).toFloat() / span).coerceIn(0f, 1f)
    BoxWithConstraints(
        modifier
            .fillMaxWidth()
            .height(Thumb)
            .clip(CircleShape)
            .background(track)
            .semantics {
                contentDescription = description
                progressBarRangeInfo = ProgressBarRangeInfo(value.toFloat(), range.first.toFloat()..range.last.toFloat(), span - 1)
                setProgress { target ->
                    latest(target.roundToInt().coerceIn(range.first, range.last))
                    true
                }
            },
    ) {
        val density = LocalDensity.current
        val travel = with(density) { (maxWidth - Thumb).toPx() }.coerceAtLeast(1f)
        Box(
            Modifier
                .fillMaxWidth()
                .height(Thumb)
                .pointerInput(range, travel) {
                    fun at(x: Float) = range.first + (((x - Thumb.toPx() / 2) / travel).coerceIn(0f, 1f) * span).roundToInt()
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        latest(at(down.position.x))
                        drag(down.id) { change ->
                            change.consume()
                            latest(at(change.position.x))
                        }
                    }
                },
        )
        Box(
            Modifier
                .offset(x = with(density) { (fraction * travel).toDp() })
                .size(Thumb)
                .shadow(3.dp, CircleShape)
                .clip(CircleShape)
                .background(thumbColor)
                .border(3.dp, thumbColor, CircleShape),
            contentAlignment = Alignment.Center,
        ) {}
    }
}
