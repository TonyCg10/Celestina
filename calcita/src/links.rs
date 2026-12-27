//! Links on the pages: hover (pointer cursor, wash, page tip), a click that
//! scrolls to an internal target or asks before an external one opens, and
//! the opener that runs `xdg-open` off the loop thread.

use std::{collections::HashMap, io, process::Command, thread};

use calcita_core::annot::{Point, Rect};
use calcita_render::{Link, LinkTarget};
use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::{
    canvas, copy,
    doc::{DocEffect, DocState},
};

/// The only schemes ever offered to `xdg-open`.
const WEB_SCHEMES: [&str; 3] = ["http", "https", "mailto"];
/// The host shown in the question is cut to this many characters.
const MAX_HOST: usize = 80;

/// The links of the pages read so far, the hovered one and the external URL
/// waiting for an answer.
#[derive(Clone, Debug, Default)]
pub struct Links {
    by_page: HashMap<usize, Vec<Link>>,
    /// (page, index) under the pointer.
    pub hover: Option<(usize, usize)>,
    /// The external URL the capsule asks about.
    pub asking: Option<String>,
}

impl Links {
    pub fn set(&mut self, page: usize, links: Vec<Link>) {
        self.by_page.insert(page, links);
    }

    /// Whether `page`'s links were read.
    pub fn known(&self, page: usize) -> bool {
        self.by_page.contains_key(&page)
    }

    pub fn of(&self, page: usize) -> &[Link] {
        self.by_page.get(&page).map_or(&[], Vec::as_slice)
    }

    pub fn get(&self, (page, index): (usize, usize)) -> Option<&Link> {
        self.of(page).get(index)
    }
}

/// Opens a URL the person agreed to; tests put their own in its place.
pub trait Opener {
    /// # Errors
    ///
    /// The opener could not be started.
    fn open(&self, url: &str) -> io::Result<()>;
}

/// `xdg-open` on a thread of its own, which waits for it so it is reaped.
#[derive(Clone, Copy, Debug, Default)]
pub struct XdgOpen;

impl Opener for XdgOpen {
    fn open(&self, url: &str) -> io::Result<()> {
        if !is_web(url) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not an http, https or mailto URL",
            ));
        }
        let url = url.to_owned();
        thread::Builder::new()
            .name("calcita-open".to_owned())
            .spawn(move || {
                // Nobody is left to tell if the opener fails.
                let _ = Command::new("xdg-open").arg(url).status();
            })
            .map(|_| ())
    }
}

/// An http, https or mailto URL, the scheme in any case.
pub fn is_web(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        WEB_SCHEMES
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    })
}

/// What the question names: the host of a web URL, the address of a mailto.
pub fn host(url: &str) -> String {
    let rest = url.split_once(':').map_or(url, |(_, rest)| rest);
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let host = if url
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("mailto:"))
    {
        authority
    } else {
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host)
    };
    host.chars().take(MAX_HOST).collect()
}

fn contains(rect: &Rect, p: Point) -> bool {
    rect.x0 <= p.x && p.x <= rect.x1 && rect.y0 <= p.y && p.y <= rect.y1
}

/// The link under view px `pos`: (page, index).
pub fn link_at(doc: &DocState, pos: (f32, f32)) -> Option<(usize, usize)> {
    let (page, at) = doc.page_point(pos)?;
    let index = doc
        .links
        .of(page)
        .iter()
        .position(|link| offered(link) && contains(&link.rect, at))?;
    Some((page, index))
}

/// Whether a click on `link` does anything: internal ones always, external
/// ones only on a web scheme.
pub fn offered(link: &Link) -> bool {
    match &link.target {
        LinkTarget::Page { .. } => true,
        LinkTarget::External(url) => is_web(url),
    }
}

/// The pointer moved to `pos`; whether the hovered link changed.
pub fn hover(doc: &mut DocState, pos: (f32, f32)) -> bool {
    let over = if doc.press().is_some() {
        None
    } else {
        link_at(doc, pos)
    };
    let changed = over != doc.links.hover;
    doc.links.hover = over;
    changed
}

pub fn unhover(doc: &mut DocState) -> bool {
    doc.links.hover.take().is_some()
}

