// language-contract: product-copy
//! Every Spanish text of the window (comments stay English); the preview's copy, word for word.

use calisto_client::{Exposure, ReviewState, SensorKind, SensorVia, Severity};

pub const APP_NAME: &str = "Barita";

/// The count with its noun in the singular or the plural.
pub fn plural(count: u32, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// A day of the month and the month (1 to 12) as the preview writes them.
pub fn date(day: i64, month: i64) -> String {
    let name = usize::try_from(month - 1)
        .ok()
        .and_then(|index| MONTHS.get(index))
        .copied()
        .unwrap_or("");
    format!("{day} {name}")
}

/// [`date`] with the time of day.
pub fn date_time(day: i64, month: i64, hour: i64, minute: i64) -> String {
    format!("{}, {hour:02}:{minute:02}", date(day, month))
}

/// How long ago, from a count of minutes, in minutes, hours or days.
pub fn ago(minutes: i64) -> String {
    let minutes = minutes.max(1);
    if minutes < 60 {
        format!("hace {minutes} min")
    } else if minutes < 1440 {
        format!("hace {} h", (minutes + 30) / 60)
    } else {
        let days = (minutes + 720) / 1440;
        format!("hace {days} {}", if days == 1 { "día" } else { "días" })
    }
}

pub mod section {
    pub const SUMMARY: &str = "Resumen";
    pub const VULNERABILITIES: &str = "Vulnerabilidades";
    pub const SENSORS: &str = "Cámara y micro";
    pub const PERMISSIONS: &str = "Permisos";
    pub const REVIEWS: &str = "AUR";
    pub const CONNECTIONS: &str = "Conexiones";
    pub const LISTENERS: &str = "Puertos";
    pub const SERVICES: &str = "Inicio";
    pub const DRIFT: &str = "Cambios";
}

pub mod summary {
    use super::plural;

    pub const NOT_READ: &str = "Sin datos";
    pub const HINT: &str = "Barita solo mira. Lo único que puede cambiar son los permisos de Flatpak y de los portales, y cada cambio se puede deshacer.";
    pub const SENSORS_IDLE: &str = "Nada en uso";
    pub const BOOT_NOTE: &str = "arrancan sin que nadie lo pida";
    pub const READ_ONLY: &str = "Calisto · solo lectura";
    pub const READY: &str = "Calisto · listo";

    pub fn vulnerabilities(fixable: u32, total: u32) -> String {
        format!(
            "{fixable} con arreglo disponible · {} sin arreglo",
            total.saturating_sub(fixable)
        )
    }

    pub fn data_of(day: &str) -> String {
        format!("Datos del {day}")
    }

    pub fn broad(count: u32) -> String {
        format!(
            "{} con permisos amplios",
            plural(count, "aplicación", "aplicaciones")
        )
    }

    pub fn orphans(count: u32) -> String {
        plural(count, "ajuste huérfano", "ajustes huérfanos")
    }

    pub fn packages(count: u32, pending: u32) -> String {
        if pending == 0 {
            format!("{}, todos revisados", plural(count, "paquete", "paquetes"))
        } else {
            format!(
                "{} · {pending} sin revisar",
                plural(count, "paquete", "paquetes")
            )
        }
    }

    pub fn open_to_network(count: u32) -> String {
        format!("{count} abiertos a la red")
    }

    pub fn ports_and_local(ports: &str, local: u32) -> String {
        if ports.is_empty() {
            format!("{local} locales")
        } else {
            format!("{ports} · {local} locales")
        }
    }

    pub fn talked(apps: u32, destinations: u32) -> String {
        format!(
            "{} {} con {} hoy",
            plural(apps, "aplicación", "aplicaciones"),
            if apps == 1 { "habló" } else { "hablaron" },
            plural(destinations, "destino", "destinos")
        )
    }

    pub const LEARNING: &str = "aprendiendo lo habitual";
    pub const NONE_NEW: &str = "ninguno nuevo";

    pub fn new_destinations(count: u32, app: Option<&str>) -> String {
        let text = plural(count, "destino nuevo", "destinos nuevos");
        match app {
            Some(app) => format!("{text} de {app}"),
            None => text,
        }
    }

    pub fn services(system: u32, user: u32) -> String {
        format!("{system} servicios de sistema · {user} de usuario")
    }

    pub fn drift(count: u32) -> String {
        format!("{} en las últimas 24 h", plural(count, "cambio", "cambios"))
    }

    pub fn last_drift(title: &str, subject: &str) -> String {
        format!("el último: {} {subject}", title.to_lowercase())
    }

    pub fn since(ago: &str) -> String {
        format!("desde {ago}")
    }
}

pub mod status {
    use super::plural;

    pub fn vulnerabilities(fixable: u32, total: u32) -> String {
        format!(
            "{fixable} con arreglo disponible · {} sin arreglo",
            total.saturating_sub(fixable)
        )
    }

    pub fn sensors(in_use: u32) -> String {
        if in_use == 0 {
            "Nada en uso".to_owned()
        } else {
            format!("{in_use} en uso ahora")
        }
    }

    pub fn reviews(count: u32, pending: u32) -> String {
        if pending == 0 {
            format!("{}, todos revisados", plural(count, "paquete", "paquetes"))
        } else {
            format!(
                "{} · {pending} sin revisar",
                plural(count, "paquete", "paquetes")
            )
        }
    }

    /// The AUR page's line when reviews wait for the person.
    pub fn reviews_waiting(count: u32, waiting: u32) -> String {
        format!(
            "{} · {}",
            plural(count, "paquete", "paquetes"),
            super::reviews::waiting(waiting)
        )
    }

    pub fn listeners(network: u32, local: u32) -> String {
        format!("{network} abiertos a la red · {local} locales")
    }

    pub fn services(system: u32, user: u32) -> String {
        format!("{system} servicios de sistema · {user} de usuario")
    }

    pub fn drift(count: u32) -> String {
        if count == 0 {
            "Sin cambios".to_owned()
        } else {
            format!("{} en las últimas 24 h", plural(count, "cambio", "cambios"))
        }
    }
}

pub mod vulnerabilities {
    pub const SEARCH: &str = "Buscar paquete o CVE";
    pub const ALL: &str = "Todas";
    pub const WITH_FIX: &str = "Con arreglo";
    pub const WITHOUT_FIX: &str = "Sin arreglo";
    pub const PACKAGE: &str = "Paquete";
    pub const INSTALLED: &str = "Instalado";
    pub const FIX: &str = "Arreglo";
    pub const SEVERITY: &str = "Gravedad";
    pub const ADVISORY: &str = "Aviso";
    pub const NO_FIX: &str = "sin arreglo";
    pub const NO_MATCH: &str = "Nada coincide con la búsqueda.";
    pub const NOTHING_TO_INSTALL: &str = "Ningún paquete tiene un arreglo pendiente de instalar.";

    pub fn count(shown: usize, total: usize) -> String {
        format!(
            "{shown} de {total} {}",
            if total == 1 { "aviso" } else { "avisos" }
        )
    }

    pub fn note(day_time: &str) -> String {
        format!("Lista de avisos de Arch del {day_time}. Arch la actualiza sin regularidad; solo avisan los que tienen arreglo.")
    }

    pub fn detail_title(package: &str, kind: &str) -> String {
        format!("{package} · {kind}")
    }

    pub fn detail_fix(source: &str, fixed: Option<&str>) -> String {
        match fixed {
            Some(version) => format!("{source} · se arregla en {version}; actualiza el sistema"),
            None => format!("{source} · Arch aún no ha publicado un arreglo"),
        }
    }

    /// The preview's Spanish for a CVE class; unknown classes stay as Arch wrote them.
    pub fn kind(word: &str) -> &str {
        match word {
            "denial of service" => "denegación de servicio",
            "information disclosure" => "fuga de información",
            "arbitrary code execution" => "ejecución de código",
            "arbitrary command execution" => "ejecución de órdenes",
            "directory traversal" => "salto de directorio",
            "signature forgery" => "firma falsificada",
            "multiple issues" => "varios fallos",
            "certificate verification bypass" => "certificado sin verificar",
            "arbitrary filesystem access" => "acceso a archivos",
            "unknown" => "sin clasificar",
            other => other,
        }
    }
}

pub fn severity(severity: &Severity) -> &'static str {
    match severity {
        Severity::Critical => "crítica",
        Severity::High => "alta",
        Severity::Medium => "media",
        Severity::Low => "baja",
        _ => "desconocida",
    }
}

