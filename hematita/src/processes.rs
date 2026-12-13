//! The Processes and Applications pages' state, as Qt properties.
//!
//! Rows are index-aligned lists plus a `revision`, like the resources. The
//! projection — what survives the search, in which order, under which
//! application — is decided in `hematita_core::process_view`; this object
//! holds the state that projection reads, applies it to the latest process
//! snapshot, and asks the engine's one signal path (`hematita_engine::signal`)
//! for every signal a person sends.
//!
//! Nothing here is prose a person reads: sort fields, reasons and the outcome
//! of an action are tokens the page turns into Spanish through `qsTr()`.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QVariant};

use hematita_core::process_view::{self, ProcessRow, SortField};
use hematita_core::services::Outcome;

use crate::lists::{doubles, strings};
use hematita_engine::publish::{self, PENDING};
use hematita_engine::sampler::{self, ProcessReading, ProcessSnapshot, Reason, Section, Snapshot};
use hematita_engine::signal::{self, Signal};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        // revision — bumped once per applied projection
        // sortField / sortAscending / filterText / grouped — the state QML sets
        // process* — index-aligned rows (see the plan's row contract)
        // group* — index-aligned groups, only when grouped
        // totalCount / shownCount — before and after the filter
        // available / reasonKind / reasonPath — the last read succeeded, or why not
        // actionOutcome / actionPid / actionKind — the last terminate or kill
        #[qobject]
        #[qml_element]
        #[qproperty(i32, revision)]
        #[qproperty(QString, sort_field)]
        #[qproperty(bool, sort_ascending)]
        #[qproperty(QString, filter_text)]
        #[qproperty(bool, grouped)]
        #[qproperty(QVariant, process_pids)]
        #[qproperty(QStringList, process_names)]
        #[qproperty(QStringList, process_display_names)]
        #[qproperty(QStringList, process_users)]
        #[qproperty(QVariant, process_cpu_percents)]
        #[qproperty(QVariant, process_memory_kib)]
        #[qproperty(QVariant, process_read_rates)]
        #[qproperty(QVariant, process_write_rates)]
        #[qproperty(QStringList, process_applications)]
        #[qproperty(QVariant, process_group_indices)]
        #[qproperty(QVariant, process_actionable)]
        #[qproperty(QStringList, group_ids)]
        #[qproperty(QStringList, group_names)]
        #[qproperty(QStringList, group_icons)]
        #[qproperty(QVariant, group_cpu_percents)]
        #[qproperty(QVariant, group_memory_kib)]
        #[qproperty(QVariant, group_counts)]
        #[qproperty(i32, total_count)]
        #[qproperty(i32, shown_count)]
        #[qproperty(bool, available)]
        #[qproperty(QString, reason_kind)]
        #[qproperty(QString, reason_path)]
        #[qproperty(QString, action_outcome)]
        #[qproperty(i32, action_pid)]
        #[qproperty(QString, action_kind)]
        #[qproperty(bool, start_failed)]
        type HematitaProcesses = super::HematitaProcessesRust;

        /// Subscribes to the shared sampler, once. The window calls it when
        /// it is up.
        #[qinvokable]
        fn start(self: Pin<&mut HematitaProcesses>);

        /// Re-projects the last snapshot with the current state. QML calls it
        /// after changing the sort, the filter or the grouping.
        #[qinvokable]
        fn refresh(self: Pin<&mut HematitaProcesses>);

        /// SIGTERM: directly to one of the user's own processes, or through
        /// `pkexec kill` to somebody else's.
        #[qinvokable]
        fn terminate(self: Pin<&mut HematitaProcesses>, pid: i32);

        /// SIGKILL: directly to one of the user's own processes, or through
        /// `pkexec kill` to somebody else's.
        #[qinvokable]
        fn kill(self: Pin<&mut HematitaProcesses>, pid: i32);

        /// Forgets the last action's outcome. The page calls it when the
        /// selection moves, because an answer about one process is not an
        /// answer about the next. Nothing else clears it — a reading of the
        /// machine two seconds later is not a reason to stop saying that a
        /// signal was refused.
        #[qinvokable]
        fn clear_action(self: Pin<&mut HematitaProcesses>);
    }

    impl cxx_qt::Threading for HematitaProcesses {}
}

