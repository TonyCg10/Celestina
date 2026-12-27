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
    pub const ANTIVIRUS: &str = "Antivirus";
    pub const BLOCKS: &str = "Bloqueos";
}

pub mod summary {
    use super::plural;

    pub const NOT_READ: &str = "Sin datos";
    pub const HINT: &str = "Barita solo mira. Lo que puede cambiar son los permisos de Flatpak y de los portales y los perfiles de Calisto, y cada cambio se puede deshacer, salvo quitar el modo pánico.";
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
    pub const DISABLED_TEXT: &str = "Calisto no hace cambios. Si fue por el modo pánico, tampoco hay bloqueos de red y tus aplicaciones aisladas se abren sin perfil. Para volver a la normalidad, en una terminal:";
    /// Undoes `calisto panic` whole; removing its file alone leaves the profiles off and calistod
    /// stopped.
    pub const PANIC_OFF_COMMAND: &str = "calisto panic --off";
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
    pub const HINT: &str = "Calisto ve a dónde se conecta, no qué envía. Un bloqueo rechaza la conexión al momento; lo que no sale del equipo, el DNS y el DHCP nunca se bloquean.";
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
    pub const OFF_TEXT: &str = "calistod arrancó con el interruptor de emergencia puesto y no mira nada. Para volver a activarla, en una terminal:";
    /// calistod reads the switch only as it starts. While the switch is on, the window shows the
    /// board of `calisto panic --off` instead of this one.
    pub const OFF_COMMAND: &str = "sudo systemctl restart calistod";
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

pub mod antivirus {
    use super::plural;

    pub const TAB_SCAN: &str = "Análisis";

    pub fn tab_quarantine(count: u32) -> String {
        if count == 0 {
            "Cuarentena".to_owned()
        } else {
            format!("Cuarentena · {count}")
        }
    }

