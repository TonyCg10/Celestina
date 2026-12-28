package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.link.PairOffer
import org.celestina.magnetita.link.PairRefusal
import org.celestina.magnetita.link.PairingState
import org.celestina.magnetita.ui.components.ButtonKind
import org.celestina.magnetita.ui.components.Fact
import org.celestina.magnetita.ui.components.SheetCard
import org.celestina.magnetita.ui.components.WideButton

/**
 * The consent in front of pairing: the desktop a link names (its id, its
 * certificate's fingerprint and the addresses the phone would dial) and
 * one press to pair or to cancel; or, for a refused link, why. Nothing
 * pairs from this screen but the confirm button.
 */
@Composable
fun PairConfirmScreen(state: PairingState, onPair: (PairOffer) -> Unit, onDismiss: () -> Unit) {
    // Drawn in the activity's own window, never a dialog: the window's focus
    // and the hidden overlays are what protect the confirm button.
    Box(
        modifier = Modifier.fillMaxSize().background(MaterialTheme.colorScheme.scrim.copy(alpha = 0.45f)).navigationBarsPadding().statusBarsPadding(),
        contentAlignment = Alignment.BottomCenter,
    ) {
        when (state) {
            is PairingState.Confirming -> {
                val offer = state.offer
                // Taps in the first moments are ignored, counted from the offer and
                // from every return of the window's focus: a tap meant for what was
                // on screen before, or for a window laid over this one, must not pair.
                val focused = LocalWindowInfo.current.isWindowFocused
                var armed by remember(offer, focused) { mutableStateOf(false) }
                LaunchedEffect(offer, focused) {
                    if (focused) {
                        kotlinx.coroutines.delay(ARM_MS)
                        armed = true
                    }
                }
                SheetCard(stringResource(R.string.pair_question)) {
                    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Text(
                            stringResource(R.string.pair_confirm_hint),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 20.dp),
                        )
                        Column {
                            Fact(stringResource(R.string.label_desktop), offer.deviceId)
                            Fact(stringResource(R.string.label_fingerprint), offer.fingerprint)
                            Fact(stringResource(R.string.label_address), offer.addresses.joinToString(", "), last = true)
                        }
                        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            WideButton(stringResource(R.string.action_cancel), Modifier.weight(1f), ButtonKind.Quiet, onClick = onDismiss)
                            WideButton(stringResource(R.string.action_pair), Modifier.weight(1f), enabled = armed) { onPair(offer) }
                        }
                    }
                }
            }
            is PairingState.Refused -> SheetCard(stringResource(R.string.title_scan)) {
                Text(
                    stringResource(
                        when (state.reason) {
                            PairRefusal.NotMagnetita -> R.string.scan_not_magnetita
                            PairRefusal.Malformed -> R.string.pair_refused_malformed
                            PairRefusal.NoAddress -> R.string.pair_refused_no_address
                            PairRefusal.NotLan -> R.string.pair_refused_not_lan
                            PairRefusal.ThisPhone -> R.string.pair_refused_this_phone
                            PairRefusal.Conflict -> R.string.pair_refused_conflict
                            PairRefusal.Expired -> R.string.pair_refused_expired
                            PairRefusal.LocalUnknown -> R.string.pair_refused_local_unknown
                        },
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                WideButton(stringResource(R.string.action_back), Modifier.padding(horizontal = 20.dp), ButtonKind.Quiet, onClick = onDismiss)
            }
            PairingState.Idle -> {}
        }
    }
}

/** How long the confirm button stays disabled after an offer appears. */
private const val ARM_MS = 500L
