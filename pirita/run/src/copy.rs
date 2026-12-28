// language-contract: product-copy
//! The control centre's words and the shared play-time line, in Spanish.
//! Pirita re-exports them through its `copy` module.

pub const CANCEL: &str = "Cancelar";

// Control centre

pub const CENTRE_PAUSED: &str = "EN PAUSA";
pub const CENTRE_RESUME: &str = "Seguir";
pub const CENTRE_TIME: &str = "TIEMPO";
pub const CENTRE_CLOSE_GAME: &str = "Cerrar el juego";
pub const CENTRE_GO_TO_PIRITA: &str = "Ir a Pirita";
pub const CENTRE_HINT_MOVE: &str = "Mover";
pub const CENTRE_HINT_PICK: &str = "Elegir";
pub const CENTRE_HINT_RESUME: &str = "Seguir jugando";
pub const CENTRE_KEY_LEFT: &str = "←";
pub const CENTRE_KEY_RIGHT: &str = "→";
pub const CENTRE_KEY_ENTER: &str = "Enter";
pub const CENTRE_KEY_ESCAPE: &str = "Esc";
pub const CENTRE_FROZEN_NOTE: &str = "El juego está congelado: no gasta CPU ni GPU";

/// `"¿Cerrar Victoria 3? Lo que no hayas guardado se pierde."`.
pub fn centre_close_question(name: &str) -> String {
    format!("¿Cerrar {name}? Lo que no hayas guardado se pierde.")
}

/// The line under a native program's name.
pub const CENTRE_NATIVE: &str = "Programa de Linux";

/// `"Juegos · Proton-CachyOS"`, the line under the game's name.
pub fn centre_bottle_runner(bottle: &str, runner: &str) -> String {
    format!("{bottle} · {runner}")
}

/// `"hoy · 41 h en total"`, the line under today's play time.
pub fn centre_today_total(total_secs: u64) -> String {
    format!("hoy · {} en total", duration_short(total_secs))
}

/// `"41 h"`, `"8 h 20 min"` or `"12 min"`: what the tiles and rows say.
pub fn duration_short(secs: u64) -> String {
    let hours = secs / 3600;
    if hours >= 1 {
        format!("{hours} h")
    } else {
        format!("{} min", (secs / 60).max(1))
    }
}

/// `"8 h 20 min"`, the program page's line.
pub fn duration_long(secs: u64) -> String {
    let (hours, minutes) = (secs / 3600, secs % 3600 / 60);
    match (hours, minutes) {
        (0, m) => format!("{} min", m.max(1)),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}