    /// A count as `es-ES` writes it: grouped from five digits on.
    pub fn number(n: u64) -> String {
        let digits = n.to_string();
        if digits.len() < 5 {
            return digits;
        }
        let mut out = String::new();
        for (at, digit) in digits.chars().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                out.push('.');
            }
            out.push(digit);
        }
        out
    }

    pub fn files(n: u64) -> String {
        if n == 1 {
            "1 archivo".to_owned()
        } else {
            format!("{} archivos", number(n))
        }
    }

    pub const STATUS_MISSING: &str = "ClamAV no está instalado";
    pub const STATUS_OFF: &str = "Apagado en config.toml";
    pub const STATUS_PAUSED: &str = "Repaso en pausa";
    pub const STATUS_RUNNING: &str = "Analizando…";
    pub const NOTHING_IN_QUARANTINE: &str = "Nada en cuarentena";

    pub fn in_quarantine(count: u32) -> String {
        plural(count, "archivo en cuarentena", "archivos en cuarentena")
    }

    /// The files set aside and those still in their place, each counted as what it is.
    pub fn waiting(quarantined: u32, held: u32) -> String {
        let held = (held > 0).then(|| plural(held, "archivo sin mover", "archivos sin mover"));
        let kept = (quarantined > 0).then(|| in_quarantine(quarantined));
        let parts: Vec<String> = kept.into_iter().chain(held).collect();
        if parts.is_empty() {
            NOTHING_IN_QUARANTINE.to_owned()
        } else {
            parts.join(" · ")
        }
    }

    pub fn status_watching(folders: u32, signatures_days: Option<i64>) -> String {
        let folders = plural(folders, "carpeta", "carpetas");
        match signatures_days {
            Some(0) => format!("Vigilando {folders} · firmas de hoy"),
            Some(days) => format!("Vigilando {folders} · {}", signatures_of(days)),
            None => format!("Vigilando {folders}"),
        }
    }

    pub fn days(n: i64) -> String {
        if n == 1 {
            "1 día".to_owned()
        } else {
            format!("{n} días")
        }
    }

    pub fn signatures_of(days_old: i64) -> String {
        format!("firmas de hace {}", days(days_old))
    }

    pub const MISSING_TITLE: &str = "ClamAV no está instalado";
    pub const MISSING_TEXT: &str = "Calisto usa ClamAV para buscar virus y no lo instala por su cuenta. Con estas dos órdenes queda instalado y con las firmas al día; la vigilancia empieza sola en cuanto estén:";
    pub const MISSING_COMMANDS: [&str; 2] = [
        "sudo pacman -S clamav",
        "sudo systemctl enable --now clamav-freshclam",
    ];
    pub const COPY_COMMANDS: &str = "Copiar órdenes";
    pub const COMMANDS_COPIED: &str = "Órdenes copiadas";
    pub const OFF_TITLE: &str = "El antivirus está apagado";
    pub const OFF_TEXT: &str = "Lo apagaste en config.toml. Nada se vigila ni se analiza; lo que ya está en cuarentena sigue ahí y se puede devolver. Para encenderlo, quita esta línea:";
    pub const OFF_FILE: &str = "~/.config/calisto/config.toml";
    pub const OFF_LINE: &str = "− [antivirus] enabled = false";
    pub const NEEDS_NEWER: &str = "Actualiza Calisto para tener el antivirus.";

    pub fn old_title(days_old: Option<i64>) -> String {
        match days_old {
            Some(n) => format!("Las firmas tienen {}", days(n)),
            None => "Las firmas están viejas".to_owned(),
        }
    }

    pub fn old_text(since: Option<&str>) -> String {
        let since = since.map_or_else(String::new, |day| format!(" desde el {day}"));
        format!("freshclam no ha podido actualizarlas{since}. Lo que ha salido después no se reconoce. Para ver por qué: {OLD_COMMAND}")
    }

    pub const OLD_COMMAND: &str = "systemctl status clamav-freshclam";
    pub const COPY_COMMAND: &str = "Copiar orden";
    pub const FAIL_TITLE: &str = "El escáner no arranca";
    pub const RETRY: &str = "Reintentar";

    pub fn late(days_late: Option<i64>) -> String {
        match days_late {
            Some(n) => format!("El repaso diario lleva {} sin hacerse: no has estado enchufado y sin usar el equipo a la vez.", days(n)),
            None => "El repaso diario todavía no se ha hecho: no has estado enchufado y sin usar el equipo a la vez.".to_owned(),
        }
    }

    pub const RUN_NOW: &str = "Repasar ahora";
    pub const QUICK: &str = "Examen rápido";
    pub const DAILY: &str = "Repaso diario";
    pub const ARRIVAL: &str = "Al llegar";
    pub const BY_YOU: &str = "Pedido por ti";
    pub const RUNNING_PATH: &str = "Analizando";
    pub const DAILY_PAUSED: &str = "Repaso diario en pausa";
    pub const RESUME: &str = "Seguir ahora";
    pub const STOP: &str = "Detener";

    /// A job that waits for what just arrived, with how far it had got.
    pub fn job_paused(progress: &str) -> String {
        format!("Primero mira lo que acaba de llegar y después sigue solo · {progress}")
    }

    /// The daily pass on hold, with the files the stopped run had looked at.
    pub fn on_hold(done: u64) -> String {
        if done == 0 {
            "Sigue la próxima vez desde donde se quedó.".to_owned()
        } else {
            format!(
                "Se paró tras mirar {} {}. Sigue la próxima vez desde donde se quedó.",
                number(done),
                if done == 1 { "archivo" } else { "archivos" }
            )
        }
    }

    pub fn progress(done: u64, total: Option<u64>, current: Option<&str>) -> String {
        let count = match total {
            Some(all) => format!("{} de {} archivos", number(done), number(all)),
            None => files(done),
        };
        match current {
            Some(path) => format!("{count} · {path}"),
            None => count,
        }
    }

    pub fn stopped(what: &str) -> String {
        format!("{what} detenido. Lo analizado hasta ahora cuenta.")
    }

    pub const LABEL_NOW: &str = "Analizar ahora";
    pub const QUICK_SUB: &str =
        "Donde algo se escondería para volver a arrancar · cerca de un minuto";
    pub const EXAMINE: &str = "Examinar";
    pub const WHAT_IT_READS: &str = "Qué mira";
    pub const QUICK_LIST: [(&str, &str, &str); 5] = [
        (
            "app-window",
            "Programas abiertos fuera de /usr",
            "Los que estén en marcha en ese momento",
        ),
        (
            "power",
            "Lo que arranca contigo",
            "Servicios de usuario, sus programas y las entradas en autostart",
        ),
        (
            "terminal",
            "~/.local/bin y tus accesos",
            "Tus programas y los accesos en ~/.local/share/applications",
        ),
        ("package", "Todos tus AppImage", "Estén donde estén"),
        (
            "folder",
            "Ejecutables en /tmp, /var/tmp y /dev/shm",
            "Sin entrar en cachés de compilación",
        ),
    ];
    pub const NOT_READ_TITLE: &str = "Lo que no mira";
    pub const NOT_READ_TEXT: &str = "La memoria (ClamAV solo lo hace en Windows) ni /usr: eso es de pacman y se comprueba con pacman -Qkk";
    pub const PICK_TITLE: &str = "Una carpeta o un archivo";
    pub const PICK_TEXT: &str = "Lo eliges tú; lo que encuentre va a cuarentena igual";
    pub const PICK: &str = "Elegir…";

    pub const LABEL_WATCHED: &str = "Vigiladas";
    pub const ADD_FOLDER: &str = "Añadir carpeta…";
    pub const STOP_WATCHING: &str = "Dejar de vigilar";
    pub const WATCHED: &str = "vigilada";

    pub fn folder_missing(path: &str) -> String {
        format!("{path} · todavía no existe")
    }

    pub fn folder(path: &str, count: u64) -> String {
        format!("{path} · {}", files(count))
    }

    pub fn unwatched(n: u32) -> String {
        format!(
            "{} sin vigilar al llegar: son demasiadas. El repaso diario las cubre.",
            plural(n, "carpeta se queda", "carpetas se quedan")
        )
    }

    pub fn dropped(n: u64) -> String {
        let what = if n == 1 {
            "1 archivo no se analizó".to_owned()
        } else {
            format!("{} archivos no se analizaron", number(n))
        };
        format!("{what} al llegar: llegaron demasiados a la vez. El repaso diario los cubre.")
    }

    pub const DAILY_NEXT: &str =
        "el próximo, cuando estés enchufado y lleves 10 min sin usar el equipo";

    pub fn today_at(time: &str) -> String {
        format!("hoy a las {time}")
    }

    pub fn yesterday_at(time: &str) -> String {
        format!("ayer a las {time}")
    }

    pub fn on_day_at(day: &str, time: &str) -> String {
        format!("el {day} a las {time}")
    }

    pub fn daily_done(when: Option<&str>) -> String {
        match when {
            Some(when) => format!("Hecho {when} · {DAILY_NEXT}"),
            None => format!("Todavía no se ha hecho · {DAILY_NEXT}"),
        }
    }

    pub fn daily_pending(since: &str) -> String {
        format!("Pendiente desde el {since}")
    }

    pub const LABEL_SIGNATURES: &str = "Firmas";
    pub const UP_TO_DATE: &str = "Al día";

    pub fn signatures_age(days_old: Option<i64>) -> String {
        match days_old {
            Some(n) => format!("De hace {}", days(n)),
            None => "Viejas".to_owned(),
        }
    }

    pub fn updated(when: &str) -> String {
        format!("Actualizadas {when}")
    }

    pub fn last_update(day: &str) -> String {
        format!("Última actualización el {day}")
    }

    pub fn signature_count(count: u64) -> String {
        let tenths = (count + 50_000) / 100_000;
        format!("{},{} millones", tenths / 10, tenths % 10)
    }

    pub fn clamav(version: &str) -> String {
        format!("ClamAV {version}")
    }

    pub const FRESHCLAM: &str = "las mantiene freshclam del sistema";

    pub const LABEL_HISTORY: &str = "Últimos análisis";
    pub const NO_HISTORY: &str = "Todavía no hay análisis";

    pub fn analysis_of(path: &str) -> String {
        format!("Análisis de {path}")
    }

    pub const BY_YOU_WHERE: &str = "pedido por ti";
    pub const SEE_QUARANTINE: &str = "mira Cuarentena";
    pub const ARRIVAL_BATCH: &str = "Varios archivos a la vez";
    pub const ANALYSIS: &str = "Análisis";
    pub const WATCHED_FOLDERS: &str = "las carpetas vigiladas";

    pub fn nothing(count: u64, seconds: u64) -> String {
        if seconds > 0 {
            format!("{} en {seconds} s, nada", files(count))
        } else {
            format!("{}, nada", files(count))
        }
    }

    pub fn allowed(n: u32) -> String {
        format!("{n} con excepción")
    }

    pub fn errors(n: u32) -> String {
        format!("{n} sin poder leer")
    }

    pub const STOPPED_EARLY: &str = "detenido";

    pub fn detections(n: u32) -> String {
        plural(n, "detección", "detecciones")
    }

    pub const CLOSING: &str = "ClamAV reconoce sobre todo virus de Windows. Que no encuentre nada no quiere decir que un archivo sea seguro.";

    pub const QUARANTINE_EMPTY_TEXT: &str =
        "Cuando ClamAV reconoce algo, el archivo se mueve aquí y se puede devolver";

    // The quarantine tab.
    pub const LABEL_QUARANTINE: &str = "En cuarentena";
    pub const TEST_FILE: &str = "archivo de prueba";
    pub const NOT_MOVED: &str = "sin mover";
    pub const GONE: &str = "ya no está";
    pub const HELD_TEXT: &str = "Sigue en su sitio: Calisto no lo ha movido por su cuenta.";
    pub const GONE_TEXT: &str = "El archivo ya no está. No hay nada que devolver.";
    pub const MOVE: &str = "Mover a cuarentena";
    pub const RETURN_ASK: &str = "Devolver…";
    pub const LABEL_EXEMPT: &str = "No volver a avisar";
    pub const REVOKE: &str = "Quitar excepción";
    pub const QUARANTINE_HINT: &str = "Calisto no borra nada. Un archivo en cuarentena no se puede abrir desde su sitio; si quieres borrarlo, hazlo tú desde la terminal.";

    pub fn found_in(signature: &str, folder: &str) -> String {
        format!("«{signature}» · de {folder}")
    }

    pub fn is_at(path: &str) -> String {
        format!("Está en {path}")
    }

    pub fn was_at(path: &str) -> String {
        format!("Estaba en {path}")
    }

    pub fn recognised(signature: &str, how: Option<&str>, when: Option<&str>) -> String {
        let mut line = format!("ClamAV reconoce «{signature}»");
        for part in how.into_iter().chain(when) {
            line.push_str(" · ");
            line.push_str(part);
        }
        line
    }

    /// A file size with one decimal under ten units.
    pub fn size(bytes: u64) -> String {
        if bytes < 1024 {
            return format!("{bytes} B");
        }
        let mut value = bytes as f64 / 1024.0;
        let mut unit = "KB";
        for next in ["MB", "GB", "TB"] {
            if value < 1024.0 {
                break;
            }
            value /= 1024.0;
            unit = next;
        }
        if value < 10.0 {
            format!("{value:.1} {unit}").replace('.', ",")
        } else {
            format!("{value:.0} {unit}")
        }
    }

    pub fn size_and_hash(size: &str, sha256: &str) -> String {
        format!("{size} · SHA-256 {sha256}…")
    }

    pub fn now_in(id: &str) -> String {
        format!("Ahora en ~/.local/share/calisto/quarantine/{id}")
    }

    pub fn exempt(signature: &str, from: &str, ago: Option<&str>) -> String {
        match ago {
            Some(ago) => format!("«{signature}» · {from} · devuelto {ago}"),
            None => format!("«{signature}» · {from} · devuelto"),
        }
    }

    // The restore dialog.
    pub fn restore_title(name: &str, folder: &str) -> String {
        format!("¿Devolver {name} a {folder}?")
    }

    pub fn restore_text(signature: &str) -> String {
        format!("Calisto lo apartó porque ClamAV reconoce en él «{signature}». Si lo devuelves, vuelve con los mismos bytes a:")
    }

    pub fn occupied(name: &str) -> String {
        format!("Ya hay otro archivo llamado {name} ahí. Calisto no lo pisa: este vuelve con otro nombre.")
    }

    pub const ASKING: &str = "Preguntando a Calisto adónde vuelve…";
    pub const NO_DESTINATION: &str = "Calisto no ha dicho adónde volvería. No se puede devolver.";
    pub const NO_ANSWER: &str = "Calisto no responde ahora. Cuando vuelva se le pregunta otra vez.";
    pub const LEFT_QUARANTINE: &str = "Este archivo ya no está en cuarentena.";
    pub const NEVER_AGAIN: &str = "No volver a avisar de este archivo";
    pub const NEVER_AGAIN_SUB: &str = "Mientras no cambie y solo por esta firma";
    pub const CANCEL: &str = "Cancelar";
    pub const RETURN: &str = "Devolver";

    // What the quarantine's calls did.
    pub fn restored(name: &str, folder: Option<&str>) -> String {
        match folder {
            Some(folder) => format!("{name} devuelto a {folder}"),
            None => format!("{name} devuelto"),
        }
    }

    pub fn moved(name: &str) -> String {
        format!("{name} movido a cuarentena")
    }

    pub fn revoked(name: &str) -> String {
        format!("{name} vuelve a analizarse como cualquier otro")
    }

    // Why Calisto did not give a file back.
    pub const RESTORE_CHANGED: &str =
        "El archivo guardado ya no es el que Calisto apartó. No se ha devuelto.";
    pub const RESTORE_GONE: &str = "Ese archivo ya no está en cuarentena. No se ha devuelto nada.";
    pub const RESTORE_IO: &str = "Calisto no pudo escribir el archivo. No se ha devuelto.";
    pub const RESTORE_BUSY: &str =
        "Calisto está ocupado. No se ha devuelto; prueba otra vez en un momento.";
    pub const RESTORE_DISABLED: &str = "Calisto tiene los cambios apagados. No se ha devuelto.";
    pub const RESTORE_DENIED: &str = "Se denegó el permiso. No se ha devuelto.";
    pub const RESTORE_FAILED: &str = "Calisto no pudo devolver el archivo.";

    // Why Calisto did not move a held file.
    pub const MOVE_CHANGED: &str =
        "El archivo ha cambiado desde que ClamAV lo reconoció. No se ha movido.";
    pub const MOVE_GONE: &str = "Ese archivo ya no está esperando. No se ha movido nada.";
    pub const MOVE_IO: &str = "Calisto no pudo mover el archivo. No se ha movido.";
    pub const MOVE_BUSY: &str =
        "Calisto está ocupado. No se ha movido; prueba otra vez en un momento.";
    pub const MOVE_DISABLED: &str = "Calisto tiene los cambios apagados. No se ha movido.";
    pub const MOVE_DENIED: &str = "Se denegó el permiso. No se ha movido.";
    pub const MOVE_FAILED: &str = "Calisto no pudo mover el archivo a cuarentena.";

    // Why Calisto did not drop an exemption.
    pub const REVOKE_CHANGED: &str = "La excepción ha cambiado mientras tanto. No se ha quitado.";
    pub const REVOKE_GONE: &str = "Esa excepción ya no existe.";
    pub const REVOKE_IO: &str = "Calisto no pudo guardar el cambio. La excepción sigue.";
    pub const REVOKE_BUSY: &str =
        "Calisto está ocupado. La excepción sigue; prueba otra vez en un momento.";
    pub const REVOKE_DISABLED: &str = "Calisto tiene los cambios apagados. La excepción sigue.";
    pub const REVOKE_DENIED: &str = "Se denegó el permiso. La excepción sigue.";
    pub const REVOKE_FAILED: &str = "Calisto no pudo quitar la excepción.";

    // Why Calisto did not undo giving a file back.
    pub const UNDO_RESTORE_CHANGED: &str =
        "El archivo ha cambiado desde que se devolvió. No se ha deshecho.";
    pub const UNDO_RESTORE_GONE: &str = "Ya no se puede deshacer. No se ha deshecho nada.";
    pub const UNDO_RESTORE_IO: &str = "Calisto no pudo mover el archivo. No se ha deshecho.";
    pub const UNDO_RESTORE_BUSY: &str = "Calisto está ocupado. No se ha deshecho.";
    pub const UNDO_RESTORE_DISABLED: &str =
        "Calisto tiene los cambios apagados. No se ha deshecho.";
    pub const UNDO_RESTORE_DENIED: &str = "Se denegó el permiso. No se ha deshecho.";
    pub const UNDO_RESTORE_FAILED: &str = "Calisto no pudo deshacer el cambio.";

    pub fn watching(name: &str) -> String {
        format!("{name} se vigila desde ahora y entra en el repaso diario")
    }

    pub fn not_watching(name: &str) -> String {
        format!("{name} ya no se vigila")
    }

    pub const BUSY: &str =
        "Calisto ya tiene un análisis en marcha o en espera. No se ha añadido otro.";
    pub const SCAN_WAITS: &str =
        "Calisto analizará eso en cuanto termine con lo que acaba de llegar.";
    pub const SCAN_DISABLED: &str = "El antivirus está apagado. No se ha analizado nada.";
    pub const SCAN_INVALID: &str = "Calisto no puede analizar eso.";
    pub const FOLDER_INVALID: &str =
        "Calisto no puede vigilar esa carpeta. Tiene que estar dentro de tu carpeta personal.";
    pub const FOLDER_BUSY: &str =
        "Calisto está ocupado. La lista de carpetas sigue igual; prueba otra vez en un momento.";
    pub const FOLDER_DISABLED: &str =
        "Calisto tiene los cambios apagados. La lista de carpetas sigue igual.";
    pub const BAD_NAME: &str =
        "Esa carpeta tiene un nombre que Calisto no puede leer. Nada ha cambiado.";

    // The Resumen row.
    pub fn summary_in_quarantine(name: &str) -> String {
        format!("{name} en cuarentena")
    }

    pub fn summary_held(name: &str) -> String {
        format!("{name} sin mover")
    }

    pub fn summary_signature(signature: &str) -> String {
        format!("«{signature}»")
    }

    pub const SUMMARY_NOTHING: &str = "Nada encontrado";
    pub const SUMMARY_WAITING: &str = "la vigilancia espera";
    pub const SUMMARY_NO_PASS: &str = "sin repaso todavía";

    pub fn summary_pass(when: &str) -> String {
        format!("repaso de {when}")
    }

    pub fn summary_pass_old(when: &str) -> String {
        format!("repaso {when}")
    }
}

