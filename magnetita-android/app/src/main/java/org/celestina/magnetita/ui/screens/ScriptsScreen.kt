// The Scripts page: the commands registered on the PC, each with its run button.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.components.Group
import org.celestina.magnetita.ui.components.IconRow
import org.celestina.magnetita.ui.components.PILL_CLEARANCE
import org.celestina.magnetita.ui.components.PageTitle
import org.celestina.magnetita.ui.components.RoundButton

/** `result` is the last answered run, shown under its own row; nothing runs while disconnected. */
@Composable
fun ScriptsScreen(commands: List<Pair<Int, String>>, result: Pair<Int, Boolean>?, pc: String, connected: Boolean, run: (Int) -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
        PageTitle(stringResource(R.string.tab_scripts), if (commands.isEmpty()) null else stringResource(R.string.scripts_run_on, pc))
        if (commands.isEmpty()) {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 40.dp, vertical = 120.dp),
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
                commands.forEachIndexed { index, (id, name) ->
                    val outcome = result?.takeIf { it.first == id }?.let {
                        stringResource(if (it.second) R.string.command_ok else R.string.command_failed)
                    }
                    IconRow(R.drawable.ic_terminal, name, outcome, last = index == commands.lastIndex) {
                        RoundButton(R.drawable.ic_media_play_fill, stringResource(R.string.action_run_named, name), enabled = connected) { run(id) }
                    }
                }
            }
        }
        Spacer(Modifier.navigationBarsPadding().height(PILL_CLEARANCE))
    }
}
