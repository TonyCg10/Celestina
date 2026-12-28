// The Scripts page: the commands registered on the PC, each a row that runs it.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.CollapsingPage
import org.celestina.magnetita.ui.components.ItemCard
import org.celestina.magnetita.ui.components.SectionTitle

/** `result` is the last answered run, shown under its own row; nothing runs while disconnected. */
@Composable
fun ScriptsScreen(commands: List<Pair<Int, String>>, result: Pair<Int, Boolean>?, pc: String, connected: Boolean, run: (Int) -> Unit) {
    CollapsingPage(subtitle = stringResource(R.string.tab_scripts)) {
        SectionTitle(stringResource(R.string.tab_scripts), if (commands.isEmpty()) null else stringResource(R.string.scripts_run_on, pc))
        if (commands.isEmpty()) {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 48.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Icon(painterResource(R.drawable.ic_terminal), contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(48.dp))
                Text(stringResource(R.string.scripts_empty), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center)
                Text(
                    stringResource(R.string.scripts_empty_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
        } else {
            Group {
                Column(Modifier.padding(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    commands.forEach { (id, name) -> ScriptRow(id, name, result, connected, run) }
                }
            }
        }
    }
}

/** One command: the whole row runs it, so the touch target is the row, and a screen reader hears one button. */
@Composable
private fun ScriptRow(id: Int, name: String, result: Pair<Int, Boolean>?, connected: Boolean, run: (Int) -> Unit) {
    val answered = result?.takeIf { it.first == id }?.let { stringResource(if (it.second) R.string.command_ok else R.string.command_failed) }
    val outcome = answered ?: if (connected) stringResource(R.string.scripts_tap_to_run) else null
    val spoken = stringResource(R.string.action_run_named, name)
    ItemCard(
        Modifier
            .alpha(if (connected) 1f else 0.4f)
            .clip(MaterialTheme.shapes.medium)
            .clickable(enabled = connected, role = Role.Button) { run(id) }
            .semantics(mergeDescendants = true) {
                contentDescription = spoken
                // The merged name hides the row's own texts, so the last answer is said as the state.
                answered?.let { stateDescription = it }
            },
    ) {
        Row(
            Modifier.heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (outcome != null) Text(outcome, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
            }
            Box(Modifier.size(36.dp).background(MaterialTheme.colorScheme.surfaceVariant, CircleShape), contentAlignment = Alignment.Center) {
                Icon(painterResource(R.drawable.ic_media_play_fill), contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(16.dp))
            }
        }
    }
}