/// Network blocks: the 60 s bar, its notices and what each refusal says.
pub mod blocks {
    pub const WHOLE_NETWORK: &str = "Toda su red";

    pub const NETWORK: &str = "Red";
    pub const CAN_USE: &str = "Puede usar la red";
    pub const CAN_USE_SUB: &str = "Fuera de este equipo; los nombres y lo local siempre funcionan";
    pub const CUT: &str = "Cortar su red";
    pub const CUT_OFF: &str = "Sin red";
    pub const CUT_PENDING: &str = "Sin red · sin confirmar";
    pub const GIVE_BACK: &str = "Devolverle la red";
    pub const PROTECTED: &str = "Protegida";
    pub const PROTECTED_SUB: &str = "Calisto nunca la bloquea: sin él te quedarías sin red";
    pub const UNBLOCKABLE: &str = "No se puede bloquear";
    pub const UNBLOCKABLE_SUB: &str = "Calisto la reconoce solo por su ejecutable: comparte su grupo con otros programas (por ejemplo, la terminal desde la que se abrió): bloquearla los cortaría a todos. Ábrela desde el lanzador de Celestina y tendrá su propio grupo.";
    pub const UNBLOCKABLE_OTHER: &str = "Calisto no puede bloquearla.";
    pub const MARKED_BELOW: &str = "Marcados abajo con «bloqueado»";
    pub const BLOCK_DESTINATION: &str = "Bloquear este destino";
    pub const UNBLOCK: &str = "Quitar el bloqueo";
    pub const CHIP_BLOCKED: &str = "bloqueado";
    pub const CHIP_PENDING: &str = "sin confirmar";
    pub const CHIP_CUT: &str = "sin red";
    pub const CHIP_PROTECTED: &str = "protegida";

