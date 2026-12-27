// language-contract: product-copy
//! The words a person reads in Hematita's window: the one file of product copy
//! (Spanish). Every other file is English; sections add their own copy here
//! in their units.

use crate::section::Section;

/// The application's name, in the window's title and the top bar.
pub const APP_NAME: &str = "Hematita";

/// The words of Rendimiento (the Qt build's `PerformancePage.qml`).
pub mod performance {
    pub const CPU: &str = "Procesador";
    pub const MEMORY: &str = "Memoria";
    pub const GPU: &str = "Gráfica";
    pub const NETWORK: &str = "Red";
    pub const WIRELESS: &str = "Inalámbrica";
    pub const WIRED: &str = "Cable";
    pub const UNAVAILABLE: &str = "No disponible";
    pub const WAITING: &str = "—";
    pub const SHOW_GRAPH: &str = "Ver una gráfica";
    pub const SHOW_CORES: &str = "Ver por núcleo";

    pub const USAGE: &str = "Uso";
    pub const FREQUENCY: &str = "Frecuencia";
    pub const CORES: &str = "Núcleos";
    pub const IN_USE: &str = "En uso";
    pub const TOTAL: &str = "Total";
    pub const SWAP: &str = "Intercambio";
    pub const MEMORY_BUSY: &str = "Memoria ocupada";
    pub const VRAM: &str = "VRAM";
    pub const GTT: &str = "GTT";
    pub const CLOCK: &str = "Reloj";
    pub const MEMORY_CLOCK: &str = "Reloj de memoria";
    pub const READ: &str = "Lectura";
    pub const WRITE: &str = "Escritura";
    pub const CAPACITY: &str = "Capacidad";
    pub const KIND: &str = "Tipo";
    pub const SPINNING_DISK: &str = "Disco mecánico";
    pub const SOLID_STATE: &str = "Estado sólido";
    pub const RECEIVED: &str = "Recibido";
    pub const SENT: &str = "Enviado";
    pub const SPEED: &str = "Velocidad";
    pub const STATE: &str = "Estado";
    pub const ACTIVE: &str = "Activa";
    pub const INACTIVE: &str = "Inactiva";

    /// Why a resource cannot be read, from the engine's reason kind.
    pub fn unreadable(path: &str) -> String {
        format!("No se pudo leer {path}")
    }
    pub fn malformed(path: &str) -> String {
        format!("Contenido inesperado en {path}")
    }
    pub fn no_rate(path: &str) -> String {
        format!("Sin variación entre dos lecturas de {path}")
    }
}

/// A section's title: the side list, the top bar and the page's marker (the
/// Qt build's tab names).
pub const fn section_title(section: Section) -> &'static str {
    match section {
        Section::Performance => "Rendimiento",
        Section::Processes => "Procesos",
        Section::Applications => "Aplicaciones",
        Section::Sensors => "Sensores",
        Section::Services => "Servicios",
        Section::Storage => "Almacenamiento",
    }
}

// ── Procesos and Aplicaciones ─────────────────────────────────────────────

/// The search field's placeholder (the Qt table's).
pub const SEARCH_PLACEHOLDER: &str = "Buscar por nombre, PID o aplicación";

/// The titles of the table's seven columns, in order.
pub const COLUMN_TITLES: [&str; 7] = [
    "Nombre",
    "Usuario",
    "PID",
    "CPU",
    "Memoria",
    "Lectura",
    "Escritura",
];

/// What the count after the search says: all of them, or the matching ones.
pub fn process_count(shown: usize, total: usize) -> String {
    if shown == total {
        format!("{total} procesos")
    } else {
        format!("{shown} de {total} procesos")
    }
}

/// An application row's second line.
pub fn application_processes(count: usize) -> String {
    if count == 1 {
        "1 proceso".to_owned()
    } else {
        format!("{count} procesos")
    }
}

/// A rate or size that cannot be read (another user's process).
pub const UNREADABLE: &str = "—";

/// The buttons of the dialog and of the bar.
pub const CANCEL: &str = "Cancelar";
pub const TERMINATE: &str = "Detener";
pub const KILL: &str = "Matar";

