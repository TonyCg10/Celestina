// Ajustes: what the PC may use (the grants), the person's switches and the paired PC.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Switch
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.components.Chevron
import org.celestina.magnetita.ui.components.Chip
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.CollapsingPage
import org.celestina.magnetita.ui.components.RoundButton
import org.celestina.magnetita.ui.components.Sheet
import org.celestina.magnetita.ui.components.SheetList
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
    CollapsingPage(
        subtitle = stringResource(R.string.tab_settings),
        action = { RoundButton(R.drawable.ic_info, stringResource(R.string.title_tech), size = 36.dp, onClick = onTech) },
    ) {
        Group(title = stringResource(R.string.section_permissions)) {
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
        Group(title = stringResource(R.string.section_options)) {
            IconRow(
                R.drawable.ic_music,
                stringResource(R.string.label_media_notifications),
                stringResource(R.string.detail_media_notifications),
                onClick = { onMediaNotifications(!mediaNotifications) },
                last = true,
                checked = mediaNotifications,
            ) { Switch(checked = mediaNotifications, onCheckedChange = null) }
        }
        if (pc != null) {
            Group(title = stringResource(R.string.section_pc)) { IconRow(R.drawable.ic_monitor, pc, stringResource(R.string.label_pairing), last = true, titleLines = 1) }
        }
    }
    if (files) {
        Sheet(stringResource(R.string.label_storage), onDismiss = { files = false }) {
            SheetList {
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
