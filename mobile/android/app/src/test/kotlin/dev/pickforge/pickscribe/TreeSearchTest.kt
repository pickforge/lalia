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
    fun aFieldOutsideTheStaleContainerUsesOnlyTheRemainingBudget() {
        val stale = Node("selector", null)
        val notes = Node("notes", focusedField = true)
        val window = Node("window", stale, notes)
        fun search(limit: Int) = findInTree(
            stale, limit, { it.children.asSequence() }, { it.focusedField }, { window },
        )

        assertNull(search(4))
        assertEquals(notes, search(5))
    }

    @Test
    fun theSearchStopsAtItsLimit() {
        val root = Node("root", Node("a"), Node("b", Node("field", focusedField = true)))
        assertNull(find(root, limit = 3))
        assertEquals("field", find(root, limit = 4))
    }

    @Test
    fun aWideContainerIsReadOnlyUpToTheLimit() {
        // Reading a child is a call to the other app, even when the child is already gone.
        val root = Node("root", *Array(300) { i -> if (i % 2 == 0) Node("child") else null })
        var reads = 0
        findInTree(root, 100, { node -> node.children.asSequence().onEach { reads++ } }, { it.focusedField })
        assertEquals(99, reads)
    }
}