pub mod sensors {
    use super::{SensorKind, SensorVia};

    pub const IN_USE: &str = "en uso";
    pub const HINT: &str = "Quién puede usarlos sin preguntar está en Permisos. Una aplicación que no está aislada puede usarlos siempre.";

    pub fn heading(kind: &SensorKind) -> &'static str {
        match kind {
            SensorKind::Microphone => "Micrófono",
            SensorKind::Camera => "Cámara",
            _ => "Pantalla",
        }
    }

    pub fn idle(kind: &SensorKind) -> &'static str {
        match kind {
            SensorKind::Microphone => "Nada lo usa ahora",
            SensorKind::Camera => "Nada la usa ahora",
            _ => "Nada la está compartiendo",
        }
    }

    pub fn uses(app: &str, kind: &SensorKind) -> String {
        let what = match kind {
            SensorKind::Microphone => "el micrófono",
            SensorKind::Camera => "la cámara",
            _ => "la pantalla",
        };
        format!("{app} usa {what}")
    }

    pub fn via(via: &SensorVia) -> &'static str {
        match via {
            SensorVia::Pipewire => "por PipeWire",
            SensorVia::V4l2 => "por V4L2",
            SensorVia::Portal => "por el portal",
            _ => "por otra vía",
        }
    }

    /// `ago` is how long ago it began (`hace 12 min`), or `None` when the stamp cannot be read.
    pub fn detail(ago: Option<&str>, via: &SensorVia, pid: Option<u32>) -> String {
        let mut text = format!("desde {} · {}", ago.unwrap_or("ahora"), self::via(via));
        if let Some(pid) = pid {
            text.push_str(&format!(" · proceso {pid}"));
        }
        text
    }
}

pub mod reviews {
    use super::{plural, ReviewState};

    pub const PACKAGE: &str = "Paquete";
    pub const INSTALLED: &str = "Instalado";
    pub const APPROVED: &str = "Aprobado";
    pub const STATE: &str = "Estado";
    pub const ACCEPTED: &str = "Aceptaste";
    pub const NEVER: &str = "nunca";
    pub const NOTHING: &str = "nada";
    pub const BUILDS_ONLINE: &str = "compila con red";
    pub const EMPTY: &str = "Calisto no ha visto ningún paquete del AUR instalado con paru.";
    pub const HINT_TERMINAL: &str = "Los paquetes se revisan en la terminal, cuando paru los instala o actualiza. Aquí se ve qué aprobaste y cuándo.";
    pub const HINT_OUTSIDE: &str =
        "Un paquete instalado con otra herramienta queda fuera de Calisto y aparece «sin revisar».";

    // The page's group of reviews that wait for the person.
    pub const HINT_WINDOW: &str = "Calisto para la compilación de un paquete sin aprobar y lo deja aquí. Desde la terminal sigue funcionando como siempre.";
    pub const PENDING: &str = "Pendientes de revisar";
    pub const CHIP_SERIOUS: &str = "Con avisos serios";
    pub const CHIP_MILD: &str = "Solo leves";
    pub const CHIP_PAYLOAD: &str = "Permisos nuevos";
    pub const STOPPED_TITLE: &str = "Calisto detuvo la revisión";
    pub const STOPPED_SUB: &str =
        "Ahora no se pueden leer los paquetes pendientes. Se volverá a intentar solo.";

    pub fn pending_sub(version: &str, findings: &str) -> String {
        format!("{version} · Calisto paró la compilación · {findings}")
    }

