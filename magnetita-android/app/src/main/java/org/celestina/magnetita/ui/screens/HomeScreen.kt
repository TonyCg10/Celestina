// Principal: the paired PC, send a file or the clipboard, its player; and the unpaired page.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.celestina.magnetita.R
import org.celestina.magnetita.link.MediaState
import org.celestina.magnetita.ui.components.ActionTile
import org.celestina.magnetita.ui.components.ButtonKind
import org.celestina.magnetita.ui.components.Chevron
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.HEADER_MAX
import org.celestina.magnetita.ui.components.Header
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.PILL_CLEARANCE
import org.celestina.magnetita.ui.components.RoundButton
import org.celestina.magnetita.ui.components.WideButton
import org.celestina.magnetita.ui.components.headerProgress
import org.celestina.magnetita.ui.home.HomeState
import org.celestina.magnetita.ui.home.PcStatus
import org.celestina.magnetita.ui.home.Permission

/** The home of a paired phone under the collapsing header. */
@Composable
fun HomeScreen(
    state: HomeState.Paired,
    battery: Int,
    ringing: Boolean,
    media: MediaState?,
    onSendFile: () -> Unit,
    onSendClipboard: () -> Unit,
    onStopRinging: () -> Unit,
    onMedia: (button: Int) -> Unit,
    onPermissions: () -> Unit,
) {
    val scroll = rememberScrollState()
    val density = LocalDensity.current
    val progress by remember { derivedStateOf { headerProgress(scroll.value.toFloat(), density) } }
    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Spacer(Modifier.height(HEADER_MAX - 12.dp))
            PcCard(state, battery)
            if (ringing) {
                Group {
                    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        Text(stringResource(R.string.ringing_title), style = MaterialTheme.typography.titleMedium)
                        WideButton(stringResource(R.string.action_stop_ringing), kind = ButtonKind.Danger, onClick = onStopRinging)
                    }
                }
            }
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(IntrinsicSize.Max),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                ActionTile(R.drawable.ic_share_2, stringResource(R.string.action_send_file), state.canSend, Modifier.weight(1f).fillMaxHeight(), onSendFile)
                ActionTile(R.drawable.ic_clipboard_paste, stringResource(R.string.action_send_clipboard), state.canSend, Modifier.weight(1f).fillMaxHeight(), onSendClipboard)
            }
            if (state.showNetworkHint) {
                Group {
                    IconRow(R.drawable.ic_wifi, stringResource(R.string.hint_same_network_title), stringResource(R.string.hint_same_network), last = true)
                }
            }
            // A player left over from a dropped session says nothing true.
            if (media != null && state.canSend) PlayerCard(media, onMedia)
            state.missing?.let { missing ->
                Group {
                    IconRow(
                        R.drawable.ic_circle_alert,
                        stringResource(R.string.permission_missing),
                        stringResource(R.string.permission_missing_detail, stringResource(missing.label())),
                        onClick = onPermissions,
                        last = true,
                    ) { Chevron() }
                }
            }
            Spacer(Modifier.navigationBarsPadding().height(PILL_CLEARANCE))
        }
        Header(progress = progress, title = stringResource(R.string.title_home), subtitle = state.pc)
    }
}

/** The name each grant has wherever it is listed. */
fun Permission.label(): Int = when (this) {
    Permission.Notifications -> R.string.label_notifications
    Permission.Phone -> R.string.label_phone_access
    Permission.ScreenControl -> R.string.label_mirror_input
    Permission.Files -> R.string.label_storage
}

@Composable
private fun PcCard(state: HomeState.Paired, battery: Int) {
    val connected = state.status == PcStatus.Connected
    val detail = when (state.status) {
        PcStatus.Searching -> stringResource(R.string.state_searching_pc)
        PcStatus.Connecting -> stringResource(R.string.state_connecting)
        PcStatus.Waiting -> stringResource(R.string.state_waiting)
        PcStatus.Connected -> stringResource(R.string.state_connected_battery, battery)
    }
    Group {
        IconRow(
            R.drawable.ic_monitor,
            state.pc,
            detail,
            last = true,
            tint = if (connected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            trailing = if (connected) {
                { Icon(painterResource(R.drawable.ic_check), contentDescription = null, tint = MaterialTheme.colorScheme.tertiary, modifier = Modifier.size(20.dp)) }
            } else {
                null
            },
        )
    }
}

/** What plays on the PC, with play/pause (button 2) and next (button 3). */
@Composable
private fun PlayerCard(media: MediaState, onMedia: (button: Int) -> Unit) {
    Group {
        Row(
            Modifier.padding(horizontal = 18.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                Modifier.size(52.dp).background(MaterialTheme.colorScheme.surfaceVariant, MaterialTheme.shapes.extraSmall),
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_music), contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(22.dp)) }
            Column(Modifier.weight(1f).padding(start = 6.dp)) {
                Text(media.title.ifBlank { media.player }, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    listOf(media.artist, media.album).filter { it.isNotBlank() }.joinToString(" · ").ifBlank { media.player },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            RoundButton(
                if (media.playing) R.drawable.ic_media_pause_fill else R.drawable.ic_media_play_fill,
                stringResource(if (media.playing) R.string.action_pause else R.string.action_play),
                primary = true,
                size = 48.dp,
            ) { onMedia(2) }
            RoundButton(R.drawable.ic_media_skip_forward_fill, stringResource(R.string.action_next), enabled = media.canNext) { onMedia(3) }
        }
    }
}

/** Without a pin there is one thing to do: scan the PC's code. */
@Composable
fun UnpairedScreen(coreFailed: Boolean, connecting: Boolean, onScan: () -> Unit) {
    Column(Modifier.fillMaxSize().navigationBarsPadding()) {
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 40.dp, end = 40.dp, top = 180.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(R.drawable.ic_qr_code), contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(96.dp))
            Text(
                stringResource(R.string.unpaired_title),
                style = MaterialTheme.typography.displayMedium.copy(fontSize = 28.sp, letterSpacing = (-0.8).sp),
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(top = 8.dp),
            )
            Text(
                stringResource(if (coreFailed) R.string.error_core else R.string.unpaired_hint),
                style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.Normal),
                color = if (coreFailed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        WideButton(
            stringResource(if (connecting) R.string.state_connecting else R.string.action_scan),
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 24.dp),
            icon = R.drawable.ic_camera,
            enabled = !coreFailed && !connecting,
            onClick = onScan,
        )
    }
}
