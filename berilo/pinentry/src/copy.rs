// language-contract: product-copy
//! The words of Berilo's pinentry (Spanish). Text from `rbw` is never shown:
//! its prompt only selects one of these (threat model 7.3).

pub const TITLE: &str = "Desbloquear la bóveda";
pub const MASTER: &str = "Contraseña maestra";
pub const API_ID: &str = "Identificador de la clave de API";
pub const API_SECRET: &str = "Secreto de la clave de API";
pub const CODE_APP: &str = "Código de 6 cifras de tu app de autenticación";
pub const CODE_EMAIL: &str = "Código que has recibido por correo";
pub const CODE_KEY: &str = "Conecta tu llave de seguridad y púlsala";
pub const CODE_OTHER: &str = "Código de verificación";
pub const GENERIC: &str = "Bitwarden pide un dato";
pub const CANCEL: &str = "Cancelar";
pub const UNLOCK: &str = "Desbloquear";
pub const CONTINUE: &str = "Continuar";
pub const CAPS_LOCK: &str = "Bloq Mayús activado";

pub fn subtitle(email: &str) -> String {
    format!("Bitwarden · {email}")
}

pub fn wrong(attempt: u8) -> String {
    format!("Contraseña incorrecta (intento {attempt} de 3)")
}

/// Derived: the preview names the inactivity lock in the same place.
pub fn locks_after(minutes: u32) -> String {
    format!("Se bloquea tras {minutes} min sin uso")
}