    // Why nothing can be blocked now.
    pub const NO_PERMISSION: &str = "calistod no tiene el permiso de red";
    pub const DOWN: &str = "calistod no está en marcha";
    pub const SWITCHED_OFF: &str = "El interruptor de emergencia está puesto";
    pub const PAUSED: &str = "Los bloqueos están en pausa";
    pub const BAD_FILE: &str = "calistod no puede leer su archivo de reglas";
    pub const OLD_CALISTO: &str = "El Calisto instalado todavía no sabe bloquear";
    pub const READ_ONLY: &str = "Calisto está en modo solo lectura";
    pub const LOADING: &str = "Leyendo los bloqueos…";

    pub const CONFIRM: &str = "Bloquear";
    pub const CANCEL: &str = "Cancelar";
    pub const LAN: &str = "Es un equipo de tu red local.";
    pub const PASSWORD: &str = "Celestina te pedirá tu contraseña. Después tendrás 60 segundos para mantenerlo; si no, se deshace solo.";

    // The page «Bloqueos».
    pub const SEARCH: &str = "Buscar una aplicación o un destino";
    pub const NEW_RULE: &str = "Nueva regla";
    pub const SEE_CONNECTIONS: &str = "Ver sus conexiones";
    pub const SEE_BLOCKS: &str = "Ver en Bloqueos";
    pub const SUBDOMAINS: &str = "y subdominios";
    pub const PENDING_LINE: &str = "Se deshace solo si no lo mantienes";
    pub const IN_PAUSE: &str = "en pausa";
    pub const REMOVE_RULE: &str = "Quitar esta regla";
    pub const EMPTY_TITLE: &str = "Ningún bloqueo";
    pub const EMPTY_TEXT: &str = "Todas las aplicaciones pueden usar la red. Bloquea desde Conexiones, en cada destino, o con «Nueva regla».";
    pub const NO_MATCH: &str = "Ningún bloqueo coincide con la búsqueda.";
    pub const REVERTED: &str = "Deshechos hace poco";
    pub const REVERTED_TIMEOUT: &str = "Se deshizo: no lo mantuviste en 60 s";
    pub const REVERTED_BY_YOU: &str = "Se deshizo: lo deshiciste";
    pub const APPLY_AGAIN: &str = "Volver a aplicar";
    pub const NEVER: &str = "Lo que nunca se bloquea";
    pub const NEVER_SERVICES: &str = "Servicios protegidos";
    pub const NEVER_SERVICES_SUB: &str = "NetworkManager, systemd-resolved, wpa_supplicant, iwd, systemd-networkd, systemd-timesyncd, chronyd, dhcpcd, ModemManager, greetd, logind, dbus, polkit, journald, niri, el shell, Calisto y la terminal que da la orden";
    pub const NEVER_ANY: &str = "Para cualquier aplicación";
    pub const NEVER_ANY_SUB: &str =
        "Lo que no sale del equipo, el DNS (puertos 53 y 853) y el DHCP (67, 68, 546 y 547)";
    pub const HINT: &str = "Si algo va mal, en cualquier terminal: sudo systemctl stop calistod quita todos los bloqueos al momento.";

