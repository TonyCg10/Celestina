// language-contract: product-copy
//! The words a person reads in Malaquita's window: the one file of product copy (Spanish).
//! Every other file is English; pages add their own copy here in their chunks.

use malaquita_core::{alpm_read::InstallReason, flatpak::Permissions, search::Origin};

use crate::card::Calisto;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Malaquita";

/// A section's title: the side list and the top bar.
pub mod section {
    pub const EXPLORE: &str = "Explorar";
    pub const INSTALLED: &str = "Instalados";
    pub const UPDATES: &str = "Actualizaciones";
    pub const MAINTENANCE: &str = "Mantenimiento";
    pub const HISTORY: &str = "Historial";
}

/// The top bar.
pub mod bar {
    pub const BACK: &str = "Volver";
    pub const SEARCH_PLACEHOLDER: &str = "Buscar apps y paquetes";
}

/// One number with its unit, in Spanish: a comma for the decimals.
pub mod size {
    fn number(value: f64, digits: usize) -> String {
        format!("{value:.digits$}").replace('.', ",")
    }

    /// Bytes in the binary units pacman speaks (KiB, MiB, GiB).
    pub fn binary(bytes: u64) -> String {
        const KIB: f64 = 1024.0;
        let value = bytes as f64;
        if value >= KIB * KIB * KIB {
            format!("{} GiB", number(value / (KIB * KIB * KIB), 2))
        } else if value >= KIB * KIB {
            let mebi = value / (KIB * KIB);
            format!("{} MiB", number(mebi, if mebi >= 100.0 { 0 } else { 1 }))
        } else if value >= KIB {
            format!("{} KiB", number(value / KIB, 0))
        } else {
            format!("{bytes} B")
        }
    }

    /// Bytes in the decimal units Flatpak speaks (kB, MB, GB).
    pub fn decimal(bytes: u64) -> String {
        let value = bytes as f64;
        if value >= 1e9 {
            format!("{} GB", number(value / 1e9, 2))
        } else if value >= 1e6 {
            let mega = value / 1e6;
            format!("{} MB", number(mega, if mega >= 100.0 { 0 } else { 1 }))
        } else if value >= 1e3 {
            format!("{} kB", number(value / 1e3, 0))
        } else {
            format!("{bytes} B")
        }
    }
}

/// The small words on a row or a card.
pub mod chip {
    pub const INSTALLED: &str = "Instalada";
    pub const RECOMMENDED: &str = "Recomendado";
}

/// Where a package comes from.
pub mod origin {
    pub const AUR: &str = "AUR";
    pub const FLATHUB: &str = "Flathub";

    /// A repository's name as a person reads it: CachyOS's, Arch's, or the repository's own.
    pub fn repo(repo: &str) -> String {
        if repo.is_empty() {
            return "Local".to_owned();
        }
        if repo.starts_with("cachyos") {
            return "CachyOS".to_owned();
        }
        let name = repo.strip_suffix("-testing").unwrap_or(repo);
        let mut chars = name.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        let spelled = format!("{}{}", first.unwrap_or_default(), chars.as_str());
        if repo.ends_with("-testing") {
            format!("{spelled} (testing)")
        } else {
            spelled
        }
    }
}

/// Explorar.
pub mod explore {
    pub const FEATURED: &str = "Destacados";
    pub const CATEGORIES: &str = "Categorías";
    pub const NEWS: &str = "Novedades en Flathub";
    pub const NEWS_NOTE: &str =
        "Las novedades siguen el orden del catálogo de Flathub; no hay fecha de versión en el AppStream local.";
    pub const LOADING_TITLE: &str = "Leyendo el catálogo";
    pub const LOADING_TEXT: &str = "Leyendo repositorios y Flathub…";

    /// «1 app» or «N apps», with thousands as Spanish writes them.
    pub fn app_count(count: usize) -> String {
        if count == 1 {
            "1 app".to_owned()
        } else {
            format!("{} apps", thousands(count))
        }
    }

    /// The line after the title.
    pub fn status(repo_apps: usize, flathub_apps: usize) -> String {
        format!(
            "{} apps en repositorios · {} en Flathub",
            thousands(repo_apps),
            thousands(flathub_apps)
        )
    }

    /// `1388` as `1 388`, with a narrow no-break space.
    pub fn thousands(count: usize) -> String {
        let digits = count.to_string();
        let mut out = String::new();
        for (at, digit) in digits.chars().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                out.push('\u{202f}');
            }
            out.push(digit);
        }
        out
    }
}

/// The AppStream categories' names.
pub mod category {
    pub fn title(key: &str) -> &'static str {
        match key {
            "Game" => "Juegos",
            "AudioVideo" => "Sonido y vídeo",
            "Graphics" => "Gráficos",
            "Development" => "Desarrollo",
            "Office" => "Oficina",
            "Network" => "Internet",
            "Utility" => "Utilidades",
            "System" => "Sistema",
            "Education" => "Educación",
            _ => "Otras",
        }
    }
}

/// The results of a search or a category.
pub mod search {
    pub const APPS: &str = "Apps";
    pub const ALL: &str = "Todos los paquetes";
    pub const SEARCHING: &str = "Buscando…";
    pub const SEARCHING_TEXT: &str = "Leyendo repositorios, AUR y Flathub…";
    pub const PACKAGE_FALLBACK: &str = "Paquete";
    pub const NOTHING_CATEGORY: &str = "Nada en esta categoría";
    pub const TRY_ALL: &str =
        "Prueba «Todos los paquetes»: busca también bibliotecas, herramientas y el AUR.";
    pub const TRY_OTHER: &str = "Prueba con otro nombre, o con parte de la descripción.";
    pub const NO_PARU: &str = "El AUR no se busca porque paru no está instalado.";
    pub const AUR_FAILED: &str =
        "No se pudo consultar el AUR; se muestran los repositorios y Flathub.";
    pub const AUR_LOADING: &str = "Buscando también en el AUR…";

    pub fn results_title(query: &str) -> String {
        format!("Resultados de «{query}»")
    }

    pub fn nothing_for(query: &str) -> String {
        format!("Nada para «{query}»")
    }

    /// «3 apps · 12 paquetes».
    pub fn counts(apps: usize, packages: usize) -> String {
        let packages = if packages == 1 {
            "1 paquete".to_owned()
        } else {
            format!("{} paquetes", super::explore::thousands(packages))
        };
        format!("{} · {packages}", super::explore::app_count(apps))
    }
}

/// Notices over the window.
pub mod notice {
    pub const OPERATION_UNAVAILABLE: &str = "No se pudo preparar la operación.";
    pub const DISMISS_FAILED: &str = "No se pudo cerrar el aviso en Calisto.";
    pub const URL_FAILED: &str = "No se pudo abrir el navegador.";
    pub const REVIEW_FAILED: &str = "No se pudo abrir la revisión en Barita.";
    pub const TERMINAL_FAILED: &str = "No se pudo abrir la terminal.";
    pub const QUEUED: &str = "Añadido a la cola.";
    pub const REMOVE_PLAN_FAILED: &str = "No se pudo calcular qué se quitaría.";

    pub fn done(title: &str) -> String {
        format!("{title}: listo")
    }
    pub const BARITA_FAILED: &str = "No se pudo abrir Barita.";
}

/// An application's or package's card.
pub mod card {
    use super::{origin, Calisto, InstallReason, Origin, Permissions};

