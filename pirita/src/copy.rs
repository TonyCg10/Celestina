// language-contract: product-copy
//! The words a person reads in Pirita: the one file of product copy
//! (Spanish). Every other file is English.

/// The application's name, in the window's title.
pub const APP_NAME: &str = "Pirita";

pub const LIBRARY: &str = "Biblioteca";
pub const BOTTLES: &str = "ENTORNOS";
pub const TOOLS: &str = "HERRAMIENTAS";
pub const LOOSE: &str = "Sueltos";
pub const RUNNERS: &str = "Runners";
pub const COMPONENTS: &str = "Componentes";

pub const SEARCH: &str = "Buscar";
pub const ADD_PROGRAM: &str = "Añadir programa";
pub const CONSOLE_MODE: &str = "Modo consola";
/// The window's button and the tray icon's menu.
pub const HIDE_TO_BAR: &str = "Ocultar en la barra";
pub const TRAY_OPEN: &str = "Abrir Pirita";
pub const TRAY_HIDE: &str = "Ocultar ventana";
pub const TRAY_HIDE_ON_LAUNCH: &str = "Ocultar al abrir un juego";
pub const TRAY_QUIT: &str = "Salir de Pirita";

/// The icon menu's line of a live game.
pub fn tray_game(name: &str, paused: bool) -> String {
    let state = if paused { "en pausa" } else { "jugando" };
    format!("{name} · {state}")
}
pub const FILTER: &str = "Filtrar";
pub const FILTER_ALL: &str = "Todos";
pub const FILTER_RECENT: &str = "Recientes";
pub const FILTER_MOST_PLAYED: &str = "Más jugados";
pub const NO_MATCHES: &str = "Nada coincide con la búsqueda";
pub const EMPTY_TITLE: &str = "Aún no hay juegos";
pub const EMPTY_LEAD: &str = "Importa tus entornos de Bottles o añade un programa de Windows.";
pub const IMPORT_BOTTLES: &str = "Importar de Bottles";

pub const PAUSED: &str = "En pausa";
pub const PLAYING: &str = "Jugando";
pub const PLAY: &str = "Jugar";
pub const NEVER_PLAYED: &str = "sin jugar";
pub const NOW: &str = "ahora";
pub const OPEN_FOLDER: &str = "Abrir carpeta";
pub const MORE_ACTIONS: &str = "Más acciones";
pub const OPEN_PAGE: &str = "Abrir ficha";

pub const LAUNCH: &str = "Lanzamiento";
pub const PERFORMANCE: &str = "Rendimiento";
pub const ADVANCED: &str = "Avanzado";
pub const LIKE_BOTTLE: &str = "Como el entorno";
pub const OWN: &str = "Propio";
pub const RESET_TO_BOTTLE: &str = "Volver a como el entorno";
pub const LIKE_LOOSE: &str = "Valor del programa";
pub const NONE: &str = "Ninguno";
pub const CHANGE_EXE: &str = "Cambiar ejecutable";
pub const EDIT_ARGS: &str = "Editar argumentos";

pub const ROW_RUNNER: &str = "Runner";
pub const ROW_WAYLAND: &str = "Controlador Wayland";
pub const ROW_EXE: &str = "Ejecutable";
pub const ROW_ARGS: &str = "Argumentos";
pub const ROW_GAMESCOPE: &str = "gamescope";
pub const ROW_MANGOHUD: &str = "MangoHud";
pub const ROW_GAMEMODE: &str = "gamemode";
pub const ROW_FRAME_LIMIT: &str = "Límite de fotogramas";
pub const ROW_GPU: &str = "GPU dedicada";
pub const ROW_DXVK: &str = "DXVK";
pub const ROW_VKD3D: &str = "VKD3D-Proton";
pub const ROW_NVAPI: &str = "dxvk-nvapi (DLSS)";
pub const ROW_FSR: &str = "FSR";
pub const ROW_FSR_SHARPNESS: &str = "Nitidez de FSR";
pub const ROW_MANGOHUD_ON_START: &str = "MangoHud al empezar";
pub const ADVANCED_CARD: &str = "AVANZADO";
pub const TOOLS_CARD: &str = "HERRAMIENTAS";
pub const DUPLICATE: &str = "Duplicar";
pub const BRING_FROM_BOTTLES: &str = "Traer de Bottles";
pub const BRING: &str = "Traer";
pub const BRING_WHAT: &str = "Copia de Bottles las partidas y ajustes más nuevos. Antes guarda una copia de los de Pirita. No borra nada y no toca el registro.";
pub const LOOKING_FOR_BOTTLES: &str = "Buscando en Bottles…";
pub const BRINGING: &str = "Trayendo…";
pub const NO_BOTTLES_FOUND: &str = "No se ha encontrado ningún entorno de Bottles.";
pub const NOTICE_BUSY: &str = "Espera: ese entorno se está copiando o borrando.";

