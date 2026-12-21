package com.wusla.hams.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateIntAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.wusla.hams.core.CloudMeter
import com.wusla.hams.core.CloudUsage
import com.wusla.hams.core.UsageWords
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The Hams cloud meters: words used in this 5-hour session and this week, like Claude's usage
 * meters. The same pool for every device on the account.
 */
@Composable
fun UsageMeters(usage: CloudUsage, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    // The countdowns tick on their own, without asking the server.
    var now by remember { mutableLongStateOf(System.currentTimeMillis() / 1000) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(30_000)
            now = System.currentTimeMillis() / 1000
        }
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(18.dp)) {
        UsageBar("This session", usage.session, now)
        UsageBar("This week", usage.week, now)
        // Numbers kept from an earlier look (offline, or the server didn't answer): say how old.
        if (usage.fetchedAt > 0 && now - usage.fetchedAt > 15 * 60) {
            Text("As of ${UsageWords.wait(now - usage.fetchedAt)} ago", style = HamsType.small, color = c.faint)
        }
    }
}

/**
 * One window. The bar fills with a spring from empty when it first shows, the count runs up to
 * the number, and new words show as a "+84" that floats up from the end of the bar with a
 * sheen across it. Past 80% the fill takes the voice colour, and a full bar breathes. Nothing
 * moves when the person turned animations off.
 */
@Composable
fun UsageBar(title: String, meter: CloudMeter, nowSeconds: Long, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    val still = rememberReducedMotion()

    // Start from empty, so the first look fills up (and the count runs up) instead of just appearing.
    var target by remember { mutableFloatStateOf(0f) }
    var shownUsed by remember { mutableIntStateOf(0) }
    LaunchedEffect(meter.used, meter.limit) {
        target = meter.percent / 100f
        shownUsed = meter.used
    }
    val fill by animateFloatAsState(
        target,
        if (still) snap() else spring(dampingRatio = 0.72f, stiffness = Spring.StiffnessLow),
        label = "fill",
    )
    val used by animateIntAsState(shownUsed, if (still) snap() else tween(900, easing = FastOutSlowInEasing), label = "used")

    // New words since the last look: a "+N" and a sheen.
    var last by remember { mutableIntStateOf(-1) }
    var gain by remember { mutableIntStateOf(0) }
    val pop = remember { Animatable(1f) }
    val sheen = remember { Animatable(1f) }
    LaunchedEffect(meter.used) {
        if (last >= 0 && meter.used > last) {
            gain = meter.used - last
            if (!still) {
                launch { sheen.snapTo(0f); sheen.animateTo(1f, tween(1100)) }
                pop.snapTo(0f)
                pop.animateTo(1f, tween(1600, easing = LinearOutSlowInEasing))
            }
        }
        last = meter.used
    }

    val hot = meter.full || meter.percent >= 80
    val color = if (hot) c.voice else c.data
    // A full bar breathes; a window that hasn't started has a dot that does.
    val breathe by rememberInfiniteTransition(label = "breathe").animateFloat(
        initialValue = 1f, targetValue = 0.55f,
        animationSpec = infiniteRepeatable(tween(1100, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "breathe",
    )
    val pulse = if (meter.full && !still) breathe else 1f

    Column(
        modifier.semantics { contentDescription = "$title: ${UsageWords.amount(meter)}. ${UsageWords.resets(meter, nowSeconds)}" },
    ) {
        Row(verticalAlignment = Alignment.Bottom) {
            Text(title, style = HamsType.bodyStrong, color = c.text, modifier = Modifier.weight(1f))
            Text(
                "${UsageWords.count(used)} of ${UsageWords.count(meter.limit)} words",
                style = HamsType.small, color = c.muted,
            )
        }
        Spacer(Modifier.height(8.dp))
        BoxWithConstraints(Modifier.fillMaxWidth().height(12.dp)) {
            val track = maxWidth
            Box(Modifier.fillMaxSize().clip(CircleShape).background(c.active)) {
                Box(
                    Modifier
                        .fillMaxWidth(fill.coerceIn(0f, 1f))
                        .fillMaxHeight()
                        .clip(CircleShape)
                        .alpha(pulse)
                        .background(color)
                        .drawWithContent {
                            drawContent()
                            val p = sheen.value
                            if (p < 1f) {
                                // A soft band of light that runs across what was just added.
                                val x = size.width * (-0.3f + 1.6f * p)
                                drawRect(
                                    brush = Brush.horizontalGradient(
                                        listOf(Color.Transparent, Color.White.copy(alpha = 0.45f), Color.Transparent),
                                        startX = x - size.width * 0.25f, endX = x + size.width * 0.25f,
                                    ),
                                )
                            }
                        },
                )
            }
            if (pop.value < 1f && gain > 0) {
                val p = pop.value
                Text(
                    "+${UsageWords.count(gain)}",
                    style = HamsType.small.copy(fontSize = 12.sp),
                    color = color,
                    modifier = Modifier
                        .offset(x = (track * fill).coerceAtLeast(28.dp) - 28.dp, y = (-16).dp - 14.dp * p)
                        .alpha(1f - p),
                )
            }
        }
        Spacer(Modifier.height(6.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (!meter.started) {
                Box(Modifier.size(7.dp).alpha(if (still) 1f else breathe).clip(CircleShape).background(c.data))
                Spacer(Modifier.width(7.dp))
            }
            Text(UsageWords.resets(meter, nowSeconds), style = HamsType.small, color = if (meter.full) c.voice else c.muted)
        }
    }
}

/** One quiet line for Home: how full the fuller window is, with a thin bar. Tap for the meters. */
@Composable
fun UsageLine(usage: CloudUsage, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Tokens.colors
    val still = rememberReducedMotion()
    val (meter, _) = usage.tightest
    var target by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(meter.percent) { target = meter.percent / 100f }
    val fill by animateFloatAsState(target, if (still) snap() else spring(dampingRatio = 0.8f, stiffness = Spring.StiffnessLow), label = "line")
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(c.surface)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(UsageWords.home(usage), style = HamsType.small, color = c.muted)
        Spacer(Modifier.height(8.dp))
        Box(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).background(c.active)) {
            Box(
                Modifier
                    .fillMaxWidth(fill.coerceIn(0f, 1f))
                    .fillMaxHeight()
                    .clip(CircleShape)
                    .background(if (meter.full || meter.percent >= 80) c.voice else c.data),
            )
        }
    }
}
