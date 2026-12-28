// The page's backdrop under open sheets: visible fraction, the deepest sheet wins, a leaving sheet gives the page back.
package org.celestina.magnetita.ui.components

import org.junit.Assert.assertEquals
import org.junit.Test

class SheetBackdropTest {
    @Test
    fun visibleFractionIsClampedAndFollowsTheTopEdge() {
        assertEquals(1f, visibleFraction(top = 400f, height = 600f, windowHeight = 1000f), 0.001f)
        assertEquals(0.5f, visibleFraction(top = 700f, height = 600f, windowHeight = 1000f), 0.001f)
        assertEquals(0f, visibleFraction(top = 1200f, height = 600f, windowHeight = 1000f), 0.001f)
        assertEquals(0f, visibleFraction(top = 0f, height = 0f, windowHeight = 1000f), 0.001f)
    }

    @Test
    fun theMostVisibleSheetSetsTheAmountAndLeavingReturnsThePage() {
        val backdrop = SheetBackdrop()
        val a = Any()
        val b = Any()
        backdrop.update(a, 0.3f)
        backdrop.update(b, 0.8f)
        assertEquals(0.8f, backdrop.amount, 0.001f)
        backdrop.remove(b)
        assertEquals(0.3f, backdrop.amount, 0.001f)
        backdrop.remove(a)
        assertEquals(0f, backdrop.amount, 0.001f)
    }
}
