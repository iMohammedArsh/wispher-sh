package com.wusla.hams.ime

import com.wusla.hams.core.BoxAction
import org.junit.Assert.assertEquals
import org.junit.Test

class ToolsTest {
    private fun tools(showActions: Boolean, showRewrites: Boolean, hasStyle: Boolean) =
        Tools.groups(showActions, showRewrites, hasStyle).flatMap { group -> group.tools.map { it.label } }

    @Test
    fun everything_is_in_the_panel() {
        assertEquals(
            listOf("Fix", "Polite", "Mine", "Clipboard", "Saved", "Languages", "Emoji", "Endings", "Settings"),
            tools(showActions = true, showRewrites = true, hasStyle = true),
        )
    }

    @Test
    fun mine_waits_for_a_style() {
        assertEquals(false, "Mine" in tools(showActions = true, showRewrites = true, hasStyle = false))
    }

    @Test
    fun a_password_box_keeps_and_sends_nothing() {
        assertEquals(listOf("Languages", "Emoji", "Settings"), tools(showActions = false, showRewrites = false, hasStyle = true))
    }

    @Test
    fun a_private_box_sends_nothing_to_the_ai() {
        assertEquals(
            listOf("Clipboard", "Saved", "Languages", "Emoji", "Settings"),
            tools(showActions = true, showRewrites = false, hasStyle = true),
        )
    }

    @Test
    fun the_second_button_is_mine_once_hams_knows_the_style() {
        assertEquals(BoxAction.POLITE, Tools.beside(hasStyle = false, changed = null))
        assertEquals(BoxAction.MINE, Tools.beside(hasStyle = true, changed = null))
        assertEquals(BoxAction.MINE, Tools.beside(hasStyle = true, changed = BoxAction.FIX))
        // Polite was tapped in the panel: its Undo has to be on the row.
        assertEquals(BoxAction.POLITE, Tools.beside(hasStyle = true, changed = BoxAction.POLITE))
    }
}
