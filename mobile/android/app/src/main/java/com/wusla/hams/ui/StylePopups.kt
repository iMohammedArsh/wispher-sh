package com.wusla.hams.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import com.wusla.hams.core.GuidePrefs
import com.wusla.hams.core.io
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.screens.styleConsent
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The two pop-ups for My style. One tells a person what it is, once, with an example that
 * plays by itself; the other appears when there is enough writing to make their style.
 * Learning is on by default, so "Sounds good" changes nothing and the other button turns it off.
 */
@Composable
fun StylePopups(model: AppModel, openArea: (String) -> Unit) {
    val context = LocalContext.current
    val settings = model.settings ?: return
    if (model.pendingDownload != null) return
    var introSeen by remember { mutableStateOf(GuidePrefs.styleIntroSeen(context)) }
    var readySeen by remember { mutableStateOf(GuidePrefs.styleReadySeen(context)) }
    // Let the screen settle first, so the pop-up doesn't land on top of a loading screen.
    var settled by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(900)
        settled = true
    }
    if (!settled) return

    if (!introSeen) {
        StyleIntroPopup(
            onGotIt = {
                GuidePrefs.markStyleIntroSeen(context)
                introSeen = true
            },
            onTurnOff = {
                model.save { edit { put("learn_style", false) } }
                GuidePrefs.markStyleIntroSeen(context)
                introSeen = true
                model.message = "Hams won't learn from you. You can change this under You, My style."
            },
        )
    } else if (!readySeen && model.myStyle?.offer == true && settings.learnStyle) {
        StyleReadyPopup(
            model,
            onLater = {
                GuidePrefs.markStyleReadySeen(context)
                readySeen = true
            },
            openArea = { area ->
                GuidePrefs.markStyleReadySeen(context)
                readySeen = true
                openArea(area)
            },
        )
    }
}

@Composable
private fun StyleIntroPopup(onGotIt: () -> Unit, onTurnOff: () -> Unit) {
    val c = Tokens.colors
    // The example appears a line at a time: what was typed, then Fix, Polite, Mine.
    var step by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        for (i in 1..4) {
            delay(if (i == 1) 500 else 700)
            step = i
        }
    }
    Dialog(onDismissRequest = onGotIt) {
        Panel(padding = PaddingValues(22.dp)) {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text("New", style = HamsType.small, color = c.data)
                Spacer(Modifier.height(4.dp))
                Text("Hams can learn how you write", style = HamsType.heading, color = c.text)
                Spacer(Modifier.height(6.dp))
                Muted("So it fixes your mistakes and still sounds like you, not like a robot.")
                Spacer(Modifier.height(16.dp))

                Column(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.ground).padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text("You type", style = HamsType.small, color = c.muted)
                    Text("hey can u send the file tmrw", style = HamsType.written, color = c.text)
                    Reveal(step >= 1) { Line("Fix", "Hey, can you send the file tomorrow?", c.muted) }
                    Reveal(step >= 2) { Line("Polite", "Hi, could you please send me the file tomorrow?", c.muted) }
                    Reveal(step >= 3) { Line("Mine", "hey can you send the file tomorrow", c.data, highlight = true) }
                }
                Spacer(Modifier.height(6.dp))
                Reveal(step >= 4) { Text("Mine keeps your small letters and your way of saying it.", style = HamsType.small, color = c.muted) }

                Spacer(Modifier.height(16.dp))
                Point("It learns from what you type and say, on this phone only.")
                Point("In about a week, a Mine button appears next to Fix and Polite.")
                Point("Passwords and private boxes are never read. Turn it off any time under You, My style.")

                Spacer(Modifier.height(20.dp))
                PrimaryButton("Sounds good", onGotIt, Modifier.fillMaxWidth())
                Spacer(Modifier.height(4.dp))
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    LinkButton("Don't learn from me", onTurnOff, color = c.muted)
                }
            }
        }
    }
}

@Composable
private fun StyleReadyPopup(model: AppModel, onLater: () -> Unit, openArea: (String) -> Unit) {
    val c = Tokens.colors
    val s = model.settings ?: return
    val style = model.myStyle ?: return
    val scope = rememberCoroutineScope()
    var working by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    Dialog(onDismissRequest = { if (!working) onLater() }) {
        Panel(padding = PaddingValues(22.dp)) {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text("Your style is ready", style = HamsType.heading, color = c.text)
                Spacer(Modifier.height(6.dp))
                Muted("Hams has read ${style.messages} of your messages and knows how you write. Let it write like you?")
                val facts = style.facts.take(3)
                if (facts.isNotEmpty()) {
                    Spacer(Modifier.height(14.dp))
                    Column(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(c.dataSoft).padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text("What Hams noticed", style = HamsType.small, color = c.data)
                        facts.forEach { Text(it, style = HamsType.body, color = c.text) }
                    }
                }
                Spacer(Modifier.height(14.dp))
                Text(styleConsent(s.aiProvider), style = HamsType.small, color = c.muted)
                error?.let {
                    Spacer(Modifier.height(8.dp))
                    Text(it, style = HamsType.small, color = c.negative)
                }
                Spacer(Modifier.height(18.dp))
                if (style.aiReady) {
                    PrimaryButton(if (working) "Making your style…" else "Make my style", {
                        scope.launch {
                            working = true
                            error = null
                            io {
                                if (s.aiProvider == "off") useHamsForStyle()
                                saveSettingsJson(s.edit { put("style_study", true) }.json.toString())
                            }
                            io { studyStyle() }
                                .onSuccess {
                                    model.message = "Done. Look for Mine on your keyboard."
                                    onLater()
                                }
                                .onFailure { error = it.message ?: "That didn't work. Try again from You, My style." }
                            working = false
                        }
                    }, Modifier.fillMaxWidth(), enabled = !working)
                } else {
                    PrimaryButton("Set up AI first", { openArea("ai") }, Modifier.fillMaxWidth())
                }
                Spacer(Modifier.height(4.dp))
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    LinkButton("Not now", { if (!working) onLater() }, color = c.muted)
                }
            }
        }
    }
}

@Composable
private fun Reveal(visible: Boolean, content: @Composable () -> Unit) {
    AnimatedVisibility(visible, enter = fadeIn(tween(350)) + slideInVertically(tween(350)) { it / 3 }) { content() }
}

@Composable
private fun Line(label: String, text: String, labelColor: Color, highlight: Boolean = false) {
    val c = Tokens.colors
    Row(
        Modifier.fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(if (highlight) c.dataSoft else Color.Transparent)
            .padding(horizontal = if (highlight) 10.dp else 0.dp, vertical = if (highlight) 8.dp else 0.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Text(label, style = HamsType.label, color = labelColor, modifier = Modifier.width(52.dp))
        Text(text, style = HamsType.body, color = c.text)
    }
}

@Composable
private fun Point(text: String) {
    val c = Tokens.colors
    Row(Modifier.padding(vertical = 4.dp), verticalAlignment = Alignment.Top) {
        Box(Modifier.padding(top = 8.dp, end = 10.dp).width(6.dp).height(6.dp).clip(RoundedCornerShape(50)).background(c.data))
        Text(text, style = HamsType.body, color = c.muted)
    }
}
