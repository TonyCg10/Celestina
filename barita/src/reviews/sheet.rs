//! AUR: the review sheet of one pending package (hosts, serious and mild findings, the typed name,
//! «Aprobar» and «Rechazar»), what it can say about the review's standing and how it is drawn.

use std::cell::{Cell, RefCell};

use calisto_client::{
    Area, AreaState, PendingKind, PendingReview, ReviewHost, ReviewWarning, WarningSeverity,
};
use celestina_app::{
    controls::{button, button_with_icon, icon_button, text_field, ButtonKind, Label},
    table::cut_to_width,
    FieldId, ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_tokens::generated::{control, icon, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    source::{self, Env},
    widgets::{
        card_height, chip, chip_width, column_width, hint, id_of, label, line, note_height,
        page_area, plate, style, Line, Scroller, Tone, LABEL_HEIGHT, TALL_ROW,
    },
};

/// The field where the person types the package name to approve a review with serious findings.
pub const TYPED: FieldId = FieldId(0x7005);
/// The header of the sheet: back button, title and the line under it.
const HEAD: f32 = 56.0;
/// How wide a glyph is as a share of its type size, to guess where a text ends.
const GLYPH_SHARE: f32 = 0.58;
/// The line height every text of the sheet is given, as a share of its size.
const LINE_SHARE: f32 = 1.45;

pub fn back_key() -> Key {
    Key::named("barita-review-back")
}
pub fn scroll_key() -> Key {
    Key::named("barita-review-scroll")
}
pub fn approve_key() -> Key {
    Key::named("barita-review-approve")
}
pub fn reject_key() -> Key {
    Key::named("barita-review-reject")
}
pub fn reload_key() -> Key {
    Key::named("barita-review-reload")
}
pub fn pkgbuild_key() -> Key {
    Key::named("barita-review-pkgbuild")
}
fn typed_key() -> Key {
    Key::named("barita-review-typed")
}

/// How the review in the sheet stands against what Calisto holds now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The review has not arrived yet.
    Loading,
    /// As the person read it: the actions are Calisto's to accept or refuse.
    Open(PendingReview),
    /// Edited since the person read it, or Calisto said so: nothing can be approved.
    Changed(PendingReview),
    /// No review waits for the package any more (resolved elsewhere, expired, or never there).
    Gone,
    /// Calisto cannot read its pending reviews now.
    Stopped(Option<PendingReview>),
}

impl Standing {
    /// The review the sheet draws, when it has one.
    pub fn review(&self) -> Option<&PendingReview> {
        match self {
            Standing::Open(review) | Standing::Changed(review) => Some(review),
            Standing::Stopped(review) => review.as_ref(),
            Standing::Loading | Standing::Gone => None,
        }
    }
}

/// Whether the person's input lets «Aprobar» through: a review with a serious finding wants its
/// package base typed exactly, one with only mild findings (or a payload review) wants nothing, and
/// one Calisto will not approve from a window is never approvable here.
pub fn approvable(review: &PendingReview, typed: &str) -> bool {
    !review.needs_terminal() && (!review.is_serious() || typed == review.pkgbase)
}

/// The sheet of one package: what the person opened and read.
#[derive(Debug)]
pub struct Sheet {
    pub pkgbase: String,
    /// The review as the person reads it. Its hash is the one an approval carries, so Calisto can
    /// tell the package was edited since. Set from the area on the first frame it is there.
    seen: RefCell<Option<PendingReview>>,
    pub typed: String,
    /// Calisto answered `changed` to what the person pressed.
    refused: Cell<bool>,
}

impl Sheet {
    pub fn new(pkgbase: String) -> Sheet {
        Sheet {
            pkgbase,
            seen: RefCell::new(None),
            typed: String::new(),
            refused: Cell::new(false),
        }
    }

    /// Calisto refused what the person pressed because the package changed.
    pub fn mark_changed(&self) {
        self.refused.set(true);
    }

    /// Reads the package again: the next frame takes what Calisto holds now.
    pub fn reload(&mut self) {
        *self.seen.borrow_mut() = None;
        self.refused.set(false);
        self.typed.clear();
    }