/// `"No se ha podido traer todo. Lo que había está en …"`.
pub fn bring_stopped(backup: &str) -> String {
    format!("No se ha podido traer todo. Lo que había en Pirita está en {backup}")
}

pub const BRING_FAILED: &str = "No se ha podido traer nada. Los datos de Pirita no han cambiado.";

/// `"Traer de Bottles a Juegos"`.
pub fn bring_title(name: &str) -> String {
    format!("Traer de Bottles a {name}")
}

/// `"3 programas en común"`.
pub fn in_common(shared: usize) -> String {
    match shared {
        0 => "ninguno en común".to_owned(),
        1 => "1 programa en común".to_owned(),
        n => format!("{n} programas en común"),
    }
}

/// `"Desde «Gaming» (Bottles): 3 programas en común."`.
pub fn bring_from(name: &str, shared: usize) -> String {
    format!("Desde «{name}» (Bottles): {}.", in_common(shared))
}

pub fn bottles_running(name: &str) -> String {
    format!("Cierra los programas de Bottles antes: hay Wine en marcha en «{name}».")
}

/// `"Traído de «Gaming»"`.
pub fn brought_from(name: &str) -> String {
    format!("Traído de «{name}»")
}

pub fn brought(copied: usize, kept_newer: usize) -> String {
    let copied = match copied {
        0 => "No había nada más nuevo en Bottles.".to_owned(),
        1 => "1 archivo copiado.".to_owned(),
        n => format!("{n} archivos copiados."),
    };
    match kept_newer {
        0 => copied,
        1 => format!("{copied} 1 era más nuevo en Pirita y se ha quedado."),
        n => format!("{copied} {n} eran más nuevos en Pirita y se han quedado."),
    }
}

pub fn backup_at(path: &str) -> String {
    format!("Copia de lo que había: {path}")
}

pub const NEW_BOTTLE: &str = "Nuevo entorno";
pub const NAME: &str = "Nombre";
pub const CREATE: &str = "Crear";
pub const RENAME: &str = "Renombrar";
pub const CREATING_PREFIX: &str = "Creando el prefijo…";
pub const NO_RUNNER: &str = "No hay ningún runner instalado";
pub const DELETE_BOTTLE_FOOTER: &str =
    "Los juegos instalados fuera del prefijo no se tocan. No se puede deshacer.";
pub const NOTICE_CREATED: &str = "Entorno creado";
pub const NOTICE_CREATE_FAILED: &str = "No se pudo crear el entorno";
pub const NOTICE_BOTTLE_DELETED: &str = "Entorno borrado";

/// `"Renombrar Juegos"`.
pub fn rename_title(name: &str) -> String {
    format!("Renombrar {name}")
}

/// `"¿Borrar «Juegos»?"`.
pub fn delete_bottle_question(name: &str) -> String {
    format!("¿Borrar «{name}»?")
}

/// `"Cierra Elden Ring antes de borrar el entorno."`.
pub fn close_before_delete(program: &str) -> String {
    format!("Cierra {program} antes de borrar el entorno.")
}

/// What deleting an environment of `programs` programs takes from the disk.
pub fn delete_bottle_body(size: Option<u64>, programs: usize) -> String {
    let size = size.map_or_else(String::new, |bytes| format!(" ({})", size_text(bytes)));
    let lead = format!("Se borra su prefijo{size}, con las partidas que tenga dentro");
    match programs {
        0 => format!("{lead}."),
        1 => format!("{lead}, y sale de Pirita su programa:"),
        n => format!("{lead}, y salen de Pirita sus {n} programas:"),
    }
}
pub const REMOVE_PROGRAM: &str = "Quitar de Pirita";
pub const NOTICE_DUPLICATED: &str = "Entorno duplicado";
pub const NOTICE_DUPLICATE_FAILED: &str = "No se pudo duplicar el entorno";
pub const NOTICE_REMOVED: &str = "Quitado de Pirita; los archivos del juego siguen";
pub const NOTICE_REMOVE_FAILED: &str = "No se pudo quitar el programa";
pub const NOTICE_CLOSE_FIRST: &str = "Ciérralo antes: está en marcha";

/// `"Juegos (copia)"`, the name of a duplicated environment.
pub fn copy_name(name: &str) -> String {
    format!("{name} (copia)")
}
pub const OPEN_TOOL: &str = "Abrir";
pub const TOOL_OPEN: &str = "Abierto: ciérralo para abrir otro";
pub const NOTICE_TOOL_FAILED: &str = "No se pudo abrir la herramienta";