    pub const LOADING_TITLE: &str = "Leyendo la ficha";
    pub const LOADING_TEXT: &str = "Consultando repositorios, Flathub y el AUR…";
    pub const MISSING_TITLE: &str = "No se encontró este paquete";
    pub const MISSING_TEXT: &str = "Ya no está en los repositorios, en Flathub ni en el AUR.";
    pub const INSTALL: &str = "Instalar";
    pub const REMOVE: &str = "Quitar";
    pub const WHERE: &str = "Dónde instalarla";
    pub const WHY_REPO: &str = "Recomiendo los repositorios: se actualizan junto al sistema, comparten bibliotecas y pesan menos.";
    pub const WHY_FLATPAK: &str = "La versión de Flathub va aislada y trae su propio runtime: pesa más, pero no depende de tu sistema.";
    pub const WHY_AUR: &str = "El AUR no pasa por los repositorios: se compila en tu equipo y Calisto revisa la compilación.";
    pub const SCREENSHOTS: &str = "Capturas";
    pub const NO_SCREENSHOTS: &str = "Sin capturas en el catálogo local";
    pub const VERSION: &str = "Versión";
    pub const ORIGIN: &str = "Origen";
    pub const DOWNLOAD: &str = "Descarga";
    pub const INSTALLED_SIZE: &str = "Instalado";
    pub const NEW_DEPS: &str = "Dependencias nuevas";
    pub const UNKNOWN: &str = "—";
    pub const ALREADY_INSTALLED: &str = "Ya instalada";
    pub const NO_NEW_DEPS: &str = "Ninguna: solo este paquete";
    pub const DEPS_AT_BUILD: &str = "Al compilar";
    pub const DEPS_RUNTIME: &str = "Runtime de Flatpak";
    pub const DEPS_TITLE: &str = "Entrarían estos paquetes";
    pub const PERMISSIONS: &str = "Permisos de Flatpak";
    pub const OPEN_BARITA: &str = "Abrir en Barita";
    pub const NO_PERMISSIONS: &str = "Sin permisos especiales";
    pub const MAINTAINER: &str = "Mantenedor";
    pub const VOTES: &str = "Votos";
    pub const OUT_OF_DATE: &str = "Desactualizado";
    pub const PAGE: &str = "Página";
    pub const REPOSITORY: &str = "Repositorio";
    pub const LICENSES: &str = "Licencias";
    pub const REASON: &str = "Motivo de la instalación";
    pub const DEPENDS: &str = "Dependencias";
    pub const OPTIONAL_DEPS: &str = "Dependencias opcionales";
    pub const REQUIRED_BY: &str = "Lo piden";
    pub const OPTIONAL_FOR: &str = "Opcional para";
    pub const FILES: &str = "Archivos instalados";
    pub const TECHNICAL: &str = "Ficha técnica";
    pub const NO_APP_CARD: &str =
        "Paquete sin ficha de aplicación: no trae descripción larga, capturas ni icono.";

    /// What the selector says under an origin's name.
    pub fn option_line(origin: &Origin, version: &str, download: Option<&str>) -> String {
        let mut parts = Vec::new();
        if !version.is_empty() {
            parts.push(version.to_owned());
        }
        if let Some(download) = download {
            parts.push(download.to_owned());
        }
        parts.push(
            match origin {
                Origin::Repo { .. } => "se actualiza con el sistema",
                Origin::Flathub { .. } => "aislada",
                Origin::Aur => "se compila aquí",
            }
            .to_owned(),
        );
        parts.join(" · ")
    }

    /// The accessible name of an origin's option.
    pub fn option_label(name: &str, chosen: bool) -> String {
        if chosen {
            format!("{name}, elegido")
        } else {
            name.to_owned()
        }
    }

    pub fn deps_toggle(open: bool) -> &'static str {
        if open {
            "Ocultar"
        } else {
            "Ver todos"
        }
    }

    pub fn new_deps(count: usize) -> String {
        if count == 1 {
            "1 paquete más".to_owned()
        } else {
            format!("{count} paquetes más")
        }
    }

    pub fn and_more(count: usize) -> String {
        format!("y {count} más")
    }

    pub fn flagged_on(date: &str) -> String {
        format!("Marcado el {date}")
    }

    pub fn reason(reason: InstallReason) -> &'static str {
        match reason {
            InstallReason::Explicit => "Instalado a propósito",
            InstallReason::Dependency => "Dependencia de otro paquete",
        }
    }

    /// The first line (what Calisto says) and the second (what it means) of the AUR card.
    pub fn calisto(state: Option<&Calisto>) -> (String, String) {
        match state {
            None => (
                "Calisto: sin consultar".to_owned(),
                "El estado de la revisión se lee al instalar.".to_owned(),
            ),
            Some(Calisto::Unreviewed) => (
                "Calisto: sin revisar".to_owned(),
                "Nadie ha mirado este PKGBUILD en tu equipo.".to_owned(),
            ),
            Some(Calisto::Approved { version }) => (
                "Calisto: revisado".to_owned(),
                format!("Aprobado en la versión {version}."),
            ),
            Some(Calisto::Stale { approved }) => (
                "Calisto: versión sin revisar".to_owned(),
                format!("Se aprobó la {approved}; esta es otra."),
            ),
        }
    }

    /// The chips of a Flatpak app's permissions: the words and whether it leaves the sandbox.
    pub fn permission_chips(permissions: &Permissions) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        let mut add = |text: String, broad: bool| {
            if !out.iter().any(|(known, _)| *known == text) {
                out.push((text, broad));
            }
        };
        if permissions.network {
            add("Red".to_owned(), false);
        }
        for socket in &permissions.sockets {
            match socket.as_str() {
                "wayland" => add("Ventanas Wayland".to_owned(), false),
                "x11" => add("Ventanas X11".to_owned(), true),
                "fallback-x11" => add("X11 si no hay Wayland".to_owned(), false),
                "pulseaudio" => add("Sonido".to_owned(), false),
                "session-bus" => add("Todo el bus de sesión".to_owned(), true),
                "system-bus" => add("Todo el bus del sistema".to_owned(), true),
                "cups" => add("Impresión".to_owned(), false),
                "ssh-auth" => add("Agente SSH".to_owned(), false),
                _ => {}
            }
        }
        for device in &permissions.devices {
            match device.as_str() {
                "dri" => add("Gráfica (GPU)".to_owned(), false),
                "all" => add("Todos los dispositivos".to_owned(), true),
                "input" => add("Dispositivos de entrada".to_owned(), false),
                _ => {}
            }
        }
        for entry in &permissions.filesystems {
            let (path, read_only) = match entry.strip_suffix(":ro") {
                Some(path) => (path, true),
                None => (entry.split(':').next().unwrap_or(entry), false),
            };
            match path {
                "host" => add("Todo el sistema de archivos".to_owned(), true),
                "home" => add("Toda tu carpeta personal".to_owned(), !read_only),
                "host-os" => add("Programas del sistema".to_owned(), false),
                "host-etc" => add("Configuración del sistema".to_owned(), false),
                other => {
                    let name = other.strip_prefix("xdg-").unwrap_or(other);
                    let suffix = if read_only { " (solo lectura)" } else { "" };
                    add(format!("Carpeta {name}{suffix}"), false);
                }
            }
        }
        if !permissions.session_bus.is_empty() {
            add(
                format!("Bus de sesión: {}", permissions.session_bus.len()),
                false,
            );
        }
        let _ = origin::AUR;
        out
    }
}

