package com.wusla.hams.ime

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.toSize
import com.wusla.hams.R
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.theme.HamsShape
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlin.math.roundToInt

private enum class Shift { OFF, ONCE, LOCK }

/** The key under a finger that hasn't typed yet. A second finger types it first, so fast typing keeps its order. */
internal class Press(private val type: () -> Unit) {
    var done = false
        private set

    fun finish() {
        if (!done) {
            done = true
            type()
        }
    }

    /** The finger turned out to mean something else (the space bar held to talk). */
    fun cancel() {
        done = true
    }
}

/** One per keyboard, shared by the letters and the row under them. */
internal class Presses {
    private var current: Press? = null

    /** Type whatever a finger is still holding. */
    fun flush() {
        current?.finish()
    }

    /** A finger went down on a key that types [type] when it lifts. */
    fun down(type: () -> Unit): Press {
        flush()
        return Press(type).also { current = it }
    }
}

/** The chance of each letter before and after the latest change, which the keys draw between. */
private class Grow {
    val from = FloatArray(26)
    var to: FloatArray = NO_ODDS
}

private val NO_ODDS = FloatArray(26)

/** Where a letter key is, and which key that is. Found again by touch, so the likely keys can be the ones hit. */
private class Entry(val rect: Rect, val def: () -> KeyDef)

/** The long-press choices showing above a key. */
private data class Popup(val options: List<String>, val labels: List<String>, val left: Float, val top: Float, val cell: Float, val height: Float, val chosen: Int)

/**
 * The letter keys: the rows of a [Layout], with Shift or the second page on the left
 * of the last row and Delete on the right. It holds no text: every key goes straight
 * to the field, and nothing typed is kept or logged.
 */
