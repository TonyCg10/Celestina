//! The window's layout and navigation, laid out for real with the toolkit's
//! tree and a fixed-width measure, and the handlers that need no window.

use std::time::Instant;

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::{Key, Tree, UiEvent, View, ViewKind};

use crate::{
    app::Cuprita,
    fake::Mode,
    section::{placeholder_page, Section},
};

/// The toolkit's side list as this application builds it: its key prefix and
/// its sections, so a test names only the section.
pub(crate) mod nav {
    pub use celestina_app::nav::{mode, width, NavMode};
    use celestina_paint::Theme;
    use celestina_ui::{Key, View};

    use crate::section::Section;

    pub(crate) fn root_key() -> Key {
        celestina_app::nav::root_key("cuprita")
    }

    pub(crate) fn item_key(section: Section) -> Key {
        celestina_app::nav::item_key("cuprita", &Section::ALL, section)
    }

    pub(crate) fn view(theme: &Theme, width: f32, current: Section) -> View {
        celestina_app::nav::side_list(theme, "cuprita", &Section::ALL, current, width)
    }
}
use nav::NavMode;

/// 7 px per char, 16 px tall.
fn measure(text: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * text.chars().count() as f32, 16.0)
}

fn laid_out(view: View, size: (f32, f32)) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured(size, measure);
    tree
}

fn rect_of(tree: &Tree, key: Key) -> Rect {
    let id = tree.node_by_key(key);
    assert!(id.is_some(), "no node keyed {key:?}");
    tree.rect(id.unwrap_or_default())
}

/// Every text of the view, in paint order.
fn texts(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        texts(child, out);
    }
}

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn window(app: &Cuprita, width: f32) -> View {
    let theme = Theme::dark();
    let page = placeholder_page(app.section(), &theme);
    app.frame(&theme, (width, 640.0), page, None)
}

#[test]
fn nav_lists_the_four_sections_in_order() {
    assert_eq!(
        Section::ALL,
        [
            Section::Network,
            Section::Bluetooth,
            Section::Audio,
            Section::Appearance
        ]
    );
    let list = nav::view(&Theme::dark(), 880.0, Section::Network);
    let titles = texts_of(&list);
    let wanted: Vec<String> = Section::ALL
        .iter()
        .map(|section| section.title().to_owned())
        .collect();
    assert_eq!(titles, wanted);
}

#[test]
fn a_click_on_a_nav_item_selects_its_section() {
    let mut app = Cuprita::new();
    assert_eq!(app.section(), Section::Network);
    let changed = app.handle(UiEvent::Click(nav::item_key(Section::Audio)));
    assert!(changed, "a new section asks for a frame");
    assert_eq!(app.section(), Section::Audio);
    // The same item again changes nothing.
    assert!(!app.handle(UiEvent::Click(nav::item_key(Section::Audio))));
    // Enter on the focused item selects it too.
    assert!(app.handle(UiEvent::Activate(nav::item_key(Section::Bluetooth))));
    assert_eq!(app.section(), Section::Bluetooth);
}

#[test]
fn ctrl_1_to_4_select_sections() {
    let mut app = Cuprita::new();
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let id = u16::try_from(index + 1).unwrap_or_default();
        // The id the window option declares for Ctrl+<digit>.
        assert_eq!(Section::from_shortcut(id), Some(section));
        app.shortcut_selects(id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(5), None);
    // Four section keys, then the two context menu keys (R3).
    let table = crate::app::shortcuts();
    assert_eq!(table.len(), 6);
    assert!(table[..4].iter().all(|s| s.ctrl));
}

#[test]
fn width_under_720_shows_the_rail_not_the_list() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let app = Cuprita::new();

    let wide = window(&app, 880.0);
    let tree = laid_out(wide.clone(), (880.0, 640.0));
    assert_eq!(rect_of(&tree, nav::root_key()).w, control::SIDEBAR_WIDTH);
    assert!(texts_of(&wide).contains(&Section::Audio.title().to_owned()));

    let narrow = window(&app, 622.0);
    let tree = laid_out(narrow.clone(), (622.0, 640.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        control::SIDEBAR_RAIL_WIDTH
    );
    // The rail draws icons only: no title is in its view.
    assert!(texts_of(&nav::view(&Theme::dark(), 622.0, Section::Audio)).is_empty());
}