/// What the table says when the process list could not be read.
pub fn unreadable_list(path: &str) -> String {
    format!("No se pudo leer {path}")
}

/// The title of the dialog that stops a process.
pub fn terminate_title(name: &str, pid: u32) -> String {
    format!("¿Detener «{name}» ({pid})?")
}

/// The consequence of stopping it.
pub fn terminate_body(foreign_owner: Option<&str>) -> String {
    match foreign_owner {
        Some(user) => foreign_body(user),
        None => "Se le pedirá que se cierre y podrá guardar su trabajo.".to_owned(),
    }
}

/// The title of Matar's dialog (the Qt build's question).
pub fn kill_title(name: &str, pid: u32) -> String {
    format!("¿Matar «{name}» ({pid})?")
}

/// The consequence of killing it.
pub fn kill_body(foreign_owner: Option<&str>) -> String {
    match foreign_owner {
        Some(user) => foreign_body(user),
        None => "El proceso no podrá guardar nada.".to_owned(),
    }
}

fn foreign_body(user: &str) -> String {
    format!("Pertenece a {user} y pedirá autorización; si el proceso termina mientras esperas, la señal podría alcanzar a otro con el mismo PID.")
}

/// The standing line about a process that is another user's.
pub fn foreign_note(pid: u32, user: &str) -> String {
    format!("El proceso {pid} pertenece a {user}; detenerlo o matarlo pedirá autorización")
}

/// What a signal's outcome says. `verb` is [`TERMINATE`] or [`KILL`].
pub fn signal_done(verb: &str, pid: u32) -> String {
    format!("{verb}: señal enviada al proceso {pid}")
}

pub fn signal_waiting(verb: &str) -> String {
    format!("{verb}: esperando la autorización")
}

pub fn signal_no_agent(verb: &str) -> String {
    format!("{verb}: esta sesión no tiene agente de autenticación; actuar sobre un proceso ajeno necesita uno")
}

pub fn signal_denied(verb: &str) -> String {
    format!("{verb}: autorización denegada o cancelada")
}

pub fn signal_refused(verb: &str, pid: u32) -> String {
    format!("{verb}: el proceso {pid} no admite esta acción")
}

pub fn signal_failed(verb: &str, pid: u32) -> String {
    format!("{verb}: el sistema rechazó la señal para el proceso {pid}")
}

/// The process changed hands between the dialog and the answer: nothing was
/// signalled.
pub fn signal_not_the_same(verb: &str, pid: u32) -> String {
    format!("{verb}: el proceso {pid} ya no es el mismo; no se envió ninguna señal")
}

// ── Sensores ──────────────────────────────────────────────────────────────

/// The words of Sensores (the Qt build's `SensorsPage.qml`).
pub mod sensors {
    /// A chip's title from its driver's name: the driver's words, then the
    /// driver's own name when they differ. `ordinal` is which chip of this
    /// driver it is and `total` how many the machine has; a driver that
    /// appears once needs no number, one that appears twice numbers both.
    pub fn chip_title(name: &str, ordinal: usize, total: usize) -> String {
        let base = match name {
            "k10temp" => "Procesador",
            "amdgpu" => "Gráfica",
            "nvme" => "Disco NVMe",
            "it8696" => "Placa base",
            "gigabyte_wmi" => "Placa base (WMI)",
            "acpitz" => "ACPI",
            "ath12k_hwmon" => "Wi-Fi",
            other => other,
        };
        let suffix = if total > 1 {
            format!(" {ordinal}")
        } else {
            String::new()
        };
        if name == base {
            format!("{base}{suffix}")
        } else {
            format!("{base}{suffix} · {name}")
        }
    }

    /// A channel the driver gave no label: its kind and its number. `kind`
    /// is the engine's token (`temperature`, `fan`, …).
    pub fn kind_word(kind: &str, index: u32) -> String {
        match kind {
            "temperature" => format!("Temperatura {index}"),
            "fan" => format!("Ventilador {index}"),
            "voltage" => format!("Tensión {index}"),
            "power" => format!("Potencia {index}"),
            "current" => format!("Corriente {index}"),
            other => format!("{other} {index}"),
        }
    }