    /// What a review found, in a few words.
    pub fn findings(serious: u32, mild: u32, payload: &[String]) -> String {
        if serious == 0 && mild == 0 && !payload.is_empty() {
            return format!(
                "permisos nuevos tras compilar: {}",
                payload
                    .iter()
                    .map(|kind| self::payload(kind))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        format!(
            "{} · {}",
            plural(serious, "aviso serio", "avisos serios"),
            plural(mild, "leve", "leves")
        )
    }

    pub fn waiting(count: u32) -> String {
        plural(count, "pendiente de revisar", "pendientes de revisar")
    }

    // The review sheet.
    pub const BACK: &str = "Volver";
    pub const VIEW_PKGBUILD: &str = "Ver PKGBUILD";
    pub const APPROVE: &str = "Aprobar";
    pub const REJECT: &str = "Rechazar";
    pub const RELOAD: &str = "Volver a revisar";
    pub const PACKAGE_BASE: &str = "Paquete base";
    pub const VERSION_TO_REVIEW: &str = "Versión a revisar";
    pub const LAST_APPROVED: &str = "Última versión aprobada";
    pub const MAINTAINER: &str = "Mantenedor";
    pub const REVIEW_MOMENT: &str = "Revisión";
    pub const BEFORE_BUILD: &str = "antes de compilar";
    pub const AFTER_BUILD: &str = "después de compilar";
    pub const HOSTS: &str = "Servidores de origen";
    pub const HOST_NEW: &str = "Nuevo";
    pub const HOST_KNOWN: &str = "Conocido";
    pub const NO_HOSTS: &str = "Este paquete no descarga de ningún servidor.";
    pub const SERIOUS: &str = "Avisos serios";
    pub const MILD: &str = "Avisos leves";
    pub const PAYLOAD_HEAD: &str = "Permisos que pide tras compilar";
    pub const PAYLOAD_SUB: &str =
        "Instala algo que corre con privilegios y no estaba en lo que aprobaste.";
    pub const FOOT_SERIOUS: &str =
        "Hay avisos serios. Escribir el nombre del paquete confirma que los leíste.";
    pub const FOOT_MILD: &str = "Solo hay avisos leves. Aprobar guarda esta versión en Calisto.";
    pub const FOOT_PAYLOAD: &str =
        "Aprobar añade estos permisos a lo que ya aprobaste de este paquete.";
    pub const CHANGED_TITLE: &str = "El paquete cambió mientras lo revisabas";
    pub const CHANGED_TEXT: &str = "Calisto compara el contenido al aprobar y ya no es el que viste. No se aprobó nada: vuelve a revisarlo.";
    pub const GONE_TITLE: &str = "Esta revisión ya no está pendiente";
    pub const GONE_TEXT: &str =
        "Se aprobó o se rechazó en otro sitio, o caducó. Vuelve a la lista para ver cómo quedó.";
    pub const STOPPED_SHEET: &str =
        "Calisto detuvo la revisión: ahora no se puede leer. Se volverá a intentar solo.";
    pub const LOADING: &str = "Buscando la revisión…";
    pub const READ_ONLY: &str =
        "Calisto está en solo lectura: puedes mirar la revisión, no resolverla.";
    pub const FOLDER_FAILED: &str = "No se pudo abrir la carpeta del paquete.";

    pub fn sheet_title(pkgbase: &str) -> String {
        format!("Revisar {pkgbase}")
    }

    pub fn hosts_more(count: u32) -> String {
        format!(
            "y {} más que Calisto no muestra",
            plural(count, "servidor", "servidores")
        )
    }

    pub fn warnings_more(count: u32) -> String {
        format!(
            "y {} más que Calisto no muestra",
            plural(count, "aviso", "avisos")
        )
    }

    pub fn reviewed(hash: &str) -> String {
        format!("Contenido revisado: sha256 {}", short_hash(hash))
    }

    /// The first and last four characters of a hash.
    pub fn short_hash(hash: &str) -> String {
        let chars: Vec<char> = hash.chars().collect();
        if chars.len() <= 10 {
            return hash.to_owned();
        }
        let head: String = chars[..4].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}…{tail}")
    }

    pub fn type_to_approve(pkgbase: &str) -> String {
        format!("Escribe {pkgbase} para aprobar")
    }

    pub fn terminal_only(pkgbase: &str) -> String {
        format!("Esta revisión tiene más servidores de los que Calisto aprueba desde una ventana. Para aprobarla usa en una terminal «calisto aur approve {pkgbase}». Aquí solo puedes rechazarla.")
    }

    pub fn approved(pkgbase: &str) -> String {
        format!("Aprobado: {pkgbase}. Calisto guardó la versión")
    }

    pub fn rejected(pkgbase: &str) -> String {
        format!("Rechazado: {pkgbase}. Calisto guardó tu decisión")
    }

    /// What a rule is called on the sheet.
    pub fn rule_title(word: &str) -> &str {
        match word {
            "maintainer_changed" => "Cambió el mantenedor",
            "source_host_new" => "Servidor de origen nuevo",
            "install_script_changed" => "Cambió el script de instalación",
            "obfuscation" => "Código ofuscado",
            "network_after_fetch" => "Usa la red después de descargar",
            "writes_outside" => "Escribe fuera de su carpeta",
            "srcinfo_mismatch" => "El .SRCINFO no coincide con el PKGBUILD",
            "unverified_source" => "Fuente sin verificar",
            "stale" => "Paquete abandonado",
            "first_review" => "Primera revisión",
            other => other,
        }
    }

    /// Why a rule matters, in one sentence.
    pub fn rule_why(word: &str) -> &str {
        match word {
            "maintainer_changed" => {
                "El paquete lo mantiene otra persona que la de la última versión aprobada."
            }
            "source_host_new" => {
                "Descarga de un servidor que Calisto no había visto en este paquete."
            }
            "install_script_changed" => {
                "El .install corre como root al instalar; es lo que más cuesta de vigilar."
            }
            "obfuscation" => "Texto codificado o comprimido que se ejecuta sin poder leerlo.",
            "network_after_fetch" => {
                "La compilación pide algo a internet cuando ya debería estar todo descargado."
            }
            "writes_outside" => "Toca rutas fuera de $srcdir y $pkgdir.",
            "srcinfo_mismatch" => "Lo que anuncia el paquete no es lo que el PKGBUILD hace.",
            "unverified_source" => {
                "No hay suma de comprobación ni commit fijado: lo descargado puede cambiar sin avisar."
            }
            "stale" => "Sin cambios desde hace mucho; nadie lo vigila.",
            "first_review" => "Es la primera vez que revisas este paquete.",
            _ => "Calisto marcó esta regla.",
        }
    }

    pub fn state(state: &ReviewState) -> &'static str {
        match state {
            ReviewState::Approved => "aprobado",
            ReviewState::Stale => "versión sin revisar",
            _ => "sin revisar",
        }
    }

    pub fn count(count: u32) -> String {
        plural(count, "paquete", "paquetes")
    }

    pub fn rule(word: &str) -> &str {
        match word {
            "first_review" => "primera revisión",
            "network_after_fetch" => "red al compilar",
            "unverified_source" => "fuente sin verificar",
            "stale" => "abandonado",
            "maintainer_changed" => "cambio de mantenedor",
            "source_host_new" => "servidor nuevo",
            "install_script_changed" => "script de instalación",
            "obfuscation" => "código ofuscado",
            "writes_outside" => "escribe fuera",
            "srcinfo_mismatch" => ".SRCINFO no coincide",
            other => other,
        }
    }

    pub fn payload(word: &str) -> &str {
        match word {
            "dkms" => "módulo DKMS",
            "setuid" => "setuid",
            "systemd_unit" => "servicio",
            "pacman_hook" => "hook de pacman",
            "udev_rule" => "regla udev",
            "polkit" => "polkit",
            "sudoers" => "sudoers",
            "pam" => "PAM",
            "dbus_system_service" => "servicio D-Bus",
            "kernel_module" => "módulo del kernel",
            "etc_file" => "archivos en /etc",
            "install_scriptlet" => "script .INSTALL",
            other => other,
        }
    }
}

pub mod listeners {
    use super::Exposure;

    pub const UNIDENTIFIED: &str = "Sin identificar";
    pub const HINT: &str = "Solo se identifican tus procesos. Los de otros usuarios y los del sistema llegarán con calistod (fase F4).";
    pub const HINT_FULL: &str =
        "Con calistod todos los puertos tienen dueño, también los del sistema.";
    pub const SYSTEM: &str = "Del sistema";
    pub const EMPTY: &str = "Ningún puerto está a la escucha.";

    pub fn heading(exposure: &Exposure) -> &'static str {
        match exposure {
            Exposure::Any => "Abiertos a cualquier red",
            Exposure::Lan => "Abiertos a la red local",
            _ => "Solo desde este equipo",
        }
    }

    pub fn many(ports: &[String], open: bool, protos: &str) -> String {
        if open {
            ports.join(", ")
        } else {
            let shown: Vec<&str> = ports.iter().take(4).map(String::as_str).collect();
            format!("puertos {}… · {protos}", shown.join(", "))
        }
    }

    pub fn process(pid: u32) -> String {
        format!("proceso {pid}")
    }
}

