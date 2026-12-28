// Datos técnicos: address, identifiers and fingerprints, and forgetting the PC.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.components.BarTitle
import org.celestina.magnetita.ui.components.ButtonKind
import org.celestina.magnetita.ui.components.Fact
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.Sheet
import org.celestina.magnetita.ui.components.WideButton
import uniffi.magnetita_mobile.Identity
import uniffi.magnetita_mobile.PinnedDesktop

/** `address` is the live session's, null without one. Forgetting asks first. */
@Composable
fun TechScreen(
    address: String?,
    pc: PinnedDesktop?,
    identity: Identity?,
    coreFailed: Boolean,
    onForget: (String) -> Unit,
    onBack: () -> Unit,
) {
    var asking by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        BarTitle(stringResource(R.string.title_tech), onBack = onBack)
        if (coreFailed) {
            Text(stringResource(R.string.error_core), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(horizontal = 32.dp))
        }
        Group {
            Fact(stringResource(R.string.label_pc_address), address ?: stringResource(R.string.no_session))
            Fact(stringResource(R.string.label_pc_fingerprint), pc?.fingerprint)
            Fact(stringResource(R.string.label_phone_id), identity?.deviceId)
            Fact(stringResource(R.string.label_phone_fingerprint), identity?.fingerprint, last = true)
        }
        if (pc != null) {
            Group {
                IconRow(
                    R.drawable.ic_unlink,
                    stringResource(R.string.action_forget),
                    onClick = { asking = true },
                    tint = MaterialTheme.colorScheme.error,
                    last = true,
                )
            }
        }
    }
    if (asking && pc != null) {
        Sheet(stringResource(R.string.forget_question), onDismiss = { asking = false }) {
            Text(pc.name, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(horizontal = 20.dp))
            Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                WideButton(stringResource(R.string.action_cancel), Modifier.weight(1f), ButtonKind.Quiet) { asking = false }
                WideButton(stringResource(R.string.action_forget_short), Modifier.weight(1f), ButtonKind.Danger) {
                    asking = false
                    onForget(pc.deviceId)
                }
            }
        }
    }
}
