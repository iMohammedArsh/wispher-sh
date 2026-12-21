package com.wusla.hams.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import com.wusla.hams.ui.theme.HandFont
import com.wusla.hams.ui.theme.Tokens
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.sin
import kotlin.random.Random

/** The coloured pencils. Fixed on purpose: drawings keep their colours whatever look is picked. */
object Crayon {
    val Green = Color(0xFF10B981)
    val Leaf = Color(0xFF86CB7F)
    val Sun = Color(0xFFF7B731)
    val Sky = Color(0xFF5AA9E6)
    val Peach = Color(0xFFFF9A73)
    val Rose = Color(0xFFF28BA8)
}

/** One thing the pencil draws: a line (maybe closed and coloured in) or a handwritten label. */
internal class SketchMark(
    val points: List<Offset>,
    val closed: Boolean,
    val fill: Color?,
    /** null = the pencil's own graphite. */
    val ink: Color?,
    val weight: Float,
    val text: String? = null,
    val textSize: Float = 0f,
)

/**
 * A drawing described in its own units ([width] × [height]); [Sketch] scales it to fit and
 * draws it with a slightly unsteady hand, so it looks pencilled and not printed.
 */
class Drawing(val width: Float = 300f, val height: Float = 220f) {
    internal val marks = mutableListOf<SketchMark>()

    private fun add(points: List<Offset>, closed: Boolean, fill: Color?, ink: Color?, weight: Float) {
        marks += SketchMark(points, closed, fill, ink, weight)
    }

    /** Straight pieces through x, y pairs. */
    fun line(vararg xy: Float, ink: Color? = null, weight: Float = 2.4f) =
        add(pairs(xy), false, null, ink, weight)

    /** A closed shape through x, y pairs, coloured in when [fill] is given. */
    fun shape(vararg xy: Float, fill: Color? = null, ink: Color? = null, weight: Float = 2.4f) =
        add(pairs(xy), true, fill, ink, weight)

    fun curve(x0: Float, y0: Float, ax: Float, ay: Float, bx: Float, by: Float, x1: Float, y1: Float, ink: Color? = null, weight: Float = 2.4f) =
        add(bezier(Offset(x0, y0), Offset(ax, ay), Offset(bx, by), Offset(x1, y1)), false, null, ink, weight)

    fun oval(cx: Float, cy: Float, rx: Float, ry: Float = rx, fill: Color? = null, ink: Color? = null, weight: Float = 2.4f) =
        add((0 until 40).map { i ->
            val a = (i / 40f) * 2f * PI.toFloat() - 1.9f
            Offset(cx + rx * cos(a), cy + ry * sin(a))
        }, true, fill, ink, weight)

    /** Part of a circle, in degrees: 0 is to the right, 90 is down. */
    fun arc(cx: Float, cy: Float, r: Float, from: Float, sweep: Float, ink: Color? = null, weight: Float = 2.4f) =
        add((0..24).map { i ->
            val a = (from + sweep * i / 24f) * (PI.toFloat() / 180f)
            Offset(cx + r * cos(a), cy + r * sin(a))
        }, false, null, ink, weight)

    /** A rectangle with round corners. */
    fun box(x: Float, y: Float, w: Float, h: Float, r: Float = 10f, fill: Color? = null, ink: Color? = null, weight: Float = 2.4f) {
        val k = min(r, min(w, h) / 2f)
        val points = mutableListOf<Offset>()
        fun corner(cx: Float, cy: Float, from: Float) {
            for (i in 0..6) {
                val a = (from + 90f * i / 6f) * (PI.toFloat() / 180f)
                points += Offset(cx + k * cos(a), cy + k * sin(a))
            }
        }
        corner(x + w - k, y + k, -90f)
        corner(x + w - k, y + h - k, 0f)
        corner(x + k, y + h - k, 90f)
        corner(x + k, y + k, 180f)
        add(points, true, fill, ink, weight)
    }

    /** A handwritten label, centred on (x, y). */
    fun label(text: String, x: Float, y: Float, size: Float = 19f, ink: Color? = null) {
        marks += SketchMark(listOf(Offset(x, y)), false, null, ink, 0f, text, size)
    }

    private fun pairs(xy: FloatArray) = List(xy.size / 2) { Offset(xy[it * 2], xy[it * 2 + 1]) }

    private fun bezier(a: Offset, b: Offset, c: Offset, d: Offset) = (0..28).map { i ->
        val t = i / 28f
        val u = 1f - t
        Offset(
            u * u * u * a.x + 3 * u * u * t * b.x + 3 * u * t * t * c.x + t * t * t * d.x,
            u * u * u * a.y + 3 * u * u * t * b.y + 3 * u * t * t * c.y + t * t * t * d.y,
        )
    }
}

/** A polyline as a hand would draw it: resampled, then nudged by two slow waves. */
private fun unsteady(points: List<Offset>, closed: Boolean, scale: Float, wobble: Float, random: Random): Path {
    val path = Path()
    if (points.size < 2) return path
    val all = if (closed) points + points[0] + points[1] else points
    val phaseA = random.nextFloat() * 6.28f
    val phaseB = random.nextFloat() * 6.28f
    var run = 0f
    var first = true
    for (i in 0 until all.size - 1) {
        val a = all[i]
        val b = all[i + 1]
        val length = hypot(b.x - a.x, b.y - a.y)
        if (length == 0f) continue
        val nx = -(b.y - a.y) / length
        val ny = (b.x - a.x) / length
        val steps = (length / 5f).toInt().coerceAtLeast(1)
        for (s in (if (first) 0 else 1)..steps) {
            val t = s / steps.toFloat()
            val d = run + length * t
            val off = wobble * (0.65f * sin(d * 0.083f + phaseA) + 0.35f * sin(d * 0.29f + phaseB))
            val x = (a.x + (b.x - a.x) * t + nx * off) * scale
            val y = (a.y + (b.y - a.y) * t + ny * off) * scale
            if (first) path.moveTo(x, y) else path.lineTo(x, y)
            first = false
        }
        run += length
    }
    return path
}