pub mod services {
    pub const SEARCH: &str = "Buscar por nombre, descripción o paquete";
    pub const AT_BOOT: &str = "Al inicio";
    pub const ALL: &str = "Todas";
    pub const SYSTEM_LABEL: &str = "Del sistema";
    pub const USER_LABEL: &str = "De usuario";
    pub const UNIT: &str = "Unidad";
    pub const PACKAGE: &str = "Paquete";
    pub const SCOPE: &str = "Ámbito";
    pub const SYSTEM: &str = "Sistema";
    pub const USER: &str = "Usuario";
    pub const NO_PACKAGE: &str = "sin paquete";
    pub const NO_MATCH: &str = "Nada coincide con la búsqueda.";
    pub const NOT_ALONE: &str = " · no arranca sola";
    pub const PROTECTED_TIP: &str = "Protegida: Calisto nunca actuará sobre ella";
    pub const NOBODY_ASKS: &str = "Nada la pide";
    pub const OPEN_IN_HEMATITA: &str = "Abrir en Hematita";
    pub const NOTE: &str = "Elige una unidad para desactivarla, enmascararla o detenerla. Iniciar y reiniciar se hace en Hematita.";
    pub const HEMATITA_FAILED: &str = "No se pudo abrir Hematita.";

    pub const DISABLE: &str = "Desactivar";
    pub const MASK: &str = "Enmascarar";
    pub const STOP: &str = "Detener hasta reiniciar";
    pub const UNDO: &str = "Deshacer";
    pub const PROTECTED_BY_NAME: &str = "Protegida: Calisto nunca actuará sobre ella.";
    pub const PROTECTED_RULE_TIP: &str = "Protegida: otras unidades protegidas la necesitan";
    pub const CHANGED_TIP: &str = "Cambiada con Calisto";
    pub const HAND_MASKED: &str =
        "Enmascarada fuera de Calisto. Para quitar la máscara: Hematita o systemctl unmask.";
    pub const STATIC_NOTE: &str = "Estática: arranca porque otra unidad la pide, no por sí misma. Desactivar no cambiaría nada; enmascarar sí.";
    pub const NOTHING_TO_DISABLE: &str = "Ya no arranca sola: no hay nada que desactivar.";
    pub const RUNNING: &str = "en marcha";
    pub const STOPPED: &str = "parada";
    // Copy not in the preview: the look-only Inicio (a Calisto without unit actions), in the tone of
    // the client's `ReadOnly` copy.
    pub const LOOK_ONLY: &str = "Para cambiar unidades desde aquí hace falta Calisto 0.6.";

    // The unit dialogs (the preview's `unitDialog`, `unitWait` and `unitOutcome`).
    pub const LEAD_DISABLE: &str =
        "Dejará de arrancar sola. Otra unidad que la necesite todavía puede arrancarla.";
    pub const LEAD_MASK: &str =
        "Nada podrá arrancarla: ni otra unidad, ni un socket, ni tú a mano, hasta que lo deshagas.";
    pub const LEAD_STOP: &str =
        "Se para ahora. Vuelve a arrancar en el próximo inicio, o antes si algo la pide.";
    pub const GROUP_DISABLE: &str = "Se desactiva";
    pub const GROUP_MASK: &str = "Se enmascara";
    pub const GROUP_STOP: &str = "Se para";
    pub const NOW: &str = "Pararla también ahora";
    pub const NOW_STOPPED: &str = "Pararla también ahora (ya está parada)";
    pub const STOPS_WITH: &str = "Se pararán con ella";
    pub const CANNOT_START: &str = "No podrán arrancar";
    pub const PASSWORD_SYSTEM: &str = "Es del sistema: Celestina te pedirá la contraseña.";
    pub const PASSWORD_USER: &str = "Es tuya: no hace falta contraseña.";
    pub const OK_STOP: &str = "Detener";
    pub const CANCEL: &str = "Cancelar";
    pub const UNDERSTOOD: &str = "Entendido";
    pub const WAITING: &str = "Esperando tu contraseña…";
    pub const WAIT_NOTE: &str = "Celestina te la pide en su propia ventana. Calisto no la ve.";
    pub const DENIED: &str = "Cancelado: nada ha cambiado";
    pub const NO_AGENT_TITLE: &str = "Nadie pidió la contraseña";
    pub const NO_AGENT_TEXT: &str = "No hay ningún programa de la sesión que pida contraseñas ahora mismo, así que systemd no pudo preguntarte. Nada ha cambiado.";
    pub const NO_AGENT_HINT: &str = "En una terminal, Calisto la pide él mismo:";
    pub const FAILED_TEXT: &str =
        "systemd rechazó el cambio. Calisto deshizo lo que alcanzó a hacer: todo está como antes.";
    pub const UNDO_FAILED_TITLE: &str = "No se pudo deshacer";
    pub const CHANGED_SINCE_TEXT: &str = "La unidad ya no está como la dejó Calisto: alguien la cambió después. Calisto no la toca para no pisar ese cambio.";
    pub const MANUAL_HINT: &str = "Si aun así quieres volver atrás, estas órdenes lo hacen a mano:";
    // Copy not in the preview: the dry run's wait, a change that was already made and the links an
    // undone disable did not recreate as they were.
    pub const CALCULATING: &str = "Calculando lo que cambiaría…";
    pub const INSTALL_DIFFERS: &str =
        "Los enlaces que se han vuelto a crear no son los de antes: míralos en Hematita.";

    pub fn dialog_title(kind: &str, unit: &str) -> String {
        match kind {
            "mask" => format!("¿Enmascarar {unit}?"),
            "stop" => format!("¿Detener {unit} hasta reiniciar?"),
            _ => format!("¿Desactivar {unit}?"),
        }
    }

    pub fn wait_title(kind: &str, unit: &str) -> String {
        match kind {
            "mask" => format!("Enmascarar {unit}"),
            "stop" => format!("Detener {unit}"),
            _ => format!("Desactivar {unit}"),
        }
    }

    pub fn undoing_title(unit: &str) -> String {
        format!("Deshaciendo el cambio de {unit}")
    }

    pub fn failed_title(kind: &str, unit: &str) -> String {
        match kind {
            "mask" => format!("No se pudo enmascarar {unit}"),
            "stop" => format!("No se pudo detener {unit}"),
            _ => format!("No se pudo desactivar {unit}"),
        }
    }

    pub fn failed_detail(reason: &str) -> String {
        format!("failed ({reason})")
    }

    pub fn include(unit: &str) -> String {
        format!("Incluir {unit}")
    }

    /// What a trigger does once the unit is off, by the kind of trigger.
    pub fn trigger_note(unit: &str) -> String {
        let when = if unit.ends_with(".socket") {
            " cuando alguien la usa"
        } else if unit.ends_with(".timer") {
            " a su hora"
        } else {
            ""
        };
        format!("La vuelve a arrancar{when}. Incluirla en el cambio.")
    }

    pub fn boot_line(units: &[String], more: u32) -> String {
        format!(
            "Ya no arrancará al inicio: la pedía {}.",
            listed(units, more)
        )
    }