/// What each of Wine's tools is for, under its name.
pub fn tool_detail(program: &str) -> &'static str {
    match program {
        "winecfg" => "Versión de Windows, unidades y bibliotecas",
        "regedit" => "Editor del registro",
        _ => "Desinstalar programas de Windows",
    }
}
pub const ROW_LATENCYFLEX: &str = "LatencyFleX";
pub const ROW_SYNC: &str = "Sincronización";
pub const ROW_VIRTUAL_DESKTOP: &str = "Escritorio virtual";
pub const ROW_ENV: &str = "Variables de entorno";
pub const ROW_DLL: &str = "Overrides de DLL";
pub const ADVANCED_DETAIL: &str =
    "DXVK, VKD3D, NVAPI, FSR, LatencyFleX, sincronización, escritorio virtual, variables, DLL";
pub const FRAME_LIMIT_OFF: &str = "Sin límite";
pub const BROKEN: &str = "No se encuentra el ejecutable";

pub const DOWNGRADE_CANCEL: &str = "Cancelar";
pub const DOWNGRADE_APPLY: &str = "Cambiar de todos modos";
pub const DOWNGRADE_MAKE_LOOSE: &str = "Hacerlo suelto";

pub const PROGRAMS: &str = "PROGRAMAS";
pub const DEPENDENCIES: &str = "DEPENDENCIAS";
pub const INSTALL_DEPS: &str = "Instalar dependencias";
pub const INSTALL: &str = "Instalar";
/// Why "Instalar" is off: the real conditions are winetricks, bash and a runner.
pub const DEPS_NEED_TOOLS: &str = "Falta winetricks, bash o un runner instalado";
pub const DEPS_BUSY: &str = "Ya hay una instalación en marcha";
pub const INHERITS_ALL: &str = "Hereda todo";
pub const NO_DEPS: &str = "Sin dependencias instaladas";
pub const ALREADY_INSTALLED: &str = "Ya instalada";
pub const DEPS_SEARCH: &str = "Buscar: vcredist, .NET, DirectX, fuentes…";
pub const LOADING_VERBS: &str = "Leyendo la lista de winetricks…";

pub const ADD_CHOOSE_FILE: &str = "Elige un instalador o un .exe";
pub const ADD_EXE_FILTER: &str = "Programas de Windows";
pub const ADD_INSTALLER: &str = "Es un instalador";
pub const ADD_INSTALLED: &str = "Ya está instalado";
pub const ADD_WHERE: &str = "DÓNDE";
pub const ADD_NEW_LOOSE: &str = "Suelto, con un prefijo limpio";
pub const ADD_CONFIRM: &str = "Añadir";
pub const ADD_INSTALLER_RUNNING: &str = "Ejecutando el instalador";
pub const ADD_INSTALLER_HINT: &str =
    "Cuando termine, Pirita busca los accesos nuevos del menú Inicio.";
pub const ADD_INSTALLER_DONE: &str = "Ya terminó";
pub const ADD_PROPOSE: &str = "Elige el ejecutable";
pub const ADD_KEEP_INSTALLER: &str = "Dejar el instalador";
pub const ADD_NO_SHORTCUTS: &str = "El instalador no dejó accesos nuevos";

pub const RUNNERS_SOON: &str = "Los runners llegan en el siguiente trozo";
pub const COMPONENTS_SOON: &str = "Los componentes llegan en el siguiente trozo";

pub const NOTICE_SAVE_FAILED: &str = "No se pudo guardar el cambio";
pub const NOTICE_PLAY_FAILED: &str = "No se pudo arrancar el programa";
pub const NOTICE_ADD_FAILED: &str = "No se pudo añadir el programa";
pub const NOTICE_LOOSE_FAILED: &str = "No se pudo hacer suelto el programa";
pub const NOTICE_LOOSE_DONE: &str = "El programa ya es suelto";
pub const NOTICE_DEP_FAILED: &str = "Falló la instalación de";
pub const NOTICE_NO_HOME: &str = "No hay carpeta de datos";

pub const KEY_BACK: &str = "Alt+←";

// Runners, components, import and first start.
pub const REFRESH_VERSIONS: &str = "Buscar versiones nuevas";
pub const NOT_NOW: &str = "Ahora no";
pub const UPDATE_COPY_AND_SWITCH: &str = "Copiar prefijos y pasar";
pub const INSTALLED: &str = "INSTALADOS";
pub const AVAILABLE: &str = "DISPONIBLES";
pub const SOURCES: &str = "ORÍGENES";
pub const DOWNLOAD: &str = "Descargar";
pub const RETRY: &str = "Reintentar";
pub const CANCEL_DOWNLOAD: &str = "Cancelar descarga";
pub const CHECKSUM_FAILED: &str =
    "No se pudo verificar: el checksum no coincide. No se ha instalado nada.";