pub struct HematitaProcessesRust {
    revision: i32,
    sort_field: QString,
    sort_ascending: bool,
    filter_text: QString,
    grouped: bool,
    process_pids: QVariant,
    process_names: QStringList,
    /// The readable part of each name: a path's last segment.
    process_display_names: QStringList,
    process_users: QStringList,
    process_cpu_percents: QVariant,
    process_memory_kib: QVariant,
    process_read_rates: QVariant,
    process_write_rates: QVariant,
    process_applications: QStringList,
    process_group_indices: QVariant,
    process_actionable: QVariant,
    group_ids: QStringList,
    group_names: QStringList,
    group_icons: QStringList,
    group_cpu_percents: QVariant,
    group_memory_kib: QVariant,
    group_counts: QVariant,
    total_count: i32,
    shown_count: i32,
    available: bool,
    reason_kind: QString,
    reason_path: QString,
    action_outcome: QString,
    action_pid: i32,
    action_kind: QString,
    start_failed: bool,
    started: bool,
    last_generation: u64,
    /// The token of the action being waited for. Every action takes the next
    /// one, so an outcome that comes back under an older token is dropped.
    action_token: u64,
    latest: Option<Arc<ProcessSnapshot>>,
}

impl Default for HematitaProcessesRust {
    fn default() -> Self {
        Self {
            revision: 0,
            // The column a table of processes is read by, busiest first.
            sort_field: QString::from(SortField::Cpu.as_str()),
            sort_ascending: false,
            filter_text: QString::default(),
            grouped: false,
            process_pids: doubles(&[]),
            process_names: QStringList::default(),
            process_display_names: QStringList::default(),
            process_users: QStringList::default(),
            process_cpu_percents: doubles(&[]),
            process_memory_kib: doubles(&[]),
            process_read_rates: doubles(&[]),
            process_write_rates: doubles(&[]),
            process_applications: QStringList::default(),
            process_group_indices: doubles(&[]),
            process_actionable: doubles(&[]),
            group_ids: QStringList::default(),
            group_names: QStringList::default(),
            group_icons: QStringList::default(),
            group_cpu_percents: doubles(&[]),
            group_memory_kib: doubles(&[]),
            group_counts: doubles(&[]),
            total_count: 0,
            shown_count: 0,
            available: true,
            reason_kind: QString::default(),
            reason_path: QString::default(),
            action_outcome: QString::default(),
            action_pid: 0,
            action_kind: QString::default(),
            start_failed: false,
            started: false,
            last_generation: 0,
            action_token: 0,
            latest: None,
        }
    }
}

impl qobject::HematitaProcesses {
    pub fn start(mut self: Pin<&mut Self>) {
        if self.rust().started {
            return;
        }
        self.as_mut().rust_mut().started = true;
        let qt = self.qt_thread();
        let outcome = sampler::subscribe(move |snapshot: &Snapshot| {
            let Some(section) = &snapshot.processes else {
                return;
            };
            let generation = snapshot.generation;
            let section = section.clone();
            let _ = qt.queue(move |processes: Pin<&mut qobject::HematitaProcesses>| {
                processes.apply(generation, section);
            });
        });
        if outcome.is_err() {
            self.as_mut().set_start_failed(true);
        }
    }

    /// Applies one process section whole. A section that arrived out of order
    /// is dropped rather than shown beside a newer one.
    fn apply(mut self: Pin<&mut Self>, generation: u64, section: Section<ProcessSnapshot>) {
        if generation <= self.rust().last_generation {
            return;
        }
        self.as_mut().rust_mut().last_generation = generation;
        match section {
            Section::Available(snapshot) => {
                self.as_mut().rust_mut().latest = Some(Arc::new(snapshot));
                self.as_mut().set_available(true);
                self.as_mut().set_reason_kind(QString::default());
                self.as_mut().set_reason_path(QString::default());
                self.as_mut().refresh();
            }
            Section::Unavailable(Reason { kind, path }) => {
                self.as_mut().set_available(false);
                self.as_mut().set_reason_kind(QString::from(kind.as_str()));
                self.as_mut().set_reason_path(QString::from(path.as_str()));
            }
        }
    }

