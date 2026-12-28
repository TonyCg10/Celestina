// What the home shows, decided from the link, the pin and the grants. Pure.
package org.celestina.magnetita.ui.home

import org.celestina.magnetita.R
import org.celestina.magnetita.link.LinkState

/** The grants the phone may be missing, in the order the home reports them. */
enum class Permission { Notifications, Phone, ScreenControl, Files }

/** Where the link to the paired PC stands. */
enum class PcStatus { Searching, Connecting, Waiting, Connected }

/** The word the hero shows as its figure for each state of the link. */
fun PcStatus.figure(): Int = when (this) {
    PcStatus.Searching -> R.string.figure_searching
    PcStatus.Connecting -> R.string.figure_connecting
    PcStatus.Waiting -> R.string.figure_waiting
    PcStatus.Connected -> R.string.figure_connected
}

/** The hero's two sends sit side by side only while each pill has room for its words (about 150 dp at the normal font). */
fun pillsSideBySide(screenWidthDp: Int, fontScale: Float): Boolean = (screenWidthDp - 80) / fontScale >= 300f

sealed interface HomeState {
    /** No desktop yet; `connecting` while a confirmed pairing is being tried. */
    data class Unpaired(val connecting: Boolean) : HomeState

    data class Paired(val pc: String, val status: PcStatus, val missing: Permission?) : HomeState {
        val canSend: Boolean get() = status == PcStatus.Connected

        /** Not found yet: the loop browses briefly and waits long, and the hint covers both. */
        val showNetworkHint: Boolean get() = status == PcStatus.Searching || status == PcStatus.Waiting
    }
}

/** A live session counts as paired even before the pin list has been read again. */
fun homeState(link: LinkState, pinnedName: String?, granted: Set<Permission>): HomeState {
    val pc = (link as? LinkState.Connected)?.desktopName ?: pinnedName
        ?: return HomeState.Unpaired(connecting = link is LinkState.Connecting)
    val status = when (link) {
        LinkState.NeedsPairing, LinkState.Searching -> PcStatus.Searching
        is LinkState.Connecting -> PcStatus.Connecting
        is LinkState.Waiting -> PcStatus.Waiting
        is LinkState.Connected -> PcStatus.Connected
    }
    return HomeState.Paired(pc, status, Permission.entries.firstOrNull { it !in granted })
}

/** The pin the pages mean: the live session's, else the first one kept. */
fun currentPinId(pins: List<String>, link: LinkState): String? =
    (link as? LinkState.Connected)?.desktopId?.takeIf { it in pins } ?: pins.firstOrNull()
