//! The "Monitor" setting's words and menu: the connected outputs by model and
//! connector, the one not connected, and the environment's choice.

use pirita_core::BaseSettings;
use pirita_io::watch::place::Screen;

use super::program::{Control, RowId, SettingRow};
use crate::copy;

/// Most characters of a monitor's name in a row or a menu. Token candidate.
const NAME_MAX: usize = 28;

/// `text` cut to [`NAME_MAX`] characters.
fn short(text: &str) -> String {
    if text.chars().count() <= NAME_MAX {
        return text.to_owned();
    }
    let cut: String = text.chars().take(NAME_MAX - 1).collect();
    format!("{}…", cut.trim_end())
}

/// What the person reads for `connector`: its monitor's model, with the
/// connector when two share it; the connector alone when not known.
pub fn name(screens: &[Screen], connector: &str) -> String {
    let Some(screen) = screens.iter().find(|s| s.connector == connector) else {
        return short(connector);
    };
    if screen.model.is_empty() {
        return short(connector);
    }
    let twins = screens.iter().filter(|s| s.model == screen.model).count();
    if twins > 1 {
        format!("{} · {}", short(&screen.model), short(connector))
    } else {
        short(&screen.model)
    }
}

/// Names the monitor on the "Monitor" row and says what will happen.
/// `screens` `None` means not known yet; `bottle` is the environment's page.
pub fn mark(
    rows: &mut [SettingRow],
    screens: Option<&[Screen]>,
    base: &BaseSettings,
    chosen: Option<&str>,
    bottle: bool,
) {
    let Some(row) = rows.iter_mut().find(|row| row.id == RowId::Output) else {
        return;
    };
    let known = screens.unwrap_or_default();
    if let Some(connector) = chosen {
        row.control = Control::Menu(name(known, connector));
    }
    if row.own {
        let theirs = base.output.as_deref().map_or_else(
            || copy::OUTPUT_FOCUSED.to_owned(),
            |connector| name(known, connector),
        );
        row.detail = copy::bottle_uses(&theirs);
    }
    match chosen {
        Some(connector) if screens.is_some() && !known.iter().any(|s| s.connector == connector) => {
            row.detail = copy::OUTPUT_UNPLUGGED.to_owned();
        }
        Some(connector) if bottle => row.detail = copy::output_of_bottle(&short(connector)),
        _ => {}
    }
}

/// An entry of the "Monitor" menu. `choice` `None` is "Usar el del entorno";
/// `Some(None)` the focused monitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub detail: Option<String>,
    pub choice: Option<Option<String>>,
    pub current: bool,
}

/// The menu over `screens`. `own` is the program's value (`None` while it
/// inherits); `shown` the one in use. `shared` adds the environment's.
pub fn entries(
    screens: &[Screen],
    shared: bool,
    own: Option<Option<&str>>,
    shown: Option<&str>,
) -> Vec<Entry> {
    let inherits = shared && own.is_none();
    let entry = |label: String, detail: Option<String>, connector: Option<&str>| Entry {
        label,
        detail,
        current: !inherits && shown == connector,
        choice: Some(connector.map(str::to_owned)),
    };
    let mut out = Vec::new();
    if shared {
        out.push(Entry {
            label: copy::OUTPUT_INHERIT.to_owned(),
            detail: None,
            choice: None,
            current: inherits,
        });
    }
    out.push(entry(
        copy::OUTPUT_FOCUSED.to_owned(),
        Some(copy::OUTPUT_FOCUSED_DETAIL.to_owned()),
        None,
    ));
    for screen in screens {
        let model = if screen.model.is_empty() {
            &screen.connector
        } else {
            &screen.model
        };
        out.push(entry(
            short(model),
            Some(screen.connector.clone()),
            Some(&screen.connector),
        ));
    }
    // The saved one that is unplugged stays in sight, and chosen.
    if let Some(gone) = shown.filter(|c| !screens.iter().any(|s| s.connector == *c)) {
        out.push(entry(
            short(gone),
            Some(copy::OUTPUT_NOT_CONNECTED.to_owned()),
            Some(gone),
        ));
    }
    out
}