    // The page's boards and cards.
    pub const DOWN_TITLE: &str = "calistod no está en marcha: no hay ningún bloqueo activo";
    pub const DOWN_TEXT: &str = "Sin calistod el kernel no guarda ninguna regla de Calisto: la red está abierta. Tus reglas siguen guardadas y vuelven en cuanto arranque.";
    pub const DOWN_COMMAND: &str = "sudo systemctl start calistod";
    pub const COPY_ORDER: &str = "Copiar orden";
    pub const SWITCH_TITLE: &str = "Interruptor de emergencia puesto";
    pub const SWITCH_TEXT: &str = "calistod arrancó con él puesto: no mira ni bloquea nada. Tus reglas siguen guardadas. Para volver a activarlo, en una terminal:";
    pub const NOCAP_TITLE: &str = "calistod no tiene permiso para bloquear";
    pub const NOCAP_TEXT: &str = "El servicio instalado es el de F4: puede mirar pero no tocar la red. Conexiones sigue funcionando. Para poder bloquear, instala el servicio nuevo:";
    pub const NOCAP_COMMANDS: [&str; 2] = [
        "sudo scripts/install-system.sh",
        "sudo systemctl restart calistod",
    ];
    pub const COPY_ORDERS: &str = "Copiar órdenes";
    pub const ORDERS_COPIED: &str = "Órdenes copiadas";
    pub const OLD_TEXT: &str = "Actualiza Calisto para bloquear la red de una aplicación.";
    pub const PAUSED_TITLE: &str = "calistod arrancó sin bloqueos";
    pub const PAUSED_TEXT: &str = "Falló 3 veces seguidas al aplicarlos y se levantó con la red abierta. Tus reglas siguen guardadas.";
    pub const RESUME: &str = "Volver a aplicarlas";
    pub const BAD_FILE_TITLE: &str = "calistod arrancó sin tus reglas";
    pub const BAD_FILE_TEXT: &str = "No pudo leer su archivo de reglas y empezó sin ningún bloqueo. El archivo se conserva como /var/lib/calisto/rules.json.bad-<hora>.";

