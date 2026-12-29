// language-contract: product-copy
//! The words of Berilo's pinentry (Spanish). Text from `rbw` is never shown:
//! its prompt only selects one of these (threat model 7.3).

pub const TITLE: &str = "Desbloquear la bóveda";
pub const TITLE_OWN_NEW: &str = "Crear contraseña propia";
pub const MASTER: &str = "Contraseña maestra";
pub const OWN: &str = "Contraseña propia";
pub const OWN_REPEAT: &str = "Repítela";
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
pub const CREATE: &str = "Crear";
pub const USE_MASTER: &str = "Usar la contraseña maestra";
pub const OWN_WARNING: &str = "Mínimo 8 caracteres. Quien copie los archivos de la bóveda podrá probar combinaciones sin límite: cuanto más larga, mejor.";
pub const OWN_TOO_SHORT: &str = "Mínimo 8 caracteres";
pub const OWN_MISMATCH: &str = "Las dos contraseñas no coinciden";
pub const CAPS_LOCK: &str = "Bloq Mayús activado";

pub fn subtitle(email: &str) -> String {
    format!("Bitwarden · {email}")
}

pub fn wrong(attempt: u8, of: u8) -> String {
    format!("Contraseña incorrecta (intento {attempt} de {of})")
}

/// Derived: the preview names the inactivity lock in the same place.
pub fn locks_after(minutes: u32) -> String {
    format!("Se bloquea tras {minutes} min sin uso")
}
