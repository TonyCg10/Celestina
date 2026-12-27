//! The pages of the window and what the client, the workers and the hand-off send its loop.

use calisto_client::Area;
use celestina_app::nav::Section as NavSection;

use crate::{
    args::Open,
    copy,
    permissions::HandedAnswer,
    source::{Acted, Found, NetDone},
};

/// The pages of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Summary,
    Vulnerabilities,
    Sensors,
    Permissions,
    Reviews,
    Connections,
    Listeners,
    Blocks,
    Antivirus,
    Services,
    Drift,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+9, then Ctrl+0; the
    /// eleventh has no shortcut.
    pub const ALL: [Section; 11] = [
        Section::Summary,
        Section::Vulnerabilities,
        Section::Sensors,
        Section::Permissions,
        Section::Reviews,
        Section::Connections,
        Section::Listeners,
        Section::Blocks,
        Section::Antivirus,
        Section::Services,
        Section::Drift,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Summary => 0,
            Section::Vulnerabilities => 1,
            Section::Sensors => 2,
            Section::Permissions => 3,
            Section::Reviews => 4,
            Section::Connections => 5,
            Section::Listeners => 6,
            Section::Blocks => 7,
            Section::Antivirus => 8,
            Section::Services => 9,
            Section::Drift => 10,
        }
    }

    /// The title the side list, the top bar and the page show.
    pub const fn title(self) -> &'static str {
        match self {
            Section::Summary => copy::section::SUMMARY,
            Section::Vulnerabilities => copy::section::VULNERABILITIES,
            Section::Sensors => copy::section::SENSORS,
            Section::Permissions => copy::section::PERMISSIONS,
            Section::Reviews => copy::section::REVIEWS,
            Section::Connections => copy::section::CONNECTIONS,
            Section::Listeners => copy::section::LISTENERS,
            Section::Blocks => copy::section::BLOCKS,
            Section::Antivirus => copy::section::ANTIVIRUS,
            Section::Services => copy::section::SERVICES,
            Section::Drift => copy::section::DRIFT,
        }
    }

    /// An English identifier: the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Summary => "summary",
            Section::Vulnerabilities => "vulnerabilities",
            Section::Sensors => "sensors",
            Section::Permissions => "permissions",
            Section::Reviews => "reviews",
            Section::Connections => "connections",
            Section::Listeners => "listeners",
            Section::Blocks => "blocks",
            Section::Antivirus => "antivirus",
            Section::Services => "services",
            Section::Drift => "drift",
        }
    }

    /// The area the page reads first: what must be ready before the page shows.
    pub const fn area(self) -> Area {
        match self {
            Section::Summary => Area::Overview,
            Section::Vulnerabilities => Area::Vulnerabilities,
            Section::Sensors => Area::Sensors,
            Section::Permissions => Area::Permissions,
            Section::Reviews => Area::Reviews,
            Section::Connections => Area::Connections,
            Section::Listeners => Area::Listeners,
            Section::Blocks => Area::NetRules,
            Section::Antivirus => Area::Scans,
            Section::Services => Area::Services,
            Section::Drift => Area::Drift,
        }
    }

    /// The number of Ctrl+n, from 1; the tenth is Ctrl+0. There are ten digits, so a section
    /// after the tenth has none.
    pub const fn shortcut_id(self) -> Option<u16> {
        match self.index() {
            index @ 0..=9 => Some(index as u16 + 1),
            _ => None,
        }
    }

    /// The section a `--page` word names: its slug, `aur` for the AUR page, `permisos` or `bloqueos`.
    pub fn from_name(name: &str) -> Option<Section> {
        if name == "aur" {
            return Some(Section::Reviews);
        }
        if name == "permisos" {
            return Some(Section::Permissions);
        }
        if name == "bloqueos" {
            return Some(Section::Blocks);
        }
        Section::ALL
            .into_iter()
            .find(|section| section.slug() == name)
    }

    pub fn from_shortcut(id: u16) -> Option<Section> {
        Section::ALL
            .into_iter()
            .find(|section| section.shortcut_id() == Some(id))
    }
}

impl NavSection for Section {
    const LIST: &'static [Section] = &Section::ALL;
    const MARKER_KEY: &'static str = "barita-section-marker";

    fn title(self) -> &'static str {
        Section::title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    fn icon(self) -> &'static str {
        match self {
            Section::Summary => "shield",
            Section::Vulnerabilities => "circle-alert",
            Section::Sensors => "camera",
            Section::Permissions => "key",
            Section::Reviews => "package",
            Section::Connections => "wifi",
            Section::Listeners => "globe",
            Section::Blocks => "circle-stop",
            Section::Antivirus => "search",
            Section::Services => "power",
            Section::Drift => "clock-arrow-up",
        }
    }
}

/// What the client, the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// A second launch (`--page`, `--app`, `--pkg` or `--area`) or a notice's «Ver» asks for a place:
    /// a page, Conexiones on one application, the review sheet of one package, or the quarantine.
    Open(Open),
    /// Calisto's link or an area changed.
    Changed,
    /// A worker's answer to an `act` or an `undo`.
    Acted(Acted),
    /// A worker's answer to lifting the panic flag.
    PanicLifted(Result<calisto_client::ActionResult, calisto_client::CallError>),
    /// A worker's answer to the search for an application's folders.
    Found(Found),
    /// A worker's answer to what a profile's application was handed.
    Handed(HandedAnswer),
    /// A timer of that list ran out; the number says which.
    HandedTick(u64),
    /// A worker's answer to a net request (a block, its keep or revert, a removal or a resume).
    Net(NetDone),
    /// A second of the block window went by.
    Countdown,
    /// The time a rule of Bloqueos stays highlighted ran out; the number says which highlight.
    Unlight(u64),
    /// A worker read whether application `key` is a web browser.
    Browser { key: String, browser: bool },
    /// The answer of the call that raises Hematita.
    Hematita(Result<(), String>),
    /// The answer of the call that opens Malaquita.
    Malaquita(Result<(), String>),
    /// The answer of the call that opens a package's folder.
    Folder(Result<(), String>),
}