    // The editor «Nueva regla».
    pub const APPLICATION: &str = "Aplicación";
    pub const WHAT: &str = "Qué bloquear";
    pub const ONE_DESTINATION: &str = "Un destino";
    pub const NAME_OR_ADDRESS: &str = "Nombre o dirección";
    pub const NAME_EXAMPLE: &str = "p. ej. example.com";
    pub const WITH_SUBDOMAINS: &str = "Y sus subdominios";
    pub const SUBDOMAINS_NOTE: &str = "Sin subdominios, solo ese nombre exacto. Calisto no sabe dónde empieza un sitio: el dominio lo escribes tú.";
    pub const NO_APPLICATION: &str = "No hay ninguna aplicación que se pueda bloquear.";

    pub fn subdomains_of(name: &str) -> String {
        format!("(*.{name})")
    }

    pub fn status(rules: u32, rejected: u64) -> String {
        let attempts = if rejected == 1 {
            "1 intento rechazado hoy".to_owned()
        } else {
            format!("{rejected} intentos rechazados hoy")
        };
        format!("{} · {attempts}", super::plural(rules, "regla", "reglas"))
    }

    pub fn by_name_since(addresses: u32, since: &str) -> String {
        format!(
            "Por nombre · {} ahora · desde {since}",
            super::plural(addresses, "dirección", "direcciones")
        )
    }

