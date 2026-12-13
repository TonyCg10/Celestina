//! Which machine the window shows: `HEMATITA_FAKE=1` selects a scripted one,
//! anything else the real sampler. The script is sixty snapshots built from
//! `hematita-core`'s captured fixtures, looped, with a fake unit listing; the
//! smoke and every screenshot run on it. The actions of fake mode are in
//! [`crate::actions`].

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    sync::Arc,
};

use hematita_core::{
    cpu, disk,
    gpu::GpuReading,
    memory::{self, Memory},
    network, passwd,
    sensors::{self, Chip, ChipListing},
    services::{Scope, Unit},
};
use hematita_engine::sampler::{
    Application, CpuReading, DiskInfo, DiskSection, Identity, InterfaceInfo, InterfaceSection,
    ProcessReading, ProcessSnapshot, Reason, ReasonKind, Section, SensorSnapshot, ServiceSnapshot,
    Snapshot, PROCESS_TICKS, SERVICE_TICKS,
};

/// The environment variable that selects the scripted machine.
pub const VARIABLE: &str = "HEMATITA_FAKE";

/// How many snapshots the script holds before it loops: one minute at the
/// sampler's cadence, the length of a graph.
pub const STEPS: usize = 60;

/// The user the scripted processes run as, and the fixture's account table
/// names.
pub const OWN_UID: u32 = 1000;

const STAT: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/proc-stat.txt");
const MEMINFO: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/proc-meminfo.txt");
const CPUINFO: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/proc-cpuinfo.txt");
const DISKSTATS: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/proc-diskstats.txt");
const NET_DEV: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/proc-net-dev.txt");
const PASSWD: &str =
    include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/etc-passwd.txt");
const HWMON: [(&str, &str); 3] = [
    (
        "hwmon2",
        include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/hwmon-amdgpu.txt"),
    ),
    (
        "hwmon4",
        include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/hwmon-it8696.txt"),
    ),
    (
        "hwmon6",
        include_str!("../../../celestina-rs/crates/hematita-core/tests/fixtures/hwmon-k10temp.txt"),
    ),
];

/// The models the fixture's whole disks show (the capture's machine).
const DISK_MODELS: [(&str, &str); 2] = [
    ("nvme0n1", "Samsung SSD 990 PRO"),
    ("sda", "WD Green SN3000"),
];

/// The scripted processes: name, owner, desktop id. Data, not copy: these are
/// the names a process list shows.
const PROCESSES: [(&str, u32, Option<&str>); 12] = [
    ("systemd", 0, None),
    ("niri", OWN_UID, None),
    ("celestina", OWN_UID, None),
    ("pipewire", OWN_UID, None),
    ("wireplumber", OWN_UID, None),
    ("firefox", OWN_UID, Some("firefox")),
    ("Isolated Web Co", OWN_UID, Some("firefox")),
    ("thunderbird", OWN_UID, Some("thunderbird")),
    ("hematita-rust", OWN_UID, None),
    ("bluetoothd", 0, None),
    ("NetworkManager", 0, None),
    ("cat", OWN_UID, None),
];

/// The scripted units: name, scope, active state, sub state, description.
const UNITS: [(&str, Scope, &str, &str, &str); 8] = [
    (
        "NetworkManager.service",
        Scope::System,
        "active",
        "running",
        "Network Manager",
    ),
    (
        "bluetooth.service",
        Scope::System,
        "active",
        "running",
        "Bluetooth service",
    ),
    (
        "cups.socket",
        Scope::System,
        "active",
        "listening",
        "CUPS Scheduler",
    ),
    (
        "fstrim.service",
        Scope::System,
        "inactive",
        "dead",
        "Discard unused blocks",
    ),
    (
        "systemd-resolved.service",
        Scope::System,
        "failed",
        "failed",
        "Network Name Resolution",
    ),
    (
        "pipewire.service",
        Scope::User,
        "active",
        "running",
        "PipeWire Multimedia Service",
    ),
    (
        "wireplumber.service",
        Scope::User,
        "active",
        "running",
        "Multimedia Service Session Manager",
    ),
    (
        "syncthing.service",
        Scope::User,
        "inactive",
        "dead",
        "Syncthing",
    ),
];

/// Fake or real machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The sampler, the buses, `pkexec` and the disk.
    Real,
    /// [`Script`] and the recording actions.
    Fake,
}

impl Mode {
    /// The mode `HEMATITA_FAKE` asks for.
    pub fn from_env() -> Mode {
        Mode::from_value(std::env::var_os(VARIABLE))
    }

    /// The mode a value of the variable asks for: only `1` selects the fakes.
    pub fn from_value(value: Option<OsString>) -> Mode {
        if value.as_deref() == Some(OsStr::new("1")) {
            Mode::Fake
        } else {
            Mode::Real
        }
    }
}