    pub fn without_triggers(units: &[String], more: u32) -> String {
        format!(
            "Sin {}, volverá a arrancar en cuanto alguien la use.",
            listed(units, more)
        )
    }

    /// `a, b` and, when Calisto cut the list, the "and N more" form.
    pub fn listed(units: &[String], more: u32) -> String {
        if more > 0 {
            format!("{} y {more} más", units.join(", "))
        } else {
            units.join(", ")
        }
    }

    pub fn more(count: usize) -> String {
        format!("y {count} más")
    }

    /// The notice after a change: «avahi-daemon.service: desactivada y parada».
    pub fn applied(unit: &str, kind: &str, and_stop: bool) -> String {
        format!(
            "{unit}: {}{}",
            done(kind),
            if and_stop { " y parada" } else { "" }
        )
    }

    pub fn already(unit: &str) -> String {
        format!("{unit}: ya estaba así, no ha cambiado nada")
    }

    pub fn undone(unit: &str) -> String {
        format!("{unit}: vuelve a estar como antes")
    }

    pub fn count(shown: usize, total: usize) -> String {
        format!("{shown} de {total} unidades")
    }

    /// The preview's `ENABLED_ES`; a word it does not know is shown as Calisto sent it.
    pub fn enabled(word: &str) -> String {
        match word {
            "enabled" => "activada",
            "enabled-runtime" => "activada hasta reiniciar",
            "disabled" => "desactivada",
            "static" => "estática",
            "indirect" => "indirecta",
            "masked" => "enmascarada",
            "masked-runtime" => "enmascarada hasta reiniciar",
            "generated" => "generada",
            "alias" => "alias",
            "linked" => "enlazada",
            other => other,
        }
        .to_owned()
    }

    /// What Calisto did, as a past participle: «desactivada», «enmascarada», «parada».
    pub fn done(kind: &str) -> &'static str {
        match kind {
            "mask" => "enmascarada",
            "stop" => "parada",
            _ => "desactivada",
        }
    }

    pub fn joined(names: &[String]) -> String {
        match names {
            [] => String::new(),
            [only] => only.clone(),
            [rest @ .., last] => format!("{} y {last}", rest.join(", ")),
        }
    }

    /// Protected by the rule: the names (`more` counts those Calisto did not list).
    pub fn protected_by_rule(names: &[String], more: u32) -> String {
        let list = if more > 0 {
            format!("{} y {more} más", names.join(", "))
        } else {
            joined(names)
        };
        format!("Protegida: la necesitan {list}. Pararla o enmascararla los tumbaría.")
    }

    pub fn triggered_by(units: &[String]) -> String {
        format!("La arranca: {}", units.join(", "))
    }

    /// The «mine» line: `kind` is `disable`, `mask` or `stop`; `via` names the unit whose change
    /// took this one along, `also` the others changed with it.
    pub fn mine(
        kind: &str,
        and_stop: bool,
        at: &str,
        via: Option<&str>,
        also: &[String],
    ) -> String {
        let word = done(kind);
        let mut word = word.to_owned();
        if let Some(first) = word.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let mut text = format!(
            "{word}{} con Calisto · {at}",
            if and_stop { " y parada" } else { "" }
        );
        if let Some(via) = via {
            text.push_str(&format!(" · junto con {via}"));
        } else if !also.is_empty() {
            text.push_str(&format!(" · también {}", also.join(", ")));
        }
        text
    }

    /// The row's sub line for a unit Calisto changed.
    pub fn changed(unit: &str, kind: &str) -> String {
        format!("{unit} · {} con Calisto", done(kind))
    }

    pub fn required_by(units: &[String], more: u32) -> String {
        let extra = usize::try_from(more).unwrap_or(0) + units.len().saturating_sub(4);
        let shown: Vec<&str> = units.iter().take(4).map(String::as_str).collect();
        if extra > 0 {
            format!("La piden: {} y {extra} más", shown.join(", "))
        } else {
            format!("La piden: {}", shown.join(", "))
        }
    }

    pub fn listens(addresses: &[String]) -> String {
        format!("Escucha en: {}", addresses.join(", "))
    }
}

pub mod drift {
    pub const MARK_ALL: &str = "Marcar todo como visto";
    pub const MARK_ONE: &str = "Marcar como visto";
    pub const UNDO: &str = "Deshacer";
    pub const EMPTY_TITLE: &str = "Nada nuevo";
    pub const EMPTY_TEXT: &str = "Calisto no ha visto servicios, puertos, arranques ni permisos nuevos en los últimos 30 días.";
    pub const HINT: &str = "Un cambio deja la lista a los 30 días o cuando lo marcas como visto. Los puertos locales no cuentan.";
    pub const MARKED_ONE: &str = "Cambio marcado como visto";
    pub const UNDONE: &str = "Cambio deshecho";
    pub const NOT_ALLOWED: &str = "Esta versión de Calisto solo deja mirar, no cambiar nada.";

    pub fn heading(count: u32) -> String {
        format!(
            "{} desde que Calisto empezó a mirar",
            super::plural(count, "cambio", "cambios")
        )
    }

    pub fn marked_many(count: u32) -> String {
        format!(
            "{} como visto",
            super::plural(count, "cambio marcado", "cambios marcados")
        )
    }

    pub fn kind(kind: &calisto_client::DriftKind) -> &'static str {
        use calisto_client::DriftKind as K;
        match kind {
            K::UnitAdded => "Servicio nuevo",
            K::UnitEnabled => "Servicio activado",
            K::ListenerAdded => "Puerto nuevo",
            K::AutostartAdded => "Arranque automático nuevo",
            K::ForeignPackageAdded => "Paquete de fuera de los repositorios",
            K::SetuidAdded => "Archivo setuid nuevo",
            K::PermissionGranted => "Permiso concedido",
            _ => "Cambio nuevo",
        }
    }

    pub fn icon(kind: &calisto_client::DriftKind) -> &'static str {
        use calisto_client::DriftKind as K;
        match kind {
            K::UnitAdded => "toolbox",
            K::UnitEnabled => "power",
            K::ListenerAdded => "globe",
            K::AutostartAdded => "media-play",
            K::ForeignPackageAdded => "package",
            K::SetuidAdded | K::PermissionGranted => "key",
            _ => "circle-alert",
        }
    }

    /// The subject as the preview writes it: a listener is `port PROTO · who`, the rest are quoted.
    pub fn subject(kind: &calisto_client::DriftKind, subject: &str) -> String {
        if matches!(kind, calisto_client::DriftKind::ListenerAdded) {
            let mut parts = subject.splitn(3, ':');
            let proto = parts.next().unwrap_or_default().to_uppercase();
            let port = parts.next().unwrap_or_default();
            return match parts.next() {
                Some(who) if who != "-" && !who.is_empty() => format!("{port} {proto} · {who}"),
                _ => format!("{port} {proto} · sin identificar"),
            };
        }
        format!("«{subject}»")
    }

    pub fn detail(detail: &str) -> &str {
        match detail {
            "enabled, starts at boot" => "activado, arranca al inicio",
            "new open port" => "abierto a la red",
            other => other,
        }
    }
}

