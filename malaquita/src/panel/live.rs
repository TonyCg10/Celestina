//! The running operation as a live notice on the shell's Island: what the
//! panel's job says there, and when its notice closes. It has no buttons: a
//! package transaction is not cut from a notice.

use celestina_core::live_notice::Face;
use malaquita_core::run::Phase;
use malaquita_proto::{Request, Stage};

use super::{phase_word, progress_fraction, Current};
use crate::{copy, jobs::Step};

pub use celestina_core::live_notice::LiveNotice;

/// What the panel after a report does to the notice of the job that reported.
#[derive(Debug, PartialEq, Eq)]
pub enum Island {
    Show(Face),
    End,
}

/// The bus client. Its notices have no actions, so no press comes back.
pub fn client() -> LiveNotice {
    LiveNotice::spawn(
        copy::APP_NAME,
        crate::activation::NAME.0,
        Box::new(|_, _| {}),
    )
}

/// The notice of job `id` with `current` on the panel. A finished job, or one
/// that left the panel, closes it.
pub fn notice(id: u64, current: Option<&Current>) -> Island {
    current
        .filter(|c| c.id == id && !matches!(c.op.phase, Phase::Finished(_)))
        .map_or(Island::End, |c| Island::Show(face(c)))
}

fn face(current: &Current) -> Face {
    let op = &current.op;
    let body = match &op.phase {
        Phase::InReview { pkgbase } => copy::panel::review_line(pkgbase),
        Phase::Asking => copy::panel::ASKING.to_owned(),
        _ if current.cancelling => copy::panel::CANCELLING.to_owned(),
        _ => match &op.appimage {
            Some((phase, done, total)) => {
                copy::appimage::phase_line(phase_word(phase), *done, *total)
            }
            None => copy::panel::live_line(op.stage, &op.package, op.done, op.total),
        },
    };
    // Only in these stages of a system upgrade is the total a count of packages.
    let packages = matches!(
        current.job.steps.get(current.step),
        Some(Step::Helper(Request::Upgrade { .. }))
    ) && matches!(op.stage, Some(Stage::Download | Stage::Install))
        && op.total > 0;
    Face {
        summary: if packages {
            copy::panel::updating_packages(op.total)
        } else {
            current.job.title.clone()
        },
        body,
        percent: (op.total > 0)
            .then(|| (progress_fraction(current).clamp(0.0, 1.0) * 100.0).round() as u8),
        actions: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use malaquita_core::run::RunEvent;
    use malaquita_proto::{Event, Outcome};

    use super::*;
    use crate::{
        jobs::Job,
        panel::{run::RunMsg, Panel},
    };

    fn upgrading() -> (Panel, u64) {
        let mut panel = Panel::new();
        let job = Job {
            title: "Actualizando el sistema".to_owned(),
            subtitle: String::new(),
            steps: vec![Step::Helper(Request::Upgrade {
                install: Vec::new(),
            })],
            install_names: Vec::new(),
            reboot: false,
        };
        let id = panel.enqueue(job).expect("starts").id;
        (panel, id)
    }

    fn report(panel: &mut Panel, id: u64, event: Event) {
        panel.apply(id, vec![RunMsg::Event(RunEvent::Event(event))]);
    }

    fn installing() -> Event {
        Event::Progress {
            stage: Stage::Install,
            package: "mesa".to_owned(),
            done: 8,
            total: 18,
            bytes: 0,
        }
    }

    fn shown(panel: &Panel, id: u64) -> Face {
        match notice(id, panel.current()) {
            Island::Show(face) => face,
            Island::End => panic!("the notice closed"),
        }
    }

    #[test]
    fn an_update_has_no_buttons() {
        let (mut panel, id) = upgrading();
        report(&mut panel, id, installing());
        let face = shown(&panel, id);
        assert_eq!(face.summary, "Actualizando 18 paquetes");
        assert_eq!(face.body, "Instalando mesa · 8 de 18");
        assert_eq!(face.percent, Some(44));
        assert!(face.actions.is_empty());
    }

    #[test]
    fn an_unknown_stage_has_no_value() {
        let (panel, id) = upgrading();
        let face = shown(&panel, id);
        assert_eq!(face.summary, "Actualizando el sistema");
        assert_eq!(face.percent, None);
    }

    #[test]
    fn a_finished_run_closes_the_notice() {
        let (mut panel, id) = upgrading();
        report(&mut panel, id, installing());
        report(
            &mut panel,
            id,
            Event::Result {
                outcome: Outcome::Done,
            },
        );
        assert_eq!(notice(id, panel.current()), Island::End);
        assert_eq!(notice(id + 1, None), Island::End);
    }
}