    /// The hwmon labels this machine's drivers publish, in words. A label not
    /// listed is the driver's own name for the channel and is shown raw.
    pub fn label_word(label: &str) -> String {
        match label {
            "Tctl" => "CPU (control)",
            "Tccd1" => "CPU chiplet 1",
            "Composite" => "Compuesta",
            "edge" => "Borde",
            "junction" => "Unión",
            "mem" => "Memoria",
            "vddgfx" => "Tensión del núcleo",
            "PPT" => "Potencia total",
            "3VSB" => "3,3 V en espera",
            "Vbat" => "Pila",
            "+3.3V" => "3,3 V",
            other => other,
        }
        .to_owned()
    }

    /// The session's lowest and highest reading of a channel.
    pub fn extremes(min: &str, max: &str) -> String {
        format!("mín. {min} · máx. {max}")
    }

    /// The chip's critical limit.
    pub fn critical(limit: &str) -> String {
        format!("crítico {limit}")
    }

    /// The chip's ordinary limit.
    pub fn limit(limit: &str) -> String {
        format!("límite {limit}")
    }

    /// What the page says when the chips cannot be listed at all.
    pub fn unreadable(path: &str) -> String {
        format!("No se pudo leer {path}")
    }
}

// ── Servicios ─────────────────────────────────────────────────────────────

/// The words of Servicios (the Qt build's `ServicesPage.qml`, `ServiceRow.qml`).
pub mod services {
    pub const SEARCH_PLACEHOLDER: &str = "Buscar por nombre o descripción";
    pub const UNIT: &str = "Unidad";
    pub const SCOPE: &str = "Ámbito";
    pub const SYSTEM: &str = "Sistema";
    pub const USER: &str = "Usuario";
    pub const SYSTEM_BUS_DOWN: &str = "No se pudo leer el bus del sistema";
    pub const USER_BUS_DOWN: &str = "No se pudo leer el bus de sesión";
    pub const START: &str = "Iniciar";
    pub const STOP: &str = "Detener";
    pub const RESTART: &str = "Reiniciar";

    /// What the count after the search says.
    pub fn unit_count(shown: usize, total: usize) -> String {
        if shown == total {
            format!("{total} unidades")
        } else {
            format!("{shown} de {total} unidades")
        }
    }

    /// systemd's active state in words; any other is shown as it is.
    pub fn state_word(active: &str) -> String {
        match active {
            "active" => "activo",
            "inactive" => "inactivo",
            "failed" => "fallido",
            "activating" => "arrancando",
            "deactivating" => "parando",
            "reloading" => "recargando",
            other => other,
        }
        .to_owned()
    }

    /// The question of the dialog, for the verb `verb` (one of the three).
    pub fn question(verb: &str, name: &str) -> String {
        match verb {
            START => format!("¿Iniciar «{name}»?"),
            STOP => format!("¿Detener «{name}»?"),
            _ => format!("¿Reiniciar «{name}»?"),
        }
    }

    /// The body of the dialog: which manager the unit belongs to.
    pub const SYSTEM_UNIT: &str = "Unidad del sistema";
    pub const USER_UNIT: &str = "Unidad de usuario";

    /// The line about the last action. `system` is whether the action was
    /// asked of the system manager, which waits for polkit.
    pub fn done(verb: &str) -> String {
        format!("{verb}: hecho")
    }

    pub fn pending(verb: &str, system: bool) -> String {
        if system {
            format!("{verb}: esperando la autorización")
        } else {
            format!("{verb}: en curso")
        }
    }

    pub fn no_agent(verb: &str) -> String {
        format!("{verb}: esta sesión no tiene agente de autenticación; la acción sobre unidades del sistema necesita uno")
    }

    pub fn denied(verb: &str) -> String {
        format!("{verb}: autorización denegada o cancelada")
    }

    pub fn failed(verb: &str) -> String {
        format!("{verb}: systemd rechazó la acción")
    }

    pub fn refused(verb: &str) -> String {
        format!("{verb}: esta unidad no admite acciones")
    }
}

