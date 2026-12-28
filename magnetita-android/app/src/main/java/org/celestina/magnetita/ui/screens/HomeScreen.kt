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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.celestina.magnetita.R
import org.celestina.magnetita.link.MediaState
import org.celestina.magnetita.ui.components.ButtonKind
import org.celestina.magnetita.ui.components.Chevron
import org.celestina.magnetita.ui.components.CollapsingPage
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.HeroCard
import org.celestina.magnetita.ui.components.ItemCard
import org.celestina.magnetita.ui.components.PillButton
import org.celestina.magnetita.ui.components.SectionTitle
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.RoundButton
import org.celestina.magnetita.ui.components.WideButton
import org.celestina.magnetita.ui.home.HomeState
import org.celestina.magnetita.ui.home.PcStatus
import org.celestina.magnetita.ui.home.Permission
import org.celestina.magnetita.ui.home.figure
import org.celestina.magnetita.ui.home.pillsSideBySide

/** The home of a paired phone: the PC's hero with its two sends, then what needs attention. */
@Composable
fun HomeScreen(
    state: HomeState.Paired,
    battery: Int,
    filesShared: Int,
    ringing: Boolean,
    media: MediaState?,
    onSendFile: () -> Unit,
    onSendClipboard: () -> Unit,
    onStopRinging: () -> Unit,
    onMedia: (button: Int) -> Unit,
    onPermissions: () -> Unit,
) {
    CollapsingPage(subtitle = stringResource(R.string.tab_home)) {
        SectionTitle(stringResource(R.string.section_pc_title), stringResource(R.string.label_pairing))
        PcHero(state, battery, filesShared, onSendFile, onSendClipboard)
        if (ringing) {
            Group {
                Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    Text(stringResource(R.string.ringing_title), style = MaterialTheme.typography.titleMedium)
                    WideButton(stringResource(R.string.action_stop_ringing), kind = ButtonKind.Danger, onClick = onStopRinging)
                }
            }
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
    }
}

/** The name each grant has wherever it is listed. */
fun Permission.label(): Int = when (this) {
    Permission.Notifications -> R.string.label_notifications
    Permission.Phone -> R.string.label_phone_access
    Permission.ScreenControl -> R.string.label_mirror_input
    Permission.Files -> R.string.label_storage
}

/** The PC's name, its state as the figure, the phone's battery and shared files, and the two sends. */
@Composable
private fun PcHero(state: HomeState.Paired, battery: Int, filesShared: Int, onSendFile: () -> Unit, onSendClipboard: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    HeroCard {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Icon(painterResource(R.drawable.ic_monitor), contentDescription = null, tint = colors.primary, modifier = Modifier.size(24.dp))
            Text(state.pc, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(
            stringResource(state.status.figure()),
            style = MaterialTheme.typography.displaySmall,
            color = colors.onSurface,
            maxLines = 2,
            modifier = Modifier.padding(top = 16.dp, bottom = 16.dp),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Fig(
                stringResource(R.string.label_phone_battery),
                stringResource(R.string.percent, battery),
                if (state.canSend) colors.tertiary else colors.onSurface,
                Modifier.weight(1f),
            )
            Fig(stringResource(R.string.label_files_short), stringResource(filesShared), colors.onSurface, Modifier.weight(1f), end = true)
        }
        HorizontalDivider(Modifier.padding(vertical = 16.dp), color = colors.outlineVariant)
        // Side by side only while each pill has room for its words; a narrow phone or a big font stacks them.
        val sideBySide = LocalConfiguration.current.let { pillsSideBySide(it.screenWidthDp, it.fontScale) }
        if (sideBySide) {
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton(stringResource(R.string.action_send_file), R.drawable.ic_share_2, state.canSend, Modifier.weight(1f).fillMaxHeight(), onSendFile)
                PillButton(stringResource(R.string.action_send_clipboard), R.drawable.ic_clipboard_paste, state.canSend, Modifier.weight(1f).fillMaxHeight(), onSendClipboard)
            }
        } else {
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton(stringResource(R.string.action_send_file), R.drawable.ic_share_2, state.canSend, Modifier.fillMaxWidth(), onSendFile)
                PillButton(stringResource(R.string.action_send_clipboard), R.drawable.ic_clipboard_paste, state.canSend, Modifier.fillMaxWidth(), onSendClipboard)
            }
        }
    }
}

/** A small grey label over a bold value. */
@Composable
private fun Fig(label: String, value: String, ink: Color, modifier: Modifier, end: Boolean = false) {
    Column(modifier, horizontalAlignment = if (end) Alignment.End else Alignment.Start) {
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.titleLarge, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** What plays on the PC, with play/pause (button 2) and next (button 3). The names take one line each. */
@Composable
private fun PlayerCard(media: MediaState, onMedia: (button: Int) -> Unit) {
    Group {
        Box(Modifier.padding(8.dp)) {
            ItemCard {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                        Box(
                            Modifier.size(52.dp).background(MaterialTheme.colorScheme.surfaceVariant, MaterialTheme.shapes.extraSmall),
                            contentAlignment = Alignment.Center,
                        ) { Icon(painterResource(R.drawable.ic_music), contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(22.dp)) }
                        Column(Modifier.weight(1f)) {
                            Text(media.title.ifBlank { media.player }, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                listOf(media.artist, media.album).filter { it.isNotBlank() }.joinToString(" · ").ifBlank { media.player },
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        PillButton(
                            stringResource(if (media.playing) R.string.action_pause else R.string.action_play),
                            if (media.playing) R.drawable.ic_media_pause_fill else R.drawable.ic_media_play_fill,
                            enabled = true,
                            modifier = Modifier.weight(1f),
                        ) { onMedia(2) }
                        RoundButton(R.drawable.ic_media_skip_forward_fill, stringResource(R.string.action_next), enabled = media.canNext) { onMedia(3) }
                    }
                }
            }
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
