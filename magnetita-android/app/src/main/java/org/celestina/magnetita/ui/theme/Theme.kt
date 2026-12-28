// The app's Material theme: dark only, whatever the system says.
package org.celestina.magnetita.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp

// Every container role is set, so a Material piece (a sheet, a switch) never
// falls back to the library's grey.
private val DarkScheme = darkColorScheme(
    primary = SamsungBlueDark,
    onPrimary = OnSamsungBlueDark,
    secondary = SoftBlueDark,
    onSecondary = OnSamsungBlueDark,
    tertiary = LinkAliveDark,
    onTertiary = CanvasDark,
    error = RefusalDark,
    onError = CanvasDark,
    background = CanvasDark,
    onBackground = InkDark,
    surface = HeroDark,
    onSurface = InkDark,
    surfaceVariant = PillDark,
    onSurfaceVariant = InkMutedDark,
    surfaceContainerLowest = HeroDark,
    surfaceContainerLow = HeroDark,
    surfaceContainer = HeroDark,
    surfaceContainerHigh = HeroDark,
    surfaceContainerHighest = PillDark,
    outline = InkMutedDark,
    outlineVariant = HairlineDark,
)

// Shapes say what a thing is: 28 for hero and settings cards, 32 for sheets,
// 20 for item cards, 18 for buttons, 14 for small items.
val MagnetitaShapes = Shapes(
    extraSmall = RoundedCornerShape(14.dp),
    small = RoundedCornerShape(18.dp),
    medium = RoundedCornerShape(20.dp),
    large = RoundedCornerShape(28.dp),
    extraLarge = RoundedCornerShape(32.dp),
)

@Composable
fun MagnetitaTheme(content: @Composable () -> Unit) {
    // Dynamic colour is deliberately off: the accent is the product's, not
    // the wallpaper's.
    MaterialTheme(
        colorScheme = DarkScheme,
        typography = MagnetitaTypography,
        shapes = MagnetitaShapes,
        content = content,
    )
}
