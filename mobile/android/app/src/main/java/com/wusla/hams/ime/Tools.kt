package com.wusla.hams.ime

import com.wusla.hams.core.BoxAction

/** What the keyboard keeps behind the Tools button, and the little it leaves on the top row. */
internal object Tools {
    enum class Tool(val label: String, val action: BoxAction? = null) {
        FIX("Fix", BoxAction.FIX),
        POLITE("Polite", BoxAction.POLITE),
        MINE("Mine", BoxAction.MINE),
        CLIPBOARD("Clipboard"),
        SAVED("Saved"),
        LANGUAGES("Languages"),
        EMOJI("Emoji"),
        ENDINGS("Endings"),
        SETTINGS("Settings"),
    }

    data class Group(val title: String, val tools: List<Tool>)

    /**
     * The panel. [showActions] is false in password boxes, where nothing is kept or sent;
     * [showRewrites] is false in private boxes, where nothing goes to the AI.
     */
    fun groups(showActions: Boolean, showRewrites: Boolean, hasStyle: Boolean): List<Group> = listOfNotNull(
        Group("Write", listOfNotNull(Tool.FIX, Tool.POLITE, Tool.MINE.takeIf { hasStyle })).takeIf { showActions && showRewrites },
        Group("Paste", listOf(Tool.CLIPBOARD, Tool.SAVED)).takeIf { showActions },
        // Endings go to the AI, so their switch is where rewrites are.
        Group("Keyboard", listOfNotNull(Tool.LANGUAGES, Tool.EMOJI, Tool.ENDINGS.takeIf { showActions && showRewrites }, Tool.SETTINGS)),
    )

    /**
     * The button beside Fix on the top row: Mine once Hams knows the style, Polite until then.
     * Whichever of those changed the box stays there, so its Undo is in reach.
     */
    fun beside(hasStyle: Boolean, changed: BoxAction?): BoxAction =
        if (changed == BoxAction.POLITE || !hasStyle) BoxAction.POLITE else BoxAction.MINE
}