#[test]
fn the_column_is_at_most_720_wide_and_centred() {
    let app = Cuprita::new();
    let tree = laid_out(window(&app, 1400.0), (1400.0, 640.0));
    let column = rect_of(&tree, crate::column::key());
    assert_eq!(column.w, control::CONTENT_COLUMN_MAX);
    let main = rect_of(&tree, crate::column::wrap_key());
    // Centred in the room the content area has.
    let left = column.x - main.x;
    let right = (main.x + main.w) - (column.x + column.w);
    // The area keeps the window margin on its right and the smaller one on
    // its left; the column sits in the middle of what is left.
    let expected = spacing::SM - celestina_tokens::generated::size::WINDOW_MARGIN;
    assert!(
        left > 0.0 && (left - right - expected).abs() < 0.5,
        "{left} {right}"
    );

    // A window narrower than the column gives it all it has, less the margins.
    let tree = laid_out(window(&app, 622.0), (622.0, 640.0));
    let column = rect_of(&tree, crate::column::key());
    assert!(column.w < control::CONTENT_COLUMN_MAX);
    assert!(column.w > 0.0);
}

#[test]
fn the_top_bar_shows_the_sections_title() {
    let mut app = Cuprita::new();
    for section in Section::ALL {
        app.select(section);
        let view = window(&app, 880.0);
        let bar = view.children.first();
        let bar_texts = bar.map(texts_of).unwrap_or_default();
        assert!(
            bar_texts.contains(&section.title().to_owned()),
            "{}: {bar_texts:?}",
            section.title()
        );
        // The section's page carries its title too, as its marker.
        let page = laid_out(view, (880.0, 640.0));
        assert!(page.node_by_key(Section::marker_key(section)).is_some());
    }
}

#[test]
fn fake_mode_is_chosen_by_the_environment_variable() {
    use std::ffi::OsString;
    assert_eq!(Mode::from_value(None), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
    assert_eq!(Mode::from_value(Some(OsString::from("0"))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from(""))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("yes"))), Mode::Real);
}

#[test]
fn the_app_id_is_the_one_the_desktop_entry_matches() {
    let entry = include_str!("../org.celestina.Cuprita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(crate::activation::NAME.0));
    assert!(entry.contains(&format!("Icon={}\n", crate::activation::NAME.0)));
}

#[test]
fn a_worker_s_result_is_posted_wrapped() {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let handle = celestina_app::worker::run_worker(
        "cuprita-worker",
        || 20 + 22,
        |value: i32| value * 2,
        move |message| {
            let _ = tx.send(message);
        },
    );
    assert!(handle.is_ok());
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(84));
}

#[test]
fn the_arguments_are_read_and_a_bad_one_is_refused() {
    use celestina_app::args::CommonArgs as Args;
    use std::ffi::OsString;
    let words = |list: &[&str]| {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    };
    let ok = Args::take(&mut words(&[
        "--exit-after",
        "6",
        "--metrics",
        "--log-sections",
    ]));
    assert_eq!(
        ok.map(|a| (a.exit_after, a.metrics, a.log_sections)),
        Ok((Some(std::time::Duration::from_secs(6)), true, true))
    );
    assert!(Args::take(&mut words(&["--exit-after"])).is_err());
    assert!(Args::take(&mut words(&["--exit-after", "x"])).is_err());
    assert!(Args::take(&mut words(&["--nope"])).is_err());
}

#[test]
fn the_content_area_never_outgrows_the_window() {
    let app = Cuprita::new();
    for width in [560.0, 622.0, 880.0, 1400.0] {
        let tree = laid_out(window(&app, width), (width, 640.0));
        let wrap = rect_of(&tree, crate::column::wrap_key());
        let list = nav::width(nav::mode(width));
        assert_eq!(wrap.x, list, "{width}");
        assert_eq!(wrap.w, width - list, "{width}");
    }
}

#[test]
fn every_icon_control_of_cuprita_has_a_label() {
    // The rail under 720 px: each item is an icon alone and names its section.
    let theme = Theme::dark();
    for section in Section::ALL {
        let rail = nav::view(&theme, 622.0, section);
        let celestina_app::controls::IconLabels {
            labelled: found,
            unlabelled: missing,
        } = celestina_app::controls::icon_labels(&rail);
        assert!(missing.is_empty(), "unlabelled rail items: {missing:?}");
        assert_eq!(found, Section::ALL.len());
        let tree = laid_out(rail, (56.0, 640.0));
        for other in Section::ALL {
            let label = tree.label_of(nav::item_key(other));
            assert_eq!(label.map(|l| l.as_str()), Some(other.title()));
        }
    }
    // The whole window at both widths, and the list with its titles.
    let app = Cuprita::new();
    for width in [622.0, 880.0] {
        let missing = celestina_app::controls::icon_labels(&window(&app, width)).unlabelled;
        assert!(missing.is_empty(), "unlabelled at {width}: {missing:?}");
    }
}
