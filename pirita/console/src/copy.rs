// language-contract: product-copy
//! Console mode's words and the ones it shares with the window, in Spanish.
//! Pirita re-exports them through its `copy` module.

pub use pirita_run::copy::*;

pub const CONSOLE_MODE: &str = "Modo consola";
pub const FILTER_RECENT: &str = "Recientes";
pub const EMPTY_TITLE: &str = "Aún no hay juegos";
pub const PAUSED: &str = "En pausa";
pub const PLAYING: &str = "Jugando";
pub const PLAY: &str = "Jugar";
/// A program out of the lists, back in them, and the lists' name for those out.
pub const HIDE: &str = "Ocultar";
pub const SHOW: &str = "Mostrar";
pub const HIDDEN: &str = "Ocultos";
/// A list that hides all it has.
pub const ALL_HIDDEN_TITLE: &str = "Todos están ocultos aquí";
pub const ALL_HIDDEN_LEAD: &str = "Siguen instalados.";

/// The button that goes to the hidden ones.
pub fn show_hidden(count: usize) -> String {
    format!("Ver ocultos ({count})")
}
pub const NEVER_PLAYED: &str = "sin jugar";
pub const HOME_LOOSE: &str = "Suelto";
pub const HOME_NATIVE: &str = "Programa de Linux";
/// When something last happened, `days` ago: `"hoy"`, `"ayer"`, `"hace 3 días"`,
/// `"hace 2 sem."`, `"hace 1 mes"`.
pub fn days_ago(days: u64) -> String {
    match days {
        0 => "hoy".to_owned(),
        1 => "ayer".to_owned(),
        2..=6 => format!("hace {days} días"),
        7..=29 => format!("hace {} sem.", days / 7),
        30..=59 => "hace 1 mes".to_owned(),
        _ => format!("hace {} meses", days / 30),
    }
}
pub const CONSOLE_TAB_GAMES: &str = "Juegos";
pub const CONSOLE_TAB_BOTTLES: &str = "Entornos";
pub const CONSOLE_MANAGE: &str = "Gestionar";
pub const CONSOLE_OPTIONS: &str = "Opciones";
pub const CONSOLE_GO_TO_GAME: &str = "Ir al juego";
pub const CONSOLE_CARD_PLAYED: &str = "TIEMPO JUGADO";
pub const CONSOLE_CARD_PLAYED_NOTE: &str = "sin contar las pausas";
pub const CONSOLE_CARD_LAST: &str = "ÚLTIMA VEZ";
pub const CONSOLE_CARD_BOTTLE: &str = "ENTORNO";
pub const CONSOLE_KEY_MENU: &str = "Menú";
pub const CONSOLE_EXIT: &str = "Salir del modo consola";
/// The pad's middle button, on a PlayStation pad and on any other.
pub const CONSOLE_KEY_PS: &str = "PS";
pub const CONSOLE_KEY_GUIDE: &str = "Guía";
/// The hint of what Guide does over the console.
pub fn console_resume(name: &str) -> String {
    format!("{CENTRE_RESUME} {name}")
}
/// `"En pausa · Juegos · Proton-CachyOS"`: the game's state when it lives, its bottle and its runner.
pub fn console_meta(state: Option<&str>, bottle: &str, runner: &str) -> String {
    [state.unwrap_or_default(), bottle, runner]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}
/// What a screen reader hears for the console's focused tile: its name and
/// its place on the shelf.
pub fn tile_position(name: &str, at: usize, of: usize) -> String {
    format!("{name}, {at} de {of}")
}

// The options panel

pub const PANEL_ENVIRONMENT: &str = "Entorno";
pub const PANEL_WINDOW: &str = "Más ajustes en la ventana";
pub const PANEL_BACK: &str = "Volver";
pub const PANEL_RETRY: &str = "Reintentar";
/// A start that skips the before script that failed.
pub const PLAY_WITHOUT_SCRIPT: &str = "Jugar sin el script";