/// The names of the jobs and of their steps.
pub mod job {
    pub const SYSTEM: &str = "Sistema";
    pub const AUR: &str = "AUR";
    pub const FLATPAK: &str = "Flatpak";
    pub const USER_FILES: &str = "Tus archivos";
    pub const UPDATING_SYSTEM: &str = "Actualizando el sistema";
    pub const UPDATING_ALL: &str = "Actualizándolo todo";
    pub const UPDATING_AUR: &str = "Actualizando el AUR";
    pub const UPDATING_FLATPAK: &str = "Actualizando Flatpak";
    pub const CLEANING: &str = "Limpiando";

    pub fn installing(name: &str) -> String {
        format!("Instalando {name}")
    }

    pub fn removing(name: &str) -> String {
        format!("Quitando {name}")
    }

    pub fn updating(name: &str) -> String {
        format!("Actualizando {name}")
    }

    pub fn upgrading_and_installing(names: &[&str]) -> String {
        format!("Actualizando el sistema e instalando {}", names.join(", "))
    }
}

/// What the helper's state says over a page and on a refused button.
pub mod helper {
    use malaquita_core::install::HelperState;

    /// The command that installs or rebuilds the packaged helper.
    pub const COMMAND: &str = "cd malaquita-helper/packaging && makepkg -si";

    pub fn note(state: &HelperState) -> Option<String> {
        match state {
            HelperState::Ready => None,
            HelperState::Missing => Some(format!(
                "El asistente de Malaquita no está instalado, así que los botones que piden contraseña están apagados. Instálalo con: {COMMAND}"
            )),
            HelperState::Unsafe(why) => Some(format!(
                "El asistente de Malaquita no es de fiar ({why}), así que los botones que piden contraseña están apagados. Reinstálalo con: {COMMAND}"
            )),
        }
    }
}

/// The dialogs of a removal, a cleanup and closing.
pub mod dialog {
    pub const REMOVE: &str = "Quitar";
    pub const REMOVE_DEPS: &str = "Se quitan también las dependencias que nadie más usa.";
    pub const CLEAN: &str = "Limpiar";
    pub const CLEAN_LEAD: &str = "Esto se borra:";
    pub const CLEAN_PERMANENT: &str = "Lo que está en tu carpeta personal (~/.cache y los clones de paru) se borra para siempre: no va a la papelera.";
    pub const CLEAN_PASSWORD: &str = "Pedirá la contraseña una vez por cada operación del sistema.";
    pub const CLOSE_TITLE: &str = "Hay una operación en marcha";
    pub const CLOSE_TEXT: &str = "Si cierras la ventana, el asistente termina lo que empezó, pero no verás el resultado aquí. Si aún no empezó a escribir, se cancela.";
    pub const CLOSE: &str = "Cerrar igualmente";
    pub const CLOSE_APPIMAGE_TEXT: &str = "Si cierras la ventana, Calisto sigue trabajando y no verás el resultado aquí: míralo en Instalados. Lo que esté en cola detrás no se hará.";

    pub fn remove_dependents(count: usize) -> String {
        if count == 1 {
            "Se quita también 1 paquete que lo necesita.".to_owned()
        } else {
            format!("Se quitan también {count} paquetes que lo necesitan.")
        }
    }

    pub fn frees(bytes: u64) -> String {
        format!("Libera {}.", super::size::binary(bytes))
    }

    pub fn clean_title(total: u64) -> String {
        format!("¿Limpiar {}?", super::size::binary(total))
    }
}

/// libalpm's questions.
pub mod question {
    use malaquita_core::run::Question;
    use malaquita_proto::QuestionKind;

    pub struct Words {
        pub title: String,
        pub text: String,
        pub yes: &'static str,
        pub no: &'static str,
    }

    pub fn words(question: &Question) -> Words {
        let first = question.subjects.first().cloned().unwrap_or_default();
        let second = question.subjects.get(1).cloned().unwrap_or_default();
        let all = question.subjects.join(", ");
        let (title, text, yes) = match question.kind {
            QuestionKind::Provider => (
                format!("Hay varias opciones para «{first}»"),
                format!(
                    "pacman necesita un paquete que ofrezca «{first}» y hay varios. Elige uno."
                ),
                "",
            ),
            QuestionKind::ReplacePackage => (
                format!("¿Reemplazar {first} por {second}?"),
                "El paquete nuevo sustituye al instalado.".to_owned(),
                "Reemplazar",
            ),
            QuestionKind::ConflictRemoval => (
                format!("{second} choca con {first}"),
                format!("¿Quitar {first} para poder instalar {second}?"),
                "Quitar",
            ),
            QuestionKind::CorruptedPackage => (
                format!("El paquete {first} está dañado"),
                "¿Borrarlo de la caché y descargarlo otra vez?".to_owned(),
                "Borrar y reintentar",
            ),
            QuestionKind::InstallIgnored => (
                format!("{first} está en IgnorePkg"),
                "pacman lo ignora a propósito. ¿Instalarlo igualmente?".to_owned(),
                "Instalar",
            ),
            QuestionKind::RemoveHeld => (
                "Paquetes sin dependencias resolubles".to_owned(),
                format!("No se pueden actualizar: {all}. ¿Saltarlos en esta actualización?"),
                "Saltarlos",
            ),
        };
        Words {
            title,
            text,
            yes,
            no: "No",
        }
    }
}

/// Instalados.
pub mod installed {
    pub const ORPHAN: &str = "Huérfano";
    pub const OPEN_CARD: &str = "Abrir la ficha";
    pub const LOADING_TITLE: &str = "Leyendo lo instalado";
    pub const LOADING_TEXT: &str = "Paquetes, AUR y Flatpak…";
    pub const FAILED_TITLE: &str = "No se pudo leer lo instalado";
    pub const FAILED_TEXT: &str =
        "La base de datos de pacman no se abrió. Vuelve a entrar en la página para reintentar.";
    pub const SORTS: [&str; 3] = ["Tamaño", "Fecha", "Nombre"];
    pub const NO_ORPHANS_TITLE: &str = "No hay huérfanos";
    pub const NO_ORPHANS_TEXT: &str = "Nada instalado como dependencia se ha quedado sin uso.";
    pub const NOTHING_TITLE: &str = "Nada con este filtro";
    pub const NOTHING_TEXT: &str = "Cambia el origen o el tipo.";
    pub const DEPENDENCY_NOTE: &str =
        "Una dependencia solo se puede quitar si nada la usa: Malaquita lo comprueba antes.";

    pub fn remove_label(name: &str) -> String {
        format!("Quitar {name}")
    }

    pub fn origin_filter(index: usize, count: usize) -> String {
        let word = ["Todo", "Repositorios", "AUR", "Flatpak", "AppImage"][index.min(4)];
        format!("{word} {}", super::explore::thousands(count))
    }

    pub fn kind_filter(index: usize, count: usize) -> String {
        let word = ["Explícitos", "Dependencias", "Huérfanos", "Todos"][index.min(3)];
        format!("{word} {}", super::explore::thousands(count))
    }

    pub fn show_more(next: usize, left: usize) -> String {
        format!("Mostrar {next} más de {}", super::explore::thousands(left))
    }

