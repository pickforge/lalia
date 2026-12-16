package dev.pickforge.pickscribe

import dev.pickforge.pickscribe.BubblePlacement.Area

/** Screen pixels, in the bubble window's coordinate space. */
internal class CaptionPlacement(
    private val area: Area,
    private val bubble: Area,
    private val keyboardTop: Int?,
    private val gap: Int,
) {
    private val left = bubble.left - gap - area.left
    private val right = area.right - bubble.right - gap
    private val room = if (keyboardTop != null) area.right - area.left else maxOf(left, right)

    fun limit(maxWidth: Int) = room.coerceIn(1, maxWidth)

    fun position(width: Int, height: Int): Pair<Int, Int> {
        val x = when {
            keyboardTop != null -> (area.left + area.right - width) / 2
            left > right -> bubble.left - gap - width
            else -> bubble.right + gap
        }
        val y = if (keyboardTop != null) keyboardTop - gap - height
            else (bubble.top + bubble.bottom - height) / 2
        return x.coerceIn(area.left, maxOf(area.left, area.right - width)) to
            y.coerceIn(area.top, maxOf(area.top, area.bottom - height))
    }
}

internal fun captionStart(current: Int, target: Int, limit: Int, reduced: Boolean): Int =
    if (reduced || current <= 0) target else minOf(current, limit)

// Keep whole trailing words. For one oversized word, let TextView ellipsize the start.
internal fun captionTail(text: String, fits: Int): String {
    if (fits >= text.length) return text
    val start = text.indexOf(' ', text.length - fits - 1)
    return if (start < 0) text.substringAfterLast(' ') else "…" + text.substring(start + 1)
}
