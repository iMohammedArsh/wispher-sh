package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.Parse
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.HeardWritten
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.components.bounceClick
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.launch

/**
 * Styles (a tab of its own): how Hams writes what you say. Say a sentence, pick a style, and see
 * that sentence written in it. Whether each app gets its own style is one switch at the bottom.
 */
@Composable
fun StylesScreen(model: AppModel) {
    val c = Tokens.colors
    val s = model.settings ?: return
    val scope = rememberCoroutineScope()
    var sample by remember { mutableStateOf("um so I think we should uh move the meeting to thursday if that works for everyone") }
    var chosen by remember { mutableStateOf("messaging") }
    var result by remember { mutableStateOf<String?>(null) }
    var trying by remember { mutableStateOf(false) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 136.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ScreenTitle("Styles", "How Hams writes what you say. Pick one to see your sentence in it.")

        Panel(color = c.dataSoft) {
            Field(sample, { sample = it; result = null }, "You said", singleLine = false)
        }

        model.styles.forEach { style ->
            val on = chosen == style.id
            val shape = RoundedCornerShape(22.dp)
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .background(c.surface)
                    .border(if (on) 2.dp else 1.dp, if (on) c.primary else c.border, shape)
                    .semantics { role = Role.RadioButton; selected = on; contentDescription = style.label }
                    .bounceClick { chosen = style.id; result = null }
                    .padding(16.dp),
                verticalAlignment = Alignment.Top,
            ) {
                Box(
                    Modifier.padding(top = 2.dp).size(22.dp).clip(CircleShape)
                        .border(if (on) 7.dp else 2.dp, if (on) c.primary else c.control, CircleShape),
                )
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(style.label, style = HamsType.section, color = c.text)
                    Text(style.prompt, style = HamsType.small, color = c.muted)
                    if (on) {
                        result?.let {
                            Spacer(Modifier.height(10.dp))
                            HeardWritten(sample, it, summary = true)
                        }
                    }
                }
            }
        }

        PrimaryButton(if (trying) "Writing…" else "Write it in this style", {
            trying = true
            scope.launch {
                result = io { Parse.restyled(styleTry(chosen, sample)).text }.getOrElse { it.message }
                trying = false
            }
        }, enabled = !trying && sample.isNotBlank(), modifier = Modifier.fillMaxWidth())

        Panel {
            SwitchRow(
                "A style for each app", "Casual in chats, formal in email, and so on",
                s.appStyles, { v -> model.save { edit { put("app_styles", v) } } },
            )
        }
    }
}
