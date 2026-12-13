//! The Services page's state, as Qt properties.
//!
//! Units are listed on the sampler thread; an action is one call of the
//! engine's [`units::act`] on one named worker thread, whose outcome is
//! queued back to Qt. The user's own manager authorises nothing; the system
//! manager lets polkit decide per call, and whatever polkit answers becomes
//! one of the typed outcomes the page turns into Spanish. See ADR 0010.
//!
//! Nothing here is prose a person reads: scopes, kinds, reasons and outcomes
//! are tokens; a unit's name and description are systemd's own data, shown raw.

use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QVariant};

use hematita_core::services::{self, is_actionable, Outcome, Scope, Unit, UnitKind};
use hematita_engine::units::{self, Action};

use crate::lists::{doubles, strings};
use hematita_engine::publish;
use hematita_engine::sampler::{self, Reason, Section, ServiceSnapshot, Snapshot};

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
        // revision — bumped once, after every list is in place
        // filterText / showSystem / showUser / servicesOnly — the state QML sets
        // unit* — index-aligned rows: name, description, scope token, active
        //   state, raw sub state, kind token and whether an action is offered
        // totalCount / shownCount — before and after the filters
        // systemAvailable / userAvailable and their reasons — one per bus
        // actionOutcome / actionUnit / actionKind — the last action asked for
        // startFailed — the sampling thread could not be created
        #[qobject]
        #[qml_element]
        #[qproperty(i32, revision)]
        #[qproperty(QString, filter_text)]
        #[qproperty(bool, show_system)]
        #[qproperty(bool, show_user)]
        #[qproperty(bool, services_only)]
        #[qproperty(QStringList, unit_names)]
        #[qproperty(QStringList, unit_descriptions)]
        #[qproperty(QStringList, unit_scopes)]
        #[qproperty(QStringList, unit_actives)]
        #[qproperty(QStringList, unit_subs)]
        #[qproperty(QStringList, unit_kinds)]
        #[qproperty(QVariant, unit_actionable)]
        #[qproperty(i32, total_count)]
        #[qproperty(i32, shown_count)]
        #[qproperty(bool, system_available)]
        #[qproperty(QString, system_reason_kind)]
        #[qproperty(QString, system_reason_path)]
        #[qproperty(bool, user_available)]
        #[qproperty(QString, user_reason_kind)]
        #[qproperty(QString, user_reason_path)]
        #[qproperty(QString, action_outcome)]
        #[qproperty(QString, action_unit)]
        #[qproperty(QString, action_kind)]
        #[qproperty(QString, action_scope)]
        #[qproperty(bool, start_failed)]
        type HematitaServices = super::HematitaServicesRust;

        /// Subscribes to the shared sampler, once. The window calls it when it
        /// is up.
        #[qinvokable]
        fn start(self: Pin<&mut HematitaServices>);

        /// Re-projects the last listing with the current state. QML calls it
        /// after changing the filter or a toggle.
        #[qinvokable]
        fn refresh(self: Pin<&mut HematitaServices>);

        /// `StartUnit` on the manager `scope` names.
        #[qinvokable]
        fn start_unit(self: Pin<&mut HematitaServices>, name: QString, scope: QString);

        /// `StopUnit` on the manager `scope` names.
        #[qinvokable]
        fn stop_unit(self: Pin<&mut HematitaServices>, name: QString, scope: QString);

        /// `RestartUnit` on the manager `scope` names.
        #[qinvokable]
        fn restart_unit(self: Pin<&mut HematitaServices>, name: QString, scope: QString);

        /// Forgets the last action's outcome. The page calls it when the
        /// selection moves, because an answer about one unit is not an answer
        /// about the next.
        #[qinvokable]
        fn clear_action(self: Pin<&mut HematitaServices>);
    }

    impl cxx_qt::Threading for HematitaServices {}
}

pub struct HematitaServicesRust {
    revision: i32,
    filter_text: QString,
    show_system: bool,
    show_user: bool,
    services_only: bool,
    unit_names: QStringList,
    unit_descriptions: QStringList,
    unit_scopes: QStringList,
    unit_actives: QStringList,
    unit_subs: QStringList,
    unit_kinds: QStringList,
    unit_actionable: QVariant,
    total_count: i32,
    shown_count: i32,
    system_available: bool,
    system_reason_kind: QString,
    system_reason_path: QString,
    user_available: bool,
    user_reason_kind: QString,
    user_reason_path: QString,
    action_outcome: QString,
    action_unit: QString,
    action_kind: QString,
    action_scope: QString,
    start_failed: bool,
    started: bool,
    last_generation: u64,
    /// The token of the action being waited for. Every action takes the next
    /// one, so an outcome that comes back under an older token is dropped.
    action_token: u64,
    /// The last listing of both buses, kept so a toggle re-projects without
    /// waiting for the next service tick, and so an action is checked
    /// against what the page shows.
    listing: Option<Arc<ServiceSnapshot>>,
}

