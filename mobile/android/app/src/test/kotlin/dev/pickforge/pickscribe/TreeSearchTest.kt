package dev.pickforge.pickscribe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TreeSearchTest {
    private class Node(val name: String, vararg val children: Node?, val focusedField: Boolean = false)

    private fun find(root: Node, limit: Int = 100) =
        findInTree(root, limit, { it.children.asSequence() }, { it.focusedField })?.name

    @Test
    fun aFocusedFieldInsideAnUnfocusedContainerIsFound() {
        val phone = Node("phone", focusedField = true)
        // A child can be gone by the time it is read.
        assertEquals("phone", find(Node("root", null, Node("name"), Node("row", Node("flag"), phone))))
    }

    @Test
    fun aContainerWithoutAFocusedFieldGivesNothing() {
        assertNull(find(Node("root", Node("button"), Node("row", Node("label")))))
    }

    @Test
    fun theSearchStopsAtItsLimit() {
        val root = Node("root", Node("a"), Node("b", Node("field", focusedField = true)))
        assertNull(find(root, limit = 3))
        assertEquals("field", find(root, limit = 4))
    }
}
