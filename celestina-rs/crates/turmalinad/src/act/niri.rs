//! niri actions from bindings: one short connection to `$NIRI_SOCKET` per
//! action, so a restarted compositor needs nothing from the daemon.

use std::path::PathBuf;

use turmalina_core::NiriAction;
use turmalina_niri::{Action, Client};

pub(crate) trait Niri: Send + Sync {
    fn run(&self, action: NiriAction) -> Result<(), String>;
}

pub(crate) struct Socket {
    pub(crate) path: Option<PathBuf>,
}

impl Niri for Socket {
    fn run(&self, action: NiriAction) -> Result<(), String> {
        let path = self.path.as_ref().ok_or("no NIRI_SOCKET")?;
        Client::connect(path)
            .and_then(|mut c| c.action(map(action)))
            .map_err(|e| e.to_string())
    }
}

fn map(action: NiriAction) -> Action {
    match action {
        NiriAction::ToggleOverview => Action::ToggleOverview,
        NiriAction::FocusWorkspaceUp => Action::FocusWorkspaceUp,
        NiriAction::FocusWorkspaceDown => Action::FocusWorkspaceDown,
        NiriAction::FocusColumnLeft => Action::FocusColumnLeft,
        NiriAction::FocusColumnRight => Action::FocusColumnRight,
        NiriAction::MoveColumnLeft => Action::MoveColumnLeft,
        NiriAction::MoveColumnRight => Action::MoveColumnRight,
        NiriAction::CloseWindow => Action::CloseWindow,
        NiriAction::MaximizeColumn => Action::MaximizeColumn,
        NiriAction::FullscreenWindow => Action::FullscreenWindow,
    }
}
