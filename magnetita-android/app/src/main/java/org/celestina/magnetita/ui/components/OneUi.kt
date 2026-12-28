// The pieces of DESIGN.md: glow canvas, collapsing page and header, hero, item and group cards, row, chip and
// buttons. Screens compose these; they paint no colour or radius of their own.
package org.celestina.magnetita.ui.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.input.pointer.pointerInput
import org.celestina.magnetita.R
import org.celestina.magnetita.ui.theme.HeroDark
import org.celestina.magnetita.ui.theme.ItemDark
import org.celestina.magnetita.ui.theme.PillDark

/**
 * The black canvas with the accent glow at the page's centre. It wraps the whole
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
                        colors = listOf(accent.copy(alpha = 0.35f), Color.Transparent),
                        center = center,
                        radius = 356.dp.toPx(),
                    ),
                )
            },
    ) {
        CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onSurface) { content() }
    }
}

/**
 * The tabs' collapsing header: the title large and centred at `progress` 1,
 * with the optional `action` under it, and at the toolbar's start with the
 * tab's name in the accent at 0. Only the
 * collapsed toolbar fades the content under it, from the canvas's black.
 */
@Composable
fun Header(progress: Float, title: String, subtitle: String? = null, action: (@Composable () -> Unit)? = null) {
    val large = ((progress - 0.35f) / 0.65f).coerceIn(0f, 1f)
    val small = (1f - progress / 0.35f).coerceIn(0f, 1f)
    val canvas = MaterialTheme.colorScheme.background
    // While the toolbar shows it also blocks the touches meant for what scrolls under it.
    val block = if (small > 0f) Modifier.pointerInput(Unit) {} else Modifier
    Box(Modifier.fillMaxWidth().height(HEADER_MIN + (HEADER_MAX - HEADER_MIN) * progress).then(block)) {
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
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text(title, style = MaterialTheme.typography.displayMedium, color = MaterialTheme.colorScheme.onSurface)
                // Gone with the large title, so a faded button never takes a tap.
                if (action != null) {
                    Spacer(Modifier.height(12.dp))
                    // The slot keeps its height, so the title does not jump when the button goes.
                    Box(Modifier.height(48.dp), contentAlignment = Alignment.Center) { if (large > 0.5f) action() }
                }
            }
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

/**
 * A tab's page: the content scrolls under the collapsing header. Its minimum
 * height is the screen plus the collapse range, so even a short page collapses
 * the header cleanly; the last card clears the tab bar.
 */
@Composable
fun CollapsingPage(subtitle: String?, action: (@Composable () -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    val density = LocalDensity.current
    val progress by remember { derivedStateOf { headerProgress(scroll.value.toFloat(), density) } }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val viewport = maxHeight
        Column(Modifier.fillMaxSize().verticalScroll(scroll)) {
            Column(
                Modifier.fillMaxWidth().heightIn(min = viewport + (HEADER_MAX - HEADER_MIN)),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Spacer(Modifier.height(HEADER_MAX - 12.dp))
                content()
                Spacer(Modifier.navigationBarsPadding().height(PILL_CLEARANCE))
            }
        }
        Header(progress = progress, title = stringResource(R.string.app_name), subtitle = subtitle, action = action)
    }
}

/** A section's title, 32 sp bold and left, with a grey subtitle; it sits inside the content. */
@Composable
fun SectionTitle(title: String, subtitle: String? = null) {
    Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
        Text(title, style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.onSurface)
        if (!subtitle.isNullOrEmpty()) {
            Text(
                subtitle,
                style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** The big card of a page: 28 dp, near-black at 80 %, 24 dp inside. */
@Composable
fun HeroCard(content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        shape = MaterialTheme.shapes.large,
        color = HeroDark.copy(alpha = 0.8f),
    ) { Column(Modifier.padding(24.dp), content = content) }
}

/** A card inside a card or on the page: 20 dp, tinted at 70 %. */
@Composable
fun ItemCard(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.medium,
        color = ItemDark.copy(alpha = 0.7f),
    ) { content() }
}

/** A 52 dp pill in grey with the accent for ink; it grows with the system font. */
@Composable
fun PillButton(label: String, @DrawableRes icon: Int, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val accent = MaterialTheme.colorScheme.primary
    Row(
        modifier = modifier
            .heightIn(min = 52.dp)
            .alpha(if (enabled) 1f else DISABLED)
            .background(PillDark, CircleShape)
            .clip(CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(icon), contentDescription = null, tint = accent, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(8.dp))
        Text(label, style = MaterialTheme.typography.labelLarge, color = accent, textAlign = TextAlign.Center)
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

/** A grouped card: 28 dp, near-black at 80 %, an optional 20 sp title, rows separated by hairlines. */
@Composable
fun Group(modifier: Modifier = Modifier, title: String? = null, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth().padding(horizontal = 16.dp),
        shape = MaterialTheme.shapes.large,
        color = HeroDark.copy(alpha = 0.8f),
    ) {
        Column {
            if (title != null) {
                Text(
                    title,
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 6.dp),
                )
            }
            content()
        }
    }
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
    titleLines: Int = Int.MAX_VALUE,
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
            .heightIn(min = 52.dp)
            .padding(horizontal = 18.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(
            modifier = Modifier.size(40.dp).background(MaterialTheme.colorScheme.surfaceVariant, MaterialTheme.shapes.extraSmall),
            contentAlignment = Alignment.Center,
        ) { Icon(painterResource(icon), contentDescription = null, tint = tint, modifier = Modifier.size(20.dp)) }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface, maxLines = titleLines, overflow = TextOverflow.Ellipsis)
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
