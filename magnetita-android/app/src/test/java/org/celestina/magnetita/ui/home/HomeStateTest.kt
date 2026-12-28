// What the home shows for a link, a pin and the grants: the pure half of the home screen.
package org.celestina.magnetita.ui.home

import org.celestina.magnetita.R
import org.celestina.magnetita.link.LinkState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeStateTest {
    private val all = Permission.entries.toSet()

    private fun paired(link: LinkState, pinned: String? = "Sobremesa", granted: Set<Permission> = all) =
        homeState(link, pinned, granted) as HomeState.Paired

    @Test
    fun noPinIsUnpaired() {
        assertEquals(HomeState.Unpaired(connecting = false), homeState(LinkState.NeedsPairing, null, all))
        assertEquals(HomeState.Unpaired(connecting = false), homeState(LinkState.Searching, null, all))
    }

    @Test
    fun aPairingInFlightSaysSo() {
        assertEquals(HomeState.Unpaired(connecting = true), homeState(LinkState.Connecting("a"), null, all))
    }

    /** The loop alternates a short browse with a long wait; the hint must not blink with it. */
    @Test
    fun theNetworkHintStaysWhileTheDesktopIsNotFound() {
        assertTrue(paired(LinkState.Searching).showNetworkHint)
        assertTrue(paired(LinkState.Waiting("gone", 1000)).showNetworkHint)
        assertFalse(paired(LinkState.Connecting("a")).showNetworkHint)
        assertFalse(paired(LinkState.Connected("id", "Torre", "a")).showNetworkHint)
    }

    @Test
    fun forgettingNamesTheDesktopOfTheLiveSession() {
        val pins = listOf("a", "b")
        assertEquals("b", currentPinId(pins, LinkState.Connected("b", "Torre", "x")))
        assertEquals("a", currentPinId(pins, LinkState.Searching))
        assertNull(currentPinId(emptyList(), LinkState.Searching))
    }

    @Test
    fun connectedCanSend() {
        // The session names the desktop even before the pin list is read again.
        val state = paired(LinkState.Connected("id", "Torre", "192.168.1.20:4747"), pinned = null)
        assertEquals("Torre", state.pc)
        assertEquals(PcStatus.Connected, state.status)
        assertTrue(state.canSend)
    }

    @Test
    fun searchingKeepsThePinnedNameAndCannotSend() {
        val state = paired(LinkState.Searching)
        assertEquals("Sobremesa", state.pc)
        assertEquals(PcStatus.Searching, state.status)
        assertFalse(state.canSend)
    }

    @Test
    fun aDroppedOrStartingLinkCannotSend() {
        assertEquals(PcStatus.Connecting, paired(LinkState.Connecting("a")).status)
        assertEquals(PcStatus.Waiting, paired(LinkState.Waiting("gone", 1000)).status)
        assertEquals(PcStatus.Searching, paired(LinkState.NeedsPairing).status)
        assertFalse(paired(LinkState.Waiting("gone", 1000)).canSend)
        assertFalse(paired(LinkState.Connecting("a")).canSend)
    }

    @Test
    fun firstMissingPermissionFollowsDeclarationOrder() {
        assertEquals(Permission.Notifications, paired(LinkState.Searching, granted = setOf(Permission.Phone)).missing)
        assertEquals(Permission.Phone, paired(LinkState.Searching, granted = setOf(Permission.Notifications)).missing)
    }

    @Test
    fun allGrantedHasNoWarning() {
        assertNull(paired(LinkState.Searching).missing)
    }

    @Test
    fun status_figure_names_each_state() {
        assertEquals(
            listOf(R.string.figure_searching, R.string.figure_connecting, R.string.figure_waiting, R.string.figure_connected),
            PcStatus.entries.map { it.figure() },
        )
    }

    @Test
    fun sendPillsStackOnANarrowPhoneOrABigFont() {
        assertTrue(pillsSideBySide(384, 1f))
        assertFalse(pillsSideBySide(360, 1f))
        assertFalse(pillsSideBySide(412, 1.3f))
    }
}
