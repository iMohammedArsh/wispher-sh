package com.wusla.hams.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.Hams
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.ConfirmLink
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.Pill
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.Rule
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens

private val PLATFORMS = mapOf("macos" to "macOS", "windows" to "Windows", "linux" to "Linux", "android" to "Android", "ios" to "iOS", "web" to "Web browser")

/** You → Account: who is signed in, on which devices, and the way out. */
@Composable
fun AccountArea(model: AppModel) {
    val c = Tokens.colors
    val account = Hams.account.collectAsState().value ?: return
    var name by remember(account.name) { mutableStateOf(account.name) }
    var wipeHistory by remember { mutableStateOf(false) }
    // Another device may have signed in or out; offline just shows what we last knew.
    LaunchedEffect(Unit) { io { accountRefresh() } }

    ScreenTitle("Account", "Who is signed in, on which devices, and what we email you.")
    Panel {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(account.email, style = HamsType.section, color = c.text, modifier = Modifier.weight(1f))
            Pill(if (account.plan == "free") "Free" else account.plan)
        }
        Spacer(Modifier.height(12.dp))
        Field(name, { name = it.take(100) }, "Name")
        if (name != account.name) {
            Spacer(Modifier.height(8.dp))
            QuietButton("Save name", { model.run("Name saved") { accountSetName(name) } })
        }
        SwitchRow(
            "Product news by email", "New features now and then. Sign-in and security emails are always sent.",
            account.news, { on -> model.run { accountSetNews(on) } },
        )
    }

    SectionTitle("Signed-in devices")
    Panel(padding = PaddingValues(horizontal = 16.dp, vertical = 6.dp)) {
        account.devices.forEachIndexed { index, device ->
            if (index > 0) Rule()
            Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(device.name, style = HamsType.written, color = c.text)
                    Text(
                        listOfNotNull(
                            PLATFORMS[device.platform] ?: device.platform,
                            "Hams ${device.appVersion}".takeIf { device.platform != "web" },
                            relativeTime(device.lastUsedAt * 1000),
                        ).joinToString(" · "),
                        style = HamsType.small, color = c.muted,
                    )
                }
                if (device.current) {
                    Text("This phone", style = HamsType.small, color = c.muted)
                } else {
                    ConfirmLink("Sign out", "Tap again") { model.run("Signed out") { accountSignOutDevice(device.id) } }
                }
            }
        }
    }

    Spacer(Modifier.height(12.dp))
    Panel {
        Muted("Signing out or deleting the account leaves your history, words and settings on this phone, unless you tick the box below.")
        SwitchRow("Also remove my history from this phone", "For a phone you share or are giving away.", wipeHistory, { wipeHistory = it })
        Spacer(Modifier.height(12.dp))
        QuietButton("Sign out", { model.run("Signed out") { accountSignOut(); if (wipeHistory) historyClearAll() } }, Modifier.fillMaxWidth())
        Spacer(Modifier.height(8.dp))
        ConfirmLink("Delete account", "Tap again to delete for good") { model.run("Account deleted") { accountDelete(); if (wipeHistory) historyClearAll() } }
    }
}