pub mod states {
    pub const ABSENT_TITLE: &str = "Calisto no está instalado";
    pub const ABSENT_TEXT: &str = "Barita enseña lo que Calisto ve en este equipo. Sin Calisto no hay nada que mostrar; el resto de la suite no cambia.";
    pub const STOPPED_TITLE: &str = "El servicio de Calisto no está en marcha";
    pub const STOPPED_TEXT: &str = "Barita se conecta sola en cuanto arranque. Para arrancarlo:";
    pub const STOPPED_COMMAND: &str = "systemctl --user start calisto-session";
    pub const COPY_COMMAND: &str = "Copiar orden";
    pub const COPIED: &str = "Orden copiada";
    pub const DISABLED_TITLE: &str = "Calisto está desactivado";
    pub const DISABLED_TEXT: &str = "El interruptor de emergencia está puesto y ninguna área informa. Para volver a activarlo, borra este archivo:";
    pub const DISABLED_FILE: &str = "/etc/calisto/disabled";
    pub const NEWER_TITLE: &str = "Este Calisto es más nuevo que Barita";
    pub const NEWER_TEXT: &str = "El servicio habla una versión del protocolo que esta Barita no conoce. Actualiza Celestina.";
    pub const LOADING: &str = "Calisto está leyendo esta área…";
    pub const OTHER_AREAS: &str = "Las demás áreas siguen funcionando.";
    pub const AREA_OFF_TITLE: &str = "Esta área está apagada";
    pub const AREA_OFF_TEXT: &str =
        "Calisto la tiene desactivada en su configuración. Las demás áreas siguen funcionando.";

    pub fn unreadable(title: &str) -> String {
        format!("No se puede leer «{title}»")
    }

    pub fn calisto_says(reason: &str) -> String {
        format!("Calisto dice: {reason}")
    }

    pub const NO_REASON: &str = "Calisto no ha podido leerla ahora.";
}

pub mod connections {
    use super::plural;
    use calisto_client::{AppKind, Proto};

    pub const GROUP_APPS: &str = "Aplicaciones";
    pub const GROUP_SERVICES: &str = "Servicios";
    pub const GROUP_NONE: &str = "Sin aplicación reconocida";
    pub const UNRESOLVED_NAME: &str = "Programas sin nombre exacto";
    pub const UNRESOLVED_LINE: &str = "Calisto no pudo leer su ejecutable con certeza";
    pub const BACK: &str = "Volver a la lista";
    pub const NEW: &str = "Nuevos";
    pub const KNOW_ALL: &str = "Los conozco todos";
    pub const KNOW_ONE: &str = "Lo conozco";
    pub const TODAY: &str = "Destinos de hoy";
    pub const SEARCH: &str = "Buscar un destino";
    pub const LOADING_DESTINATIONS: &str = "Leyendo los destinos…";
    pub const DESTINATIONS_UNAVAILABLE: &str = "Ahora no se pueden leer.";
    pub const NO_MATCH: &str = "Ningún destino coincide.";
    pub const NOTICES: &str = "Avisos";
    pub const NOTIFY_TITLE: &str = "Avisar de destinos nuevos";
    pub const NOTIFY_SUB: &str =
        "Un solo aviso agrupado cuando hable con sitios que no había usado";
    pub const HOW: &str = "Cómo la reconoce Calisto";
    pub const NO_PACKAGE: &str = "no es de ningún paquete";
    pub const IN_FLATPAK: &str = "dentro de su Flatpak";
    pub const LOOPBACK_SUB: &str = "Se cuentan y no se listan";
    pub const NOT_AN_APP: &str = "No es de ninguna aplicación conocida";
    pub const HINT: &str =
        "Calisto ve a dónde se conecta, no qué envía. Con F4 solo mira: no bloquea nada.";
    pub const CHIP_NEW: &str = "nuevo";
    pub const CHIP_NO_NAME: &str = "sin nombre";
    pub const CHIP_LAN: &str = "red local";
    pub const CHIP_MULTICAST: &str = "difusión local";
    pub const LEARNING: &str = "aprendiendo";
    pub const READ_ONLY_LINE: &str =
        "Calisto está en modo solo lectura: se pueden mirar las conexiones, no cambiar los avisos.";

    pub const ABSENT_TITLE: &str = "Falta el servicio de sistema de Calisto";
    pub const ABSENT_TEXT: &str = "Las conexiones las ve calistod, que corre aparte con permisos del sistema. Las demás áreas de Barita no lo necesitan. Para arrancarlo:";
    pub const SERVICE_COMMAND: &str = "sudo systemctl enable --now calistod";
    pub const OFF_TITLE: &str = "La vista de red está desactivada";
    pub const OFF_TEXT: &str = "El interruptor de emergencia está puesto: calistod no mira nada. Para volver a activarla, borra este archivo y reinicia el servicio:";
    pub const OFF_FILE: &str = "/etc/calisto/disabled";
    pub const DENIED_TITLE: &str = "Esta sesión no puede ver las conexiones";
    pub const DENIED_TEXT: &str = "Calisto solo las enseña a quien está sentado delante del equipo: una sesión local y activa. Por SSH o con la sesión bloqueada no responde.";
    pub const OLD_TITLE: &str = "Este Calisto no ve las conexiones";
    pub const OLD_TEXT: &str = "El Calisto instalado todavía no sabe leer las conexiones de red. Actualízalo para verlas; el resto de Barita sigue igual.";
    pub const EMPTY_TITLE: &str = "Todavía no hay conexiones";
    pub const EMPTY_TEXT: &str = "calistod acaba de arrancar. Las conexiones aparecen aquí en cuanto una aplicación abre la primera.";
    pub const UNREADABLE: &str = "No se pueden leer las conexiones";
    pub const STILL_WORKS: &str =
        "La red funciona igual: Calisto solo mira. Las demás áreas siguen funcionando.";

    pub fn status(apps: u32, destinations: u32, new: u32, learning: bool) -> String {
        let mut line = format!(
            "{} · {} hoy",
            plural(apps, "aplicación", "aplicaciones"),
            plural(destinations, "destino", "destinos")
        );
        if new > 0 {
            line.push_str(" · ");
            line.push_str(&plural(new, "nuevo", "nuevos"));
        } else if learning {
            line.push_str(" · ");
            line.push_str(LEARNING);
        }
        line
    }

    pub fn destinations(count: u32, muted: bool) -> String {
        let text = plural(count, "destino", "destinos");
        if muted {
            format!("{text} · sin avisos")
        } else {
            text
        }
    }

    pub fn new_chip(count: u32) -> String {
        plural(count, "nuevo", "nuevos")
    }

    pub fn learn_bar(date: &str) -> String {
        format!("Calisto está aprendiendo lo habitual de cada aplicación. Los avisos de destinos nuevos empiezan el {date}.")
    }