    pub fn refresh(mut self: Pin<&mut Self>) {
        let Some(snapshot) = self.rust().latest.clone() else {
            return;
        };
        let field =
            SortField::from_token(&self.rust().sort_field.to_string()).unwrap_or(SortField::Cpu);
        let ascending = self.rust().sort_ascending;
        let filter = self.rust().filter_text.to_string();
        let grouped = self.rust().grouped;
        let own_uid = snapshot.own_uid;

        let rows: Vec<ProcessRow> = snapshot
            .readings
            .iter()
            .map(|reading| row_of(reading, own_uid))
            .collect();
        let order = process_view::project(&rows, &filter, field, ascending);
        let groups = if grouped {
            process_view::group(&rows, &order)
        } else {
            Vec::new()
        };

        // The group each shown row belongs to; -1 in the flat layout.
        let mut group_of: HashMap<usize, f64> = HashMap::new();
        for (group_index, group) in groups.iter().enumerate() {
            for &member in &group.member_indices {
                let index = i32::try_from(group_index).unwrap_or(-1);
                group_of.insert(member, f64::from(index));
            }
        }
        // The grouped layout lists members group by group; flat keeps `order`.
        let shown: Vec<usize> = if grouped {
            groups
                .iter()
                .flat_map(|group| group.member_indices.iter().copied())
                .collect()
        } else {
            order
        };

        let user_name = |uid: u32| {
            snapshot
                .users
                .get(&uid)
                .cloned()
                .unwrap_or_else(|| uid.to_string())
        };
        let pids = doubles(
            &shown
                .iter()
                .map(|&index| f64::from(rows[index].pid))
                .collect::<Vec<_>>(),
        );
        let cpu_percents = doubles(
            &shown
                .iter()
                .map(|&index| f64::from(rows[index].cpu_percent))
                .collect::<Vec<_>>(),
        );
        let memory = doubles(
            &shown
                .iter()
                .map(|&index| kib_as_f64(rows[index].memory_kib))
                .collect::<Vec<_>>(),
        );
        let reads = doubles(
            &shown
                .iter()
                .map(|&index| rows[index].read_rate)
                .collect::<Vec<_>>(),
        );
        let writes = doubles(
            &shown
                .iter()
                .map(|&index| rows[index].write_rate)
                .collect::<Vec<_>>(),
        );
        let group_indices = doubles(
            &shown
                .iter()
                .map(|&index| group_of.get(&index).copied().unwrap_or(-1.0))
                .collect::<Vec<_>>(),
        );
        let actionable = doubles(
            &shown
                .iter()
                .map(|&index| if rows[index].actionable { 1.0 } else { 0.0 })
                .collect::<Vec<_>>(),
        );
        let names = strings(shown.iter().map(|&index| rows[index].name.clone()));
        let display_names = strings(
            shown
                .iter()
                .map(|&index| process_view::display_name(&rows[index].name).to_owned()),
        );
        let users = strings(shown.iter().map(|&index| user_name(rows[index].uid)));
        let applications = strings(
            shown
                .iter()
                .map(|&index| rows[index].application.clone().unwrap_or_default()),
        );

        self.as_mut().set_process_pids(pids);
        self.as_mut().set_process_names(names);
        self.as_mut().set_process_display_names(display_names);
        self.as_mut().set_process_users(users);
        self.as_mut().set_process_cpu_percents(cpu_percents);
        self.as_mut().set_process_memory_kib(memory);
        self.as_mut().set_process_read_rates(reads);
        self.as_mut().set_process_write_rates(writes);
        self.as_mut().set_process_applications(applications);
        self.as_mut().set_process_group_indices(group_indices);
        self.as_mut().set_process_actionable(actionable);

        let mut group_names = Vec::new();
        let mut group_icons = Vec::new();
        for group in &groups {
            let (name, icon) = entry_for(&snapshot, &group.id);
            group_names.push(name);
            group_icons.push(icon);
        }
        let ids = strings(groups.iter().map(|group| group.id.clone()));
        let group_cpu = doubles(
            &groups
                .iter()
                .map(|group| f64::from(group.cpu_percent))
                .collect::<Vec<_>>(),
        );
        let group_memory = doubles(
            &groups
                .iter()
                .map(|group| kib_as_f64(group.memory_kib))
                .collect::<Vec<_>>(),
        );
        let group_counts = doubles(
            &groups
                .iter()
                .map(|group| count_as_f64(group.member_indices.len()))
                .collect::<Vec<_>>(),
        );
        self.as_mut().set_group_ids(ids);
        self.as_mut().set_group_names(strings(group_names));
        self.as_mut().set_group_icons(strings(group_icons));
        self.as_mut().set_group_cpu_percents(group_cpu);
        self.as_mut().set_group_memory_kib(group_memory);
        self.as_mut().set_group_counts(group_counts);
        self.as_mut()
            .set_total_count(i32::try_from(rows.len()).unwrap_or(i32::MAX));
        self.as_mut()
            .set_shown_count(i32::try_from(shown.len()).unwrap_or(i32::MAX));
        // Last, so the page rebuilds once, with every list in place.
        let next = self.rust().revision.wrapping_add(1).max(1);
        self.as_mut().set_revision(next);
    }