impl Default for HematitaServicesRust {
    fn default() -> Self {
        Self {
            revision: 0,
            filter_text: QString::default(),
            show_system: true,
            show_user: true,
            // A machine has hundreds of mounts, slices and devices and a few
            // dozen services; the page opens on what a person came for.
            services_only: true,
            unit_names: QStringList::default(),
            unit_descriptions: QStringList::default(),
            unit_scopes: QStringList::default(),
            unit_actives: QStringList::default(),
            unit_subs: QStringList::default(),
            unit_kinds: QStringList::default(),
            unit_actionable: doubles(&[]),
            total_count: 0,
            shown_count: 0,
            system_available: true,
            system_reason_kind: QString::default(),
            system_reason_path: QString::default(),
            user_available: true,
            user_reason_kind: QString::default(),
            user_reason_path: QString::default(),
            action_outcome: QString::default(),
            action_unit: QString::default(),
            action_kind: QString::default(),
            action_scope: QString::default(),
            start_failed: false,
            started: false,
            last_generation: 0,
            action_token: 0,
            listing: None,
        }
    }
}

/// Which bus a scope token names. An unknown token is the session bus: it is
/// the manager that authorises nothing, so a token nobody recognises can only
/// fail locally, never ask the system for something.
fn scope_of_token(token: &str) -> Scope {
    if token == Scope::System.as_str() {
        Scope::System
    } else {
        Scope::User
    }
}

impl qobject::HematitaServices {
    pub fn start(mut self: Pin<&mut Self>) {
        if self.rust().started {
            return;
        }
        self.as_mut().rust_mut().started = true;
        let qt = self.qt_thread();
        let outcome = sampler::subscribe(move |snapshot: &Snapshot| {
            let Some(services) = &snapshot.services else {
                return;
            };
            let generation = snapshot.generation;
            let services = services.clone();
            let _ = qt.queue(move |hub: Pin<&mut qobject::HematitaServices>| {
                hub.apply(generation, services);
            });
        });
        if outcome.is_err() {
            self.as_mut().set_start_failed(true);
        }
    }

    /// Applies one listing whole. A listing that arrived out of order is
    /// dropped rather than shown beside a newer one.
    fn apply(mut self: Pin<&mut Self>, generation: u64, snapshot: ServiceSnapshot) {
        if !publish::accepts(generation, self.rust().last_generation) {
            return;
        }
        self.as_mut().rust_mut().last_generation = generation;
        match &snapshot.system {
            Section::Available(_) => {
                self.as_mut().set_system_available(true);
                self.as_mut().set_system_reason_kind(QString::default());
                self.as_mut().set_system_reason_path(QString::default());
            }
            Section::Unavailable(Reason { kind, path }) => {
                self.as_mut().set_system_available(false);
                self.as_mut()
                    .set_system_reason_kind(QString::from(kind.as_str()));
                self.as_mut()
                    .set_system_reason_path(QString::from(path.as_str()));
            }
        }
        match &snapshot.user {
            Section::Available(_) => {
                self.as_mut().set_user_available(true);
                self.as_mut().set_user_reason_kind(QString::default());
                self.as_mut().set_user_reason_path(QString::default());
            }
            Section::Unavailable(Reason { kind, path }) => {
                self.as_mut().set_user_available(false);
                self.as_mut()
                    .set_user_reason_kind(QString::from(kind.as_str()));
                self.as_mut()
                    .set_user_reason_path(QString::from(path.as_str()));
            }
        }
        self.as_mut().rust_mut().listing = Some(Arc::new(snapshot));
        self.as_mut().refresh();
    }

    pub fn refresh(mut self: Pin<&mut Self>) {
        let units = self.rust().all_units();
        let filter = self.rust().filter_text.to_string();
        let show_system = self.rust().show_system;
        let show_user = self.rust().show_user;
        let services_only = self.rust().services_only;
        let order = services::project(&units, &filter, show_system, show_user, services_only);

        let names = strings(order.iter().map(|&index| units[index].name.clone()));
        let descriptions = strings(order.iter().map(|&index| units[index].description.clone()));
        let scopes = strings(
            order
                .iter()
                .map(|&index| units[index].scope.as_str().to_owned()),
        );
        let actives = strings(order.iter().map(|&index| units[index].active.clone()));
        let subs = strings(order.iter().map(|&index| units[index].sub.clone()));
        let kinds = strings(
            order
                .iter()
                .map(|&index| UnitKind::of_name(&units[index].name).as_str().to_owned()),
        );
        let actionable = doubles(
            &order
                .iter()
                .map(|&index| {
                    if is_actionable(UnitKind::of_name(&units[index].name)) {
                        1.0
                    } else {
                        0.0
                    }
                })
                .collect::<Vec<_>>(),
        );

        self.as_mut().set_unit_names(names);
        self.as_mut().set_unit_descriptions(descriptions);
        self.as_mut().set_unit_scopes(scopes);
        self.as_mut().set_unit_actives(actives);
        self.as_mut().set_unit_subs(subs);
        self.as_mut().set_unit_kinds(kinds);
        self.as_mut().set_unit_actionable(actionable);
        self.as_mut()
            .set_total_count(i32::try_from(units.len()).unwrap_or(i32::MAX));
        self.as_mut()
            .set_shown_count(i32::try_from(order.len()).unwrap_or(i32::MAX));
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
        self.as_mut().set_action_unit(QString::default());
        self.as_mut().set_action_kind(QString::default());
        self.as_mut().set_action_scope(QString::default());
    }