    /// The review against what the area holds now. The first look at a review pins it.
    pub fn standing(&self, env: &Env) -> Standing {
        let area = env.source.area(Area::AurPending);
        let seen = self.seen.borrow().clone();
        match area.state {
            AreaState::Ready => {
                let live = source::pending_reviews(&area)
                    .into_iter()
                    .find(|review| review.pkgbase == self.pkgbase)
                    .cloned();
                match (seen, live) {
                    (None, Some(live)) => {
                        *self.seen.borrow_mut() = Some(live.clone());
                        Standing::Open(live)
                    }
                    (Some(seen), Some(live)) => {
                        if seen.content_hash == live.content_hash && !self.refused.get() {
                            Standing::Open(seen)
                        } else {
                            Standing::Changed(seen)
                        }
                    }
                    (_, None) => Standing::Gone,
                }
            }
            AreaState::Starting => seen.map_or(Standing::Loading, |s| Standing::Stopped(Some(s))),
            AreaState::Unavailable if area.reason.is_none() && seen.is_none() => Standing::Loading,
            _ => Standing::Stopped(seen),
        }
    }
}

/// What the sheet may do right now, from the service and the call in flight.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub can_approve: bool,
    pub can_reject: bool,
    pub busy: bool,
    pub read_only: bool,
}

fn body_height(theme: &Theme) -> f32 {
    theme.type_scale.body * LINE_SHARE
}

/// What a text of `chars` characters takes at `size`, to put it at the right of a row.
fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * GLYPH_SHARE
}

/// The ink of a finding's severity.
fn tone_of(severity: &WarningSeverity) -> Tone {
    if *severity == WarningSeverity::Serious {
        Tone::Warn
    } else {
        Tone::Plain
    }
}

/// A text the package wrote, made safe to draw: no control character.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// `file:line`, or what there is of it.
fn place(warning: &ReviewWarning) -> String {
    match (&warning.file, warning.line) {
        (Some(file), Some(line)) => format!("{}:{line}", clean(file)),
        (Some(file), None) => clean(file),
        _ => String::new(),
    }
}

/// How tall one finding block is: its title, its reason and the text it found.
fn warn_height(theme: &Theme) -> f32 {
    2.0 * spacing::SM
        + theme.type_scale.row_title * LINE_SHARE
        + 2.0 * theme.type_scale.caption * LINE_SHARE
}

