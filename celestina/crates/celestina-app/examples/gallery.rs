//! The gallery of `celestina-app`: one window, a scroll area and one labelled
//! section per control of the suite's app base. The sections are empty until
//! the unit that builds a control puts it in. It is a development tool, not a
//! product: its strings are English and nothing in it is translated.
//!
//! ```text
//! gallery [--exit-after SECONDS] [--page NAME]
//! ```
//!
//! `--exit-after SECONDS` closes the window after that long (the smoke phase
//! `appwindow` uses it); `--page NAME` opens the window scrolled to the
//! section NAME (a section that fits in the first view moves nothing).
#![forbid(unsafe_code)]

use std::{process::ExitCode, time::Duration};

use celestina_app::{
    run, scroll_area, App, AppCx, Key, ScrollState, TickCx, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{size::WINDOW_MARGIN, spacing};
use celestina_ui::view;

/// The application id the compositor matches window rules and the smoke
/// phase's check with.
const APP_ID: &str = "org.celestina.Gallery";

/// The logical size the window opens at until the compositor configures
/// another: the size `celestina-wayland`'s `window` example opens at. No token
/// names a window size.
const OPEN_SIZE: (u32, u32) = (880, 640);

/// The sections: the name `--page` takes and the label shown, one per control
/// of the identity direction's section 5.5.
const SECTIONS: [(&str, &str); 12] = [
    ("button", "Capsule button"),
    ("icon-button", "Icon button"),
    ("icon-toggle", "Icon toggle"),
    ("check-capsule", "Check capsule"),
    ("slider", "Slider"),
    ("field", "Field"),
    ("select", "Select"),
    ("segmented", "Segmented control"),
    ("section-label", "Section label"),
    ("card", "Card"),
    ("row", "Row"),
    ("spinner", "Spinner"),
];

fn scroll_key() -> Key {
    Key::named("gallery-scroll")
}

fn content_key() -> Key {
    Key::named("gallery-content")
}

fn section_key(index: usize) -> Key {
    Key::indexed("gallery-section", index as u64)
}

struct Gallery {
    scroll: ScrollState,
    /// The section `--page` named, until the first layout lets the window
    /// scroll to it.
    page: Option<usize>,
}

impl App for Gallery {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let label = TextStyle {
            size: cx.theme.type_scale.row_title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let sections = SECTIONS.iter().enumerate().map(|(index, (_, text))| {
            view::col(section_key(index)).child(view::text(
                Key::indexed("gallery-label", index as u64),
                text,
                label,
            ))
        });
        let content = view::col(content_key())
            .padding(WINDOW_MARGIN)
            .gap(spacing::XXXL)
            .children(sections);
        view::col(Key::named("gallery-root"))
            .size(cx.size.0, cx.size.1)
            .child(scroll_area(scroll_key(), &self.scroll, cx.size.1, content))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::Scroll(_, _, dy) = ev {
            if self.scroll.wheel(dy) {
                cx.redraw();
            }
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
        let Some(index) = self.page else {
            return;
        };
        // The extent is unknown before the first layout: wait until the area,
        // the content and the section all have a rectangle, then ask once.
        let (Some(area), Some(content), Some(section)) = (
            cx.rect_of(scroll_key()),
            cx.rect_of(content_key()),
            cx.rect_of(section_key(index)),
        ) else {
            return;
        };
        self.page = None;
        let top = section.y - content.y;
        // A span as tall as the viewport brings the section's top to the
        // viewport's top; the state stops at the end of the content.
        self.scroll.scroll_to_show(top, top + section.h.max(area.h));
        cx.redraw();
    }
}

/// What the command line asked for.
struct Args {
    exit_after: Option<Duration>,
    page: Option<usize>,
}

fn usage() -> String {
    let names: Vec<&str> = SECTIONS.iter().map(|(name, _)| *name).collect();
    format!(
        "usage: gallery [--exit-after SECONDS] [--page NAME]\n  NAME is one of: {}",
        names.join(", ")
    )
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        exit_after: None,
        page: None,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--exit-after" => {
                let value = args
                    .next()
                    .ok_or("--exit-after wants a number of seconds")?;
                let seconds: u64 = value.parse().map_err(|_| {
                    format!("--exit-after '{value}' is not a whole number of seconds")
                })?;
                parsed.exit_after = Some(Duration::from_secs(seconds));
            }
            "--page" => {
                let name = args.next().ok_or("--page wants a section name")?;
                let index = SECTIONS
                    .iter()
                    .position(|(section, _)| *section == name)
                    .ok_or_else(|| format!("--page '{name}' is not a section"))?;
                parsed.page = Some(index);
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(parsed)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!("gallery: {problem}\n{}", usage());
            return ExitCode::from(2);
        }
    };
    let options = WindowOptions {
        app_id: APP_ID,
        title: "Celestina gallery".to_owned(),
        size: OPEN_SIZE,
        min_size: None,
        shortcuts: Vec::new(),
        exit_after: args.exit_after,
    };
    let gallery = Gallery {
        scroll: ScrollState::new(),
        page: args.page,
    };
    match run(gallery, options, |_| {}) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gallery: {error}");
            ExitCode::FAILURE
        }
    }
}