    pub fn start_unit(self: Pin<&mut Self>, name: QString, scope: QString) {
        self.act(name, scope, Action::Start, "start");
    }

    pub fn stop_unit(self: Pin<&mut Self>, name: QString, scope: QString) {
        self.act(name, scope, Action::Stop, "stop");
    }

    pub fn restart_unit(self: Pin<&mut Self>, name: QString, scope: QString) {
        self.act(name, scope, Action::Restart, "restart");
    }

    /// The one action path. A unit the engine does not admit (not in the
    /// latest listing of that manager, or a kind that has nothing to start or
    /// stop) is refused here, without a thread and without a bus; everything
    /// else is one call on one worker thread, whose outcome comes back
    /// through the Qt thread.
    fn act(mut self: Pin<&mut Self>, name: QString, scope: QString, action: Action, kind: &str) {
        let unit = name.to_string();
        let scope = scope_of_token(&scope.to_string());
        // The four properties are written together, so the page never reads
        // this action's outcome beside the last one's unit.
        self.as_mut().set_action_unit(QString::from(unit.as_str()));
        self.as_mut().set_action_kind(QString::from(kind));
        self.as_mut()
            .set_action_scope(QString::from(scope.as_str()));
        let listing = self
            .rust()
            .listing
            .clone()
            .filter(|listing| units::admits(listing, &unit, scope));
        let Some(listing) = listing else {
            let token = self.rust().action_token.wrapping_add(1);
            self.as_mut().rust_mut().action_token = token;
            self.as_mut()
                .set_action_outcome(QString::from(Outcome::Refused.as_str()));
            return;
        };
        // "asked, waiting": the prompt may be up, and a page saying nothing
        // while polkit waits would read as a click that did not land.
        self.as_mut()
            .set_action_outcome(QString::from(publish::PENDING));
        let token = self.rust().action_token.wrapping_add(1);
        self.as_mut().rust_mut().action_token = token;
        let qt = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("hematita-systemd".to_owned())
            .spawn(move || {
                let outcome = units::act(&listing, &unit, scope, action);
                let _ = qt.queue(move |mut hub: Pin<&mut qobject::HematitaServices>| {
                    if publish::still_current(token, hub.rust().action_token) {
                        hub.as_mut()
                            .set_action_outcome(QString::from(outcome.as_str()));
                    }
                });
            });
        if spawned.is_err() {
            self.as_mut()
                .set_action_outcome(QString::from(Outcome::Failed.as_str()));
        }
    }
}

impl HematitaServicesRust {
    /// Both buses' units in one list, user first, for `project` to order.
    fn all_units(&self) -> Vec<Unit> {
        let mut units = Vec::new();
        if let Some(listing) = &self.listing {
            for section in [&listing.user, &listing.system] {
                if let Section::Available(listed) = section {
                    units.extend(listed.iter().cloned());
                }
            }
        }
        units
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(name: &str, scope: Scope) -> Unit {
        Unit {
            name: name.to_owned(),
            description: "a unit".to_owned(),
            scope,
            active: "active".to_owned(),
            sub: "running".to_owned(),
        }
    }

    #[test]
    fn a_scope_token_names_a_bus_and_an_unknown_one_is_the_session() {
        assert_eq!(scope_of_token("system"), Scope::System);
        assert_eq!(scope_of_token("user"), Scope::User);
        assert_eq!(scope_of_token(""), Scope::User);
        assert_eq!(scope_of_token("root"), Scope::User);
    }

    #[test]
    fn both_buses_units_are_projected_together_with_the_user_first() {
        let state = HematitaServicesRust {
            listing: Some(Arc::new(ServiceSnapshot {
                system: Section::Available(vec![unit("sshd.service", Scope::System)]),
                user: Section::Available(vec![unit("at-spi-dbus-bus.service", Scope::User)]),
            })),
            ..HematitaServicesRust::default()
        };
        let units = state.all_units();
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].scope, Scope::User);
        assert_eq!(units[1].scope, Scope::System);
        assert_eq!(
            services::project(&units, "", true, true, true),
            vec![0, 1],
            "the user's unit leads"
        );
    }
}