/// The program menu's entry, and what pressing the cover opens.
pub const CHANGE_COVER: &str = "Cambiar portada";
pub const COVER_SEARCHING: &str = "Buscando en SteamGridDB…";
pub const COVER_NO_KEY_TITLE: &str = "Sin clave de SteamGridDB";
pub const COVER_NO_KEY_BODY: &str =
    "Pon api_key = \"…\" en ~/.config/pirita/steamgriddb.toml para buscar portadas.";
pub const COVER_OFFLINE_TITLE: &str = "Sin conexión";
pub const COVER_OFFLINE_BODY: &str = "Las portadas que ya tienes siguen aquí.";
pub const COVER_NOT_FOUND_BODY: &str = "Prueba con otro nombre.";
pub const COVER_REJECTED: &str = "SteamGridDB no acepta la clave de steamgriddb.toml";
pub const MAKE_LOOSE: &str = "Hacer suelto";
pub const DOWNGRADE_CANCEL: &str = "Cancelar";
pub const ROW_RUNNER: &str = "Runner";
/// The downgrade plate's title: `"Wine del sistema 10.0 es más viejo que el que actualizó el prefijo"`.
pub fn downgrade_title(chosen: &str) -> String {
    format!("{chosen} es más viejo que el que actualizó el prefijo")
}
/// `"Proton-CachyOS 11 tocó Juegos por última vez. Bajar de versión puede romper los otros 6 programas."`.
pub fn downgrade_body(last: &str, place: &str, others: usize) -> String {
    match others {
        0 => format!("{last} tocó {place} por última vez. Bajar de versión puede romper el prefijo."),
        1 => format!(
            "{last} tocó {place} por última vez. Bajar de versión puede romper el otro programa."
        ),
        n => format!(
            "{last} tocó {place} por última vez. Bajar de versión puede romper los otros {n} programas."
        ),
    }
}
/// `"No hay portadas para "term""`.
pub fn cover_none_title(term: &str) -> String {
    format!("No hay portadas para \"{term}\"")
}
/// `"Portada 3 de 12"`, with `", seleccionada"` for the one picked: the
/// toolkit has no state beyond a node's name, so the name carries it.
pub fn cover_thumb_label(number: usize, total: usize, selected: bool) -> String {
    let tail = if selected { ", seleccionada" } else { "" };
    format!("Portada {number} de {total}{tail}")
}
pub const DOWNGRADE_MAKE_LOOSE: &str = "Hacerlo suelto";

/// A game launched with no window yet.
pub const STARTING: &str = "Abriendo…";

/// Why the game did not open: `"No se abrió: el juego terminó a los 3 segundos."`.
/// An after script's failure is only a notice: the game did open.
pub fn not_opened(failure: pirita_core::activity::Failure) -> String {
    use pirita_core::activity::{Failure as F, ScriptFault, ScriptMoment};
    let why = match failure {
        F::Script(ScriptMoment::After, ScriptFault::Writable) => {
            return "El juego podría cambiar el script de al cerrar; muévelo fuera de sus carpetas."
                .to_owned()
        }
        F::Script(_, ScriptFault::Writable) => {
            "el juego podría cambiar este script; muévelo fuera de sus carpetas.".to_owned()
        }
        F::Script(ScriptMoment::After, _) => return "El script de al cerrar falló.".to_owned(),
        F::Script(ScriptMoment::Before, _) => "el script de antes falló.".to_owned(),
        F::NoBwrap => "falta bubblewrap (bwrap).".to_owned(),
        F::Start => "no se pudo preparar el aislamiento.".to_owned(),
        F::Bus => "gamemode no pudo conectarse desde el aislamiento.".to_owned(),
        F::NoRunner => "su runner no está instalado.".to_owned(),
        F::Launch => "no se pudo lanzar.".to_owned(),
        F::NotExecutable => "el archivo no tiene permiso de ejecución.".to_owned(),
        F::Ended(1) => "el juego terminó al segundo de abrirlo.".to_owned(),
        F::Ended(secs) => format!("el juego terminó a los {secs} segundos."),
    };
    format!("No se abrió: {why}")
}