fn warn_block(warning: &ReviewWarning, at: u64, width: f32, theme: &Theme) -> View {
    let k = |n: u64| Key::indexed("barita-review-warn", at.wrapping_mul(16).wrapping_add(n));
    let tone = tone_of(&warning.severity);
    let ink = if tone == Tone::Warn {
        Role::Warning
    } else {
        Role::TextLo
    };
    let room = (width - 3.0 * spacing::MD - icon::MD).max(0.0);
    let title_style = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let small = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let code = style(
        theme.type_scale.caption,
        Weight::Regular,
        true,
        Role::TextHi,
    );
    let spot = place(warning);
    let spot_width = if spot.is_empty() {
        0.0
    } else {
        text_width(&spot, small.size) + spacing::MD
    };
    let mut head = view::row(k(1))
        .width(room)
        .gap(spacing::SM)
        .child(view::text(
            k(2),
            &cut_to_width(
                copy::reviews::rule_title(&warning.rule),
                title_style.size,
                (room - spot_width).max(0.0),
            ),
            title_style,
        ));
    head.style.align_items = AlignItems::CENTER;
    let mut spacer = view::row(k(3)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    head = head.child(spacer);
    if !spot.is_empty() {
        head = head.child(view::text(
            k(4),
            &cut_to_width(&spot, small.size, spot_width),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        ));
    }
    let text = view::col(k(5))
        .width(room)
        .clip()
        .child(head)
        .child(view::text(
            k(6),
            &cut_to_width(copy::reviews::rule_why(&warning.rule), small.size, room),
            small,
        ))
        .child(view::text(
            k(7),
            &cut_to_width(&clean(&warning.text), code.size, room),
            code,
        ));
    let mut node = view::row(k(0))
        .width(width)
        .height(warn_height(theme))
        .gap(spacing::MD)
        .clip()
        .child(
            view::icon(
                k(8),
                if tone == Tone::Warn {
                    "circle-alert"
                } else {
                    "info"
                },
                icon::MD,
            )
            .tint(ink),
        )
        .child(text);
    node.style.align_items = AlignItems::CENTER;
    node.style.padding.left = LengthPercentage::length(spacing::MD);
    node.style.padding.right = LengthPercentage::length(spacing::MD);
    node
}

/// A row of a card with a left word and a right one.
fn pair(
    id: u64,
    icon_name: &'static str,
    left: &str,
    right: &str,
    width: f32,
    theme: &Theme,
) -> View {
    let ink = style(
        theme.type_scale.caption,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let right_room = text_width(right, ink.size).min(width * 0.6);
    line(
        "barita-review-pair",
        Line {
            id,
            icon: icon_name,
            badge: None,
            tone: Tone::Plain,
            title: left.to_owned(),
            sub: None,
            trailing: vec![view::text(
                Key::indexed("barita-review-pair-value", id),
                &cut_to_width(&clean(right), ink.size, right_room),
                ink,
            )],
            trail: right_room,
            interactive: false,
            selected: false,
        },
        width,
        theme,
    )
}

fn host_row(host: &ReviewHost, at: u64, width: f32, theme: &Theme) -> View {
    let (word, role) = if host.new {
        (copy::reviews::HOST_NEW, Role::Warning)
    } else {
        (copy::reviews::HOST_KNOWN, Role::ControlFill)
    };
    let tag = chip(
        Key::indexed("barita-review-host-chip", at),
        Key::indexed("barita-review-host-chip-text", at),
        word,
        role,
        theme,
    );
    line(
        "barita-review-host",
        Line {
            id: at,
            icon: "globe",
            badge: None,
            tone: if host.new { Tone::Warn } else { Tone::Plain },
            title: cut_to_width(
                &clean(&host.name),
                theme.type_scale.row_title,
                (width - 4.0 * spacing::MD - icon::MD - chip_width(word, theme)).max(0.0),
            ),
            sub: None,
            trailing: vec![tag],
            trail: chip_width(word, theme),
            interactive: false,
            selected: false,
        },
        width,
        theme,
    )
}

/// A note in a card: the line of a banner, with its title, its text and an optional button.
fn banner(
    id: u64,
    icon_name: &'static str,
    title: &str,
    text: &str,
    action: Option<View>,
    width: f32,
    cx: &ViewCx<'_>,
) -> (View, f32) {
    let theme = cx.theme;
    let inner = width - 2.0 * spacing::CARD_INSET;
    let k = |n: u64| Key::indexed("barita-review-banner", id.wrapping_mul(8).wrapping_add(n));
    let head_style = style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi);
    let mut head = view::row(k(0))
        .gap(spacing::SM)
        .child(view::icon(k(1), icon_name, icon::MD).tint(Role::Warning));
    head.style.align_items = AlignItems::CENTER;
    head = head.child(view::text(
        k(2),
        &cut_to_width(title, head_style.size, inner - icon::MD - 2.0 * spacing::MD),
        head_style,
    ));
    head.style.padding.left = LengthPercentage::length(spacing::MD);
    let note = hint(k(3), "info", text, inner, theme);
    let mut height = 2.0 * spacing::CARD_INSET
        + body_height(theme)
        + spacing::SM
        + note_height(text, inner, theme);
    let mut rows = vec![head, note];
    if let Some(action) = action {
        let mut bar = view::row(k(4)).width(inner).child(action);
        bar.style.padding.left = LengthPercentage::length(spacing::LG);
        rows.push(bar);
        height += spacing::SM + size::CONTROL_HEIGHT;
    }
    let card = plate(k(5), rows, width, cx).gap(spacing::SM);
    (card, height)
}

/// The sheet, `Standing` and all, in the room beside the side list.
pub fn view(
    sheet: &Sheet,
    standing: &Standing,
    facts: &Facts,
    last_approved: Option<&str>,
    scroll: &Scroller,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let (full, height) = page_area(cx.size);
    let width = column_width(full);
    let inner = width - 2.0 * spacing::CARD_INSET;
    let review = standing.review();

    let mut blocks: Vec<(View, f32)> = Vec::new();
    match standing {
        Standing::Loading => blocks.push((
            hint(
                Key::named("barita-review-loading"),
                "loader-circle",
                copy::reviews::LOADING,
                width,
                theme,
            ),
            note_height(copy::reviews::LOADING, width, theme),
        )),
        Standing::Gone => blocks.push(banner(
            1,
            "circle-alert",
            copy::reviews::GONE_TITLE,
            copy::reviews::GONE_TEXT,
            None,
            width,
            cx,
        )),
        Standing::Changed(_) => {
            let reload = button_with_icon(
                reload_key(),
                "rotate-ccw",
                copy::reviews::RELOAD,
                ButtonKind::Normal,
                !facts.busy,
                cx,
            );
            blocks.push(banner(
                2,
                "circle-alert",
                copy::reviews::CHANGED_TITLE,
                copy::reviews::CHANGED_TEXT,
                Some(reload),
                width,
                cx,
            ));
        }
        Standing::Stopped(_) => blocks.push(banner(
            3,
            "circle-alert",
            copy::reviews::STOPPED_TITLE,
            copy::reviews::STOPPED_SHEET,
            None,
            width,
            cx,
        )),
        Standing::Open(_) => {}
    }
    if facts.read_only && review.is_some() {
        blocks.push((
            hint(
                Key::named("barita-review-read-only"),
                "info",
                copy::reviews::READ_ONLY,
                width,
                theme,
            ),
            note_height(copy::reviews::READ_ONLY, width, theme),
        ));
    }
    if let Some(review) = review {
        blocks.extend(details(review, last_approved, width, inner, cx));
    }
    let gaps = spacing::SM * blocks.len().saturating_sub(1) as f32;
    let total = blocks.iter().map(|(_, h)| h).sum::<f32>() + gaps;
    let content = view::col(Key::named("barita-review-content"))
        .width(width)
        .gap(spacing::SM)
        .children(blocks.into_iter().map(|(v, _)| v));

    let head = head(sheet, review, width, cx);
    let foot = match standing {
        Standing::Loading | Standing::Gone => None,
        _ => review.map(|review| footer(sheet, standing, review, facts, width, cx)),
    };
    let foot_height = foot.as_ref().map_or(0.0, |(_, h)| *h + spacing::SM);
    let viewport = (height - HEAD - spacing::SM - foot_height).max(0.0);
    let mut page = view::col(Key::named("barita-review-page"))
        .size(width, height)
        .gap(spacing::SM)
        .child(head)
        .child(scroll.view(scroll_key(), content, total, viewport));
    if let Some((foot, _)) = foot {
        page = page.child(foot);
    }
    page
}

/// The title row: the back button, the package and what is being reviewed.
fn head(sheet: &Sheet, review: Option<&PendingReview>, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let room = (width - control::ICON_BUTTON_SIZE - spacing::MD).max(0.0);
    let sub = review.map_or_else(String::new, |review| {
        let moment = match review.kind {
            PendingKind::Payload => copy::reviews::AFTER_BUILD,
            _ => copy::reviews::BEFORE_BUILD,
        };
        format!("{} · {moment}", clean(&review.version))
    });
    let title = copy::reviews::sheet_title(&sheet.pkgbase);
    let text = view::col(Key::named("barita-review-head-text"))
        .width(room)
        .clip()
        .child(view::text(
            Key::named("barita-review-head-title"),
            &cut_to_width(&title, theme.type_scale.body, room),
            style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
        ))
        .child(view::text(
            Key::named("barita-review-head-sub"),
            &cut_to_width(&sub, theme.type_scale.caption, room),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextLo,
            ),
        ));
    let mut row = view::row(Key::named("barita-review-head"))
        .width(width)
        .height(HEAD)
        .gap(spacing::MD)
        .child(icon_button(
            back_key(),
            "chevron-left",
            Label::new(copy::reviews::BACK),
            true,
            cx,
        ))
        .child(text);
    row.style.align_items = AlignItems::CENTER;
    row
}

