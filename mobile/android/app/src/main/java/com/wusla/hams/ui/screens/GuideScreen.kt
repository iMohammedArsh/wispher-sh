package com.wusla.hams.ui.screens

import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.R
import com.wusla.hams.ui.components.Crayon
import com.wusla.hams.ui.components.Drawing
import com.wusla.hams.ui.components.Drawings
import com.wusla.hams.ui.components.HamsIcon
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.Sketch
import com.wusla.hams.ui.components.rememberReducedMotion
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlin.math.PI
import kotlin.math.sin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private enum class GuidePage(val wash: Color) {
    Hello(Crayon.Green),
    Try(Crayon.Peach),
    Slides(Crayon.Sky),
    Tidy(Crayon.Sun),
    Numbers(Crayon.Leaf),
    Tabs(Crayon.Rose),
    Anywhere(Crayon.Sky),
}

/**
 * The walk round Hams: a few hand-drawn pages, shown once after setup, once to people who
 * had Hams before its new look, and again from "?" on Home. [newHere] only changes the
 * first page. It never opens the microphone: the practice page is pretend.
 */
@Composable
fun GuideScreen(newHere: Boolean, onDone: () -> Unit) {
    val c = Tokens.colors
    val pages = GuidePage.entries
    val pager = rememberPagerState { pages.size }
    val scope = rememberCoroutineScope()
    val at = pager.currentPage
    fun go(page: Int) {
        scope.launch { pager.animateScrollToPage(page) }
    }
    BackHandler { if (at > 0) go(at - 1) else onDone() }
    val wash by animateColorAsState(pages[at].wash.copy(alpha = if (c.dark) 0.16f else 0.22f), tween(600), label = "wash")

    Column(
        Modifier
            .fillMaxSize()
            .background(c.ground)
            .background(Brush.verticalGradient(0f to wash, 0.62f to Color.Transparent))
            // Nothing under the guide should get the taps.
            .pointerInput(Unit) {}
            .windowInsetsPadding(WindowInsets.safeDrawing),
    ) {
        Row(Modifier.fillMaxWidth().height(52.dp).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Spacer(Modifier.weight(1f))
            if (at < pages.lastIndex) LinkButton("Skip", onDone, color = c.muted)
        }
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth()) { index ->
            // A page draws itself when it arrives, not while it is still off screen.
            val here = pager.settledPage == index
            when (pages[index]) {
                GuidePage.Hello -> Leaf(
                    Drawings.hello, here,
                    if (newHere) "You're all set!" else "Hams got a fresh coat!",
                    if (newHere) "Here's a one-minute walk round, so nothing surprises you."
                    else "Same Hams, easier to use. Take a one-minute walk round. Your words and settings are just where you left them.",
                )
                GuidePage.Try -> TryLeaf(here)
                GuidePage.Slides -> Leaf(
                    Drawings.slides, here,
                    "Two little slides",
                    "While you hold the button, slide up to lock it and talk hands-free. Slide left to throw it away.",
                )
                GuidePage.Tidy -> Leaf(
                    Drawings.tidy, here,
                    "Messy in, tidy out",
                    "Talk the way you talk. Hams drops the ums and adds the full stops.",
                ) {
                    Panel(padding = PaddingValues(18.dp)) {
                        HeardWritten("um so i'll be there at like six", "I'll be there at six.", summary = true)
                    }
                }
                GuidePage.Numbers -> Leaf(
                    Drawings.numbers, here,
                    "Find it again",
                    "Tap your word count at the top of Home to see your numbers. Tap Earlier, under your words, for everything you said before.",
                )
                GuidePage.Tabs -> TabsLeaf()
                GuidePage.Anywhere -> Leaf(
                    Drawings.anywhere, here,
                    "It works in other apps",
                    "Open any chat, tap the message box, switch to the Hams keyboard, then hold the mic or the space bar.",
                ) { Note("Forgot something? Tap ? on Home to see this again.") }
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(80.dp)) { if (at > 0) LinkButton("Back", { go(at - 1) }, color = c.muted) }
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally)) {
                pages.indices.forEach { i ->
                    val width by animateDpAsState(if (i == at) 22.dp else 8.dp, label = "dot")
                    Box(Modifier.size(width, 8.dp).clip(RoundedCornerShape(50)).background(if (i == at) c.primary else c.control))
                }
            }
            PrimaryButton(
                if (at == pages.lastIndex) "Start" else "Next",
                { if (at == pages.lastIndex) onDone() else go(at + 1) },
                Modifier.width(104.dp),
            )
        }
    }
}