    pub fn status(packages: usize, flatpaks: usize, appimages: usize) -> String {
        let mut text = format!(
            "{} paquetes · {} apps de Flatpak",
            super::explore::thousands(packages),
            super::explore::thousands(flatpaks)
        );
        if appimages > 0 {
            text.push_str(&format!(" · {appimages} AppImage"));
        }
        text
    }
}

/// Actualizaciones.
pub mod updates {
    use celestina_updates::Origin;

    pub const NOTHING_HERE: &str = "Nada que actualizar aquí.";
    pub const APPIMAGE: &str = "AppImage";
    pub const APPIMAGE_UPDATE: &str = "Actualizar";
    pub const APPIMAGE_JOB: &str = "Actualizar AppImage";
    pub const NOT_CHECKED: &str = "Sin comprobar";
    pub const NOT_BY_ITSELF: &str = "No se actualiza sola";
    pub const CURRENT: &str = "Al día";
    pub const REVIEW_LINE: &str = "Viene firmada con otra clave o sin firma. No se instala.";
    pub const CHECK_OFF: &str = "La comprobación de AppImage está apagada en Calisto.";
    pub const CALISTO_OFF: &str = "Calisto está apagado: los AppImage no se muestran.";
    pub const CALISTO_OLD: &str =
        "Calisto es de una versión que Malaquita no entiende: los AppImage no se muestran.";
    pub const CALISTO_DOWN: &str = "Calisto no responde: los AppImage no se pueden comprobar.";
    pub const APPIMAGE_NOTE: &str =
        "«Actualizar todo» hace repositorios, AUR, Flatpak y después AppImage.";

    pub fn available(from: Option<&str>, to: &str, host: Option<&str>) -> String {
        let versions = from.map_or_else(|| to.to_owned(), |f| format!("{f} → {to}"));
        match host {
            Some(host) => format!("{versions} · desde {host}"),
            None => versions,
        }
    }

    pub fn check_failed(host: Option<&str>) -> String {
        match host {
            Some(host) => format!("No se pudo comprobar en {host}."),
            None => "No se pudo comprobar.".to_owned(),
        }
    }
    pub const ASKS_REBOOT: &str = "Pide reinicio";
    pub const CHECKING_TITLE: &str = "Comprobando actualizaciones";
    pub const CHECKING_TEXT: &str = "Repositorios, AUR y Flathub…";
    pub const CHECKING_LINE: &str = "Comprobando repositorios, AUR y Flathub…";
    pub const CHECK_NOW: &str = "Comprobar";
    pub const IN_TERMINAL: &str = "Actualizar en la terminal";
    pub const ALL: &str = "Actualizar todo";
    pub const UP_TO_DATE_TITLE: &str = "Todo al día";
    pub const UP_TO_DATE_TEXT: &str = "Sistema, AUR y Flatpak no tienen nada pendiente.";
    pub const READ: &str = "Leer";
    pub const NEWS_FAILED: &str = "No se pudieron leer las noticias de Arch.";
    pub const RETRY: &str = "Reintentar";
    pub const FAILED_TITLE: &str = "No se pudo comprobar";
    pub const FAILED_TEXT: &str = "checkupdates no llegó a los espejos o no está instalado. Los datos anteriores se conservan.";

    pub fn group(origin: Origin) -> (&'static str, &'static str) {
        match origin {
            Origin::Repo => ("Sistema", "Actualizar sistema"),
            Origin::Aur => ("AUR", "Actualizar AUR"),
            Origin::Flatpak => ("Flatpak", "Actualizar Flatpak"),
        }
    }

    pub fn count(count: usize) -> String {
        match count {
            0 => "Al día".to_owned(),
            1 => "1 actualización".to_owned(),
            n => format!("{n} actualizaciones"),
        }
    }

    pub fn versions(from: &str, to: &str) -> String {
        if from.is_empty() {
            to.to_owned()
        } else {
            format!("{from} → {to}")
        }
    }

    pub fn checked(minutes: u64) -> String {
        match minutes {
            0 => "Comprobado ahora mismo".to_owned(),
            1 => "Comprobado hace 1 min".to_owned(),
            n => format!("Comprobado hace {n} min"),
        }
    }

    pub const REBOOT_SHOW: &str = "Ver cuáles";
    pub const REBOOT_HIDE: &str = "Ocultar";

    pub fn reboot_title(count: usize) -> String {
        match count {
            1 => "1 paquete pide reiniciar".to_owned(),
            n => format!("{n} paquetes piden reiniciar"),
        }
    }

    /// The first two names, and how many more there are.
    pub fn reboot_names(names: &[&str]) -> String {
        match names {
            [] => String::new(),
            [one] => (*one).to_owned(),
            [first, second] => format!("{first} y {second}"),
            [first, second, rest @ ..] => format!("{first}, {second} y {} más", rest.len()),
        }
    }

    pub fn news_line(title: &str) -> String {
        format!("Antes de actualizar, noticia de Arch: «{title}»")
    }

    pub fn show_rest(count: usize) -> String {
        format!("Mostrar las {count} restantes")
    }

    pub fn all_note(repo: usize, flatpak: usize, aur: usize) -> String {
        format!(
            "«Actualizar todo» actualiza el sistema (una contraseña), luego el AUR (otra) y luego Flatpak. Ahora: {repo} del sistema, {aur} del AUR y {flatpak} de Flatpak."
        )
    }
}

/// Mantenimiento.
pub mod maintenance {
    pub const PACMAN_CACHE: &str = "Caché de pacman";
    pub const PARU_CACHE: &str = "Caché de paru";
    pub const ORPHANS: &str = "Paquetes huérfanos";
    pub const RUNTIMES: &str = "Runtimes de Flatpak sin uso";
    pub const JOURNAL: &str = "Registro del sistema";
    pub const USER_CACHE: &str = "Caché de usuario (~/.cache)";
    pub const USER_CACHE_TEXT: &str =
        "Nada viene marcado: parte de esto no se regenera. Elige carpeta a carpeta.";
    pub const LOADING_TITLE: &str = "Calculando tamaños";
    pub const LOADING_TEXT: &str = "Cachés, huérfanos, runtimes y registro…";
    pub const CLEAN: &str = "Limpiar seleccionado";
    pub const BELOW: &str = "Ya está por debajo de 200 MiB";
    pub const COULD_NOT: &str = "No se pudo calcular";

    pub fn pacman_cache(items: usize) -> String {
        format!("{items} archivos antiguos; conserva las 2 últimas versiones de cada paquete.")
    }

    pub fn paru_cache(items: usize) -> String {
        format!("{items} clones de PKGBUILD de paquetes que ya no tienes.")
    }

    pub fn orphans(items: usize) -> String {
        format!("{items} paquetes instalados como dependencia que nada necesita.")
    }

    pub fn runtimes(items: usize) -> String {
        format!("{items} runtimes que ninguna app pide.")
    }

    pub fn journal(bytes: u64) -> String {
        format!("Usa {}; se deja en 200 MiB.", super::size::binary(bytes))
    }

    pub fn selected(total: u64) -> String {
        if total == 0 {
            "Nada seleccionado".to_owned()
        } else {
            format!("Seleccionado: {}", super::size::binary(total))
        }
    }

    pub fn other_dirs(open: bool, more: usize) -> String {
        if open {
            "Menos carpetas".to_owned()
        } else {
            format!("Otras {more} carpetas")
        }
    }
}