pub const DOWNLOAD_FAILED: &str = "No se pudo descargar. No se ha instalado nada.";
pub const NOTHING_AVAILABLE: &str = "Pulsa «Buscar versiones nuevas» para leer el catálogo";
pub const LOADING_CATALOGUE: &str = "Leyendo el catálogo…";
pub const NO_USERS: &str = "ningún programa";
pub const FROM_BOTTLES: &str = "traído de Bottles";
pub const FROM_STEAM: &str = "de Steam";
pub const FROM_SYSTEM: &str = "del sistema";
pub const READ_ONLY: &str = "solo lectura";
pub const SYSTEM_WINE: &str = "Wine del sistema";
pub const FAMILY_PROTON: &str = "Proton";
pub const FAMILY_WINE: &str = "Wine";
pub const COMPONENTS_INSTALLED_EMPTY: &str = "No hay componentes instalados";
pub const TOOLS_MISSING: &str = "Faltan herramientas";
pub const TOOLS_MISSING_LEAD: &str = "Sin ellas no se puede descargar ni extraer:";
pub const WELCOME: &str = "Bienvenido a Pirita";
pub const NOTES: &str = "NOTAS";

/// `"ENCONTRÉ 3 ENTORNOS EN BOTTLES"`.
pub fn found_in_bottles(count: usize) -> String {
    match count {
        0 => "ENTORNOS EN BOTTLES".to_owned(),
        1 => "ENCONTRÉ 1 ENTORNO EN BOTTLES".to_owned(),
        n => format!("ENCONTRÉ {n} ENTORNOS EN BOTTLES"),
    }
}
pub const RUNNERS_AND_COMPONENTS: &str = "Runners y componentes";
pub const BTRFS_NOTE: &str = "Se copian con btrfs: al instante y sin ocupar espacio";
pub const BOTTLES_UNTOUCHED: &str = "Bottles no se toca. Lo desinstalas tú cuando quieras.";
pub const SYSTEM_TOOLS: &str = "Herramientas del sistema";
pub const ALL_PRESENT: &str = "todas presentes";
pub const ALREADY_IMPORTED: &str = "Ya importado";
pub const IMPORT_NONE: &str = "No hay entornos de Bottles que importar";
pub const NO_REFLINK: &str = "Esta carpeta no admite copia instantánea";
pub const REAL_COPY: &str = "Copiar";
pub const IMPORTING: &str = "Importando";
pub const NOTICE_IMPORT_DONE: &str = "Importación terminada";
pub const NOTICE_IMPORT_FAILED: &str = "No se pudo importar";
pub const NOTICE_DELETE_FAILED: &str = "No se pudo borrar";
pub const NOTICE_UPDATE_FAILED: &str = "No se pudo pasar los programas al runner nuevo";
pub const NOTICE_UPDATE_DONE: &str = "Programas pasados al runner nuevo";
pub const COPY_TO_PIRITA: &str = "Copiar a Pirita";
pub const NOTICE_RUNNER_COPIED: &str = "Runner copiado a Pirita";
pub const NOTICE_RUNNER_COPY_FAILED: &str = "No se pudo copiar el runner";
pub const NOTICE_CATALOGUE_FAILED: &str = "No se pudo leer el catálogo";

pub const DELETE: &str = "Borrar";
pub const MOVE_THEM_TO: &str = "Pasarlos a";
pub const MOVE_AND_DELETE: &str = "Pasar y borrar";

fn who_uses(programs: usize) -> String {
    if programs == 1 {
        "1 programa lo usa".to_owned()
    } else {
        format!("{programs} programas lo usan")
    }
}

/// The question's words for a runner that `programs` use.
pub fn runner_in_use(programs: usize) -> String {
    let who = who_uses(programs);
    format!("{who}. Antes de pasarlos, Pirita copia sus prefijos. El borrado no se puede deshacer.")
}

/// The same with no other runner to move them to.
pub fn runner_without_other(programs: usize) -> String {
    let who = who_uses(programs);
    format!("{who} y no hay otro runner instalado al que pasarlos.")
}
pub const DELETE_BODY: &str = "Se borra su carpeta del disco. No se puede deshacer.";

/// `"¿Borrar soda-11.0-10?"`.
pub fn delete_question(name: &str) -> String {
    format!("¿Borrar {name}?")
}

/// `"Borrar soda-11.0-10"`.
pub fn delete_runner(id: &str) -> String {
    format!("Borrar {id}")
}

/// `"Proton · 11 programas · traído de Bottles"`.
pub fn runner_line(
    family: &str,
    programs: usize,
    origin: Option<&str>,
    size: Option<&str>,
) -> String {
    let users = match programs {
        0 => NO_USERS.to_owned(),
        1 => "1 programa".to_owned(),
        n => format!("{n} programas"),
    };
    let mut parts = vec![family.to_owned(), users];
    parts.extend(origin.map(str::to_owned));
    parts.extend(size.map(str::to_owned));
    parts.join(" · ")
}

