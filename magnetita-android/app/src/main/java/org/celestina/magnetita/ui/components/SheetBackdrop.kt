// What an open sheet does to the page behind it: blur and shrink it by how much of the sheet shows.
package org.celestina.magnetita.ui.components

import android.os.Build
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp

private val MAX_BLUR = 12.dp
private const val SHRINK = 0.03f

/**
 * How much the open sheets cover the page: 0 none, 1 a sheet fully in view.
 * Each sheet reports the part of it that shows, so the blur follows it up and
 * down. Read [amount] inside `graphicsLayer {}` or a draw, never while composing.
 */
@Stable
class SheetBackdrop {
    private val fractions = mutableStateMapOf<Any, Float>()

    val amount: Float get() = fractions.values.maxOrNull() ?: 0f

    fun update(sheet: Any, fraction: Float) {
        fractions[sheet] = fraction
    }

    /** A sheet that leaves, however it leaves, gives the page back sharp. */
    fun remove(sheet: Any) {
        fractions.remove(sheet)
    }
}

val LocalSheetBackdrop = staticCompositionLocalOf { SheetBackdrop() }

/** The visible part (0..1) of a card `height` tall whose top edge is at `top`. */
fun visibleFraction(top: Float, height: Float, windowHeight: Float): Float =
    if (height <= 0f) 0f else ((windowHeight - top) / height).coerceIn(0f, 1f)

/** The page shrinks a little while a sheet is in front. */
fun Modifier.sheetShrink(backdrop: SheetBackdrop): Modifier = graphicsLayer {
    val scale = 1f - SHRINK * backdrop.amount
    scaleX = scale
    scaleY = scale
}

/** The page's blur, in proportion to the sheet's visible part; Android 12 or later, else none. */
fun Modifier.sheetBlur(backdrop: SheetBackdrop): Modifier = graphicsLayer {
    val radius = MAX_BLUR.toPx() * backdrop.amount
    val blurred = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && radius > 0.5f
    renderEffect = if (blurred) BlurEffect(radius, radius, TileMode.Clamp) else null
    clip = blurred
}
