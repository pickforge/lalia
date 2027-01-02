package dev.pickforge.pickscribe

/**
 * Searches each tree level by level, and reads no more than [limit] nodes, counting both roots and
 * children that are gone. [children] must be lazy, so that a wide node is not read in full.
 */
internal fun <T : Any> findInTree(
    root: T,
    limit: Int,
    children: (T) -> Sequence<T?>,
    matches: (T) -> Boolean,
    fallbackRoot: () -> T? = { null },
): T? {
    var remaining = limit
    fun search(start: T): T? {
        val queue = ArrayDeque(listOf(start))
        remaining--
        while (queue.isNotEmpty()) {
            val node = queue.removeFirst()
            if (matches(node)) return node
            children(node).take(remaining).forEach {
                remaining--
                if (it != null) queue.add(it)
            }
        }
        return null
    }

    if (remaining <= 0) return null
    val match = search(root)
    if (match != null || remaining == 0) return match
    return fallbackRoot()?.let(::search)
}
