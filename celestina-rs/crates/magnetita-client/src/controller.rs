//! The desktop app's plugin table and the bus actions a click queues.

use magnetita_core::MediaAction;

/// The plugins the Settings surface shows, in order: (D-Bus key, Spanish label).
pub const PLUGINS: [(&str, &str); 12] = [
    ("battery", "Bater\u{ed}a"),
    ("notifications", "Notificaciones del m\u{f3}vil"),
    ("clipboard", "Portapapeles"),
    ("share", "Compartir archivos"),
    ("findmyphone", "Sonar el m\u{f3}vil"),
    ("media", "Control de medios"),
    ("contacts", "Contactos"),
    ("sms", "Mensajes SMS"),
    ("telephony", "Llamadas"),
    ("commands", "\u{d3}rdenes desde el m\u{f3}vil"),
    ("input", "Trackpad y teclado"),
    ("media_notifications", "Notificaciones de reproducci\u{f3}n"),
];

pub enum ClientCommand {
    Pair(String),
    Unpair(String),
    Ring(String),
    CallAction(String, String),
    Media(String, MediaAction),
    Forget(String),
    SetPlugin(&'static str, bool),
    MirrorStart,
    MirrorStop,
    MirrorPair(String),
    MirrorOption(String, String),
}

impl ClientCommand {
    /// Runs the bus call, logging a failure; true when the settings snapshot is stale and must be re-read.
    pub fn run(self) -> bool {
        let refresh_settings = matches!(&self, Self::Forget(_) | Self::SetPlugin(_, _));
        let result = match self {
            Self::Pair(id) => crate::devices::request_pair(&id),
            Self::Unpair(id) => crate::devices::unpair(&id),
            Self::Ring(id) => crate::devices::ring(&id),
            Self::CallAction(id, action) => crate::devices::call_action(&id, &action),
            Self::Media(id, action) => crate::devices::media_action(&id, action),
            Self::Forget(id) => crate::devices::forget(&id),
            Self::SetPlugin(plugin, enabled) => crate::devices::set_plugin(plugin, enabled),
            Self::MirrorStart => crate::devices::mirror_start(),
            Self::MirrorStop => crate::devices::mirror_stop(),
            Self::MirrorPair(code) => crate::devices::mirror_pair(&code),
            Self::MirrorOption(key, value) => crate::devices::mirror_set_option(&key, &value),
        };
        if let Err(error) = result {
            eprintln!("magnetita: D-Bus action failed: {error}");
        }
        refresh_settings
    }
}