/// What the fixtures hold that every step reuses.
struct Base {
    cores: usize,
    memory: Option<Memory>,
    disks: Vec<String>,
    interfaces: Vec<String>,
    chips: Vec<Chip>,
    users: Arc<HashMap<u32, String>>,
    applications: Arc<HashMap<String, Application>>,
    identity: Identity,
}

impl Base {
    fn read() -> Base {
        let cores = cpu::parse_stat(STAT).map_or(0, |stat| stat.cores.len());
        let disks = disk::parse_diskstats(DISKSTATS)
            .unwrap_or_default()
            .into_iter()
            .map(|stat| stat.name)
            .filter(|name| disk::is_whole_device(name))
            .collect();
        let interfaces = network::parse_net_dev(NET_DEV)
            .unwrap_or_default()
            .into_iter()
            .map(|stat| stat.name)
            .filter(|name| name != "lo")
            .collect();
        let chips = HWMON
            .iter()
            .map(|(key, text)| sensors::discover(&chip_listing(key, text)))
            .collect();
        let applications = [
            ("firefox", "Firefox", "firefox"),
            ("thunderbird", "Thunderbird", "thunderbird"),
        ]
        .into_iter()
        .map(|(id, name, icon)| {
            (
                id.to_owned(),
                Application {
                    name: name.to_owned(),
                    icon: icon.to_owned(),
                },
            )
        })
        .collect();
        Base {
            cores,
            memory: memory::parse_meminfo(MEMINFO).ok(),
            disks,
            interfaces,
            chips,
            users: Arc::new(passwd::parse(PASSWD)),
            applications: Arc::new(applications),
            identity: Identity {
                cpu_model: cpu::parse_model(CPUINFO).unwrap_or_default(),
                cpu_cores: cores,
                gpu_id: "1002:744c".to_owned(),
            },
        }
    }
}

/// A hwmon fixture (`file<TAB>contents` per line) as the sampler lists a chip.
fn chip_listing(key: &str, text: &str) -> ChipListing {
    let files: Vec<(String, String)> = text
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(file, contents)| (file.to_owned(), contents.to_owned()))
        .collect();
    let name = files
        .iter()
        .find(|(file, _)| file == "name")
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    ChipListing {
        key: key.to_owned(),
        name,
        files,
    }
}

/// The periods of the scripted waves: each divides [`STEPS`], so the loop
/// from the last step to the first is as smooth as any other step.
pub(crate) const PERIODS: [usize; 5] = [10, 12, 15, 20, 30];

/// A smooth value between `low` and `high` that repeats every `period` steps,
/// starting at `phase`: the scripted machine's load.
fn wave(step: usize, period: usize, phase: usize, low: f64, high: f64) -> f64 {
    let turn = ((step + phase) % period.max(1)) as f64 / period.max(1) as f64;
    let middle = (low + high) / 2.0;
    middle + (high - middle) * (turn * std::f64::consts::TAU).sin()
}

fn percent(value: f64) -> u8 {
    value.clamp(0.0, 100.0).round() as u8
}

/// The scripted machine: [`STEPS`] snapshots, looped, with a generation that
/// keeps growing across the loop as the sampler's does.
pub struct Script {
    base: Base,
    generation: u64,
}

impl Default for Script {
    fn default() -> Self {
        Script::new()
    }
}

impl Script {
    pub fn new() -> Script {
        Script {
            base: Base::read(),
            generation: 0,
        }
    }

    /// The next snapshot. As the sampler, processes come every
    /// [`PROCESS_TICKS`] and units on the first and every [`SERVICE_TICKS`]
    /// snapshot; the identity only with the first.
    pub fn next_snapshot(&mut self) -> Snapshot {
        self.generation += 1;
        let generation = self.generation;
        let step = usize::try_from((generation - 1) % STEPS as u64).unwrap_or(0);
        let base = &self.base;
        Snapshot {
            generation,
            cpu: Section::Available(Some(cpu_reading(base.cores, step))),
            memory: match base.memory {
                Some(memory) => Section::Available(memory_at(memory, step)),
                None => Section::Unavailable(Reason {
                    kind: ReasonKind::Malformed,
                    path: "/proc/meminfo".to_owned(),
                }),
            },
            gpu: Some(Section::Available(gpu_reading(step))),
            disks: disks(&base.disks, generation, step),
            interfaces: interfaces(&base.interfaces, generation, step),
            processes: (generation.is_multiple_of(PROCESS_TICKS))
                .then(|| Section::Available(processes(base, generation, step))),
            sensors: Section::Available(SensorSnapshot {
                chips: chips(&base.chips, step),
            }),
            services: (generation == 1 || generation.is_multiple_of(SERVICE_TICKS)).then(listing),
            identity: (generation == 1).then(|| base.identity.clone()),
        }
    }
}

