package org.celestina.magnetita.core

import org.junit.Assert.assertEquals
import org.junit.Test

/** The device name the pairing shows: the user's setting, else the model. */
class CoreTest {
    @Test
    fun theSettingWinsThenTheModelThenAFixedName() {
        assertEquals("Mi móvil", Core.chooseDeviceName(" Mi móvil ", "SM-S901B"))
        assertEquals("SM-S901B", Core.chooseDeviceName(null, "SM-S901B"))
        assertEquals("SM-S901B", Core.chooseDeviceName("  ", "SM-S901B"))
        assertEquals("Android", Core.chooseDeviceName(null, ""))
    }
}
