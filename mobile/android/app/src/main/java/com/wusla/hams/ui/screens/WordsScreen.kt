package com.wusla.hams.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import com.wusla.hams.ui.components.bounceClick
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.Rule
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

/**
 * Words (a tab): names and terms Hams should get right, fixes for words it keeps mishearing,
 * snippets (say the trigger, get the text), and the fixes it learned and wants approved.
 */
@Composable
fun WordsScreen(model: AppModel) {
    val c = Tokens.colors
    var section by rememberSaveable { mutableStateOf(0) }
    var term by rememberSaveable { mutableStateOf("") }
    var replacement by rememberSaveable { mutableStateOf("") }
    var trigger by rememberSaveable { mutableStateOf("") }
    var expansion by rememberSaveable { mutableStateOf("") }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 136.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { ScreenTitle("Your words", "Names and terms Hams should always get right.") }
        item {
            Segmented(listOf("Dictionary", "Fixes", "Snippets"), section) { section = it }
        }

        if (model.suggestions.isNotEmpty()) {
            item {
                val n = model.suggestions.size
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(c.voiceSoft).padding(16.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(8.dp).clip(CircleShape).background(c.voiceDeep))
                        Spacer(Modifier.width(8.dp))
                        Text(if (n == 1) "Hams noticed a fix" else "Hams noticed $n fixes", style = HamsType.section, color = c.text)
                    }
                    Muted("You corrected these. Add them so Hams writes them right next time.")
                    Spacer(Modifier.height(10.dp))
                    model.suggestions.take(3).forEach { s ->
                        Row(
                            Modifier.fillMaxWidth().padding(top = 8.dp).clip(RoundedCornerShape(16.dp)).background(c.surface).padding(start = 14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                                Text("${s.heard} → ${s.correct}", style = HamsType.bodyStrong, color = c.text)
                                if (s.count > 1) Text("Seen ${s.count} times", style = HamsType.small, color = c.muted)
                            }
                            LinkButton("Skip", { model.run { suggestionResolve(s.id, false) } }, color = c.muted)
                            Spacer(Modifier.width(2.dp))
                            LinkButton("Add", { model.run("Added to Fixes") { suggestionResolve(s.id, true) } }, color = c.data)
                            Spacer(Modifier.width(6.dp))
                        }
                    }
                    if (n > 3) Muted("${n - 3} more waiting.", Modifier.padding(top = 8.dp))
                }
            }
        }

        when (section) {
            0 -> {
                item {
                    Panel {
                        Field(term, { term = it }, "Add a word or name", placeholder = "Tauri")
                        Spacer(Modifier.height(10.dp))
                        PrimaryButton("Add", {
                            model.run { dictionaryUpsert(term.trim(), null) }
                            term = ""
                        }, enabled = term.isNotBlank())
                    }
                }
                val words = model.dictionary.filter { it.replacement == null }
                if (words.isEmpty()) item { Muted("No words yet. Add names you use often.") }
                else item {
                    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
                        words.forEachIndexed { i, entry ->
                            if (i > 0) Rule()
                            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                                Column(Modifier.weight(1f)) {
                                    Text(entry.term, style = HamsType.bodyStrong, color = c.text)
                                    if (entry.source != "user") Text("Learned", style = HamsType.small, color = c.muted)
                                }
                                ConfirmLink("Remove", "Remove?") { model.run { dictionaryDelete(entry.id) } }
                            }
                        }
                    }
                }
            }
            1 -> {
                item {
                    Panel {
                        Field(term, { term = it }, "Hams hears", placeholder = "tory")
                        Spacer(Modifier.height(8.dp))
                        Field(replacement, { replacement = it }, "Write instead", placeholder = "Tauri")
                        Spacer(Modifier.height(10.dp))
                        PrimaryButton("Add fix", {
                            // "tory" → "Tauri": the heard form is the term, the written form the replacement.
                            model.run { dictionaryUpsert(term.trim(), replacement.trim()) }
                            term = ""
                            replacement = ""
                        }, enabled = term.isNotBlank() && replacement.isNotBlank())
                    }
                }
                val fixes = model.dictionary.filter { it.replacement != null }
                if (fixes.isEmpty()) item { Muted("No fixes yet. When Hams keeps mishearing a word, add what it should write.") }
                else item {
                    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
                        fixes.forEachIndexed { i, entry ->
                            if (i > 0) Rule()
                            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                                Column(Modifier.weight(1f)) {
                                    Text(entry.replacement ?: "", style = HamsType.bodyStrong, color = c.text)
                                    Text("heard as \"${entry.term}\"", style = HamsType.small, color = c.muted)
                                }
                                ConfirmLink("Remove", "Remove?") { model.run { dictionaryDelete(entry.id) } }
                            }
                        }
                    }
                }
            }
            else -> {
                item {
                    Panel {
                        Field(trigger, { trigger = it }, "When I say", placeholder = "my address")
                        Spacer(Modifier.height(8.dp))
                        Field(expansion, { expansion = it }, "Write", singleLine = false, placeholder = "12 Oak Street, Springfield 01234")
                        Spacer(Modifier.height(10.dp))
                        PrimaryButton("Add snippet", {
                            model.run { snippetUpsert(trigger, expansion) }
                            trigger = ""
                            expansion = ""
                        }, enabled = trigger.isNotBlank() && expansion.isNotBlank())
                    }
                }
                item { Muted("A snippet is used when the whole dictation is just its trigger, and skips the AI.") }
                if (model.snippets.isNotEmpty()) item {
                    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 4.dp)) {
                        model.snippets.forEachIndexed { i, snippet ->
                            if (i > 0) Rule()
                            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                                Column(Modifier.weight(1f)) {
                                    Text("\"${snippet.trigger}\"", style = HamsType.bodyStrong, color = c.text)
                                    Text(snippet.expansion, style = HamsType.small, color = c.muted, maxLines = 2)
                                }
                                ConfirmLink("Remove", "Remove?") { model.run { snippetDelete(snippet.id) } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** A track with the chosen part lifted: Dictionary · Fixes · Snippets. */
@Composable
private fun Segmented(options: List<String>, selected: Int, onSelect: (Int) -> Unit) {
    val c = Tokens.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(18.dp)).background(c.active).padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier
                    .weight(1f).height(44.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(if (on) c.surface else Color.Transparent)
                    .semantics { role = Role.Tab; this.selected = on }
                    .bounceClick { onSelect(i) },
                contentAlignment = Alignment.Center,
            ) { Text(label, style = HamsType.label, color = if (on) c.text else c.muted) }
        }
    }
}
