package org.celestina.magnetita

import org.celestina.magnetita.ui.theme.CanvasDark
import org.celestina.magnetita.ui.theme.SamsungBlueDark
import org.celestina.magnetita.ui.theme.HeroDark
import org.celestina.magnetita.ui.theme.ItemDark
import org.celestina.magnetita.ui.theme.PillDark
import org.junit.Assert.assertEquals
import org.junit.Test

/** The tokens are the ones DESIGN.md names; a drift here is a design change. */
class ThemeTest {
    @Test
    fun theCanvasIsPureBlack() {
        assertEquals(0xFF000000L, argb(CanvasDark))
    }

    @Test
    fun theAccentIsSamsungBlue() {
        assertEquals(0xFF4D9FFFL, argb(SamsungBlueDark))
    }

    @Test
    fun theme_follows_milahub() {
        assertEquals(0xFF07080AL, argb(HeroDark))
        assertEquals(0xFF10141AL, argb(ItemDark))
        assertEquals(0xFF232323L, argb(PillDark))
        assertEquals(0xFF4D9FFFL, argb(SamsungBlueDark))
    }

    /** The colour's ARGB word: Compose keeps it in the top 32 bits of `value`. */
    private fun argb(color: androidx.compose.ui.graphics.Color): Long = (color.value shr 32).toLong()
}
