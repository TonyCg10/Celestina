//! When Pirita's window hides into the tray and when it comes back, and
//! whether the icon exists. No IO: the window applies each [`Move`].

use std::collections::BTreeSet;

use pirita_core::ProgramId;

/// What the window has to do now.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Stay,
    Hide,
    Show,
}

#[derive(Clone, Debug)]
pub struct Visibility {
    hidden: bool,
    /// A tray can show the icon: without it the window never hides.
    host: bool,
    hide_on_launch: bool,
    /// The live games last read; `None` before the first read, which only
    /// records what already runs.
    live: Option<BTreeSet<ProgramId>>,
    /// The console showed the hidden window: hide again after the game.
    restore: bool,
    /// A launch hid the console: it comes back with the window.
    console: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            hidden: false,
            host: false,
            hide_on_launch: true,
            live: None,
            restore: false,
            console: false,
        }
    }
}

impl Visibility {
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    pub fn has_host(&self) -> bool {
        self.host
    }

    pub fn hide_on_launch(&self) -> bool {
        self.hide_on_launch
    }

    pub fn set_hide_on_launch(&mut self, on: bool) {
        self.hide_on_launch = on;
    }

    /// The icon exists only while a game is live or the window is hidden.
    pub fn needs_icon(&self) -> bool {
        self.hidden || self.live.as_ref().is_some_and(|live| !live.is_empty())
    }

    pub fn set_host(&mut self, host: bool) -> Move {
        self.host = host;
        if host {
            return Move::Stay;
        }
        self.restore = false;
        self.console = false;
        self.show_if_hidden()
    }

    /// The games live now. A game that appears hides the window when
    /// `may_hide`; the last one to end brings it back.
    pub fn games(&mut self, live: BTreeSet<ProgramId>, may_hide: bool) -> Move {
        let opened = |before: &BTreeSet<ProgramId>| live.difference(before).next().is_some();
        let Some(before) = self.live.replace(live.clone()) else {
            return Move::Stay;
        };
        if live.is_empty() {
            if before.is_empty() {
                return Move::Stay;
            }
            self.restore = false;
            return self.show_if_hidden();
        }
        if opened(&before) && may_hide && self.hide_on_launch && self.host && !self.hidden {
            self.hidden = true;
            self.restore = false;
            return Move::Hide;
        }
        Move::Stay
    }

    /// A game that opened hid the window while it showed the console.
    pub fn hid_console(&mut self) {
        self.console |= self.hidden;
    }

    /// Whether the console has to come back; asked after a [`Move::Show`] of
    /// [`Self::games`] or [`Self::show`].
    #[must_use]
    pub fn take_console(&mut self) -> bool {
        std::mem::take(&mut self.console)
    }

    /// The person opened Pirita.
    pub fn show(&mut self) -> Move {
        self.restore = false;
        self.show_if_hidden()
    }

    /// The person asked to hide it.
    pub fn hide(&mut self) -> Move {
        self.restore = false;
        if self.hidden || !self.host {
            return Move::Stay;
        }
        self.hidden = true;
        Move::Hide
    }

    /// Console mode needs the window on screen.
    pub fn entered_console(&mut self) -> Move {
        if self.hidden {
            self.restore = true;
        }
        self.show_if_hidden()
    }

    /// Console mode ended; `stay` when the person left it for the window.
    pub fn left_console(&mut self, stay: bool) -> Move {
        let restore = std::mem::take(&mut self.restore);
        let playing = self.live.as_ref().is_some_and(|live| !live.is_empty());
        if restore && !stay && playing {
            return self.hide();
        }
        self.console = false;
        Move::Stay
    }

    fn show_if_hidden(&mut self) -> Move {
        if std::mem::take(&mut self.hidden) {
            Move::Show
        } else {
            Move::Stay
        }
    }
}