/// `"Nueva versión. 11 programas usan 11.0-20260703."`.
pub fn update_line(programs: usize, from: &str) -> String {
    let who = if programs == 1 {
        "1 programa usa".to_owned()
    } else {
        format!("{programs} programas usan")
    };
    format!("Nueva versión. {who} {from}.")
}

/// `"312 de 540 MB"`.
pub fn progress_of(done: u64, total: u64) -> String {
    format!("{} de {}", size_text(done), size_text(total))
}

/// `"7 programas · Proton-CachyOS · 17 GB"`.
pub fn bottle_line(programs: usize, runner: &str, bytes: u64) -> String {
    let users = if programs == 1 {
        "1 programa".to_owned()
    } else {
        format!("{programs} programas")
    };
    format!("{users} · {runner} · {}", size_text(bytes))
}

/// `"Importar 3 entornos"`.
pub fn import_n(count: usize) -> String {
    if count == 1 {
        "Importar 1 entorno".to_owned()
    } else {
        format!("Importar {count} entornos")
    }
}

/// `"cabextract, unzip: faltan"`-style line for the tools plate.
pub fn tools_line(missing: &[&str]) -> String {
    missing.join(", ")
}

/// `"Hay 17 GB que copiar y quedan 120 GB libres"`.
pub fn ask_line(name: &str, size: u64, free: u64) -> String {
    format!(
        "{name}: hay {} que copiar y quedan {} libres.",
        size_text(size),
        size_text(free)
    )
}

/// `"612 MB"`, `"2,9 GB"`, `"17 GB"` (decimal units, comma).
pub fn size_text(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    if bytes >= 10 * GB {
        format!("{} GB", bytes / GB)
    } else if bytes >= GB {
        format!("{},{} GB", bytes / GB, bytes % GB / (GB / 10))
    } else if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else {
        format!("{} KB", bytes / 1000)
    }
}

/// `"Volver a Juegos"`, the program page's back button.
pub fn back_to(place: &str) -> String {
    format!("Volver a {place}")
}

/// `"Entorno Juegos · 8 h 20 min jugadas · última vez ayer"`.
pub fn program_line(home: &str, played: Option<(u64, &str)>) -> String {
    match played {
        Some((secs, when)) => format!(
            "{home} · {} jugadas · última vez {when}",
            duration_long(secs)
        ),
        None => format!("{home} · {NEVER_PLAYED}"),
    }
}

/// `"Entorno Juegos"`.
pub fn home_bottle(name: &str) -> String {
    format!("Entorno {name}")
}

pub const HOME_LOOSE: &str = "Suelto";

/// `"El entorno usa Proton-CachyOS 11.0"`.
pub fn bottle_uses(runner: &str) -> String {
    format!("El entorno usa {runner}")
}

/// `"Propio · el entorno lo tiene encendido"`.
pub fn own_but_bottle(on: bool) -> &'static str {
    if on {
        "Propio · el entorno lo tiene encendido"
    } else {
        "Propio · el entorno lo tiene apagado"
    }
}

/// `"3 del entorno · 1 propia: DXVK_HUD=fps"`.
pub fn env_detail(from_bottle: usize, own: &[String]) -> String {
    match own.len() {
        0 => format!("{from_bottle} del entorno"),
        1 => format!("{from_bottle} del entorno · 1 propia: {}", own[0]),
        n => format!("{from_bottle} del entorno · {n} propias"),
    }
}

/// `"Propio: runner GE-Proton11-17, MangoHud"`.
pub fn own_summary(parts: &[String]) -> String {
    format!("Propio: {}", parts.join(", "))
}

/// `"y 4 más"`.
pub fn and_more(count: usize) -> String {
    format!("y {count} más")
}

/// `"5 instaladas"`.
pub fn installed_count(count: usize) -> String {
    if count == 1 {
        "1 instalada".to_owned()
    } else {
        format!("{count} instaladas")
    }
}

/// `"Instalando .NET Framework 4.8"`.
pub fn installing(title: &str) -> String {
    format!("Instalando {title}")
}

/// `"1 de 2"`.
pub fn step_of(done: usize, total: usize) -> String {
    format!("{done} de {total}")
}

/// `"Instalar 2"`.
pub fn install_n(count: usize) -> String {
    format!("Instalar {count}")
}

/// `"Ya instalada en Juegos"`.
pub fn installed_in(place: &str) -> String {
    format!("Ya instalada en {place}")
}

/// `"Con winetricks 20260125 y Proton-CachyOS 11.0-20260703"`.
pub fn deps_footer(winetricks: &str, runner: &str) -> String {
    format!("Con winetricks {winetricks} y {runner}")
}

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

