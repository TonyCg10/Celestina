package org.celestina.magnetita.phone

// The rule that decides whether an app's icon is sent to the desktop.

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AppIconsTest {
    @Test
    fun anIconTravelsOnlyForAnInstalledAppWhoseVersionTheDesktopLacks() {
        assertTrue(AppIcons.sends(0, 12))
        assertTrue(AppIcons.sends(11, 12))
        assertFalse(AppIcons.sends(12, 12))
        assertFalse(AppIcons.sends(0, null))
    }
}