/** 0 → 1 once, as the pencil goes over the page; straight to 1 with animations off. */
@Composable
private fun rememberDrawIn(key: Any, millis: Int, play: Boolean): State<Float> {
    val still = rememberReducedMotion()
    if (still) return remember { mutableStateOf(1f) }
    val progress = remember(key) { Animatable(0f) }
    LaunchedEffect(key, play) {
        if (play) progress.animateTo(1f, tween(millis, easing = FastOutSlowInEasing)) else progress.snapTo(0f)
    }
    return progress.asState()
}

/**
 * Draws [drawing] in pencil: the lines appear in order, colour follows them, and then the
 * whole page floats very slowly. [play] false keeps it blank (a page not yet on screen).
 * [key] restarts the drawing when it changes.
 */
@Composable
fun Sketch(drawing: Drawing, modifier: Modifier = Modifier, key: Any = drawing, play: Boolean = true, float: Boolean = true) {
    val graphite = Tokens.colors.text.copy(alpha = 0.88f)
    val dark = Tokens.colors.dark
    val measurer = rememberTextMeasurer()
    val progress by rememberDrawIn(key, 1500, play)
    val still = rememberReducedMotion()
    val drift = rememberInfiniteTransition(label = "float").animateFloat(
        -1f, 1f, infiniteRepeatable(tween(2800, easing = LinearEasing), RepeatMode.Reverse), label = "drift",
    )
    Box(
        modifier
            .graphicsLayer { translationY = if (still || !float) 0f else sin(drift.value * 1.4f) * 4f * density }
            .drawWithCache {
                val scale = min(size.width / drawing.width, size.height / drawing.height)
                val shift = Offset((size.width - drawing.width * scale) / 2f, (size.height - drawing.height * scale) / 2f)
                val random = Random(7)
                val ready = drawing.marks.map { mark ->
                    if (mark.text != null) {
                        val style = TextStyle(fontFamily = HandFont, fontSize = (mark.textSize * scale).toSp())
                        Ready(mark, label = measurer.measure(mark.text, style))
                    } else {
                        val first = unsteady(mark.points, mark.closed, scale, 0.9f, random)
                        val second = unsteady(mark.points, mark.closed, scale, 1.5f, random)
                        val length = PathMeasure().apply { setPath(first, false) }.length
                        Ready(mark, first, second, length)
                    }
                }
                // Each mark takes its turn, longer lines taking longer.
                val total = ready.sumOf { (if (it.label != null) 30.0 * scale else it.length.toDouble()) }.toFloat()
                val measure = PathMeasure()
                val segment = Path()
                onDrawBehind {
                    var start = 0f
                    val reached = progress * total
                    drawContext.transform.translate(shift.x, shift.y)
                    ready.forEach { r ->
                        val span = if (r.label != null) 30f * scale else r.length
                        val t = if (span <= 0f) 1f else ((reached - start) / span).coerceIn(0f, 1f)
                        start += span
                        if (t <= 0f) return@forEach
                        val mark = r.mark
                        val ink = mark.ink ?: graphite
                        if (r.label != null) {
                            val at = mark.points[0]
                            drawText(
                                r.label, color = ink, alpha = t,
                                topLeft = Offset(at.x * scale - r.label.size.width / 2f, at.y * scale - r.label.size.height / 2f),
                            )
                            return@forEach
                        }
                        mark.fill?.let { colour -> crayon(r.first!!, colour, t, scale, dark) }
                        val width = mark.weight * scale
                        fun pencil(path: Path, alpha: Float, w: Float) {
                            val shown = if (t >= 1f) path else {
                                measure.setPath(path, false)
                                segment.reset()
                                measure.getSegment(0f, measure.length * t, segment, true)
                                segment
                            }
                            drawPath(shown, ink, alpha = alpha, style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round))
                        }
                        pencil(r.first!!, 0.95f, width)
                        pencil(r.second!!, 0.35f, width * 0.6f)
                    }
                    drawContext.transform.translate(-shift.x, -shift.y)
                }
            },
    )
}

private class Ready(
    val mark: SketchMark,
    val first: Path? = null,
    val second: Path? = null,
    val length: Float = 0f,
    val label: androidx.compose.ui.text.TextLayoutResult? = null,
)

/** Coloured-pencil filling: a pale wash with slanted strokes over it, a little off the outline. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.crayon(outline: Path, colour: Color, alpha: Float, scale: Float, dark: Boolean) {
    val off = 2.2f * scale
    val area = Path().apply { addPath(outline, Offset(off, off * 0.7f)); close() }
    drawPath(area, colour, alpha = (if (dark) 0.34f else 0.42f) * alpha)
    val bounds = area.getBounds()
    val gap = 5.5f * scale
    clipPath(area) {
        var x = bounds.left - bounds.height
        while (x < bounds.right) {
            drawLine(
                colour, Offset(x, bounds.bottom), Offset(x + bounds.height, bounds.top),
                strokeWidth = 2.4f * scale, cap = StrokeCap.Round, alpha = 0.55f * alpha,
            )
            x += gap
        }
    }
}
