// The bottom sheet: the floating 32 dp black card, its list, and the modal sheet that blurs the page.
package org.celestina.magnetita.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalWindowInfo
import org.celestina.magnetita.ui.theme.SheetListDark
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

/** The sheet's card, 12 dp from the edges: a title over its content. */
@Composable
fun SheetCard(title: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth().padding(12.dp),
        shape = MaterialTheme.shapes.extraLarge,
        color = Color.Black,
    ) {
        Column(Modifier.padding(top = 28.dp, bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text(title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = 20.dp))
            content()
        }
    }
}

/** The list inside a sheet: 26 dp in `#171717`, 12 dp from the card's edges. */
@Composable
fun SheetList(content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp),
        shape = RoundedCornerShape(26.dp),
        color = SheetListDark,
    ) { Column { content() } }
}

/**
 * A sheet that rises over the page and closes on back, scrim tap or swipe. While
 * it shows, the page behind blurs and shrinks by the part of the sheet in view.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(title: String, onDismiss: () -> Unit, content: @Composable () -> Unit) {
    val backdrop = LocalSheetBackdrop.current
    val key = remember { Any() }
    val windowHeight = LocalWindowInfo.current.containerSize.height.toFloat()
    // However the sheet leaves, even mid-animation, the page comes back sharp.
    DisposableEffect(key) { onDispose { backdrop.remove(key) } }
    ModalBottomSheet(onDismissRequest = onDismiss, containerColor = Color.Transparent, dragHandle = null) {
        SheetCard(
            title,
            modifier = Modifier.onGloballyPositioned {
                backdrop.update(key, visibleFraction(it.positionInRoot().y, it.size.height.toFloat(), windowHeight))
            },
            content = content,
        )
    }
}