// ── Almacenamiento ────────────────────────────────────────────────────────

/// The words of Almacenamiento (the Qt build's `StoragePage.qml`,
/// `LocationList.qml`, `FolderList.qml`, `DuplicateList.qml`,
/// `DetailsCard.qml`, `ScanProgress.qml` and `PathCrumbs.qml`, and the
/// approved preview's status line and dialog buttons).
pub mod storage {
    pub const SYSTEM: &str = "Sistema";
    pub const HOME: &str = "Inicio";
    pub const LOCATIONS: &str = "Ubicaciones";
    pub const DUPLICATES: &str = "Duplicados";
    pub const EMPTY_FOLDERS: &str = "Vacías";
    pub const SCAN_HERE: &str = "Escanear aquí";
    pub const SCAN_AGAIN: &str = "Volver a escanear";
    pub const OPEN_IN_SIDERITA: &str = "Abrir en Siderita";
    pub const TRASH: &str = "Papelera";
    pub const DELETE: &str = "Borrar";
    pub const ENTER: &str = "Entrar";
    pub const MARK: &str = "Marcar";
    pub const UNMARK: &str = "Quitar la marca";
    pub const READING: &str = "Leyendo la carpeta…";
    pub const DETAILS: &str = "Detalles";
    pub const REFRESH: &str = "Actualizar";
    pub const START_FAILED: &str = "No se pudo iniciar la lectura del disco";
    pub const SCAN_FAILED: &str = "No se pudo analizar esta carpeta";
    pub const FOLDER_UNREADABLE: &str = "No se pudo leer esta carpeta";
    pub const FOLDER_EMPTY: &str = "Carpeta vacía";
    pub const NOTHING_MATCHES: &str = "Nada coincide con el filtro";
    pub const NO_DUPLICATES: &str = "Sin duplicados";
    pub const CHECK_CONTENT: &str = "Comprobar contenido";
    pub const ALL_BUT_ONE: &str = "Seleccionar todas menos una";
    pub const VERIFIED: &str = "verificado";
    pub const UNREADABLE: &str = "no se pudo leer";
    pub const IDENTICAL_COPIES: &str = "Copias idénticas";
    pub const OTHERS: &str = "otros";
    pub const NO_SIZE: &str = "—";
    /// The status line of the analysed folder with nothing marked. The keys
    /// are this build's: Enter and Space are one activation in the toolkit,
    /// so Right enters a folder.
    pub const KEYS_HINT: &str =
        "Flechas para moverse, Derecha entra, Retroceso sube, Espacio marca";

    /// The status line with `count` entries marked.
    pub fn marked_hint(count: i32) -> String {
        format!("{count} seleccionados · Espacio marca · Supr envía a la papelera")
    }

    /// What a scan has walked so far: files and bytes.
    pub fn progress(files: &str, size: &str) -> String {
        format!("{files} archivos · {size}")
    }

    /// A location's fill: `used` of `total`.
    pub fn usage(used: &str, total: &str) -> String {
        format!("{used} de {total}")
    }

    /// The merged row of the entries past the list's cap.
    pub fn more_rows(count: u64) -> String {
        format!("otros ({count}) · Intro para ver más")
    }

    /// The candidate copies an entry has, before they are checked.
    pub fn copies(count: u32) -> String {
        format!("{count} copias")
    }

    /// A duplicate set's header.
    pub fn group(count: usize, size: &str) -> String {
        format!("{count} copias · {size}")
    }

    /// The sets the duplicate list leaves out.
    pub fn hidden_groups(count: usize) -> String {
        format!("{count} grupos más no se muestran")
    }

    /// The details card's sizes line.
    pub fn details(allocated: &str, apparent: &str, files: &str) -> String {
        format!("En disco: {allocated} · Tamaño: {apparent} · {files} archivos")
    }

    /// The question before moving `count` entries to the trash.
    pub fn trash_question(count: i32, size: &str) -> String {
        format!("¿Enviar {count} elementos ({size}) a la papelera?")
    }

    pub const TRASH_BODY: &str = "Se podrán recuperar desde la papelera.";