/// The blocks of a review: the facts, the hosts, the findings and the line that opens the files.
fn details(
    review: &PendingReview,
    last_approved: Option<&str>,
    width: f32,
    inner: f32,
    cx: &ViewCx<'_>,
) -> Vec<(View, f32)> {
    let theme = cx.theme;
    let mut out: Vec<(View, f32)> = Vec::new();
    let mut facts = vec![
        pair(
            0,
            "package",
            copy::reviews::PACKAGE_BASE,
            &review.pkgbase,
            inner,
            theme,
        ),
        pair(
            1,
            "hash",
            copy::reviews::VERSION_TO_REVIEW,
            &review.version,
            inner,
            theme,
        ),
    ];
    if let Some(version) = last_approved {
        facts.push(pair(
            2,
            "check",
            copy::reviews::LAST_APPROVED,
            version,
            inner,
            theme,
        ));
    }
    if let Some(maintainer) = &review.maintainer {
        facts.push(pair(
            3,
            "info",
            copy::reviews::MAINTAINER,
            maintainer,
            inner,
            theme,
        ));
    }
    let moment = match review.kind {
        PendingKind::Payload => copy::reviews::AFTER_BUILD,
        _ => copy::reviews::BEFORE_BUILD,
    };
    facts.push(pair(
        4,
        "shield",
        copy::reviews::REVIEW_MOMENT,
        moment,
        inner,
        theme,
    ));
    let count = facts.len();
    out.push((
        plate(Key::named("barita-review-facts"), facts, width, cx),
        card_height(count, spacing::ROW_HEIGHT),
    ));

    // The hosts.
    out.push((
        label(
            Key::named("barita-review-hosts-label"),
            copy::reviews::HOSTS,
            cx,
        ),
        LABEL_HEIGHT,
    ));
    let mut rows: Vec<View> = review
        .hosts
        .iter()
        .enumerate()
        .map(|(at, host)| host_row(host, at as u64, inner, theme))
        .collect();
    if rows.is_empty() {
        rows.push(note_row(10, "globe", copy::reviews::NO_HOSTS, inner, theme));
    }
    if review.hosts_more > 0 {
        rows.push(note_row(
            11,
            "globe",
            &copy::reviews::hosts_more(review.hosts_more),
            inner,
            theme,
        ));
    }
    let count = rows.len();
    out.push((
        plate(Key::named("barita-review-hosts"), rows, width, cx),
        card_height(count, spacing::ROW_HEIGHT),
    ));

    // The findings, the serious ones first.
    for (title, serious, prefix) in [
        (copy::reviews::SERIOUS, true, "barita-review-serious"),
        (copy::reviews::MILD, false, "barita-review-mild"),
    ] {
        let found: Vec<&ReviewWarning> = review
            .warnings
            .iter()
            .filter(|w| (w.severity == WarningSeverity::Serious) == serious)
            .collect();
        if found.is_empty() {
            continue;
        }
        out.push((label(Key::named(prefix), title, cx), LABEL_HEIGHT));
        let one = warn_height(theme);
        let mut blocks: Vec<View> = found
            .iter()
            .enumerate()
            .map(|(at, w)| warn_block(w, id_of(prefix).wrapping_add(at as u64), inner, theme))
            .collect();
        let mut total = found.len() as f32 * one;
        if !serious && review.warnings_more > 0 {
            blocks.push(note_row(
                12,
                "info",
                &copy::reviews::warnings_more(review.warnings_more),
                inner,
                theme,
            ));
            total += spacing::ROW_HEIGHT;
        }
        out.push((
            plate(
                Key::indexed("barita-review-findings", id_of(prefix)),
                blocks,
                width,
                cx,
            ),
            total + 2.0 * spacing::CARD_INSET,
        ));
    }
    if review.warnings.is_empty() && review.warnings_more > 0 {
        out.push((
            hint(
                Key::named("barita-review-more-hint"),
                "info",
                &copy::reviews::warnings_more(review.warnings_more),
                width,
                theme,
            ),
            note_height(
                &copy::reviews::warnings_more(review.warnings_more),
                width,
                theme,
            ),
        ));
    }

    // What a payload review found after the build.
    if !review.payload_kinds.is_empty() {
        out.push((
            label(
                Key::named("barita-review-payload-label"),
                copy::reviews::PAYLOAD_HEAD,
                cx,
            ),
            LABEL_HEIGHT,
        ));
        let rows: Vec<View> = review
            .payload_kinds
            .iter()
            .enumerate()
            .map(|(at, kind)| {
                line(
                    "barita-review-payload",
                    Line {
                        id: at as u64,
                        icon: "circle-alert",
                        badge: None,
                        tone: Tone::Warn,
                        title: copy::reviews::payload(kind).to_owned(),
                        sub: Some(copy::reviews::PAYLOAD_SUB.to_owned()),
                        trailing: Vec::new(),
                        trail: 0.0,
                        interactive: false,
                        selected: false,
                    },
                    inner,
                    theme,
                )
            })
            .collect();
        let count = rows.len();
        out.push((
            plate(Key::named("barita-review-payload"), rows, width, cx),
            card_height(count, TALL_ROW),
        ));
    }

    // The files.
    let hash = copy::reviews::reviewed(&review.content_hash);
    let ink = style(
        theme.type_scale.caption,
        Weight::Regular,
        true,
        Role::TextFaint,
    );
    let open = button_with_icon(
        pkgbuild_key(),
        "file-text",
        copy::reviews::VIEW_PKGBUILD,
        ButtonKind::Normal,
        true,
        cx,
    );
    let mut spacer = view::row(Key::named("barita-review-files-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut files = view::row(Key::named("barita-review-files"))
        .width(width)
        .height(size::CONTROL_HEIGHT)
        .gap(spacing::MD)
        .child(open)
        .child(spacer)
        .child(view::text(
            Key::named("barita-review-hash"),
            &cut_to_width(&hash, ink.size, (width * 0.55).max(0.0)),
            ink,
        ));
    files.style.align_items = AlignItems::CENTER;
    files.style.padding.left = LengthPercentage::length(spacing::SM);
    files.style.padding.right = LengthPercentage::length(spacing::SM);
    out.push((files, size::CONTROL_HEIGHT));
    out
}

/// A plain line of a card that only says something.
fn note_row(id: u64, icon_name: &'static str, text: &str, width: f32, theme: &Theme) -> View {
    line(
        "barita-review-note",
        Line {
            id,
            icon: icon_name,
            badge: None,
            tone: Tone::Muted,
            title: text.to_owned(),
            sub: None,
            trailing: Vec::new(),
            trail: 0.0,
            interactive: false,
            selected: false,
        },
        width,
        theme,
    )
}

/// The foot of the sheet: what approving does, the typed name, and the two buttons.
fn footer(
    sheet: &Sheet,
    standing: &Standing,
    review: &PendingReview,
    facts: &Facts,
    width: f32,
    cx: &ViewCx<'_>,
) -> (View, f32) {
    let theme = cx.theme;
    let open = matches!(standing, Standing::Open(_));
    let say = if review.needs_terminal() {
        copy::reviews::terminal_only(&review.pkgbase)
    } else if review.is_serious() {
        copy::reviews::FOOT_SERIOUS.to_owned()
    } else if review.kind == PendingKind::Payload {
        copy::reviews::FOOT_PAYLOAD.to_owned()
    } else {
        copy::reviews::FOOT_MILD.to_owned()
    };
    let note = hint(
        Key::named("barita-review-foot-hint"),
        "info",
        &say,
        width,
        theme,
    );
    let mut row = view::row(Key::named("barita-review-foot"))
        .width(width)
        .height(size::CONTROL_HEIGHT)
        .gap(spacing::SM);
    row.style.align_items = AlignItems::CENTER;
    let typing = review.is_serious() && !review.needs_terminal();
    if typing {
        row = row.child(
            text_field(
                typed_key(),
                TYPED,
                &copy::reviews::type_to_approve(&review.pkgbase),
                None,
                open && !facts.busy,
                cx,
            )
            .height(control::FIELD_HEIGHT),
        );
    } else {
        let mut spacer = view::row(Key::named("barita-review-foot-spacer")).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        row = row.child(spacer);
    }
    let go = open && !facts.busy;
    row = row.child(button_with_icon(
        reject_key(),
        "x",
        copy::reviews::REJECT,
        ButtonKind::Normal,
        go && facts.can_reject,
        cx,
    ));
    row = row.child(button(
        approve_key(),
        copy::reviews::APPROVE,
        ButtonKind::Main,
        go && facts.can_approve && approvable(review, &sheet.typed),
        cx,
    ));
    let height = note_height(&say, width, theme) + spacing::SM + size::CONTROL_HEIGHT;
    let col = view::col(Key::named("barita-review-foot-col"))
        .width(width)
        .gap(spacing::SM)
        .child(note)
        .child(row);
    (col, height)
}