    pub fn clear_action(mut self: Pin<&mut Self>) {
        // Forgetting the question also retires its token: an answer that
        // arrives after the person moved on is not written back.
        let token = self.rust().action_token.wrapping_add(1);
        self.as_mut().rust_mut().action_token = token;
        self.as_mut().set_action_outcome(QString::default());
        self.as_mut().set_action_kind(QString::default());
        self.as_mut().set_action_pid(0);
    }

    pub fn terminate(self: Pin<&mut Self>, pid: i32) {
        self.send_signal(pid, Signal::Terminate, "terminate");
    }

    pub fn kill(self: Pin<&mut Self>, pid: i32) {
        self.send_signal(pid, Signal::Kill, "kill");
    }

    /// Asks for one signal through the engine's gate, against the latest
    /// snapshot and `/proc` as it is now (see [`signal::gate`]).
    ///
    /// The gate reads two small files of `/proc` on the Qt thread, once per
    /// signal a person asked for: the only way to close the gap between a
    /// snapshot up to two seconds old and the syscall, accepted because it
    /// happens on a human action, not on a tick.
    ///
    /// The user's own process is signalled at once. Somebody else's is asked
    /// for through `pkexec kill` on a worker thread, which is the whole of
    /// Hematita's privilege (ADR 0010): the outcome is `pending` until polkit
    /// and the person have answered, and whatever they answer is queued back
    /// here. `init`, this process, a PID the table never showed and one that
    /// is no longer the process the table showed stay `refused`.
    fn send_signal(mut self: Pin<&mut Self>, pid: i32, wanted: Signal, kind: &str) {
        let gated = self
            .rust()
            .latest
            .as_ref()
            .ok_or(signal::Refusal::NotAllowed)
            .and_then(|latest| signal::gate(latest, pid));
        // The three properties are written together, so the page never reads
        // this action's outcome beside the last one's pid.
        self.as_mut().set_action_pid(pid);
        self.as_mut().set_action_kind(QString::from(kind));
        let token = self.rust().action_token.wrapping_add(1);
        self.as_mut().rust_mut().action_token = token;
        let outcome = match gated {
            Ok(gated) if gated.is_foreign() => {
                let qt = self.as_mut().qt_thread();
                let asked = std::thread::Builder::new()
                    .name("hematita-signal".to_owned())
                    .spawn(move || {
                        let outcome = signal::send(gated, wanted);
                        let _ =
                            qt.queue(move |mut processes: Pin<&mut qobject::HematitaProcesses>| {
                                // A prompt can stand for minutes; by the time
                                // it is answered the person may have asked for
                                // something else, and that newer question is
                                // the one the page is showing.
                                if publish::still_current(token, processes.rust().action_token) {
                                    processes
                                        .as_mut()
                                        .set_action_outcome(QString::from(outcome.as_str()));
                                }
                            });
                    })
                    .is_ok();
                if asked {
                    PENDING
                } else {
                    Outcome::Failed.as_str()
                }
            }
            Ok(gated) => signal::send(gated, wanted).as_str(),
            Err(_) => Outcome::Refused.as_str(),
        };
        self.as_mut().set_action_outcome(QString::from(outcome));
    }
}