/// `"Instalador: setup.exe"`, the name of a program added as an installer until a shortcut replaces it.
pub fn installer_name(file: &str) -> String {
    format!("Instalador: {file}")
}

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

/// `"Visual C++ 2015–2022"` and the other titles Pirita translates; `None` leaves winetricks' own.
pub fn verb_title(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "vcrun2022" => "Visual C++ 2015–2022",
        "dotnet48" => ".NET Framework 4.8",
        "d3dx9" => "DirectX 9 (d3dx9)",
        "d3dcompiler_47" => "d3dcompiler_47",
        "xact" => "XAudio y XACT",
        "corefonts" => "Fuentes básicas de Windows",
        "vcrun2010" => "Visual C++ 2010",
        "d3dx11_43" => "DirectX 11 (d3dx11)",
        _ => return None,
    })
}

/// The line under a translated verb's title.
pub fn verb_detail(verb: &str) -> Option<&'static str> {
    Some(match verb {
        "vcrun2022" => "vcrun2022 · lo piden casi todos los juegos nuevos",
        "dotnet48" => "dotnet48 · launchers y herramientas",
        "d3dx9" => "d3dx9 · juegos con DirectX 9",
        "d3dcompiler_47" => "Compilador de sombreadores de DirectX",
        "xact" => "xact · sonido en juegos antiguos",
        "corefonts" => "corefonts · Arial, Times, Verdana…",
        "vcrun2010" => "vcrun2010 · juegos de hace unos años",
        "d3dx11_43" => "d3dx11_43 · juegos con DirectX 11",
        _ => return None,
    })
}

// Owned by pirita-run (control-centre words, CANCEL, duration_long): re-exported.
pub use pirita_run::copy::*;

// Console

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
    match state {
        Some(state) => format!("{state} · {bottle} · {runner}"),
        None => format!("{bottle} · {runner}"),
    }
}

pub const BOTTLE_YML_UNREADABLE: &str = "no se pudo leer bottle.yml";

pub fn unreadable_line(error: &str) -> String {
    format!("No se puede importar: {error}")
}

/// What a screen reader hears for the console's focused tile: its name and
/// its place on the shelf.
pub fn tile_position(name: &str, at: usize, of: usize) -> String {
    format!("{name}, {at} de {of}")
}

pub const COMPONENT_OFF: &str = "Apagado";
pub const ARGS_TITLE: &str = "Argumentos";
pub const ARGS_PLACEHOLDER: &str = "Argumentos que recibe el programa";
pub const SAVE: &str = "Guardar";
pub const OPEN_PREFIX: &str = "Abrir carpeta del prefijo";
pub const MAKE_LOOSE: &str = "Hacer suelto";

pub const ADD_ORIGIN: &str = "Añadir origen";
pub const ORIGIN_TITLE: &str = "Añadir origen";
pub const ORIGIN_KIND_PROTON: &str = "Proton";
pub const ORIGIN_KIND_WINE: &str = "Wine";
pub const ORIGIN_KIND_DXVK: &str = "DXVK";
pub const ORIGIN_KIND_VKD3D: &str = "VKD3D";
pub const ORIGIN_KIND_NVAPI: &str = "dxvk-nvapi";
pub const ORIGIN_KIND_LATENCYFLEX: &str = "LatencyFleX";
pub const ORIGIN_NAME: &str = "Nombre";
pub const ORIGIN_REPO: &str = "Repositorio de GitHub (dueño/nombre)";
pub const ORIGIN_ASSET: &str = "Patrón del archivo, por ejemplo proton-*.tar.xz";
pub const ORIGIN_CHECKSUM: &str = "Patrón del checksum (opcional)";
pub const ORIGIN_ERR_NAME: &str = "Escribe un nombre";
pub const ORIGIN_ERR_TAKEN: &str = "Ya hay un origen con ese nombre";
pub const ORIGIN_ERR_REPO: &str = "El repositorio debe ser dueño/nombre";
pub const ORIGIN_ERR_ASSET: &str = "El patrón del archivo no puede estar vacío ni llevar «/»";
pub const ORIGIN_ERR_CHECKSUM: &str = "El patrón del checksum no puede llevar «/»";
pub const ORIGIN_ERR_WRITE: &str = "No se pudo guardar el origen";
pub const NOTICE_ORIGIN_ADDED: &str = "Origen añadido";
pub const SOURCES_UNREADABLE: &str =
    "No se pudo usar todo tu catálogo (catalogue.toml); se usan los orígenes válidos";
pub const NO_CHECKSUM: &str = "sin checksum";

