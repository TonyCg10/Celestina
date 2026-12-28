// The floating pill of the four destinations: Principal, Trackpad, Scripts, Ajustes.
package org.celestina.magnetita.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import org.celestina.magnetita.R

/** The pages the pill leads to, in its order. */
enum class Destination(val label: Int, val icon: Int) {
    Home(R.string.tab_home, R.drawable.ic_monitor),
    Trackpad(R.string.tab_trackpad, R.drawable.ic_mouse),
    Scripts(R.string.tab_scripts, R.drawable.ic_terminal),
    Settings(R.string.tab_settings, R.drawable.ic_settings),
}

/** The room a page leaves under its content so the pill covers nothing. */
val PILL_CLEARANCE = 100.dp

/** Icon and label per destination, on frosted glass over the page. */
@Composable
fun BottomTabs(selected: Destination, onSelect: (Destination) -> Unit, haze: HazeState) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier = Modifier.fillMaxWidth().navigationBarsPadding().padding(bottom = 20.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            modifier = Modifier.clip(CircleShape).hazeEffect(
                state = haze,
                style = HazeStyle(
                    backgroundColor = colors.background,
                    tints = listOf(HazeTint(colors.surface.copy(alpha = 0.85f))),
                    blurRadius = 20.dp,
                    noiseFactor = 0.15f,
                ),
            ),
            shape = CircleShape,
            color = Color.Transparent,
            border = BorderStroke(1.dp, colors.outlineVariant),
        ) {
            Row(
                modifier = Modifier.padding(5.dp).selectableGroup(),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Destination.entries.forEach { destination ->
                    val on = destination == selected
                    val ink = if (on) colors.primary else colors.onSurfaceVariant
                    Column(
                        modifier = Modifier
                            .widthIn(min = 72.dp)
                            .heightIn(min = 56.dp)
                            .clip(CircleShape)
                            .background(if (on) colors.primary.copy(alpha = 0.15f) else Color.Transparent)
                            .selectable(selected = on, role = Role.Tab) { onSelect(destination) }
                            .padding(horizontal = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(painterResource(destination.icon), contentDescription = null, tint = ink, modifier = Modifier.size(22.dp))
                        Text(
                            stringResource(destination.label),
                            style = MaterialTheme.typography.bodySmall.copy(fontSize = 10.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium),
                            color = ink,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}
