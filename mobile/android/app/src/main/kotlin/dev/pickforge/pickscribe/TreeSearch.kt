package dev.pickforge.pickscribe

/** Searches a tree level by level, and looks at no more than [limit] nodes. */
internal fun <T : Any> findInTree(root: T, limit: Int, children: (T) -> Sequence<T?>, matches: (T) -> Boolean): T? {
    val queue = ArrayDeque(listOf(root))
    var seen = 0
    while (queue.isNotEmpty() && seen++ < limit) {
        val node = queue.removeFirst()
        if (matches(node)) return node
        children(node).forEach { if (it != null) queue.add(it) }
    }
    return null
}