/// Historial.
pub mod history {
    pub const INSTALLED: &str = "Instalado";
    pub const UPGRADED: &str = "Actualizado";
    pub const DOWNGRADED: &str = "Degradado";
    pub const REINSTALLED: &str = "Reinstalado";
    pub const REMOVED: &str = "Quitado";
    pub const FLATPAK_LINE: &str = "Flatpak";
    pub const LOADING_TITLE: &str = "Leyendo el historial";
    pub const LOADING_TEXT: &str = "pacman.log y flatpak history…";
    pub const EMPTY_TITLE: &str = "Sin historial";
    pub const EMPTY_TEXT: &str = "No hay transacciones en pacman.log ni en Flatpak.";

    const MONTHS: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];

    /// `25 dic 14:03` (UTC, as the log's epoch has no zone).
    pub fn when(epoch: i64) -> String {
        let days = epoch.div_euclid(86_400);
        let secs = epoch.rem_euclid(86_400);
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let _ = era;
        let name = MONTHS[usize::try_from(month - 1).unwrap_or(0).min(11)];
        format!("{day} {name} {:02}:{:02}", secs / 3600, secs % 3600 / 60)
    }

    /// `2 actualizados, 1 instalado` from the counts of installed, upgraded, downgraded,
    /// reinstalled and removed.
    pub fn summary(counts: &[usize; 5]) -> String {
        let words = [
            ("instalado", "instalados"),
            ("actualizado", "actualizados"),
            ("degradado", "degradados"),
            ("reinstalado", "reinstalados"),
            ("quitado", "quitados"),
        ];
        let parts: Vec<String> = counts
            .iter()
            .zip(words)
            .filter(|(count, _)| **count > 0)
            .map(|(count, (one, many))| format!("{count} {}", if *count == 1 { one } else { many }))
            .collect();
        parts.join(", ")
    }

    pub fn flatpak_summary(change: &str) -> String {
        if change.contains("uninstall") {
            "Flatpak: app quitada".to_owned()
        } else if change.contains("update") {
            "Flatpak: actualización".to_owned()
        } else {
            "Flatpak: instalación".to_owned()
        }
    }

    pub fn row_label(when: &str, summary: &str, open: bool) -> String {
        format!(
            "{when}, {summary}, {}",
            if open { "abierto" } else { "cerrado" }
        )
    }
}

/// The bottom panel.
pub mod panel {
    use malaquita_proto::{Outcome, Stage};

    pub const SHOW_LOG: &str = "Ver registro";
    pub const HIDE_LOG: &str = "Ocultar registro";
    pub const LOG: &str = "Registro";
    pub const CANCEL: &str = "Cancelar";
    pub const CLOSE: &str = "Cerrar";
    pub const RETRY: &str = "Reintentar";
    pub const REVIEW: &str = "Revisar";
    pub const RESUME: &str = "Ya la aprobé, seguir";
    pub const CANCEL_INSTALL: &str = "Cancelar instalación";
    pub const UPGRADE_AND_INSTALL: &str = "Actualizar todo e instalar";
    pub const ASKING: &str = "pacman espera tu respuesta";
    pub const CANCELLING: &str = "Cancelando…";
    pub const NO_CANCEL: &str = "Ya no se puede cancelar";

    pub fn progress_label(fraction: f32) -> String {
        format!("Progreso: {} %", (fraction.clamp(0.0, 1.0) * 100.0).round())
    }

    pub fn with_queue(title: &str, queued: usize) -> String {
        format!("{title} (+{queued} en cola)")
    }

    pub fn review_line(pkgbase: &str) -> String {
        format!("Calisto necesita tu revisión de «{pkgbase}»")
    }

    const STARTING: &str = "Esperando la contraseña y empezando…";

    /// The body of the Island's notice: the stage, its package and how far.
    pub fn live_line(stage: Option<Stage>, package: &str, done: u32, total: u32) -> String {
        let Some(stage) = stage else {
            return STARTING.to_owned();
        };
        let mut line = stage_word(stage).to_owned();
        if !package.is_empty() {
            line.push_str(&format!(" {package}"));
        }
        if total > 0 {
            line.push_str(&format!(" · {done} de {total}"));
        }
        line
    }

    /// The summary of the Island's notice while a system upgrade counts packages.
    pub fn updating_packages(count: u32) -> String {
        if count == 1 {
            "Actualizando 1 paquete".to_owned()
        } else {
            format!("Actualizando {count} paquetes")
        }
    }

    fn stage_word(stage: Stage) -> &'static str {
        match stage {
            Stage::Refresh => "Sincronizando",
            Stage::Download => "Descargando",
            Stage::Verify => "Comprobando integridad",
            Stage::Install => "Instalando",
            Stage::Remove => "Quitando",
            Stage::Hooks => "Ejecutando hooks",
            Stage::Other => "Trabajando",
        }
    }

    pub fn running_line(
        stage: Option<Stage>,
        package: &str,
        done: u32,
        total: u32,
        bytes: u64,
        step: Option<(usize, usize, &str)>,
        committed: bool,
    ) -> String {
        let mut parts = Vec::new();
        if let Some((at, of, label)) = step {
            parts.push(format!("Paso {at} de {of}: {label}"));
        }
        match stage {
            None => parts.push(STARTING.to_owned()),
            Some(stage) => {
                let mut line = stage_word(stage).to_owned();
                if total > 0 {
                    line.push_str(&format!(" {done} de {total}"));
                }
                if !package.is_empty() {
                    line.push_str(&format!(" · {package}"));
                }
                if bytes > 0 && stage == Stage::Download {
                    line.push_str(&format!(" · {}", super::size::binary(bytes)));
                }
                parts.push(line);
            }
        }
        if committed {
            parts.push(NO_CANCEL.to_owned());
        }
        parts.join(" · ")
    }

    /// Said after a failure that left the system part done.
    pub const SYSTEM_REBOOT: &str =
        "El sistema sí se actualizó: hace falta reiniciar para usar lo nuevo.";

    /// The title and the text an outcome shows. `job` is what ran.
    pub fn outcome(outcome: &Outcome, job: &str, reboot: bool) -> (String, String) {
        let (title, text) = match outcome {
            Outcome::Done => (
                "Listo".to_owned(),
                if reboot {
                    format!("{job}: hecho. Hace falta reiniciar para usar lo nuevo.")
                } else {
                    format!("{job}: hecho.")
                },
            ),
            Outcome::NoAgent => (
                "No se pudo pedir la contraseña".to_owned(),
                "No hay un agente de polkit en esta sesión. Inicia el agente de Celestina y vuelve a intentarlo. No se ha cambiado nada.".to_owned(),
            ),
            Outcome::Denied => (
                "Contraseña rechazada o cancelada".to_owned(),
                "polkit no autorizó la operación. No se ha cambiado nada.".to_owned(),
            ),
            Outcome::Cancelled => (
                "Cancelado".to_owned(),
                "Lo ya instalado se queda; el resto no se tocó.".to_owned(),
            ),
            Outcome::Locked => (
                "pacman está ocupado".to_owned(),
                "otra operación de pacman está en marcha. Espera a que termine y reintenta.".to_owned(),
            ),
            Outcome::NeedsUpgrade => (
                "Hay que actualizar el sistema primero".to_owned(),
                "Ese paquete no está en tus bases de datos locales. Se puede actualizar todo e instalarlo en una sola operación.".to_owned(),
            ),
            Outcome::Conflict { files } => (
                "Conflicto de archivos".to_owned(),
                format!(
                    "pacman paró antes de escribir. Archivos: {}. No se ha cambiado nada.",
                    files.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                ),
            ),
            Outcome::Protected { names } => (
                "Paquetes protegidos".to_owned(),
                format!("No se quitan: {}. No se ha cambiado nada.", names.join(", ")),
            ),
            Outcome::Failed { message } => ("No se pudo completar".to_owned(), message.clone()),
            Outcome::Refused => (
                "Operación rechazada".to_owned(),
                "El asistente no acepta esta petición.".to_owned(),
            ),
        };
        (title, text)
    }
}

