package dev.pickforge.pickscribe

/**
 * Searches a tree level by level, and reads no more than [limit] nodes, counting the root and
 * children that are gone. [children] must be lazy, so that a wide node is not read in full.
 */
internal fun <T : Any> findInTree(root: T, limit: Int, children: (T) -> Sequence<T?>, matches: (T) -> Boolean): T? {
    val queue = ArrayDeque(listOf(root))
    var read = 1
    while (queue.isNotEmpty()) {
        val node = queue.removeFirst()
        if (matches(node)) return node
        children(node).take(limit - read).forEach {
            read++
            if (it != null) queue.add(it)
        }
    }
    return null
}