fn cpu_reading(cores: usize, step: usize) -> CpuReading {
    let core_percents: Vec<u8> = (0..cores)
        .map(|core| {
            percent(wave(
                step,
                PERIODS[core % PERIODS.len()],
                core * 3,
                2.0,
                70.0,
            ))
        })
        .collect();
    let sum: u32 = core_percents.iter().map(|value| u32::from(*value)).sum();
    let aggregate = u32::try_from(cores.max(1)).map_or(0, |count| sum / count);
    CpuReading {
        aggregate_percent: u8::try_from(aggregate).unwrap_or(100),
        core_percents,
        frequency_mhz: Some(wave(step, 15, 0, 3000.0, 5300.0).round() as u32),
    }
}

fn memory_at(memory: Memory, step: usize) -> Memory {
    let total = memory.total_kib as f64;
    Memory {
        used_kib: (wave(step, STEPS, 0, 0.35, 0.55) * total) as u64,
        ..memory
    }
}

fn gpu_reading(step: usize) -> GpuReading {
    const GIB: u64 = 1024 * 1024 * 1024;
    GpuReading {
        busy_percent: percent(wave(step, 12, 4, 0.0, 85.0)),
        memory_busy_percent: percent(wave(step, 12, 6, 0.0, 40.0)),
        vram_used: (wave(step, STEPS, 10, 2.0, 6.0) * GIB as f64) as u64,
        vram_total: 16 * GIB,
        gtt_used: GIB / 4,
        gtt_total: 32 * GIB,
        core_mhz: Some(wave(step, 12, 4, 500.0, 2600.0).round() as u32),
        memory_mhz: Some(1249),
    }
}

/// A rate from the second snapshot on; `None` on the first, as the
/// sampler's before its second reading (not again when the script loops).
fn rate(generation: u64, step: usize, period: usize, phase: usize, high: f64) -> Option<[f64; 2]> {
    (generation > 1).then(|| {
        [
            wave(step, period, phase, 0.0, high).max(0.0),
            wave(step, period, phase + 3, 0.0, high / 4.0).max(0.0),
        ]
    })
}

fn disks(names: &[String], generation: u64, step: usize) -> Vec<DiskSection> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| DiskSection {
            info: DiskInfo {
                name: name.clone(),
                model: DISK_MODELS
                    .iter()
                    .find(|(device, _)| device == name)
                    .map_or_else(|| name.clone(), |(_, model)| (*model).to_owned()),
                size_bytes: 1_000_204_886_016,
                rotational: false,
            },
            rate: Section::Available(rate(generation, step, 20, index * 5, 40.0e6)),
        })
        .collect()
}

fn interfaces(names: &[String], generation: u64, step: usize) -> Vec<InterfaceSection> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| InterfaceSection {
            info: InterfaceInfo {
                name: name.clone(),
                wireless: name.starts_with("wl"),
                up: true,
                speed_mbit: (!name.starts_with("wl")).then_some(1000),
            },
            rate: Section::Available(rate(generation, step, 10, index * 4, 2.0e6)),
        })
        .collect()
}

fn processes(base: &Base, generation: u64, step: usize) -> ProcessSnapshot {
    let readings = PROCESSES
        .iter()
        .enumerate()
        .map(|(index, (name, uid, application))| {
            let index_u32 = u32::try_from(index).unwrap_or(0);
            let own = *uid == OWN_UID;
            ProcessReading {
                pid: if *name == "systemd" {
                    1
                } else {
                    2000 + 37 * index_u32
                },
                start_ticks: 100 + u64::from(index_u32),
                name: (*name).to_owned(),
                uid: *uid,
                cpu_percent: (generation > PROCESS_TICKS).then(|| {
                    wave(step, PERIODS[index % PERIODS.len()], index * 2, 0.0, 12.0).max(0.0) as f32
                }),
                memory_kib: 20_000 + 45_000 * u64::from(index_u32),
                io_rate: (own && generation > PROCESS_TICKS)
                    .then(|| [wave(step, 10, index, 0.0, 9.0e4).max(0.0), 0.0]),
                application: application.map(str::to_owned),
            }
        })
        .collect();
    ProcessSnapshot {
        own_uid: OWN_UID,
        readings,
        users: Arc::clone(&base.users),
        applications: Arc::clone(&base.applications),
    }
}

fn chips(chips: &[Chip], step: usize) -> Vec<Chip> {
    chips
        .iter()
        .map(|chip| {
            let mut chip = chip.clone();
            for (index, channel) in chip.channels.iter_mut().enumerate() {
                let swing = channel.value.abs() * 0.08;
                channel.value += wave(step, 15, index, -swing, swing);
            }
            chip
        })
        .collect()
}

/// The fake unit listing: both scopes answer.
pub fn listing() -> ServiceSnapshot {
    let units = |scope: Scope| -> Vec<Unit> {
        UNITS
            .iter()
            .filter(|unit| unit.1 == scope)
            .map(|(name, scope, active, sub, description)| Unit {
                name: (*name).to_owned(),
                description: (*description).to_owned(),
                scope: *scope,
                active: (*active).to_owned(),
                sub: (*sub).to_owned(),
            })
            .collect()
    };
    ServiceSnapshot {
        system: Section::Available(units(Scope::System)),
        user: Section::Available(units(Scope::User)),
    }
}