/// `AppImage` programs: the install sheet and what Calisto refuses.
pub mod appimage {
    use calisto_client::profiles::ProfileKey;
    use calisto_client::{Reason, ResultStatus, X11Support};
    use malaquita_core::appimage::{Choices, SheetAction};

    pub const LABEL: &str = "AppImage";
    pub const TITLE: &str = "Instalar un AppImage";
    pub const BUTTON: &str = "Instalar un AppImage…";
    pub const FILTER: &str = "AppImage";
    pub const CLOSE: &str = "Cerrar";
    pub const READING_TITLE: &str = "Leyendo el archivo…";
    pub const READING_TEXT: &str = "Calisto lo está mirando. No se ejecuta para instalarlo.";
    pub const REFUSED_TITLE: &str = "No se puede instalar";
    pub const FAILED_TITLE: &str = "No se pudo mirar el archivo";
    pub const MISSING: &str = "El archivo ya no está donde estaba.";
    pub const BAD_NAME: &str = "La ruta del archivo no se puede leer como texto.";
    pub const SIZE: &str = "Tamaño";
    pub const SIGNATURE: &str = "Firma";
    pub const UPDATES: &str = "Actualiza";
    pub const ELECTRON: &str = "Electron";
    pub const WINDOWS: &str = "Ventanas";
    pub const OWN_X11: &str =
        "X11 propio. Solo para ella: no ve las demás ventanas ni lo que tecleas en ellas.";
    pub const ELECTRON_TEXT: &str = "Se abre sin su caja interna; la caja de Calisto la sustituye.";
    pub const UNSIGNED: &str =
        "Sin firma: no se sabe quién lo hizo. Instálalo solo si el archivo viene de donde esperas.";
    pub const PIN_CHANGED: &str =
        "La firma no es la de la versión instalada. Calisto pedirá tu revisión.";
    pub const PERMISSIONS: &str = "Permisos (ninguno viene marcado)";
    pub const NO_PERMISSIONS: &str = "No pide nada. Se abre aislada: sin red, gráfica ni sonido.";
    pub const PANIC: &str =
        "Calisto tiene el pánico puesto: las apps aisladas no arrancan en su caja.";
    pub const BUSY_NOTE: &str = "Calisto está con otro AppImage.";
    pub const REVIEW_NEEDED: &str = "Calisto necesita tu revisión.";
    pub const NOT_CONFIRMED: &str =
        "Calisto no confirmó cómo terminó. Mira Instalados antes de repetirlo.";
    pub const LOST: &str =
        "Se perdió la conexión con Calisto. El trabajo puede seguir: mira Instalados antes de repetirlo.";

    pub fn install_title(name: &str) -> String {
        format!("Instalar {name}")
    }

    pub fn job_title(name: &str) -> String {
        format!("Instalando {name}")
    }

    pub fn head_line(version: Option<&str>, file: &str) -> String {
        match version {
            Some(version) => format!("{version} · {file}"),
            None => file.to_owned(),
        }
    }

    pub fn sizes(file: u64, tree: u64) -> String {
        format!(
            "{} el archivo · unos {} instalado",
            super::size::binary(file),
            super::size::binary(tree)
        )
    }

    /// The key's first and last groups are enough to compare two of them.
    pub fn short_key(fingerprint: &str) -> String {
        let chars: Vec<char> = fingerprint.chars().collect();
        if chars.len() <= 12 {
            return fingerprint.to_owned();
        }
        let head: String = chars[..8].iter().collect();
        let tail: String = chars[chars.len() - 4..].iter().collect();
        format!("{head}…{tail}")
    }

    pub fn signed(uid: Option<&str>, fingerprint: Option<&str>) -> String {
        let who = uid.unwrap_or("clave sin nombre");
        let key = fingerprint.map(short_key).unwrap_or_default();
        format!("Firmada · {who} · {key}. Las próximas versiones deben llevar la misma.")
    }

    pub fn update_line(host: Option<&str>) -> String {
        match host {
            Some(host) => format!("Se actualiza desde {host}."),
            None => "No se actualiza sola. Para actualizar, abre un archivo más nuevo.".to_owned(),
        }
    }

    pub fn relation_note(
        action: SheetAction,
        installed: Option<&str>,
        new: Option<&str>,
        x11: X11Support,
    ) -> Option<String> {
        let old = installed.unwrap_or("la instalada");
        let new = new.unwrap_or("la nueva");
        match action {
            SheetAction::Install => None,
            SheetAction::Update => Some(format!(
                "{old} → {new}. Conserva sus permisos y la anterior queda para volver atrás."
            )),
            SheetAction::Downgrade => Some(format!(
                "Es más antigua que la instalada ({old}). Si la instalas, la {old} queda guardada y puedes volver a ella."
            )),
            SheetAction::AlreadyInstalled => Some(format!("Ya la tienes ({old}).")),
            SheetAction::NeedsX11 => Some(
                match x11 {
                    X11Support::BridgeMissing | X11Support::Ready => "Necesita X11, y falta «xwayland-satellite» para darle uno propio. No se puede instalar.",
                    X11Support::Older => "Necesita X11. Hace falta Calisto 0.12 o posterior.",
                    X11Support::Unknown => "Necesita X11. Calisto aún no dice si puede darle uno propio.",
                }
                .to_owned(),
            ),
        }
    }

    /// The button's word; none when there is nothing to install.
    pub fn verb(action: SheetAction, version: Option<&str>) -> Option<String> {
        match action {
            SheetAction::Install => Some("Instalar".to_owned()),
            SheetAction::Update => Some("Actualizar".to_owned()),
            SheetAction::Downgrade => Some(match version {
                Some(version) => format!("Instalar la {version}"),
                None => "Instalar la más antigua".to_owned(),
            }),
            SheetAction::AlreadyInstalled | SheetAction::NeedsX11 => None,
        }
    }

