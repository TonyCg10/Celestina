// Ajustes: what the PC may use (the grants), the person's switches and the paired PC.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.components.Chevron
import org.celestina.magnetita.ui.components.Chip
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.PILL_CLEARANCE
import org.celestina.magnetita.ui.components.PageTitle
import org.celestina.magnetita.ui.components.Sheet
import org.celestina.magnetita.ui.home.Permission

/**
 * `onGrant` opens what grants one permission (for files, the whole phone);
 * `onFolder` picks the one folder to share instead.
 */
@Composable
fun SettingsScreen(
    granted: Set<Permission>,
    wholePhone: Boolean,
    pc: String?,
    mediaNotifications: Boolean,
    onMediaNotifications: (Boolean) -> Unit,
    onGrant: (Permission) -> Unit,
    onFolder: () -> Unit,
    onTech: () -> Unit,
) {
    var files by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        PageTitle(stringResource(R.string.tab_settings))
        SectionLabel(R.string.section_permissions)
        Group {
            PermissionRow(R.drawable.ic_bell, Permission.Notifications, granted, onGrant)
            PermissionRow(R.drawable.ic_phone, Permission.Phone, granted, onGrant)
            PermissionRow(R.drawable.ic_mouse, Permission.ScreenControl, granted, onGrant, stringResource(R.string.detail_mirror_input))
            val shared = stringResource(
                when {
                    wholePhone -> R.string.files_whole
                    Permission.Files in granted -> R.string.files_folder
                    else -> R.string.files_none
                },
            )
            IconRow(R.drawable.ic_folder, stringResource(R.string.label_storage), shared, onClick = { files = true }, last = true) {
                if (Permission.Files in granted) {
                    Chevron()
                } else {
                    Chip(stringResource(R.string.action_allow), stringResource(R.string.action_allow_named, stringResource(R.string.label_storage))) { files = true }
                }
            }
        }
        SectionLabel(R.string.section_options)
        Group {
            IconRow(
                R.drawable.ic_music,
                stringResource(R.string.label_media_notifications),
                stringResource(R.string.detail_media_notifications),
                onClick = { onMediaNotifications(!mediaNotifications) },
                last = true,
                checked = mediaNotifications,
            ) { Switch(checked = mediaNotifications, onCheckedChange = null) }
        }
        SectionLabel(R.string.section_pc)
        if (pc != null) {
            Group { IconRow(R.drawable.ic_monitor, pc, stringResource(R.string.label_pairing), last = true) }
        }
        Group {
            IconRow(R.drawable.ic_info, stringResource(R.string.title_tech), stringResource(R.string.detail_tech), onClick = onTech, last = true) { Chevron() }
        }
        Spacer(Modifier.navigationBarsPadding().height(PILL_CLEARANCE))
    }
    if (files) {
        Sheet(stringResource(R.string.label_storage), onDismiss = { files = false }) {
            Column {
                IconRow(R.drawable.ic_phone, stringResource(R.string.files_whole), if (wholePhone) stringResource(R.string.chip_on) else null, onClick = {
                    files = false
                    onGrant(Permission.Files)
                })
                // The whole phone wins over a folder, so a folder needs that access withdrawn first.
                IconRow(
                    R.drawable.ic_folder,
                    stringResource(R.string.files_folder),
                    if (wholePhone) stringResource(R.string.files_folder_blocked) else null,
                    onClick = {
                        files = false
                        if (wholePhone) onGrant(Permission.Files) else onFolder()
                    },
                    last = true,
                )
            }
        }
    }
}

@Composable
private fun SectionLabel(text: Int) {
    Text(
        stringResource(text),
        style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Bold),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 34.dp, end = 34.dp, top = 6.dp),
    )
}

@Composable
private fun PermissionRow(
    icon: Int,
    permission: Permission,
    granted: Set<Permission>,
    onGrant: (Permission) -> Unit,
    detail: String? = null,
) {
    IconRow(icon, stringResource(permission.label()), detail) {
        if (permission in granted) {
            Chip(stringResource(R.string.chip_on))
        } else {
            Chip(stringResource(R.string.action_allow), stringResource(R.string.action_allow_named, stringResource(permission.label()))) { onGrant(permission) }
        }
    }
}
