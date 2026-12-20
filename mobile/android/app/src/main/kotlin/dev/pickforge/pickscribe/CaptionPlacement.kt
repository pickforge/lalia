package dev.pickforge.pickscribe

import dev.pickforge.pickscribe.BubblePlacement.Area

/** Screen pixels, in the bubble window's coordinate space. */
internal class CaptionPlacement(
    private val area: Area,
    private val bubble: Area,
    minWidth: Int,
) {
    // The bubble frame already includes the glow and the caption has its own inset.
    private val left = bubble.left - area.left
    private val right = area.right - bubble.right
    val stacked = maxOf(left, right) < minWidth
    val onLeft = !stacked && left > right

    fun limit(maxWidth: Int): Int {
        val room = if (stacked) area.right - area.left else maxOf(left, right)
        return room.coerceIn(1, maxWidth)
    }

    fun position(width: Int, height: Int): Pair<Int, Int> {
        val x = when {
            stacked -> (bubble.left + bubble.right - width) / 2
            onLeft -> bubble.left - width
            else -> bubble.right
        }
        val y = when {
            !stacked -> bubble.top + (bubble.bottom - bubble.top) * 45 / 100 - height / 2
            bubble.top - area.top >= height -> bubble.top - height
            else -> bubble.bottom
        }
        return x.coerceIn(area.left, maxOf(area.left, area.right - width)) to
            y.coerceIn(area.top, maxOf(area.top, area.bottom - height))
    }
}

// Keep whole trailing words. For one oversized word, let TextView ellipsize the start.
internal fun captionTail(text: String, fits: Int): String {
    if (fits >= text.length) return text
    val start = text.indexOf(' ', text.length - fits - 1)
    return if (start < 0) text.substringAfterLast(' ') else "…" + text.substring(start + 1)
}