    pub fn permission(key: &ProfileKey) -> &'static str {
        match key {
            ProfileKey::Network => "Red",
            ProfileKey::Dri => "Gráfica (GPU)",
            ProfileKey::Pulseaudio => "Sonido",
            _ => "Otro",
        }
    }

    pub fn summary(choices: Choices) -> String {
        let on: Vec<&str> = [
            (choices.network, "red"),
            (choices.dri, "gráfica (GPU)"),
            (choices.pulseaudio, "sonido"),
        ]
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect();
        if on.is_empty() {
            "Aislada, sin permisos nuevos".to_owned()
        } else {
            format!("Con {}", on.join(", "))
        }
    }

    /// A failure Calisto keeps: it may be older than the programs for an own X server.
    pub fn past_refusal(reason: &Reason, x11: X11Support) -> String {
        if *reason != Reason::X11Required {
            return refusal(reason);
        }
        match x11 {
            X11Support::Ready => "Necesitaba X11 y no se instaló. Vuelve a intentarlo.",
            X11Support::BridgeMissing => return refusal(reason),
            X11Support::Older => "Necesita X11. Hace falta Calisto 0.12 o posterior.",
            X11Support::Unknown => "Necesitaba X11 y no se instaló.",
        }
        .to_owned()
    }

    /// Why Calisto does not do it, one sentence per reason.
    pub fn refusal(reason: &Reason) -> String {
        let text = match reason {
            Reason::NotAppimage => "El archivo no es un AppImage.",
            Reason::Type1 => {
                "Es un AppImage de formato antiguo (tipo 1): Calisto no lo instala."
            }
            Reason::WrongArch => {
                "Es para otro tipo de procesador y no funcionará en este equipo."
            }
            Reason::PayloadUnsupported => {
                "No se puede leer por dentro: el formato no está soportado o el archivo está dañado."
            }
            Reason::TooLarge => "El AppImage es demasiado grande.",
            Reason::BadSignature => "La firma no es válida: no se ha instalado.",
            Reason::ReviewNeeded => REVIEW_NEEDED,
            Reason::Detected => "El antivirus encontró una amenaza. No se ha instalado nada.",
            Reason::NoUpdate => "No hay ninguna versión más nueva que instalar.",
            Reason::DownloadFailed => "No se pudo descargar la actualización.",
            Reason::Mismatch => {
                "La descarga no coincide con lo anunciado. No se ha instalado nada."
            }
            Reason::X11Required => "Esta aplicación necesita X11 y falta «xwayland-satellite».",
            Reason::ShellExec => {
                "Su entrada del menú es una orden de terminal y no se puede aislar."
            }
            Reason::FlatpakId => "Ya hay una aplicación Flatpak con ese identificador.",
            Reason::Exists => "Ya hay una aplicación, un perfil o una entrada del menú con ese nombre.",
            Reason::Busy => {
                "Calisto está con otro AppImage. Vuelve a intentarlo cuando termine."
            }
            Reason::ChangedSince => "El archivo cambió después de mirarlo. Vuelve a abrirlo.",
            Reason::Disabled => "Calisto está apagado con su interruptor de seguridad.",
            Reason::Io => "Calisto no pudo escribir en tu carpeta. No se ha instalado nada.",
            other => calisto_client::copy::reason(&ResultStatus::Refused, Some(other)),
        };
        text.to_owned()
    }

    /// What the panel says of a running job.
    pub fn phase_line(word: &str, done: u64, total: Option<u64>) -> String {
        match total.filter(|_| done > 0) {
            Some(total) => format!(
                "{word} · {} de {}",
                super::size::binary(done),
                super::size::binary(total)
            ),
            None => format!("{word}…"),
        }
    }

    pub const REMOVE: &str = "Quitar";
    pub const REVIEW: &str = "Revisar";
    pub const ROLLBACK: &str = "Volver a la anterior";
    pub const CHANGE_IN_BARITA: &str = "Cambiar en Barita";
    pub const VERSION: &str = "Versión";
    pub const UNKNOWN_VERSION: &str = "Sin número de versión";
    pub const PERMISSIONS_HELD: &str = "Permisos";
    pub const RUNNING: &str = "Abierta: el cambio vale al reabrirla.";
    pub const UNREAD_TITLE: &str = "Sin noticias de Calisto";
    pub const GONE_TITLE: &str = "Ya no está instalado";
    pub const GONE_TEXT: &str = "Calisto ya no tiene este AppImage.";
    pub const ROW_SUMMARY: &str = "AppImage aislado";
    pub const DETECTED_CHIP: &str = "Amenaza";
    pub const REVIEW_CHIP: &str = "Pide revisión";

    pub fn card_head(version: Option<&str>) -> String {
        version.map_or_else(|| "aislada".to_owned(), |v| format!("{v} · aislada"))
    }

    pub fn previous(version: Option<&str>, size: &str) -> String {
        format!(
            "Anterior: {}, {size} en disco.",
            version.unwrap_or("sin número")
        )
    }

    pub fn detected(detail: Option<&str>) -> String {
        detail.map_or_else(
            || "El antivirus encontró una amenaza.".to_owned(),
            |d| format!("El antivirus encontró una amenaza: {d}."),
        )
    }

    pub fn review_note(version: Option<&str>) -> String {
        format!(
            "Calisto necesita tu revisión: la versión {} no coincide con la firma anterior.",
            version.unwrap_or("nueva")
        )
    }

    /// What the profile holds, and what it does not.
    pub fn grants(values: Option<&calisto_client::profiles::ProfileValues>) -> (String, String) {
        let Some(values) = values else {
            return (
                "Sin leer".to_owned(),
                "Calisto no ha dado el perfil.".to_owned(),
            );
        };
        let all = [
            ("Red", values.network),
            ("Gráfica", values.dri),
            ("Sonido", values.pulseaudio),
        ];
        let words = |on: bool| {
            all.iter()
                .filter(|(_, held)| *held == on)
                .map(|(word, _)| *word)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let held = words(true);
        let off = words(false);
        (
            if held.is_empty() {
                "Ninguno".to_owned()
            } else {
                held
            },
            if off.is_empty() {
                "Ninguno apagado.".to_owned()
            } else {
                format!("Apagados: {off}.")
            },
        )
    }

    pub fn not_installed(name: &str, why: &str) -> String {
        format!("{name} no se instaló. {why}")
    }

    pub fn remove_job(name: &str) -> String {
        format!("Quitar {name}")
    }

    pub fn rollback_job(name: &str) -> String {
        format!("Volver atrás {name}")
    }

    pub const DOWNLOADING: &str = "Descargando";
    pub const VERIFYING: &str = "Verificando";
    pub const EXTRACTING: &str = "Extrayendo";
    pub const SCANNING: &str = "Analizando";
    pub const SWITCHING: &str = "Cambiando de versión";
}

/// The folders an application leaves behind.
pub mod leftovers {
    use std::path::Path;

    use malaquita_core::leftovers::{Chip, Evidence, Word};