    pub fn by_address_since(since: &str) -> String {
        format!("Por dirección · desde {since}")
    }

    pub fn outside_since(since: &str) -> String {
        format!("Fuera de este equipo · desde {since}")
    }

    pub fn attempts_today(count: u64) -> String {
        if count == 1 {
            "1 intento hoy".to_owned()
        } else {
            format!("{count} intentos hoy")
        }
    }

    pub fn reverted_title(app: &str, dest: Option<&str>) -> String {
        format!("{app} · {}", dest.unwrap_or(WHOLE_NETWORK))
    }

    /// A Conexiones row's second line when a wider rule of the application blocks it.
    pub fn covered_by(domain: &str) -> String {
        format!("Por {domain} {SUBDOMAINS}")
    }

    pub fn see_rule(domain: &str) -> String {
        format!("Ver la regla de {domain} {SUBDOMAINS}")
    }

    pub fn confirm_title(app: &str, dest: Option<&str>) -> String {
        match dest {
            Some(dest) => format!("¿Bloquear {dest} para {app}?"),
            None => format!("¿Cortar la red de {app}?"),
        }
    }

    pub fn confirm_text(app: &str, dest: Option<&str>) -> String {
        match dest {
            Some(dest) => format!("Sus conexiones a {dest} se rechazarán al momento. Lo demás sigue igual, y las otras aplicaciones pueden seguir usando ese sitio."),
            None => format!("{app} no podrá conectarse a nada fuera de este equipo. Sigue pudiendo preguntar nombres y hablar con programas de este mismo equipo."),
        }
    }

