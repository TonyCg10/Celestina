// The Trackpad page: the phone as the PC's trackpad and keyboard.
package org.celestina.magnetita.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.celestina.magnetita.R
import org.celestina.magnetita.control.TrackpadMath
import org.celestina.magnetita.ui.components.BarTitle
import org.celestina.magnetita.ui.components.PILL_CLEARANCE

/** What the trackpad page sends; the service turns it into wire input. */
interface Remote {
    fun move(dx: Int, dy: Int)
    fun button(button: Int, pressed: Boolean)
    fun scroll(dx: Int, dy: Int)
    fun key(code: Int, pressed: Boolean)
    fun type(text: String)
}

/**
 * The pad fills the page: one finger moves, a tap clicks, two fingers
 * scroll, a long press is the right button; the two buttons at its foot
 * hold as long as they are held. Below it a field that types straight to
 * the PC and the keys a field cannot send.
 */
@Composable
fun ControlScreen(remote: Remote, pc: String?) {
    val math = remember { TrackpadMath() }
    val colors = MaterialTheme.colorScheme
    val keyboardUp = WindowInsets.ime.getBottom(LocalDensity.current) > 0
    // With the keyboard up the pill is behind it and needs no room.
    val bottom = if (keyboardUp) Modifier.imePadding() else Modifier.navigationBarsPadding().padding(bottom = PILL_CLEARANCE)
    Column(Modifier.fillMaxSize().then(bottom)) {
        BarTitle(stringResource(R.string.tab_trackpad), pc)
        Column(
            Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp)
                .background(colors.surface, MaterialTheme.shapes.large)
                .padding(6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(
                Modifier.weight(1f).fillMaxWidth()
                    .pointerInput(Unit) {
                        awaitEachGesture {
                            val first = awaitFirstDown()
                            var moved = false
                            var fingers = 1
                            val start = System.currentTimeMillis()
                            var last = first.position
                            while (true) {
                                val event = awaitPointerEvent()
                                val pressed = event.changes.filter { it.pressed }
                                if (pressed.isEmpty()) break
                                fingers = maxOf(fingers, pressed.size)
                                val current = pressed.first().position
                                val dx = current.x - last.x
                                val dy = current.y - last.y
                                if (kotlin.math.abs(dx) + kotlin.math.abs(dy) > 0.5f) {
                                    moved = true
                                    if (fingers >= 2) {
                                        val steps = math.scroll(dy)
                                        if (steps != 0) remote.scroll(0, steps)
                                    } else {
                                        val (mx, my) = math.move(dx, dy)
                                        if (mx != 0 || my != 0) remote.move(mx, my)
                                    }
                                }
                                last = current
                                event.changes.forEach { it.consume() }
                            }
                            if (!moved) {
                                val held = System.currentTimeMillis() - start
                                val button = if (fingers >= 2 || held > 400) 1 else 0
                                remote.button(button, true)
                                remote.button(button, false)
                            }
                        }
                    },
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Icon(painterResource(R.drawable.ic_mouse), contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(32.dp))
                    Text(stringResource(R.string.trackpad_hint), color = colors.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
            }
            Row(Modifier.fillMaxWidth().height(64.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                ClickButton(remote, 0, stringResource(R.string.action_click_left), Modifier.weight(1f), RoundedCornerShape(bottomStart = 20.dp))
                ClickButton(remote, 1, stringResource(R.string.action_click_right), Modifier.weight(1f), RoundedCornerShape(bottomEnd = 20.dp))
            }
        }
        var typed by remember { mutableStateOf("") }
        BasicTextField(
            value = typed,
            onValueChange = { next ->
                val (added, removed) = TrackpadMath.diff(typed, next)
                repeat(removed) { remote.tap(TrackpadMath.KEY_BACKSPACE) }
                if (added.isNotEmpty()) remote.type(added)
                // The field forgets what it sent: the PC holds the text.
                typed = TrackpadMath.fieldAfter(next)
            },
            textStyle = MaterialTheme.typography.titleSmall.copy(color = colors.onSurface),
            cursorBrush = SolidColor(colors.primary),
            modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 8.dp),
            decorationBox = { inner ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 52.dp).background(colors.surface, CircleShape).padding(horizontal = 18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Icon(painterResource(R.drawable.ic_keyboard), contentDescription = null, tint = colors.onSurfaceVariant, modifier = Modifier.size(20.dp))
                    Box(Modifier.weight(1f)) {
                        if (typed.isEmpty()) Text(stringResource(R.string.keyboard_hint), style = MaterialTheme.typography.titleSmall, color = colors.onSurfaceVariant)
                        inner()
                    }
                }
            },
        )
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            KeyButton("Esc", R.string.key_escape, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_ESC) }
            KeyButton("Tab", R.string.key_tab, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_TAB) }
            KeyButton("←", R.string.key_left, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_LEFT) }
            KeyButton("↑", R.string.key_up, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_UP) }
            KeyButton("↓", R.string.key_down, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_DOWN) }
            KeyButton("→", R.string.key_right, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_RIGHT) }
            KeyButton("↵", R.string.key_enter, Modifier.weight(1f)) { remote.tap(TrackpadMath.KEY_ENTER) }
        }
    }
}

private fun Remote.tap(code: Int) {
    key(code, true)
    key(code, false)
}

/** A mouse button that stays down while the finger does, so a drag is possible. */
@Composable
private fun ClickButton(remote: Remote, button: Int, label: String, modifier: Modifier, shape: RoundedCornerShape) {
    Box(
        modifier.fillMaxSize()
            .background(MaterialTheme.colorScheme.surfaceVariant, shape)
            .pointerInput(button) {
                detectTapGestures(onPress = {
                    remote.button(button, true)
                    try {
                        tryAwaitRelease()
                    } finally {
                        remote.button(button, false)
                    }
                })
            }
            .semantics {
                contentDescription = label
                role = Role.Button
                onClick {
                    remote.button(button, true)
                    remote.button(button, false)
                    true
                }
            },
    )
}

@Composable
private fun KeyButton(glyph: String, label: Int, modifier: Modifier, onClick: () -> Unit) {
    val name = stringResource(label)
    Box(
        modifier.height(48.dp)
            .clip(MaterialTheme.shapes.extraSmall)
            .background(MaterialTheme.colorScheme.surfaceVariant)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = name },
        contentAlignment = Alignment.Center,
    ) { Text(glyph, style = MaterialTheme.typography.labelLarge) }
}