/// `"github.com/CachyOS/proton-cachyos · sha512"`, or `… · sin checksum`.
pub fn source_line(forge: &str, repo: &str, checksum: Option<&str>) -> String {
    format!("{forge}/{repo} · {}", checksum.unwrap_or(NO_CHECKSUM))
}

// Isolation block, warning plate and folders dialog.
pub const ISOLATION: &str = "AISLAMIENTO";
pub const ROW_ISOLATE_PROGRAM: &str = "Aislar el programa";
pub const ROW_ISOLATE_BOTTLE: &str = "Aislar los programas";
pub const ROW_NETWORK: &str = "Red";
pub const ROW_FOLDERS_PROGRAM: &str = "Carpetas que ve";
pub const ROW_FOLDERS_BOTTLE: &str = "Carpetas que ven";
pub const CHANGE: &str = "Cambiar";
pub const ENTRY_PLACEHOLDER: &str = "NOMBRE=valor";
pub const ADD_ENTRY: &str = "Añadir";
pub const CLOSE: &str = "Cerrar";
pub const ENTRIES_OWN_ONLY: &str = "Solo las de este programa; las del entorno siguen aplicando.";

/// `"Variables de Juegos"`.
pub fn env_title(name: &str) -> String {
    format!("Variables de {name}")
}

/// `"Overrides de DLL de Juegos"`.
pub fn dll_title(name: &str) -> String {
    format!("Overrides de DLL de {name}")
}

/// `"Quitar DXVK_HUD"`.
pub fn remove_entry(name: &str) -> String {
    format!("Quitar {name}")
}

/// Why a typed entry was not taken.
pub fn entry_error(error: pirita_core::EntryError) -> &'static str {
    use pirita_core::EntryError;
    match error {
        EntryError::NoEquals => "Falta el «=»: escribe NOMBRE=valor.",
        EntryError::NoName => "Falta el nombre antes del «=».",
        EntryError::BadCharacter => "Tiene un carácter que no se puede guardar.",
        EntryError::TooLong => "Es demasiado largo.",
        EntryError::TooMany => "Ya hay 64 entradas: quita alguna antes.",
    }
}
pub const ISOLATE_ON_DETAIL: &str = "solo ve su prefijo, el runner y estas carpetas";
pub const ISOLATE_ON_BOTTLE_DETAIL: &str = "Solo ven su prefijo, el runner y estas carpetas";
pub const ISOLATE_OFF_DETAIL: &str = "Apagado: ve y puede cambiar toda tu carpeta personal";
pub const ISOLATE_OFF_BOTTLE_DETAIL: &str =
    "Apagado: ven y pueden cambiar toda tu carpeta personal";
pub const NETWORK_BOTTLE_DETAIL: &str = "Los launchers la necesitan";
pub const NO_FOLDERS: &str = "solo el prefijo y el runner";
pub const NO_FOLDERS_BOTTLE: &str = "Solo el prefijo y el runner";
pub const ISOLATE_AGAIN: &str = "Volver a aislarlo";
pub const ISOLATE_WARNING_BODY: &str = "Puede leer y cambiar todo lo que tú puedes: tu carpeta personal, tus claves, tus otros programas. Apágalo solo para un programa del que te fíes y que no funcione aislado.";
pub const FROM_BOTTLES_NOTE: &str = "traídas de los permisos de Bottles";
pub const FOLDERS_READ_WRITE: &str = "Lectura y escritura";
pub const FOLDERS_READ_ONLY: &str = "Solo lectura";
pub const FOLDERS_ADD: &str = "Añadir carpeta";
pub const FOLDERS_ONLY_PROGRAM: &str = "SOLO DE ESTE PROGRAMA";
pub const FOLDERS_FOOTER: &str =
    "El prefijo y el runner siempre están. De tu carpeta personal solo ve lo que añadas aquí.";
pub const FOLDERS_FOOTER_BOTTLE: &str =
    "El prefijo y el runner siempre están. De tu carpeta personal solo ven lo que añadas aquí.";

/// `"Quitar JUEGOS"`: the remove button's name, which tells its rows apart.
pub fn folders_remove(path: &std::path::Path) -> String {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    format!("Quitar {name}")
}

/// `"Propio · el entorno la tiene encendida"`.
pub fn own_network_but_bottle(on: bool) -> &'static str {
    if on {
        "Propio · el entorno la tiene encendida"
    } else {
        "Propio · el entorno la tiene apagada"
    }
}

/// `"No se pudo aislar Endless Legend 2"`: the plate of a program whose
/// sandbox did not start.
pub fn sandbox_failed_title(name: &str) -> String {
    format!("No se pudo aislar {name}")
}

