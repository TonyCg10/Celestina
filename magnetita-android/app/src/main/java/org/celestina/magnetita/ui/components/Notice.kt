// The in-app notice: a frosted-glass pill that slides up over the page, replacing any one showing.
package org.celestina.magnetita.ui.components

import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import kotlinx.coroutines.delay
import org.celestina.magnetita.ui.theme.GlassTintDark

/** One notice; `id` tells a repeated text from the one already showing. */
data class Notice(val id: Long, val text: String)

/** The notice on screen, at most one: a new one replaces it and restarts the clock. */
@Stable
class NoticeState {
    var current: Notice? by mutableStateOf(null)
        private set
    private var next = 0L

    /** The text of the latest notice, kept so it stays readable while the exit animation runs. */
    var lastText by mutableStateOf("")
        private set

    fun show(text: String) {
        lastText = text
        current = Notice(next++, text)
    }

    fun clear(notice: Notice) {
        if (current == notice) current = null
    }
}

/** How long a notice stays. */
const val NOTICE_MS = 2500L

/** Shows `state`'s notice on glass over `haze`; it clears itself after [NOTICE_MS]. */
@Composable
fun NoticeHost(state: NoticeState, haze: HazeState, modifier: Modifier = Modifier) {
    val notice = state.current
    LaunchedEffect(notice) {
        if (notice != null) {
            delay(NOTICE_MS)
            state.clear(notice)
        }
    }
    AnimatedVisibility(
        visible = notice != null,
        modifier = modifier.padding(horizontal = 42.dp, vertical = 12.dp),
        enter = slideInVertically(tween(400, easing = LinearOutSlowInEasing)) { it } + fadeIn(tween(400)),
        exit = slideOutVertically(tween(300, easing = LinearOutSlowInEasing)) { it } + fadeOut(tween(300)),
    ) {
        Surface(
            shape = RoundedCornerShape(22.dp),
            color = Color.Transparent,
            shadowElevation = 8.dp,
            modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(22.dp)).hazeEffect(
                state = haze,
                style = HazeStyle(
                    backgroundColor = Color.Black,
                    tints = listOf(HazeTint(GlassTintDark.copy(alpha = 0.4f))),
                    blurRadius = 20.dp,
                    noiseFactor = 0.05f,
                ),
            ) {
                blurEnabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
            },
        ) {
            Text(
                state.lastText,
                color = MaterialTheme.colorScheme.onSurface,
                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium),
                modifier = Modifier.padding(horizontal = 18.dp, vertical = 14.dp).semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
    }
}
