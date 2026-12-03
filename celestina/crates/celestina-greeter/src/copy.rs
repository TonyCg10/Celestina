// language-contract: product-copy
//! Every word the login screen shows, in Spanish (ADR 0007,
//! `docs/decisions/0007-spanish-product-copy.md`; greeter design §5.2). The
//! string literals of this file are the product copy; the comments and
//! identifiers around them are development truth, in English. No other file of
//! the greeter holds a Spanish string: the view names these items, and the
//! tests name them too.
//!
//! The weekday and month names and the date format are the lock's
//! (`celestina-lock/src/copy.rs`), written again here: the greeter and the
//! lock are different processes with different dependency closures.
#![forbid(unsafe_code)]

/// Placeholder of the empty password field ("Password").
pub const FIELD: &str = "Contraseña";

/// Shown while greetd checks the password ("Checking…").
pub const CHECKING: &str = "Comprobando…";

/// Shown once greetd accepted the password ("Signing in…").
pub const ENTERING: &str = "Entrando…";

/// The password was refused ("Wrong password").
pub const REFUSED: &str = "Contraseña incorrecta";

/// The check could not be made: greetd failed, died or timed out ("The
/// password could not be checked. Try again.").
pub const UNAVAILABLE: &str = "No se ha podido comprobar la contraseña. Vuelve a intentarlo.";

/// The login asks for more than the password ("The login asks for more than
/// the password, and this screen only asks for the password.").
pub const MORE_THAN_PASSWORD: &str =
    "El inicio de sesión pide algo más que la contraseña, y esta pantalla solo pide la contraseña.";

/// From the second counted refusal: `pam_faillock` may refuse even the right
/// password for a while ("After several failed attempts the account may be
/// locked for a few minutes.").
pub const FAILLOCK_HINT: &str =
    "Tras varios intentos fallidos la cuenta puede quedar bloqueada unos minutos.";

/// Caps Lock is on while the password is typed ("Caps Lock is on").
pub const CAPS: &str = "Bloq Mayús activado";

/// The suspend capsule ("Suspend").
pub const SUSPEND: &str = "Suspender";

/// The reboot capsule ("Restart").
pub const REBOOT: &str = "Reiniciar";

/// The power-off capsule ("Shut down").
pub const POWER_OFF: &str = "Apagar";

/// The reboot capsule once armed ("Press again to restart").
pub const ARMED_REBOOT: &str = "Pulsa otra vez para reiniciar";

/// The power-off capsule once armed ("Press again to shut down").
pub const ARMED_POWER_OFF: &str = "Pulsa otra vez para apagar";

/// logind refused or failed the suspend ("Could not suspend").
pub const SUSPEND_FAILED: &str = "No se ha podido suspender";

/// logind refused or failed the reboot ("Could not restart").
pub const REBOOT_FAILED: &str = "No se ha podido reiniciar";

/// logind refused or failed the power-off ("Could not shut down").
pub const POWER_OFF_FAILED: &str = "No se ha podido apagar";

/// There is no greetd socket ("This screen was not started by greetd. You
/// cannot log in from here.").
pub const NOT_STARTED_BY_GREETD: &str =
    "Esta pantalla no la ha iniciado greetd. No se puede iniciar sesión desde aquí.";

/// No human account exists ("There is no account to log in with.").
pub const NO_ACCOUNTS: &str = "No hay ninguna cuenta con la que entrar.";

/// No session file is usable ("There is no session to start.").
pub const NO_SESSIONS: &str = "No hay ninguna sesión que iniciar.";

/// The countdown of the delay between attempts ("Wait N s to try again").
#[must_use]
pub fn wait(seconds: u32) -> String {
    format!("Espera {seconds} s para volver a intentarlo")
}

/// The weekdays of the date line, Sunday first ("Sunday" to "Saturday").
pub const WEEKDAYS: [&str; 7] = [
    "domingo",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
];

/// The months of the date line, January first ("January" to "December").
pub const MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];

/// The date line ("Friday 23 October"): `weekday` counts from Sunday = 0,
/// `month` from January = 1. An index out of range leaves its word out rather
/// than panic; the clock never produces one.
#[must_use]
pub fn date(weekday: u8, day: u8, month: u8) -> String {
    let weekday = WEEKDAYS.get(usize::from(weekday)).copied();
    let month = usize::from(month)
        .checked_sub(1)
        .and_then(|index| MONTHS.get(index))
        .copied();
    match (weekday, month) {
        (Some(weekday), Some(month)) => format!("{weekday} {day} de {month}"),
        (None, Some(month)) => format!("{day} de {month}"),
        _ => day.to_string(),
    }
}