/// A click on `link`: an internal one scrolls there, an external one asks.
pub fn follow(doc: &mut DocState, link: (usize, usize)) -> bool {
    let Some(target) = doc.links.get(link).map(|l| l.target.clone()) else {
        return false;
    };
    match target {
        LinkTarget::Page { page, at } => {
            doc.go_to_point(page, at);
            true
        }
        LinkTarget::External(url) if is_web(&url) => {
            doc.links.asking = Some(url);
            doc.effect(DocEffect::Focus(open_key()));
            true
        }
        LinkTarget::External(_) => false,
    }
}

/// The capsule's "Abrir": the URL goes to the opener.
pub fn confirm(doc: &mut DocState) -> bool {
    let Some(url) = doc.links.asking.take() else {
        return false;
    };
    if is_web(&url) {
        doc.effect(DocEffect::OpenExternal(url));
    }
    doc.effect(DocEffect::Focus(crate::canvas::canvas_key()));
    true
}

/// "Cancelar" or Escape.
pub fn dismiss(doc: &mut DocState) -> bool {
    if doc.links.asking.take().is_none() {
        return false;
    }
    doc.effect(DocEffect::Focus(crate::canvas::canvas_key()));
    true
}

pub fn capsule_key() -> Key {
    Key::named("calcita-link-question")
}

pub fn cancel_key() -> Key {
    Key::named("calcita-link-cancel")
}

pub fn open_key() -> Key {
    Key::named("calcita-link-open")
}

pub fn hover_key() -> Key {
    Key::named("calcita-link-hover")
}

pub fn tip_key() -> Key {
    Key::named("calcita-link-tip")
}

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The question at the bottom centre: "Abrir enlace externo", the host,
/// "Cancelar" and "Abrir". `stage` is the size of the area under the bar.
pub fn question_view(doc: &DocState, stage: (f32, f32), cx: &ViewCx<'_>) -> Option<View> {
    let url = doc.links.asking.as_deref()?;
    let (gaps, body) = (cx.theme.spacing, cx.theme.type_scale.body);
    let mut capsule = canvas::opaque(view::row(capsule_key()))
        .radius(radius::PILL)
        .padding_xy(gaps.lg, gaps.sm)
        .gap(gaps.md)
        .child(
            view::text(
                Key::named("calcita-link-title"),
                copy::OPEN_LINK_TITLE,
                style(body, Weight::Semibold, Role::TextHi),
            )
            .elide()
            .min_width(0.0),
        )
        .child(
            view::text(
                Key::named("calcita-link-host"),
                &host(url),
                style(body, Weight::Regular, Role::TextLo),
            )
            .elide_middle()
            .min_width(0.0),
        )
        .child(button(
            cancel_key(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            open_key(),
            copy::OPEN_LINK,
            ButtonKind::Main,
            true,
            cx,
        ));
    capsule.style.align_items = AlignItems::CENTER;
    // Never wider than the pages: the words are cut, the buttons stay.
    capsule.style.max_size.width = taffy::LengthPercentageAuto::percent(1.0);
    let bottom = (stage.1 - CAPSULE_HEIGHT - gaps.lg).max(0.0);
    let mut lane = view::row(Key::named("calcita-link-lane"))
        .width(stage.0)
        .child(capsule)
        .absolute(0.0, bottom);
    lane.style.justify_content = JustifyContent::CENTER;
    Some(lane)
}

/// The question capsule's height, for its place. Token candidate.
const CAPSULE_HEIGHT: f32 = 48.0;

/// Over the hovered link: the wash, and for an internal one the page tip
/// under it.
pub fn hover_views(doc: &DocState, tip_size: f32) -> Vec<View> {
    let Some((page, index)) = doc.links.hover else {
        return Vec::new();
    };
    let Some(link) = doc.links.get((page, index)) else {
        return Vec::new();
    };
    let Some((x, y, w, h)) = doc.to_view_rect(page, &link.rect) else {
        return Vec::new();
    };
    let metrics = doc.metrics.get();
    let mut out = vec![view::col(hover_key())
        .fill(Role::AccentSoft)
        .radius(metrics.radius.xs)
        .absolute(x, y)
        .size(w, h)];
    if let LinkTarget::Page { page: to, .. } = link.target {
        out.push(
            canvas::opaque(view::row(tip_key()))
                .radius(metrics.radius.sm)
                .padding_xy(metrics.spacing.sm, metrics.spacing.xs)
                .child(view::text(
                    Key::named("calcita-link-tip-text"),
                    &copy::link_tip(to + 1),
                    style(tip_size, Weight::Regular, Role::TextHi),
                ))
                .absolute(x, y + h + metrics.spacing.xs),
        );
    }
    out
}