/** One page: the drawing, a handwritten heading, a plain sentence and sometimes more. */
@Composable
private fun Leaf(drawing: Drawing, here: Boolean, title: String, body: String, more: @Composable () -> Unit = {}) {
    val c = Tokens.colors
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val art = (maxHeight * 0.46f).coerceAtMost(300.dp)
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = maxHeight).padding(horizontal = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Sketch(drawing, Modifier.fillMaxWidth().height(art), play = here)
            Spacer(Modifier.height(18.dp))
            Text(title, style = HamsType.hand, color = c.text, textAlign = TextAlign.Center)
            Spacer(Modifier.height(10.dp))
            Text(body, style = HamsType.written, color = c.muted, textAlign = TextAlign.Center)
            Spacer(Modifier.height(18.dp))
            more()
        }
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = HamsType.note, color = Tokens.colors.data, textAlign = TextAlign.Center)
}

/** The bar at the bottom, one coloured line for each place. */
@Composable
private fun TabsLeaf() {
    val c = Tokens.colors
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Four places, one bar", style = HamsType.hand, color = c.text, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth())
        Text("It floats at the bottom of every screen.", style = HamsType.written, color = c.muted, textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth())
        Spacer(Modifier.height(4.dp))
        Place(R.drawable.ic_home, Crayon.Green, "Home", "Talk, and see what Hams wrote.")
        Place(R.drawable.ic_meeting, Crayon.Sky, "Meetings", "Record a meeting and see who said what.")
        Place(R.drawable.ic_book, Crayon.Sun, "Writing", "Your words, and how your writing should sound.")
        Place(R.drawable.ic_person, Crayon.Rose, "You", "Settings, colour, dark mode and help.")
    }
}

@Composable
private fun Place(icon: Int, colour: Color, name: String, what: String) {
    val c = Tokens.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(colour.copy(alpha = if (c.dark) 0.18f else 0.16f))
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp).clip(CircleShape).background(colour), contentAlignment = Alignment.Center) {
            HamsIcon(icon, tint = Color(0xFF0A0F0D), size = 24.dp)
        }
        Spacer(Modifier.width(14.dp))
        Column {
            Text(name, style = HamsType.note.copy(fontSize = 26.sp, fontWeight = FontWeight.Bold), color = c.text)
            Text(what, style = HamsType.body, color = c.muted)
        }
    }
}

private enum class Practice { Waiting, Holding, Locked, Written, Thrown, TooShort }

/** What the pretend dictation "hears", a word at a time. */
private val SPOKEN = "um so i'll be there at like six".split(" ")

/**
 * The real gesture with nothing behind it: hold, let go, slide up, slide left. No microphone,
 * no engine; the words are made up, so it is safe to play with.
 */
