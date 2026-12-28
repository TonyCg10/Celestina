// The floating pill of the four destinations: Principal, Trackpad, Scripts, Ajustes.
package org.celestina.magnetita.ui.components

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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import android.os.Build
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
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
import org.celestina.magnetita.ui.theme.GlassTintDark

/** The pages the pill leads to, in its order. */
enum class Destination(val label: Int, val icon: Int) {
    Home(R.string.tab_home, R.drawable.ic_monitor),
    Trackpad(R.string.tab_trackpad, R.drawable.ic_mouse),
    Scripts(R.string.tab_scripts, R.drawable.ic_terminal),
    Settings(R.string.tab_settings, R.drawable.ic_settings),
}

/** The room a page leaves under its content so the pill covers nothing. */
val PILL_CLEARANCE = 96.dp

/** Icon and label per destination, on frosted glass over the page (MilaHub's bar). */
@Composable
fun BottomTabs(selected: Destination, onSelect: (Destination) -> Unit, haze: HazeState, modifier: Modifier = Modifier) {
    // The labels are 10 sp in a bar four tabs wide: past 1.2 the words would not fit, so the bar stops growing there.
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, minOf(density.fontScale, 1.2f))) {
    Box(
        modifier = modifier.fillMaxWidth().padding(horizontal = 38.dp).padding(bottom = 6.dp).navigationBarsPadding(),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            modifier = Modifier.clip(CircleShape).hazeEffect(
                state = haze,
                style = HazeStyle(
                    backgroundColor = Color.Black,
                    tints = listOf(HazeTint(GlassTintDark.copy(alpha = 0.55f))),
                    blurRadius = 30.dp,
                    noiseFactor = 0.05f,
                ),
            ) {
                // Before Android 12 the veil stays and nothing blurs.
                blurEnabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
            },
            shape = CircleShape,
            color = Color.Transparent,
            shadowElevation = 16.dp,
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().heightIn(min = TAB_BAR_HEIGHT).padding(horizontal = 4.dp).selectableGroup(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Destination.entries.forEach { destination ->
                    val on = destination == selected
                    val ink = Color.White.copy(alpha = if (on) 1f else 0.5f)
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 49.dp)
                            .clip(CircleShape)
                            .background(if (on) Color.White.copy(alpha = 0.06f) else Color.Transparent)
                            .selectable(selected = on, role = Role.Tab) { onSelect(destination) }
                            .padding(horizontal = 4.dp, vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(painterResource(destination.icon), contentDescription = null, tint = ink, modifier = Modifier.size(24.dp))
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
}

private val TAB_BAR_HEIGHT = 58.dp
