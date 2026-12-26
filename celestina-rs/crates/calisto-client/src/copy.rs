// language-contract: product-copy
//! Spanish texts a page shows when the client cannot do something (comments stay English).

use crate::client::{CallError, Link};
use crate::proto::{ErrorCode, Reason, ResultStatus};

/// One line telling the person what Calisto's link is.
#[must_use]
pub fn link(link: Link) -> &'static str {
    match link {
        Link::Absent => "Calisto no está instalado o no ha arrancado en esta sesión.",
        Link::Stopped => "Calisto no responde. Se volverá a intentar solo.",
        Link::Disabled => "Calisto está apagado con su interruptor de seguridad.",
        Link::ReadOnly => "Calisto está en modo solo lectura: se puede mirar, no cambiar.",
        Link::Ready => "Calisto está listo.",
        Link::Incompatible => {
            "Esta versión de Calisto no se entiende con la aplicación. Actualiza una de las dos."
        }
    }
}

/// Why a change did not go through, for a notice or a modal.
#[must_use]
pub fn call_error(error: &CallError) -> String {
    match error {
        CallError::Unreachable(state) => link(*state).to_owned(),
        CallError::Dropped => "Se cortó la conexión con Calisto. No sabemos si el cambio llegó a hacerse: mira el estado antes de repetirlo.".to_owned(),
        CallError::Timeout => "Calisto tardó demasiado en contestar. Mira el estado antes de repetir el cambio.".to_owned(),
        CallError::ReadOnly => "Esta versión de Calisto solo deja mirar, no cambiar nada.".to_owned(),
        CallError::Incompatible => link(Link::Incompatible).to_owned(),
        CallError::Service(err) => match err.code {
            ErrorCode::Unauthorized => "Calisto no te deja hacer este cambio.".to_owned(),
            ErrorCode::Busy => "Calisto está ocupado. Prueba otra vez en un momento.".to_owned(),
            ErrorCode::Unavailable => "Esta parte de Calisto no está disponible ahora.".to_owned(),
            _ => "Calisto no entendió la petición. Nada ha cambiado.".to_owned(),
        },
        CallError::Unexpected => "Calisto contestó algo que la aplicación no entiende. Nada ha cambiado que sepamos.".to_owned(),
        CallError::ChangeLost => "No se pudo confirmar el cambio porque se perdió la conexión que lo pidió. Se deshará solo.".to_owned(),
        CallError::Invalid(_) => "El cambio no es válido. Nada ha cambiado.".to_owned(),
        CallError::Write(_) => "No se pudo enviar el cambio a Calisto. Nada ha cambiado.".to_owned(),
    }
}

/// Why Calisto refused or failed an action, when the result carries a reason.
#[must_use]
pub fn reason(status: &ResultStatus, reason: Option<&Reason>) -> &'static str {
    match (status, reason) {
        (ResultStatus::Denied, _) => "Se denegó el permiso. Nada ha cambiado.",
        (ResultStatus::NoAgent, _) => {
            "No hay ninguna ventana de autorización disponible. Nada ha cambiado."
        }
        (_, Some(Reason::Disabled)) => "Calisto tiene los cambios apagados.",
        (_, Some(Reason::InvalidTarget)) => "Calisto no acepta ese cambio.",
        (_, Some(Reason::TooLarge)) => "El ajuste es demasiado grande para tocarlo desde aquí.",
        (_, Some(Reason::ChangedSince)) => {
            "Algo cambió el ajuste mientras tanto. Nada se ha tocado."
        }
        (_, Some(Reason::Changed)) => "El paquete cambió, vuelve a revisarlo. No se aprobó nada.",
        (_, Some(Reason::TypedMismatch)) => {
            "El nombre escrito no es el del paquete. No se aprobó nada."
        }
        (_, Some(Reason::NotPending)) => "Esa revisión ya no está pendiente. Nada ha cambiado.",
        (_, Some(Reason::Io)) => "Calisto no pudo escribir el ajuste. Nada ha cambiado.",
        (_, Some(Reason::Bus)) => {
            "Calisto no pudo hablar con el servicio del sistema. Nada ha cambiado."
        }
        (_, Some(Reason::Busy)) => "Calisto está con otra tarea. Prueba cuando termine.",
        (_, Some(Reason::X11Required)) => {
            "Esta aplicación necesita X11 y no se puede aislar. Nada ha cambiado."
        }
        (_, Some(Reason::ShellExec)) => {
            "Su entrada del menú es una orden de terminal y no se puede aislar. Nada ha cambiado."
        }
        (_, Some(Reason::FlatpakId)) => {
            "Ya hay una aplicación Flatpak con ese identificador. Nada ha cambiado."
        }
        (_, Some(Reason::ForbiddenPath)) => "Calisto no permite dar esa carpeta. Nada ha cambiado.",
        (_, Some(Reason::NotOffered)) => "Calisto no ofrece ese permiso. Nada ha cambiado.",
        (_, Some(Reason::Exists)) => "Ya existe. Nada ha cambiado.",
        (_, Some(Reason::NoUpdate)) => "No hay ninguna versión a la que cambiar.",
        (_, Some(Reason::Appimage)) => {
            "Es el perfil de un AppImage: quita el AppImage. Nada ha cambiado."
        }
        _ => "Calisto no pudo hacer el cambio.",
    }
}