@Composable
private fun TryLeaf(here: Boolean) {
    val c = Tokens.colors
    val view = LocalView.current
    var stage by remember { mutableStateOf(Practice.Waiting) }
    var words by remember { mutableIntStateOf(0) }
    val open = stage == Practice.Holding || stage == Practice.Locked

    LaunchedEffect(here) {
        if (!here) {
            stage = Practice.Waiting
            words = 0
        }
    }
    LaunchedEffect(open) {
        if (!open) return@LaunchedEffect
        while (words < SPOKEN.size) {
            delay(260)
            words += 1
        }
    }

    Column(
        Modifier.fillMaxSize().padding(horizontal = 28.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("Hold, talk, let go", style = HamsType.hand, color = c.text, textAlign = TextAlign.Center)
        Spacer(Modifier.height(6.dp))
        Text("Try it here. It's only practice: the mic is off.", style = HamsType.written, color = c.muted, textAlign = TextAlign.Center)

        Column(
            Modifier.weight(1f).fillMaxWidth().animateContentSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            when (stage) {
                Practice.Waiting -> Note("press the green button and hold it ↓")
                Practice.Holding, Practice.Locked -> {
                    Scribble(Modifier.fillMaxWidth().height(56.dp))
                    Spacer(Modifier.height(12.dp))
                    Text(
                        SPOKEN.take(words).joinToString(" ").ifEmpty { "listening…" },
                        style = HamsType.heading, color = c.text, textAlign = TextAlign.Center,
                    )
                    Spacer(Modifier.height(12.dp))
                    Note(if (stage == Practice.Locked) "locked! let go, then tap the button to finish" else "now let go ↓")
                }
                Practice.Written -> {
                    Text("I'll be there at six.", style = HamsType.title, color = c.text, textAlign = TextAlign.Center)
                    Spacer(Modifier.height(10.dp))
                    Note("That's it! The ums are gone.")
                }
                Practice.Thrown -> Note("Thrown away. Nothing was written.")
                Practice.TooShort -> Note("Too quick! Keep your finger down while you talk.")
            }
        }

        val press by animateDpAsState(if (open) 148.dp else 132.dp, label = "press")
        Box(
            Modifier
                .size(160.dp)
                .semantics(mergeDescendants = true) {
                    role = Role.Button
                    contentDescription = "Practice button. Nothing is recorded."
                    onClick(label = "Try it") {
                        words = SPOKEN.size
                        stage = if (stage == Practice.Locked) Practice.Written else Practice.Locked
                        true
                    }
                }
                .pointerInput(Unit) {
                    val lock = 72.dp.toPx()
                    val cancel = 80.dp.toPx()
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        down.consume()
                        view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                        // A tap while locked finishes, as it does on Home.
                        val finishing = stage == Practice.Locked
                        if (!finishing) {
                            words = 0
                            stage = Practice.Holding
                        }
                        val began = System.currentTimeMillis()
                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id }
                            if (change != null && stage == Practice.Holding) {
                                val dx = change.position.x - down.position.x
                                val dy = down.position.y - change.position.y
                                if (-dx > cancel && -dx > dy) stage = Practice.Thrown
                                else if (dy > lock && dy > -dx) {
                                    stage = Practice.Locked
                                    view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                }
                            }
                            // Consumed, so the pages don't swipe while practising a slide.
                            event.changes.forEach { it.consume() }
                            if (event.changes.none { it.pressed }) break
                        }
                        if (finishing) {
                            words = SPOKEN.size
                            stage = Practice.Written
                        } else if (stage == Practice.Holding) {
                            val short = System.currentTimeMillis() - began < 350
                            if (!short) words = SPOKEN.size
                            stage = if (short) Practice.TooShort else Practice.Written
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Sketch(PRACTICE_RING, Modifier.fillMaxSize(), play = here, float = false)
            Box(Modifier.size(press * 0.72f).clip(CircleShape).background(c.voice), contentAlignment = Alignment.Center) {
                HamsIcon(R.drawable.ic_mic, tint = c.voiceInk, size = 34.dp)
            }
        }
        Text("Hold to talk", style = HamsType.note, color = c.muted)
    }
}

/** A sun-yellow pencil ring round the practice button. */
private val PRACTICE_RING = Drawing(200f, 200f).apply {
    oval(100f, 100f, 80f, ink = Crayon.Sun, weight = 4f)
    oval(101f, 99f, 92f, 90f, ink = Crayon.Peach, weight = 2f)
}

/** Pencil waves while the pretend mic is "open". */
@Composable
private fun Scribble(modifier: Modifier) {
    val still = rememberReducedMotion()
    val phase by rememberInfiniteTransition(label = "wave").animateFloat(
        0f, (2 * PI).toFloat(), infiniteRepeatable(tween(1100, easing = LinearEasing)), label = "phase",
    )
    Canvas(modifier) {
        val shift = if (still) 0f else phase
        listOf(Crayon.Green to 0f, Crayon.Sky to 1.7f, Crayon.Peach to 3.4f).forEachIndexed { line, (colour, offset) ->
            val path = Path()
            val steps = 90
            for (i in 0..steps) {
                val t = i / steps.toFloat()
                val swell = sin(t * PI).toFloat()
                val y = size.height / 2f + sin(t * (14f + line * 4f) + shift * (line + 1) + offset) * swell * size.height * (0.42f - line * 0.08f)
                val point = Offset(t * size.width, y)
                if (i == 0) path.moveTo(point.x, point.y) else path.lineTo(point.x, point.y)
            }
            drawPath(path, colour, style = Stroke(3.dp.toPx(), cap = StrokeCap.Round))
        }
    }
}
