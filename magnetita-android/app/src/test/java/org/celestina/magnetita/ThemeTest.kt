package org.celestina.magnetita

import org.celestina.magnetita.ui.theme.CanvasDark
import org.celestina.magnetita.ui.theme.SamsungBlueDark
import org.celestina.magnetita.ui.theme.CardDark
import org.celestina.magnetita.ui.theme.InnerDark
import org.junit.Assert.assertEquals
import org.junit.Test

/** The tokens are the ones DESIGN.md names; a drift here is a design change. */
class ThemeTest {
    @Test
    fun theCanvasIsPureBlack() {
        assertEquals(0xFF000000L, argb(CanvasDark))
    }

    @Test
    fun cardsAndInnerContainersAreTintedNotGrey() {
        assertEquals(0xFF0F141CL, argb(CardDark))
        assertEquals(0xFF1A2230L, argb(InnerDark))
    }

    @Test
    fun theAccentIsSamsungBlue() {
        assertEquals(0xFF4D9FFFL, argb(SamsungBlueDark))
    }

    /** The colour's ARGB word: Compose keeps it in the top 32 bits of `value`. */
    private fun argb(color: androidx.compose.ui.graphics.Color): Long = (color.value shr 32).toLong()
}