/// Why the sandbox did not start, under [`sandbox_failed_title`].
pub fn sandbox_failure(failure: crate::run::state::Failure) -> &'static str {
    use crate::run::state::Failure as F;
    match failure {
        F::NoBwrap => "Falta bubblewrap (bwrap), que es el que lo aísla. Instálalo y vuelve a intentarlo. No se ha abierto.",
        F::Start => "El aislamiento no se pudo preparar, así que no se ha abierto.",
        F::Bus => "gamemode no pudo conectarse desde el aislamiento. No se ha abierto: apaga gamemode o reinténtalo.",
    }
}

/// The badge of a tile whose program's sandbox did not start.
pub const NOT_STARTED: &str = "No arrancó";

/// `"Endless Legend 2 se lanza sin aislamiento"`.
pub fn isolation_off_title(name: &str) -> String {
    format!("{name} se lanza sin aislamiento")
}

/// `"Carpetas que ve Endless Legend 2"`.
pub fn folders_title_program(name: &str) -> String {
    format!("Carpetas que ve {name}")
}

/// `"Carpetas que ven Juegos"`.
pub fn folders_title_bottle(name: &str) -> String {
    format!("Carpetas que ven {name}")
}

/// `"DEL ENTORNO Juegos"`.
pub fn folders_from_bottle(name: &str) -> String {
    format!("DEL ENTORNO {name}")
}

/// `"4 carpetas"`.
pub fn folders_count(count: usize) -> String {
    format!("{count} carpetas")
}

/// One sentence for why a folder cannot be shared.
pub fn folder_refusal(reason: &pirita_core::FolderRefusal) -> String {
    use pirita_core::FolderRefusal as R;
    match reason {
        R::NotAbsolute => "La ruta de la carpeta tiene que ser absoluta.".to_owned(),
        R::Root => "No se puede compartir todo el sistema de archivos.".to_owned(),
        R::Home => "No se puede compartir tu carpeta personal entera.".to_owned(),
        R::ParentOfHome => {
            "No se puede compartir una carpeta que contiene tu carpeta personal.".to_owned()
        }
        R::Secret(dir) => {
            format!("No se puede compartir {dir}: guarda tus claves o tu configuración.")
        }
        R::PiritaData => "No se pueden compartir los datos de Pirita.".to_owned(),
        R::System(dir) => format!("No se puede compartir {dir}: es una carpeta del sistema."),
        R::Hidden => "No se pueden compartir las carpetas ocultas de tu carpeta personal: guardan tus claves y tu configuración.".to_owned(),
        R::NotFolder => "Solo se pueden compartir carpetas.".to_owned(),
        R::Missing => "Esa carpeta no existe.".to_owned(),
    }
}

/// The refused path, then its reason.
pub fn folder_refused(path: &std::path::Path, reason: &pirita_core::FolderRefusal) -> String {
    format!("{}: {}", path.display(), folder_refusal(reason))
}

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
pub const COVER_CHOOSE_FILE: &str = "Elegir archivo…";
pub const COVER_REMOVE: &str = "Quitar portada";
pub const COVER_USE: &str = "Usar esta";
pub const COVER_IMAGE_FILTER: &str = "Imágenes";
pub const COVER_SEARCH_PLACEHOLDER: &str = "Nombre del programa";
pub const COVER_FILE_REFUSED: &str = "No se puede usar esa imagen como portada";

/// `"Portada de "Endless Legend 2""`.
pub fn cover_title(name: &str) -> String {
    format!("Portada de \"{name}\"")
}

/// `"No hay portadas para "term""`.
pub fn cover_none_title(term: &str) -> String {
    format!("No hay portadas para \"{term}\"")
}

/// `"12 portadas de SteamGridDB, de más a menos votada"`.
pub fn cover_count(count: usize) -> String {
    format!("{count} portadas de SteamGridDB, de más a menos votada")
}

/// `"Portada 3 de 12"`, with `", seleccionada"` for the one picked: the
/// toolkit has no state beyond a node's name, so the name carries it.
pub fn cover_thumb_label(number: usize, total: usize, selected: bool) -> String {
    let tail = if selected { ", seleccionada" } else { "" };
    format!("Portada {number} de {total}{tail}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_bottle_in_copy() {
        // Spelled in two halves so this file does not contain the word.
        let word = ["bote", "lla"].concat();
        let source = include_str!("copy.rs").to_lowercase();
        let found: Vec<&str> = source.lines().filter(|l| l.contains(&word)).collect();
        assert!(found.is_empty(), "{found:?}");
        // The pieces that format a count or a name say it too.
        for text in [
            super::import_n(1),
            super::import_n(3),
            super::found_in_bottles(2),
            super::home_bottle("Juegos"),
            super::bottle_uses("proton"),
            super::own_but_bottle(true).to_owned(),
            super::env_detail(2, &[]),
            super::folders_from_bottle("Juegos"),
        ] {
            assert!(!text.to_lowercase().contains(&word), "{text}");
        }
    }
}
