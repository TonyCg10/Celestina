// The One UI pieces of DESIGN.md: glow canvas, headers, group, row, chip and
// buttons. Screens compose these; they paint no colour or radius of their own.
package org.celestina.magnetita.ui.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R

/**
 * The black canvas with the accent glow from the top-left. It wraps the whole
 * app once: no header or screen paints a background over it.
 */
@Composable
fun Canvas(content: @Composable () -> Unit) {
    val accent = MaterialTheme.colorScheme.primary
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.background)
            .drawBehind {
                drawRect(
                    Brush.radialGradient(
                        colors = listOf(accent.copy(alpha = 0.25f), Color.Transparent),
                        center = Offset.Zero,
                        radius = 420.dp.toPx(),
                    ),
                )
            },
    ) {
        CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onSurface) { content() }
    }
}

/**
 * The home's collapsing header: the title large and centred at `progress` 1,
 * at the toolbar's start with the subtitle in the accent at 0. Only the
 * collapsed toolbar fades the content under it, from the canvas's black.
 */
@Composable
fun Header(progress: Float, title: String, subtitle: String? = null) {
    val large = ((progress - 0.35f) / 0.65f).coerceIn(0f, 1f)
    val small = (1f - progress / 0.35f).coerceIn(0f, 1f)
    val canvas = MaterialTheme.colorScheme.background
    Box(Modifier.fillMaxWidth().height(HEADER_MIN + (HEADER_MAX - HEADER_MIN) * progress)) {
        Box(
            Modifier.fillMaxSize().alpha(small)
                .background(Brush.verticalGradient(0f to canvas, 0.7f to canvas.copy(alpha = 0.92f), 1f to Color.Transparent)),
        )
        Box(
            modifier = Modifier.fillMaxSize().graphicsLayer {
                alpha = large
                val scale = 0.82f + progress * 0.18f
                scaleX = scale
                scaleY = scale
            },
            contentAlignment = Alignment.Center,
        ) {
            Text(title, style = MaterialTheme.typography.displayMedium, color = MaterialTheme.colorScheme.onSurface)
        }
        Row(
            modifier = Modifier.fillMaxSize().statusBarsPadding().padding(horizontal = 24.dp).alpha(small),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
            if (!subtitle.isNullOrEmpty()) {
                Spacer(Modifier.width(6.dp))
                Text(
                    subtitle,
                    style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold),
                    color = MaterialTheme.colorScheme.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** The header's two heights, MilaHub's. */
val HEADER_MAX: Dp = 280.dp
val HEADER_MIN: Dp = 110.dp

/** The header's collapse for a scroll position, 1 at the top and 0 once the range is scrolled. */
fun headerProgress(scrollPx: Float, density: Density): Float {
    val range = with(density) { (HEADER_MAX - HEADER_MIN).toPx() }
    return (1f - scrollPx / range).coerceIn(0f, 1f)
}

/** The left-aligned large title of the tabs other than the home. */
@Composable
fun PageTitle(title: String, subtitle: String? = null) {
    Column(Modifier.fillMaxWidth().statusBarsPadding().padding(start = 24.dp, end = 24.dp, top = 32.dp, bottom = 24.dp)) {
        Text(title, style = MaterialTheme.typography.displayMedium.copy(fontWeight = FontWeight.SemiBold), color = MaterialTheme.colorScheme.onSurface)
        if (!subtitle.isNullOrEmpty()) {
            Text(
                subtitle,
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(top = 6.dp),
            )
        }
    }
}

/** A compact toolbar: an optional back button, the title, and a live subtitle beside it. */
@Composable
fun BarTitle(title: String, subtitle: String? = null, onBack: (() -> Unit)? = null) {
    Row(
        modifier = Modifier.fillMaxWidth().statusBarsPadding().heightIn(min = 64.dp)
            .padding(start = if (onBack == null) 24.dp else 16.dp, end = 24.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (onBack != null) {
            RoundButton(R.drawable.ic_chevron_left, stringResource(R.string.action_back), onClick = onBack)
            Spacer(Modifier.width(8.dp))
        }
        Text(title, style = MaterialTheme.typography.titleLarge, color = MaterialTheme.colorScheme.onSurface, maxLines = 1)
        if (!subtitle.isNullOrEmpty()) {
            Spacer(Modifier.width(8.dp))
            Text(
                subtitle,
                style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
                color = MaterialTheme.colorScheme.tertiary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** A grouped card: 26 dp radius in `surface`, rows separated by hairlines. */
@Composable
fun Group(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surface,
    ) { Column { content() } }
}

/** One row of a group: an icon, a title, its detail and a control on the right. */
@Composable
fun IconRow(
    @DrawableRes icon: Int,
    title: String,
    detail: String? = null,
    onClick: (() -> Unit)? = null,
    last: Boolean = false,
    tint: Color = MaterialTheme.colorScheme.primary,
    checked: Boolean? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .then(
                when {
                    onClick == null -> Modifier
                    // The whole row is the switch: one stop for a screen reader, with its state.
                    checked != null -> Modifier.toggleable(value = checked, role = Role.Switch) { onClick() }
                    else -> Modifier.clickable(role = Role.Button, onClick = onClick)
                },
            )
            .heightIn(min = 58.dp)
            .padding(horizontal = 18.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            modifier = Modifier.size(40.dp).background(MaterialTheme.colorScheme.surfaceVariant, MaterialTheme.shapes.extraSmall),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(icon), contentDescription = null, tint = tint, modifier = Modifier.size(20.dp)) }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface)
            if (detail != null) {
                Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        if (trailing != null) trailing()
    }
    if (!last) {
        HorizontalDivider(modifier = Modifier.padding(horizontal = 20.dp), color = MaterialTheme.colorScheme.outlineVariant)
    }
}

/** A name over its value in monospace, selectable so it can be copied; rows of one group. */
@Composable
fun Fact(label: String, value: String?, last: Boolean = false) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 13.dp)) {
        Text(label, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurface)
        SelectionContainer {
            Text(value ?: "—", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    if (!last) {
        HorizontalDivider(modifier = Modifier.padding(horizontal = 20.dp), color = MaterialTheme.colorScheme.outlineVariant)
    }
}

/** The mark at the end of a row that opens something. */
@Composable
fun Chevron() {
    Icon(painterResource(R.drawable.ic_chevron_right), contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.size(18.dp))
}

/** A pill at the end of a row: a state, or with `onClick` the action that reaches it. */
@Composable
fun Chip(text: String, spoken: String? = null, onClick: (() -> Unit)? = null) {
    val action = onClick != null
    val press = onClick?.let { Modifier.minimumInteractiveComponentSize().clickable(role = Role.Button, onClick = it) } ?: Modifier
    Box(
        modifier = if (spoken == null) press else press.semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        Surface(shape = CircleShape, color = if (action) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant) {
            Text(
                text,
                style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                color = if (action) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.tertiary,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                maxLines = 1,
            )
        }
    }
}

/** A circular icon button; `label` is what a screen reader says. The touch target is never under 48 dp. */
@Composable
fun RoundButton(
    @DrawableRes icon: Int,
    label: String,
    primary: Boolean = false,
    enabled: Boolean = true,
    size: Dp = 44.dp,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .minimumInteractiveComponentSize()
            .size(size)
            .alpha(if (enabled) 1f else DISABLED)
            .background(if (primary) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceVariant, CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painterResource(icon),
            contentDescription = label,
            tint = if (primary) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.size(size * 0.42f),
        )
    }
}

/** A large square-cornered action of the home: icon above, label below. */
@Composable
fun ActionTile(@DrawableRes icon: Int, label: String, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.heightIn(min = 112.dp).alpha(if (enabled) 1f else DISABLED),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surface,
    ) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Icon(painterResource(icon), contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(28.dp))
            Text(label, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        }
    }
}

/** How a full-width button reads: the main action, the other one, or ending something. */
enum class ButtonKind { Primary, Quiet, Danger }

/** An 18 dp button, at least 52 dp tall. */
@Composable
fun WideButton(
    label: String,
    modifier: Modifier = Modifier,
    kind: ButtonKind = ButtonKind.Primary,
    @DrawableRes icon: Int? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val (container, ink) = when (kind) {
        ButtonKind.Primary -> colors.primary to colors.onPrimary
        ButtonKind.Quiet -> colors.surfaceVariant to colors.onSurface
        ButtonKind.Danger -> colors.error to colors.onError
    }
    Surface(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.fillMaxWidth().heightIn(min = 52.dp).alpha(if (enabled) 1f else DISABLED),
        shape = MaterialTheme.shapes.small,
        color = container,
        contentColor = ink,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) {
                Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(8.dp))
            }
            Text(label, style = MaterialTheme.typography.titleSmall, textAlign = TextAlign.Center)
        }
    }
}

private const val DISABLED = 0.4f
