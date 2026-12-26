//! The pages of the window and what the client, the workers and the hand-off send its loop.

use calisto_client::Area;
use celestina_app::nav::Section as NavSection;

use crate::{args::Open, copy, source::Acted};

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
    Antivirus,
    Services,
    Drift,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+9, then Ctrl+0.
    pub const ALL: [Section; 10] = [
        Section::Summary,
        Section::Vulnerabilities,
        Section::Sensors,
        Section::Permissions,
        Section::Reviews,
        Section::Connections,
        Section::Listeners,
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
            Section::Antivirus => 7,
            Section::Services => 8,
            Section::Drift => 9,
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
            Section::Antivirus => Area::Scans,
            Section::Services => Area::Services,
            Section::Drift => Area::Drift,
        }
    }

    /// The number of Ctrl+n, from 1; the tenth is Ctrl+0.
    pub const fn shortcut_id(self) -> u16 {
        self.index() as u16 + 1
    }

    /// The section a `--page` word names: its slug, or `aur` for the AUR page.
    pub fn from_name(name: &str) -> Option<Section> {
        if name == "aur" {
            return Some(Section::Reviews);
        }
        Section::ALL
            .into_iter()
            .find(|section| section.slug() == name)
    }

    pub fn from_shortcut(id: u16) -> Option<Section> {
        usize::from(id)
            .checked_sub(1)
            .and_then(|index| Section::ALL.get(index).copied())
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
    /// The answer of the call that raises Hematita.
    Hematita(Result<(), String>),
    /// The answer of the call that opens a package's folder.
    Folder(Result<(), String>),
}