    /// The question before deleting `count` entries for good.
    pub fn delete_question(count: i32, size: &str) -> String {
        format!("¿Borrar definitivamente {count} elementos ({size})?")
    }

    pub const DELETE_BODY: &str = "No se podrán recuperar.";

    /// The verb of an action's outcome line: open, trash or delete.
    pub const OPEN_VERB: &str = "Abrir";
    pub const TRASH_VERB: &str = "Papelera";
    pub const DELETE_VERB: &str = "Borrar";

    /// An action's outcome (the engine's token) as a sentence.
    pub fn outcome(verb: &str, outcome: &str, done: usize, total: usize, size: &str) -> String {
        match outcome {
            "done" => format!("{verb}: hecho ({size})"),
            "partial" => format!("{verb}: {done} de {total}"),
            "failed" => format!("{verb}: no se pudo"),
            "refused" => format!("{verb}: rechazado"),
            "cancelled" => format!("{verb}: cancelado tras {done} de {total}"),
            _ => String::new(),
        }
    }
}

/// The names icon controls show in their label popup, with the reason each
/// gives while it is off.
pub mod labels {
    /// Rendimiento: the CPU graph's switch to the cores.
    pub const SHOW_CORES: &str = "Ver los núcleos";
    /// Rendimiento: the cores' switch back to the total.
    pub const SHOW_TOTAL: &str = "Ver el total";
    /// Procesos: the gentle stop.
    pub const TERMINATE: &str = "Detener el proceso";
    /// Procesos: the forced stop.
    pub const KILL: &str = "Matar el proceso";
    /// Why Procesos' controls are off: no row is chosen.
    pub const PICK_PROCESS: &str = "elige uno en la lista";
    /// Servicios: the system scope filter.
    pub const SYSTEM_SERVICES: &str = "Servicios del sistema";
    /// Servicios: the user scope filter.
    pub const USER_SERVICES: &str = "Servicios de usuario";
    /// Servicios: the filter for service units only.
    pub const SERVICES_ONLY: &str = "Solo servicios";
    /// Servicios: start a unit.
    pub const START: &str = "Arrancar";
    /// Servicios: stop a unit.
    pub const STOP: &str = "Detener";
    /// Servicios: restart a unit.
    pub const RESTART: &str = "Reiniciar";
    /// Why Servicios' controls are off: no unit is chosen.
    pub const PICK_SERVICE: &str = "elige un servicio";
    /// Almacenamiento: the filter for duplicate files.
    pub const DUPLICATES: &str = "Duplicados";
    /// Almacenamiento: the filter for empty folders.
    pub const EMPTY_FOLDERS: &str = "Carpetas vacías";
    /// Almacenamiento: the details panel's switch.
    pub const DETAILS: &str = "Detalles";
    /// Almacenamiento: the first analysis of a folder.
    pub const ANALYSE: &str = "Analizar el uso";
    /// Almacenamiento: the analysis again.
    pub const ANALYSE_AGAIN: &str = "Analizar de nuevo";
    /// Why a control is off while a scan or an action runs.
    pub const WAIT_FOR_IT: &str = "espera a que termine";
    /// Almacenamiento: open the marked item.
    pub const OPEN: &str = "Abrir";
    /// Almacenamiento: move the marks to the trash.
    pub const TRASH: &str = "Mover a la papelera";
    /// Almacenamiento: delete the marks for good.
    pub const DELETE: &str = "Borrar para siempre";
    /// Why the actions on the marks are off: nothing is marked.
    pub const MARK_FIRST: &str = "marca algo primero";
    /// Almacenamiento: cancel the running action.
    pub const CANCEL: &str = "Cancelar";
    /// Almacenamiento: reload the listing.
    pub const RELOAD: &str = "Recargar";
    /// Almacenamiento: the crumbs' first stop, the locations.
    pub const ROOT: &str = "Raíz";
    /// Almacenamiento: mark a duplicates group as checked.
    pub const CHECK_GROUP: &str = "Comprobar el grupo";
    /// Almacenamiento: mark all of a group but one.
    pub const MARK_ALL_BUT_ONE: &str = "Marcar todos menos uno";
}
