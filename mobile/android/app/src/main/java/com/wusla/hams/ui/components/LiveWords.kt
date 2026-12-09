package com.wusla.hams.ui.components

/**
 * The end of what is being said, for a space that fits only a few lines: the words
 * you just spoke must stay in view, so what is cut is the beginning ("…" marks it),
 * never the end. Cut at a word boundary.
 */
fun liveTail(text: String, max: Int = 90): String {
    val clean = text.trim()
    if (clean.length <= max) return clean
    val cut = clean.length - max
    // Move forward to the next space so no word is cut in half.
    val space = clean.indexOf(' ', cut)
    val start = if (space in cut until clean.length - 1) space + 1 else cut
    return "…" + clean.substring(start)
}
