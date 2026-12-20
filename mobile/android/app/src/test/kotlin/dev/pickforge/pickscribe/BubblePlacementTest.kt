package dev.pickforge.pickscribe

import dev.pickforge.pickscribe.BubblePlacement.Area
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BubblePlacementTest {
    private val size = 100

    // A 1000 x 2000 screen with a 10 pixel margin.
    private val phone = Area(left = 10, top = 10, right = 990, bottom = 1990)

    private fun dropped(x: Int, y: Int, area: Area = phone) = BubblePlacement.nearest(x, y, size, area)

    @Test
    fun aDropGoesToTheSideItsCenterIsOn() {
        assertFalse(dropped(x = 449, y = 500).right)
        assertTrue(dropped(x = 450, y = 500).right)
        assertFalse(dropped(x = -80, y = 500).right)
        assertTrue(dropped(x = 2000, y = 500).right)
    }

    @Test
    fun theBubbleRestsAgainstItsEdgeOfTheArea() {
        assertEquals(10, BubblePlacement(right = false, fraction = 0f).x(size, phone))
        assertEquals(890, BubblePlacement(right = true, fraction = 0f).x(size, phone))
    }

    @Test
    fun theHeightStaysInsideTheArea() {
        assertEquals(10, dropped(x = 0, y = -300).y(size, phone))
        assertEquals(1890, dropped(x = 0, y = 5000).y(size, phone))
        assertEquals(950, dropped(x = 0, y = 950).y(size, phone))
        assertEquals(951, dropped(x = 0, y = 951).y(size, phone))
    }

    @Test
    fun theSideAndRelativeHeightSurviveAnotherScreen() {
        val placement = dropped(x = 900, y = 950)
        // Unfolded: wider and a little shorter.
        val unfolded = Area(left = 10, top = 10, right = 1990, bottom = 1810)
        assertEquals(1890, placement.x(size, unfolded))
        assertEquals(860, placement.y(size, unfolded))
    }

    @Test
    fun barsAndACutoutMoveTheRestingSpots() {
        // Landscape with a status bar on top, a cutout on the left, and buttons on the right.
        val landscape = Area(left = 90, top = 60, right = 1850, bottom = 990)
        assertEquals(90, BubblePlacement(right = false, fraction = 0f).x(size, landscape))
        assertEquals(1750, BubblePlacement(right = true, fraction = 0f).x(size, landscape))
        assertEquals(60, dropped(x = 0, y = 0, area = landscape).y(size, landscape))
        assertEquals(890, dropped(x = 0, y = 5000, area = landscape).y(size, landscape))
        assertFalse(dropped(x = 919, y = 0, area = landscape).right)
        assertTrue(dropped(x = 920, y = 0, area = landscape).right)
    }

    @Test
    fun anAreaSmallerThanTheBubbleKeepsItAtTheTopLeft() {
        val tiny = Area(left = 10, top = 10, right = 70, bottom = 80)
        val placement = dropped(x = 0, y = 40, area = tiny)
        assertEquals(0f, placement.fraction)
        assertEquals(10, placement.y(size, tiny))
        assertEquals(10, BubblePlacement(right = true, fraction = 1f).x(size, tiny))
    }

    @Test
    fun captionStaysLevelWithTheFaceAndFollowsTheWiderSide() {
        val left = CaptionPlacement(phone, Area(10, 500, 110, 600), 128)
        val right = CaptionPlacement(phone, Area(890, 500, 990, 600), 128)
        assertEquals(110 to 525, left.position(200, 40))
        assertEquals(690 to 525, right.position(200, 40))
        assertEquals(280, left.limit(280))
        assertEquals(450, CaptionPlacement(phone, Area(460, 0, 560, 100), 128).limit(500))
        assertEquals(790 to 10, CaptionPlacement(phone, Area(990, -30, 1090, 70), 128).position(200, 40))
    }

    @Test
    fun captionStacksNextToTheBubbleInNarrowWindows() {
        val narrow = Area(10, 20, 290, 600)
        val top = CaptionPlacement(narrow, Area(80, 20, 180, 120), 128)
        val bottom = CaptionPlacement(narrow, Area(100, 500, 200, 600), 128)
        assertEquals(280, top.limit(320))
        assertEquals(10 to 120, top.position(280, 60))
        assertEquals(50 to 440, bottom.position(200, 60))
    }

    @Test
    fun reconcileCorrectionsAndSlidingWindows() {
        assertEquals("…last words", captionTail("first last words", 12))
        assertEquals("oversized", captionTail("an oversized", 4))
        assertEquals(11, commonPrefixLength("Hello world", "Hello world again"))
        assertEquals(6, commonPrefixLength("Hello world", "Hello there"))
        val prev = "primeira parte longa do ditado que vai deslizando suavemente pela esquerda"
        val next = "longa do ditado que vai deslizando suavemente pela esquerda e continua agora"
        val patch = reconcileStream(prev, next)
        assertEquals(15, patch.droppedChars)
        assertEquals(prev.length - 15, patch.keptPrefix)
        val revised = "longa do ditado que vai deslizando suave pela esquerda e continua agora"
        val revPatch = reconcileStream(prev, revised)
        assertEquals(15, revPatch.droppedChars)
        assertEquals("longa do ditado que vai deslizando suave".length, revPatch.keptPrefix)
        val repPrev = "a gente termina a primeira parte e a gente vai deslizando suavemente pela esquerda"
        val repNext = "a gente vai deslizando suave pela esquerda e continua agora"
        val repPatch = reconcileStream(repPrev, repNext)
        assertEquals(35, repPatch.droppedChars)
        assertEquals(28, repPatch.keptPrefix)
        val cutPrev = "Olha, quando eu começo a falar, ele apareceu aqui bonitinho, né? Aí ele vai aparecer os textos aqui, que vão começar a ser detectados"
        val cutNext = "Aí! Aí ele vai aparecer os textos aqui, que vão começar a ser detectados agora"
        val cutPatch = reconcileStream(cutPrev, cutNext)
        assertTrue(cutPatch.matched)
        assertTrue(cutPatch.droppedChars > 50)
        assertTrue(cutPatch.keptPrefix > 50)
    }
}