    pub const EMPTY: &str = "No dejó carpetas en tu casa.";
    pub const HINT: &str =
        "Lo marcado va a la papelera y se puede recuperar. El resto se queda donde está.";
    pub const NOTHING_MARKED: &str = "Nada marcado";
    pub const CANCEL: &str = "Cancelar";
    pub const ONLY_APP: &str = "Solo quitar la app";
    pub const REMOVE_AND_TRASH: &str = "Quitar y mover a la papelera";
    pub const REMOVE: &str = "Quitar";
    pub const CHOOSE: &str = "Elige qué se va con la app";
    pub const REMOVING: &str = "Quitando…";
    pub const REMOVED: &str = "quitada";
    pub const REMOVED_WITH_FAILURE: &str = "Quitada, con un fallo";
    pub const RESTORE: &str = "Restaurar de la papelera";
    pub const BACK: &str = "Volver";
    pub const RETRY: &str = "Reintentar";
    pub const LOADING_TITLE: &str = "Mirando sus carpetas";
    pub const LOADING_TEXT: &str = "Inventario, paquetes y disco…";
    pub const HANDED: &str = "Archivos que le entregaste";
    pub const HANDED_HINT: &str = "Al quitarla deja de poder leerlos. Los archivos no se tocan.";
    pub const ALSO_GOES: &str = "También se quitan";
    pub const PROGRAM_GOES: &str =
        "El programa, su entrada del menú y su perfil se borran; los archivos .AppImage van a la papelera.";
    pub const DOCUMENTS_CHIP: &str = "Tus documentos";
    pub const CALISTO_DOWN: &str = "Calisto no responde";
    pub const CALISTO_DOWN_TEXT: &str =
        "No se anota lo que crean las apps. Solo ves coincidencias por nombre.";
    pub const CALISTO_QUIET: &str = "Calisto no está anotando";
    pub const CALISTO_QUIET_TEXT: &str =
        "No se anota lo que crean las apps ahora. Ves lo anotado hasta ahora y coincidencias por nombre.";
    pub const CALISTO_KEPT_TEXT: &str =
        "No se anota lo que crean las apps. Ves el último inventario guardado y coincidencias por nombre.";
    pub const HANDED_UNREAD: &str = "No se pudo leer lo que le entregaste";
    pub const HANDED_UNREAD_TEXT: &str =
        "Al quitarla se retiran igualmente sus permisos sobre tus archivos.";
    pub const NOT_REMOVED: &str = "La app no se quitó";
    pub const NOT_REMOVED_TEXT: &str = "Ya se habían retirado sus permisos sobre tus archivos.";
    pub const PARTIAL_TEXT: &str =
        "Algo cambió mientras se movía y sigue en su sitio. Lo demás está en la papelera.";
    pub const WITHDRAW_FAILED: &str = "No se pudieron retirar sus permisos";
    pub const WITHDRAW_FAILED_TEXT: &str =
        "La app ya está quitada. Puedes reintentarlo en Mantenimiento.";
    pub const SECTION: &str = "Restos de apps quitadas";
    pub const SECTION_EMPTY: &str = "No hay restos de apps quitadas.";
    pub const MOVE: &str = "Mover a la papelera";
    pub const CARD_LABEL: &str = "Lo que ha creado en tu casa";
    pub const CARD_EMPTY: &str = "No ha creado carpetas que se sepa.";
    pub const CARD_STARTS_TODAY: &str =
        "La observación empieza hoy. De momento solo hay coincidencias por nombre.";

    pub fn card_since(day: &str) -> String {
        format!("Calisto anota esto desde el {day}. Lo anterior sale por nombre.")
    }

    pub fn remove_title(name: &str) -> String {
        format!("Quitar {name}")
    }

    pub fn many_title(count: usize) -> String {
        format!("Quitar {count} apps")
    }

    pub fn job_trash() -> String {
        "Moviendo a la papelera".to_owned()
    }

    pub fn job_withdraw() -> String {
        "Retirando permisos".to_owned()
    }

    pub const STEP_TRASH: &str = "Papelera";
    pub const STEP_WITHDRAW: &str = "Permisos";

    pub fn folders(count: usize) -> String {
        if count == 1 {
            "1 carpeta".to_owned()
        } else {
            format!("{count} carpetas")
        }
    }

    /// The footer's sum.
    pub fn sum(count: usize, bytes: u64) -> String {
        if count == 0 {
            NOTHING_MARKED.to_owned()
        } else {
            format!("{} · {}", folders(count), size(bytes))
        }
    }

    /// A size as the rows write it.
    pub fn size(bytes: u64) -> String {
        if bytes < 1 << 20 {
            "< 1 MiB".to_owned()
        } else {
            super::size::binary(bytes)
        }
    }

    /// «7 jun» from an `2026-06-07T…` time.
    pub fn day(time: &str) -> String {
        const MONTHS: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ];
        let mut parts = time.get(..10).unwrap_or_default().split('-').skip(1);
        let month = parts
            .next()
            .and_then(|m| m.parse::<usize>().ok())
            .and_then(|m| MONTHS.get(m.checked_sub(1)?));
        let day = parts.next().and_then(|d| d.parse::<u8>().ok());
        match (day, month) {
            (Some(day), Some(month)) => format!("{day} {month}"),
            _ => time.to_owned(),
        }
    }

    pub fn chip(chip: Chip) -> &'static str {
        match chip {
            Chip::Observed => "Observado",
            Chip::Home => "Su casa",
            Chip::Sandbox => "Sandbox",
            Chip::ByName => "Por nombre",
            Chip::Doubtful => "Dudosa",
            Chip::Shared => "Compartida",
            Chip::Documents => DOCUMENTS_CHIP,
        }
    }

    pub fn reason(evidence: &Evidence) -> String {
        match evidence {
            Evidence::Weak(inner) => reason(inner),
            Evidence::Created { since } => format!("Creada por la app el {}", day(since)),
            Evidence::Wrote { since } => format!("La app escribe aquí desde el {}", day(since)),
            Evidence::Home => "Todo lo que escribe queda aquí".to_owned(),
            Evidence::Sandbox => "Su carpeta de Flatpak".to_owned(),
            Evidence::Package(name) => format!("Coincide con el paquete «{name}»"),
            Evidence::FlatpakId(id) => format!("Coincide con la app «{id}»"),
            Evidence::Similar { exact: false, .. } => "Solo se parece el nombre".to_owned(),
            Evidence::Similar { word, .. } => match word {
                Word::Launcher(word) => format!("Coincide con el lanzador «{word}»"),
                Word::Name(word) => format!("Coincide con el nombre «{word}»"),
                Word::Window(word) => format!("Coincide con la ventana «{word}»"),
            },
            Evidence::Shared(other) => format!("También la escribe o reclama {other}"),
            Evidence::Documents => "Guardó archivos aquí; no se ofrece".to_owned(),
        }
    }

    /// The done state of a package or Flatpak removal.
    pub fn done(name: &str, moved: usize) -> String {
        if moved == 0 {
            format!("{name} se quitó. Sus carpetas siguen en el inventario.")
        } else {
            format!("{name} se quitó. {} en la papelera.", folders(moved))
        }
    }

    /// The same for an `AppImage`.
    pub fn done_appimage(name: &str, moved: usize, withdrawn: bool) -> String {
        let permissions = if withdrawn {
            ", sin permisos sobre tus archivos"
        } else {
            ""
        };
        if moved == 0 {
            format!("{name} se quitó{permissions}. Su casa sigue en el inventario.")
        } else {
            format!(
                "{name} se quitó{permissions}. {} en la papelera.",
                folders(moved)
            )
        }
    }

    pub fn handed_kind(folder: bool, write: bool) -> &'static str {
        match (folder, write) {
            (false, true) => "Archivo · lectura y escritura",
            (false, false) => "Archivo · solo lectura",
            (true, true) => "Carpeta · lectura y escritura",
            (true, false) => "Carpeta · solo lectura",
        }
    }

    pub fn move_failed(home: &Path, path: &Path) -> String {
        format!(
            "No se pudo mover {} a la papelera",
            malaquita_core::leftovers::shown(home, path)
        )
    }

    pub fn partly_moved(home: &Path, path: &Path) -> String {
        format!(
            "Parte de {} sigue en su sitio",
            malaquita_core::leftovers::shown(home, path)
        )
    }

    pub const MOVE_FAILED_TEXT: &str =
        "La app ya está quitada. La carpeta sigue en su sitio y en el inventario.";
    pub const RESTORE_FAILED: &str = "No se pudo restaurar de la papelera.";
    pub const RESTORED: &str = "Restaurado de la papelera.";
    pub const SECTION_MOVE_FAILED: &str = "La carpeta sigue en su sitio.";
}