@Composable
internal fun LetterPad(
    presses: Presses,
    layout: Layout,
    language: String,
    symbols: Boolean,
    editor: HamsKeyboardService.Editor,
    preview: Boolean,
    /**
     * How likely each letter a to z is next, or null: the likely keys are drawn a little bigger and
     * easier to hit. A function, so a change redraws the keys without composing the pad again.
     */
    odds: () -> FloatArray?,
    onType: (String) -> Unit,
    onBackspace: () -> Unit,
    onDeleteWord: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var page by remember(layout, symbols) { mutableIntStateOf(0) }
    var shift by remember(layout) { mutableStateOf(Shift.OFF) }
    var shiftTappedAt by remember { mutableStateOf(0L) }
    var popup by remember { mutableStateOf<Popup?>(null) }
    var pressed by remember { mutableStateOf<Pair<String, Rect>?>(null) }
    var origin by remember { mutableStateOf(Offset.Zero) }
    var width by remember { mutableStateOf(0f) }
    val view = LocalView.current

    // The field asks for a capital (start of a sentence): look again after every change in it.
    LaunchedEffect(layout, symbols, editor.field, editor.cursor) {
        if (shift != Shift.LOCK) shift = if (layout.shift && !symbols && editor.capsAtCursor) Shift.ONCE else Shift.OFF
    }

    fun shown(text: String) = if (shift != Shift.OFF && layout.shift && !symbols) Layouts.capital(text, language) else text
    fun typed(text: String) {
        onType(text)
        if (shift == Shift.ONCE) shift = Shift.OFF
    }
    // A key's touch handler is set up once and outlives the layout it was first drawn for,
    // so it reaches Shift, the language and the field through these.
    val showNow by rememberUpdatedState<(String) -> String> { shown(it) }
    val typeNow by rememberUpdatedState<(String) -> Unit> { typed(it) }
    val previewNow by rememberUpdatedState(preview)
    val oddsNow by rememberUpdatedState(odds)
    // How big each key is drawn is worked out as it is drawn, from where the chances were and where
    // they are going, so nothing here is composed again while a key grows.
    val grow = remember { Grow() }
    val blend = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        snapshotFlow { oddsNow() }.collect { next ->
            val at = blend.value
            for (i in 0 until 26) grow.from[i] += (grow.to[i] - grow.from[i]) * at
            grow.to = next ?: NO_ODDS
            blend.snapTo(0f)
            blend.animateTo(1f, tween(90))
        }
    }
    val entries = remember { HashMap<Int, Entry>() }
    // A thumb lands off-centre: near the edge of two keys, the one the next letter is likelier to be wins.
    fun resolve(x: Float, y: Float): Entry? {
        val guess = oddsNow() ?: return null
        val all = entries.values.toList()
        val spots = ArrayList<TouchModel.Spot>(all.size)
        val kept = ArrayList<Entry>(all.size)
        for (entry in all) {
            val letter = entry.def().text.singleOrNull()?.lowercaseChar() ?: continue
            if (letter !in 'a'..'z') continue
            spots += TouchModel.Spot(letter, entry.rect.left, entry.rect.top, entry.rect.width, entry.rect.height)
            kept += entry
        }
        return kept.getOrNull(TouchModel.pick(x, y, spots, guess))
    }

    val rows = layout.pages[page.coerceAtMost(layout.pages.lastIndex)]
    val widest = rows.maxOf { it.size }.coerceAtLeast(10)

    // Key order is the same whichever way the phone's own language reads.
    CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
        Box(
            modifier.onGloballyPositioned {
                origin = it.positionInRoot()
                width = it.size.width.toFloat()
            },
        ) {
            Column(Modifier.fillMaxSize()) {
                rows.forEachIndexed { index, row ->
                    val last = index == rows.lastIndex
                    Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.Center) {
                        if (last) {
                            when {
                                layout.pages.size > 1 -> SideKey(if (page == 0) (if (symbols) "=\\<" else "⇄") else (if (symbols) "?123" else "⇄"), "More keys") {
                                    page = 1 - page
                                }
                                layout.shift -> SideKey(
                                    if (shift == Shift.LOCK) "⇪" else "⇧",
                                    if (shift == Shift.LOCK) "Caps lock is on" else "Shift",
                                    on = shift != Shift.OFF,
                                ) {
                                    val now = System.currentTimeMillis()
                                    shift = when {
                                        shift != Shift.LOCK && now - shiftTappedAt < 300 -> Shift.LOCK
                                        shift == Shift.OFF -> Shift.ONCE
                                        else -> Shift.OFF
                                    }
                                    shiftTappedAt = now
                                }
                            }
                        } else if (row.size < widest) {
                            Box(Modifier.weight((widest - row.size) / 2f).fillMaxHeight())
                        }
                        row.forEachIndexed { col, def ->
                            val current by rememberUpdatedState(def)
                            var bounds by remember { mutableStateOf(Rect.Zero) }
                            val density = LocalDensity.current
                            val id = index * 100 + col
                            DisposableEffect(id) { onDispose { entries.remove(id) } }
                            val letter = def.text.singleOrNull()?.lowercaseChar()?.takeIf { it in 'a'..'z' }
                            Box(
                                Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .onGloballyPositioned {
                                        bounds = Rect(it.positionInRoot() - origin, it.size.toSize())
                                        entries[id] = Entry(bounds) { current }
                                    }
                                    .semantics {
                                        contentDescription = current.label
                                        onClick { typed(shown(current.text)); true }
                                    }
                                    .pointerInput(Unit) {
                                        awaitEachGesture {
                                            val down = awaitFirstDown(requireUnconsumed = false)
                                            down.consume()
                                            presses.flush()
                                            view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                                            val hit = resolve(bounds.left + down.position.x, bounds.top + down.position.y)
                                            val key = hit?.def?.invoke() ?: current
                                            val target = hit?.rect ?: bounds
                                            val text = showNow(key.text)
                                            var options = emptyList<String>()
                                            var chosen = 0
                                            val press = presses.down { typeNow(options.getOrNull(chosen) ?: text) }
                                            val label = if (text == key.text) key.label else Layouts.labelOf(text)
                                            if (previewNow) pressed = label to target
                                            val released = withTimeoutOrNull(350) { waitUntilUp() }
                                            if (released == null && key.alts.isNotEmpty()) {
                                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                                pressed = null
                                                // The first choice is picked until the finger slides; keys on the right open to the left.
                                                val fromRight = target.center.x > width / 2
                                                val alts = if (fromRight) key.alts.reversed() else key.alts
                                                val cell = minOf(with(density) { 38.dp.toPx() }, width / alts.size)
                                                val left = (if (fromRight) target.right - cell * alts.size else target.left)
                                                    .coerceIn(0f, (width - cell * alts.size).coerceAtLeast(0f))
                                                options = alts.map { showNow(Layouts.textOf(it)) }
                                                val labels = alts.map { if (it.startsWith("U+")) Layouts.labelOf(it) else Layouts.labelOf(showNow(it)) }
                                                // A long list can't open right over the key, so the choice follows
                                                // how far the finger has slid, not where the popup ended up.
                                                val first = if (fromRight) alts.lastIndex else 0
                                                fun at(x: Float) = (first + ((x - down.position.x) / cell).roundToInt()).coerceIn(0, alts.lastIndex)
                                                chosen = first
                                                val height = target.height
                                                popup = Popup(options, labels, left, target.top - height - with(density) { 4.dp.toPx() }, cell, height, chosen)
                                                while (true) {
                                                    val event = awaitPointerEvent()
                                                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                                    if (!change.pressed) break
                                                    chosen = at(change.position.x)
                                                    popup = popup?.copy(chosen = chosen)
                                                    change.consume()
                                                }
                                                popup = null
                                            } else if (released == null) {
                                                waitUntilUp()
                                            }
                                            pressed = null
                                            press.finish()
                                        }
                                    }
                                    .padding(horizontal = 2.dp, vertical = 2.5.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                val c = Tokens.colors
                                Box(
                                    Modifier
                                        .fillMaxSize()
                                        .graphicsLayer {
                                            val chance = if (letter == null) 0f else grow.from[letter - 'a'] + (grow.to[letter - 'a'] - grow.from[letter - 'a']) * blend.value
                                            val size = TouchModel.grow(chance)
                                            scaleX = size
                                            scaleY = size
                                        }
                                        .clip(RoundedCornerShape(HamsShape.key))
                                        .background(c.surface),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    val text = shown(def.text)
                                    Text(
                                        if (text == def.text) def.label else Layouts.labelOf(text),
                                        style = letter(def.label.length), color = c.text, maxLines = 1,
                                    )
                                }
                            }
                        }
                        if (last) {
                            RepeatKey(Modifier.weight(1.5f).padding(horizontal = 2.dp, vertical = 2.5.dp), "Delete", onDeleteWord, onBackspace)
                        } else if (row.size < widest) {
                            Box(Modifier.weight((widest - row.size) / 2f).fillMaxHeight())
                        }
                    }
                }
            }

            val c = Tokens.colors
            val density = LocalDensity.current
            // The letter under the finger, above it, where the finger doesn't cover it.
            pressed?.let { (label, at) ->
                Box(
                    Modifier
                        .offset { IntOffset(at.left.roundToInt(), (at.top - at.height).roundToInt()) }
                        .size(with(density) { at.width.toDp() }, with(density) { at.height.toDp() })
                        .clip(RoundedCornerShape(HamsShape.key))
                        .background(c.active),
                    contentAlignment = Alignment.Center,
                ) { Text(label, style = letter(label.length).copy(fontSize = 24.sp), color = c.text) }
            }
            popup?.let { open ->
                Row(
                    Modifier
                        .offset { IntOffset(open.left.roundToInt(), open.top.roundToInt()) }
                        .size(with(density) { (open.cell * open.options.size).toDp() }, with(density) { open.height.toDp() })
                        .clip(RoundedCornerShape(HamsShape.key))
                        .background(c.surface)
                        .border(1.dp, c.border, RoundedCornerShape(HamsShape.key)),
                ) {
                    open.labels.forEachIndexed { i, label ->
                        Box(
                            Modifier.weight(1f).fillMaxHeight().background(if (i == open.chosen) c.primary else c.surface),
                            contentAlignment = Alignment.Center,
                        ) { Text(label, style = letter(label.length), color = if (i == open.chosen) c.primaryInk else c.text) }
                    }
                }
            }
        }
    }
}

/** Letters use the phone's own fonts for scripts the app's typeface doesn't have. */
private fun letter(length: Int): TextStyle = HamsType.body.copy(fontSize = if (length > 3) 12.sp else 20.sp)

/** Shift, or the second page. */
@Composable
private fun RowScope.SideKey(label: String, description: String, on: Boolean = false, onTap: () -> Unit) {
    val c = Tokens.colors
    val view = LocalView.current
    val tap by rememberUpdatedState(onTap)
    Box(
        Modifier
            .weight(1.5f)
            .fillMaxHeight()
            .padding(horizontal = 2.dp, vertical = 2.5.dp)
            .clip(RoundedCornerShape(HamsShape.key))
            .background(if (on) c.primary else c.active)
            .semantics {
                contentDescription = description
                onClick { tap(); true }
            }
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                    tap()
                    waitUntilUp()
                }
            },
        contentAlignment = Alignment.Center,
    ) { Text(label, style = letter(label.length), color = if (on) c.primaryInk else c.text, maxLines = 1) }
}