    pub fn rule(kind: &AppKind, key: &str) -> &'static str {
        match kind {
            AppKind::Flatpak => "Flatpak",
            AppKind::Desktop | AppKind::Profile => "Aplicación",
            AppKind::Unit if key.starts_with("user:") => "Servicio de usuario",
            AppKind::Unit => "Servicio del sistema",
            AppKind::Exe => "Por su ejecutable",
            _ => "Sin reconocer",
        }
    }

    pub fn icon(kind: &AppKind) -> &'static str {
        match kind {
            AppKind::Unit => "toolbox",
            AppKind::Exe | AppKind::Unknown | AppKind::Other(_) => "terminal",
            _ => "app-window",
        }
    }

    pub fn reach_icon(reach: &calisto_client::Reach) -> &'static str {
        match reach {
            calisto_client::Reach::Internet => "globe",
            calisto_client::Reach::Lan => "monitor",
            _ => "share-2",
        }
    }

    pub fn head(rule: &str, id: &str) -> String {
        format!("{rule} · {id}")
    }

    /// The service a port stands for, or the protocol and the port.
    pub fn service(proto: &Proto, port: u16) -> String {
        match (proto, port) {
            (Proto::Tcp, 443) => "HTTPS".to_owned(),
            (Proto::Udp, 443) => "HTTPS (QUIC)".to_owned(),
            (Proto::Tcp, 80) => "HTTP sin cifrar".to_owned(),
            (_, 53) => "DNS".to_owned(),
            (Proto::Udp, 5353) => "mDNS".to_owned(),
            (Proto::Tcp, 22) => "SSH".to_owned(),
            (proto, port) => format!("{} {port}", proto.as_str().to_uppercase()),
        }
    }

    pub fn destination_sub(
        service: &str,
        name: bool,
        addresses: &[String],
        total: u32,
        port: u16,
    ) -> String {
        let tail = if !name {
            format!("puerto {port}")
        } else if let (1, Some(address)) = (total, addresses.first()) {
            address.clone()
        } else {
            format!("{total} direcciones")
        };
        format!("{service} · {tail}")
    }

    pub fn times(count: u64, ago: &str) -> String {
        let word = if count == 1 { "vez" } else { "veces" };
        format!("{count} {word} · {ago}")
    }

    pub fn seen_between(first: &str, last: &str) -> String {
        format!("primera vez {first} · última {last}")
    }

    pub fn know_named(name: &str) -> String {
        format!("{KNOW_ONE}: {name}")
    }

    pub fn marked(count: u32) -> String {
        if count == 1 {
            "1 destino marcado como conocido".to_owned()
        } else {
            format!("{count} destinos marcados como conocidos")
        }
    }

    pub fn notify_changed(name: &str, on: bool) -> String {
        if on {
            format!("Avisos de destinos nuevos activados para {name}")
        } else {
            format!("Avisos de destinos nuevos desactivados para {name}")
        }
    }

    pub fn of_package(package: &str) -> String {
        format!("del paquete {package}")
    }

    pub fn more(count: u32) -> String {
        format!("y {count} más")
    }

    pub fn loopback(count: u32) -> String {
        format!(
            "{} dentro de este equipo",
            plural(count, "conexión", "conexiones")
        )
    }

    pub fn calisto_says(reason: &str) -> String {
        super::states::calisto_says(reason)
    }

    pub fn unit_group(unit: &str) -> String {
        format!("Su grupo ({unit}) no es de ninguna aplicación conocida")
    }
}

pub mod permissions {
    use calisto_client::BusPolicy;

    pub const SEARCH: &str = "Buscar aplicación";
    pub const NO_MATCH: &str = "Ninguna aplicación coincide con la búsqueda.";
    pub const GLOBAL_NAME: &str = "Todas las aplicaciones";
    pub const GLOBAL_SUB: &str = "ajustes que valen para todas";
    pub const GLOBAL_HEAD: &str = "Lo que pongas aquí vale para todas las aplicaciones de Flatpak";
    pub const LEFTOVERS: &str = "Ya no instaladas";
    pub const NO_APP: &str = "Sin aplicación";
    pub const LEFTOVER_FLATPAK: &str = "ajuste de Flatpak";
    pub const LEFTOVER_PORTAL: &str = "permiso de portal";
    pub const NO_BROAD: &str = "sin permisos amplios";
    pub const PICK_TITLE: &str = "Elige una aplicación";
    pub const PICK_TEXT: &str = "A la izquierda están las aplicaciones de Flatpak y los ajustes que quedan de las que ya no tienes.";
    pub const READ_ONLY_LINE: &str =
        "El Calisto instalado no puede cambiar permisos todavía. Actualízalo para editarlos.";
    pub const BACK: &str = "Volver a Permisos";
    pub const RESET: &str = "Restablecer";
    pub const BROAD_CHIP: &str = "Amplio";
    pub const YOU_SET: &str = "puesto por ti";
    pub const YOU_REMOVED: &str = "quitado por ti";
    pub const OTHER_PATHS: &str = "Otras rutas";
    pub const PATH_REMOVED: &str = "la aplicación la pide; tú la has quitado";
    pub const EMPTY_VALUE: &str = "vacía";
    pub const FORGET: &str = "Olvidar";
    pub const FORGET_ASKS: &str = "Olvidar: la aplicación volverá a preguntar";
    pub const FORGET_ALL: &str = "Olvidar todos";
    pub const ALLOWED: &str = "permitido sin preguntar";
    pub const DENIED: &str = "denegado";
    pub const SESSION: &str = "Sesión recordada";
    pub const SCREENCAST: &str = "Compartir pantalla";
    pub const SCREENCAST_HEAD: &str =
        "Permisos que el portal recuerda sin saber de qué aplicación son";
    pub const SCREENCAST_HINT: &str = "Las aplicaciones sin aislar que comparten pantalla dejan aquí un permiso por sesión. Olvidarlos solo hace que el portal vuelva a preguntar.";
    pub const LEFT_FILE: &str = "Ajuste que queda";
    pub const LEFT_FILE_NOTE: &str =
        "Si vuelves a instalar la aplicación, este ajuste se le aplicará sin avisar.";
    pub const LEFT_PORTAL: &str = "Permisos de portal que quedan";
    pub const LEFT_REMOVE: &str = "Quitar lo que queda";
    pub const LEFT_REMOVE_NOTE: &str = "Calisto guarda una copia: se puede deshacer.";
    pub const REMOVE: &str = "Quitar";
    pub const CANCEL: &str = "Cancelar";
    pub const GRANT: &str = "Conceder";
    pub const UNDERSTOOD: &str = "Entendido";
    pub const FAILED_TITLE: &str = "No se pudo guardar el cambio";

    pub fn broad_apps_status(apps: u32, leftovers: u32) -> String {
        format!(
            "{} con permisos amplios · {}",
            super::plural(apps, "aplicación", "aplicaciones"),
            super::plural(leftovers, "ajuste huérfano", "ajustes huérfanos")
        )
    }

    pub fn broad_count(count: u32) -> String {
        super::plural(count, "permiso amplio", "permisos amplios")
    }

    pub fn remembered(count: u32) -> String {
        super::plural(count, "permiso recordado", "permisos recordados")
    }