    pub fn by_name(addresses: u32) -> String {
        format!(
            "Por nombre: hoy {}; las nuevas que dé el DNS entran solas.",
            super::plural(addresses, "dirección", "direcciones")
        )
    }

    pub fn browser(app: &str) -> String {
        format!("{app} es un navegador y puede buscar nombres por su cuenta (DNS cifrado). Si lo hace, este bloqueo no la alcanza; cortar toda su red sí.")
    }

    pub fn cut_since(since: &str, today: Option<u64>) -> String {
        match today {
            Some(1) => format!("Toda su red se rechaza desde {since} · 1 intento hoy"),
            Some(n) => format!("Toda su red se rechaza desde {since} · {n} intentos hoy"),
            None => format!("Toda su red se rechaza desde {since}"),
        }
    }

    pub fn rejected_today(count: u64) -> String {
        if count == 1 {
            "1 intento rechazado hoy".to_owned()
        } else {
            format!("{count} intentos rechazados hoy")
        }
    }

    pub fn blocked_destinations(count: u32) -> String {
        super::plural(count, "destino bloqueado", "destinos bloqueados")
    }
    pub const UNDO_NOW: &str = "Deshacer ya";
    pub const KEEP: &str = "Mantener";
    /// The action on the notice of a removed rule.
    pub const UNDO: &str = "Deshacer";
    pub const WAITING: &str = "Esperando tu contraseña…";
    pub const RESUMING: &str = "Los bloqueos vuelven a aplicarse";
    pub const UNDONE: &str = "Bloqueo deshecho";
    pub const TIMED_OUT: &str = "El bloqueo se deshizo solo: no lo mantuviste en 60 s";
    pub const RESUME_KEPT: &str = "Bloqueos mantenidos: vuelven a aplicarse";
    pub const IN_FLIGHT: &str = "Hay otra petición en marcha. Espera a que termine.";
    pub const BUSY: &str =
        "Hay otro cambio sin confirmar. Mantenlo o deshazlo antes de pedir otro.";
    pub const UNAUTHORIZED: &str =
        "No se aceptó la contraseña o no hay ventana para pedirla. Nada ha cambiado.";
    pub const KEEP_LOST: &str = "No se pudo mantener el bloqueo: se deshará solo.";
    pub const REVERT_LOST: &str =
        "No se pudo deshacer desde aquí: se deshará solo al acabar la cuenta.";
    pub const UNAVAILABLE: &str =
        "calistod no está en marcha o ahora no puede bloquear. Nada ha cambiado.";
    pub const REFUSED: &str = "Calisto no acepta ese bloqueo. Nada ha cambiado.";
    pub const NEVER_DESTINATION: &str =
        "Ese destino no se bloquea: lo que no sale de este equipo siempre funciona.";
    pub const BAD_NAME: &str = "Ese nombre o dirección no es válido. No se ha bloqueado nada.";
    pub const LIMIT: &str =
        "Ya hay demasiadas reglas (256 en total, 64 por aplicación). Quita alguna.";
    pub const DUPLICATE: &str = "Ese bloqueo ya existe.";

    pub fn protected(app: &str) -> String {
        format!("{app} está protegido: sin él te quedarías sin red. Calisto nunca lo bloquea.")
    }

    pub fn own(app: &str) -> String {
        format!("{app} es quien pide el bloqueo o el propio escritorio: Calisto no lo bloquea.")
    }

    pub fn unblockable(app: &str) -> String {
        format!("{app} no se puede bloquear: comparte su grupo con otros programas. Ábrela desde el lanzador de Celestina.")
    }

    pub fn blocked(app: &str, dest: Option<&str>) -> String {
        match dest {
            Some(dest) => format!("{app}: bloqueado {dest}"),
            None => format!("{app}: sin red"),
        }
    }

    /// Seconds as `m:ss`.
    fn clock(seconds: u32) -> String {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    pub fn countdown(seconds: u32) -> String {
        format!("Se deshace solo en {} si no lo mantienes", clock(seconds))
    }

    /// The window another client opened: it can only be kept there.
    pub fn countdown_elsewhere(seconds: u32) -> String {
        format!(
            "Se deshace solo en {}. Para mantenerlo usa el aviso o la terminal que lo pidió.",
            clock(seconds)
        )
    }

    pub fn kept(app: &str, dest: Option<&str>) -> String {
        format!(
            "Bloqueo mantenido: {app} · {}",
            dest.unwrap_or(WHOLE_NETWORK)
        )
    }

    pub fn removed(app: &str, dest: Option<&str>) -> String {
        match dest {
            Some(dest) => format!("{app}: bloqueo de {dest} quitado"),
            None => format!("{app}: vuelve a tener red"),
        }
    }
}