/// The application's name and icon as the snapshot carries them: the
/// sampler thread looked its `.desktop` entry up, bounded, while its
/// processes are listed, so nothing is read here. An id without an entry
/// answers the id as the name and no icon.
fn entry_for(snapshot: &ProcessSnapshot, desktop_id: &str) -> (String, String) {
    snapshot.applications.get(desktop_id).map_or_else(
        || (desktop_id.to_owned(), String::new()),
        |application| (application.name.clone(), application.icon.clone()),
    )
}

/// Kibibytes as the `double` QML reads. A `double` is exact to 2^53, which
/// is more kibibytes than any machine has.
fn kib_as_f64(kib: u64) -> f64 {
    kib as f64
}

fn count_as_f64(count: usize) -> f64 {
    count as f64
}

/// The rate published for a process whose disk IO cannot be read — somebody
/// else's, or one of the person's own before its second reading. A measured
/// zero is a real answer and the page shows it as one; before this sentinel
/// both read as a dash, so an idle process of the person's own looked
/// unreadable.
const NO_RATE: f64 = -1.0;

fn row_of(reading: &ProcessReading, own_uid: u32) -> ProcessRow {
    ProcessRow {
        pid: reading.pid,
        name: reading.name.clone(),
        uid: reading.uid,
        cpu_percent: reading.cpu_percent.unwrap_or(0.0),
        memory_kib: reading.memory_kib,
        read_rate: reading.io_rate.map_or(NO_RATE, |[read, _]| read),
        write_rate: reading.io_rate.map_or(NO_RATE, |[_, write]| write),
        application: reading.application.clone(),
        actionable: reading.uid == own_uid,
    }
}

#[cfg(test)]
mod tests {
    use super::{entry_for, row_of, NO_RATE};
    use hematita_engine::sampler::{Application, ProcessReading, ProcessSnapshot};
    use std::collections::HashMap;
    use std::sync::Arc;

    fn reading(pid: u32, uid: u32) -> ProcessReading {
        ProcessReading {
            pid,
            start_ticks: 67_467_262,
            name: "zsh".to_owned(),
            uid,
            cpu_percent: Some(1.5),
            memory_kib: 4736,
            io_rate: Some([10.0, 20.0]),
            application: Some("kitty".to_owned()),
        }
    }

    #[test]
    fn a_row_is_actionable_only_when_it_is_the_users_own() {
        let mine = row_of(&reading(42, 1000), 1000);
        assert!(mine.actionable);
        assert_eq!(mine.cpu_percent, 1.5);
        assert_eq!(mine.read_rate, 10.0);
        assert_eq!(mine.write_rate, 20.0);
        assert!(!row_of(&reading(42, 0), 1000).actionable);
    }

    #[test]
    fn a_reading_without_rates_yet_reads_as_no_rate_not_zero() {
        let mut waiting = reading(42, 1000);
        waiting.cpu_percent = None;
        waiting.io_rate = None;
        let row = row_of(&waiting, 1000);
        assert_eq!(row.cpu_percent, 0.0);
        assert_eq!(row.read_rate, NO_RATE);
        assert_eq!(row.write_rate, NO_RATE);
    }

    #[test]
    fn a_measured_idle_rate_stays_zero() {
        let mut idle = reading(42, 1000);
        idle.io_rate = Some([0.0, 0.0]);
        let row = row_of(&idle, 1000);
        assert_eq!(row.read_rate, 0.0);
        assert_eq!(row.write_rate, 0.0);
    }

    #[test]
    fn an_application_reads_as_the_entry_the_snapshot_carries() {
        let snapshot = ProcessSnapshot {
            own_uid: 1000,
            readings: Vec::new(),
            users: Arc::new(HashMap::new()),
            applications: Arc::new(HashMap::from([(
                "kitty".to_owned(),
                Application {
                    name: "kitty".to_owned(),
                    icon: "kitty".to_owned(),
                },
            )])),
        };
        assert_eq!(
            entry_for(&snapshot, "kitty"),
            ("kitty".to_owned(), "kitty".to_owned())
        );
        assert_eq!(
            entry_for(&snapshot, "org.example.Unknown"),
            ("org.example.Unknown".to_owned(), String::new()),
            "no entry: the id as the name, no icon"
        );
    }
}