    pub fn gone(id: &str) -> String {
        format!("{id} · ya no está instalada")
    }

    pub fn more(count: usize) -> String {
        format!("y {count} más")
    }

    pub fn revert_row(label: &str) -> String {
        format!("Volver al valor de la aplicación: {label}")
    }

    pub fn drop_name(name: &str) -> String {
        format!("Quitar {name}")
    }

    pub fn give_back(name: &str) -> String {
        format!("Devolver {name}")
    }

    /// The group titles in Flatseal's order; `None` for a permission this window does not know.
    pub fn group(permission: &str) -> Option<&'static str> {
        Some(match permission {
            "shared" => "Compartir",
            "sockets" => "Sockets",
            "devices" => "Dispositivos",
            "features" => "Funciones",
            "filesystems" => "Archivos",
            "persistent" => "Persistentes",
            _ => return None,
        })
    }

    pub const SESSION_BUS: &str = "Bus de sesión";
    pub const SYSTEM_BUS: &str = "Bus del sistema";
    pub const ENVIRONMENT: &str = "Variables de entorno";
    pub const PORTALS: &str = "Portales";

    /// The Spanish name of an entry Flatseal lists; `None` for one Calisto reports and this window
    /// does not know.
    pub fn label(permission: &str, entry: &str) -> Option<&'static str> {
        Some(match (permission, entry) {
            ("shared", "network") => "Red",
            ("shared", "ipc") => "Comunicación entre procesos",
            ("sockets", "wayland") => "Ventanas Wayland",
            ("sockets", "x11") => "Ventanas X11",
            ("sockets", "fallback-x11") => "X11 si no hay Wayland",
            ("sockets", "pulseaudio") => "Sonido (PulseAudio)",
            ("sockets", "session-bus") => "Todo el bus de sesión",
            ("sockets", "system-bus") => "Todo el bus del sistema",
            ("sockets", "ssh-auth") => "Agente SSH",
            ("sockets", "pcsc") => "Tarjetas inteligentes",
            ("sockets", "cups") => "Impresión",
            ("sockets", "gpg-agent") => "Agente GPG",
            ("devices", "dri") => "Gráfica (GPU)",
            ("devices", "input") => "Dispositivos de entrada",
            ("devices", "kvm") => "Virtualización",
            ("devices", "shm") => "Memoria compartida",
            ("devices", "all") => "Todos los dispositivos",
            ("features", "devel") => "Herramientas de desarrollo",
            ("features", "multiarch") => "Programas de 32 bits",
            ("features", "bluetooth") => "Bluetooth",
            ("features", "canbus") => "Bus CAN",
            ("features", "per-app-dev-shm") => "Memoria compartida propia",
            ("filesystems", "host") => "Todo el sistema de archivos",
            ("filesystems", "host-os") => "Programas y bibliotecas del sistema",
            ("filesystems", "host-etc") => "Configuración del sistema",
            ("filesystems", "home") => "Toda tu carpeta personal",
            _ => return None,
        })
    }

    pub fn path_mode(mode: Option<&calisto_client::EntryMode>) -> &'static str {
        use calisto_client::EntryMode as M;
        match mode {
            Some(M::Ro) => "solo lectura",
            Some(M::Create) => "la crea si falta",
            _ => "lectura y escritura",
        }
    }

    pub fn policy_text(policy: &BusPolicy) -> String {
        match policy {
            BusPolicy::Own => "puede adueñarse del nombre".to_owned(),
            BusPolicy::Talk => "puede hablar con él".to_owned(),
            BusPolicy::See => "puede verlo".to_owned(),
            BusPolicy::None => "bloqueado".to_owned(),
            other => other.as_str().to_owned(),
        }
    }

    pub fn policy_chip(policy: &BusPolicy) -> String {
        match policy {
            BusPolicy::Own => "dueño".to_owned(),
            BusPolicy::Talk => "hablar".to_owned(),
            BusPolicy::See => "ver".to_owned(),
            BusPolicy::None => "ninguno".to_owned(),
            other => other.as_str().to_owned(),
        }
    }

    pub fn portal_name(table: &str) -> String {
        match table {
            "notifications" => "Notificaciones",
            "background" => "Seguir en segundo plano",
            "devices" => "Cámara y micrófono",
            "location" => "Ubicación",
            "screencast" => "Compartir pantalla",
            other => other,
        }
        .to_owned()
    }

    pub fn granted(name: &str, what: &str) -> String {
        format!("{name}: «{what}» concedido")
    }

    pub fn revoked(name: &str, what: &str) -> String {
        format!("{name}: «{what}» quitado")
    }

    pub fn reverted(name: &str, what: &str) -> String {
        format!("{name}: «{what}» vuelve al valor de la aplicación")
    }

    pub fn allowed(name: &str, what: &str) -> String {
        format!("{name}: «{what}» permitido")
    }

    pub fn denied(name: &str, what: &str) -> String {
        format!("{name}: «{what}» denegado")
    }

    pub fn forgot(name: &str, what: &str) -> String {
        format!("{name}: «{what}» olvidado")
    }

    pub fn reset_done(name: &str) -> String {
        format!("{name}: permisos restablecidos")
    }

    pub fn leftover_done(name: &str) -> String {
        format!("Ajuste de {name} quitado")
    }

    pub fn forgot_all(count: usize) -> String {
        format!("{count} permisos olvidados")
    }

    pub fn dialog_broad_title(name: &str, what: &str) -> String {
        format!("¿Dar a {name} «{}»?", what.to_lowercase())
    }

    pub const DIALOG_BROAD_FILES: &str = "Podrá leer y escribir ahí como tú: documentos, claves y la configuración de otras aplicaciones.";
    pub const DIALOG_BROAD_DEVICES: &str = "Podrá usar la cámara, el micrófono y cualquier otro dispositivo sin pasar por los portales.";
    pub const DIALOG_BROAD_OTHER: &str =
        "Es un permiso amplio: deja a la aplicación fuera de buena parte de su aislamiento.";

    pub fn dialog_reset_title(name: &str) -> String {
        format!("¿Restablecer los permisos de {name}?")
    }

    pub const DIALOG_RESET_GLOBAL: &str =
        "Se quitan los ajustes que valen para todas las aplicaciones.";
    pub const DIALOG_RESET_APP: &str =
        "La aplicación vuelve a los permisos que ella misma declara. Se borra tu ajuste:";

    pub fn dialog_leftover_title(name: &str) -> String {
        format!("¿Quitar lo que queda de {name}?")
    }

    pub const DIALOG_LEFTOVER_FLATPAK: &str =
        "Se borra el ajuste de una aplicación que ya no está instalada. Nada más cambia.";
    pub const DIALOG_LEFTOVER_PORTAL: &str =
        "Se borran los permisos de portal de una aplicación que ya no está instalada.";

    pub fn dialog_forget_title(count: usize) -> String {
        format!("¿Olvidar los {count} permisos de compartir pantalla?")
    }

    pub const DIALOG_FORGET_TEXT: &str =
        "El portal volverá a preguntar qué pantalla o ventana compartir la próxima vez.";
}
