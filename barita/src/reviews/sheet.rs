//! AUR: the review sheet of one pending package (hosts, serious and mild findings, the typed name,
//! «Aprobar» and «Rechazar»), what it can say about the review's standing and how it is drawn.

use std::cell::{Cell, RefCell};

use calisto_client::{
    Area, AreaState, PendingKind, PendingReview, ReviewHost, ReviewWarning, WarningSeverity,
};
use celestina_app::{
    controls::{button, button_with_icon, icon_button, text_field, ButtonKind, Label},
    FieldId, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Justify, Key, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    source::{self, Env},
    widgets::{
        column_width, id_of, label, line, note, page_area, plate, style, tag, Line, Measured,
        Scroller, Tone,
    },
};

/// The field where the person types the package name to approve a review with serious findings.
pub const TYPED: FieldId = FieldId(0x7005);
/// The header of the sheet: back button, title and the line under it.
const HEAD: f32 = 56.0;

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

fn warn_block(warning: &ReviewWarning, at: u64, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let k = |n: u64| Key::indexed("barita-review-warn", at.wrapping_mul(16).wrapping_add(n));
    let tone = tone_of(&warning.severity);
    let ink = if tone == Tone::Warn {
        Role::Warning
    } else {
        Role::TextLo
    };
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
    let mut head = view::row(k(1)).gap(theme.spacing.sm).child(
        view::text(k(2), copy::reviews::rule_title(&warning.rule), title_style)
            .elide()
            .grow()
            .min_width(0.0),
    );
    head.style.align_items = AlignItems::CENTER;
    if !spot.is_empty() {
        head = head.child(
            view::text(
                k(4),
                &spot,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextLo,
                ),
            )
            .shrink(0.0),
        );
    }
    let text = view::col(k(5))
        .grow()
        .min_width(0.0)
        .clip()
        .child(head)
        .child(view::text(k(6), copy::reviews::rule_why(&warning.rule), small).elide())
        .child(view::text(k(7), &clean(&warning.text), code).elide());
    let mut node = view::row(k(0))
        .width(width)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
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
    node
}

/// A row of a card with a left word and a right one.
fn pair(
    id: u64,
    icon_name: &'static str,
    left: &str,
    right: &str,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let ink = style(
        cx.theme.type_scale.caption,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let value = view::text(
        Key::indexed("barita-review-pair-value", id),
        &clean(right),
        ink,
    )
    .elide_middle()
    .max_width(width * 0.6);
    line(
        "barita-review-pair",
        Line {
            id,
            icon: icon_name,
            badge: None,
            tone: Tone::Plain,
            title: left.to_owned(),
            sub: None,
            trailing: vec![value],
            interactive: false,
            selected: false,
        },
        cx,
    )
    .width(width)
}

fn host_row(host: &ReviewHost, at: u64, width: f32, cx: &ViewCx<'_>) -> View {
    let (word, role) = if host.new {
        (copy::reviews::HOST_NEW, Role::Warning)
    } else {
        (copy::reviews::HOST_KNOWN, Role::ControlFill)
    };
    let chip = tag(Key::indexed("barita-review-host-chip", at), word, role, cx);
    line(
        "barita-review-host",
        Line {
            id: at,
            icon: "globe",
            badge: None,
            tone: if host.new { Tone::Warn } else { Tone::Plain },
            title: clean(&host.name),
            sub: None,
            trailing: vec![chip],
            interactive: false,
            selected: false,
        },
        cx,
    )
    .width(width)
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
) -> View {
    let theme = cx.theme;
    let inner = width - 2.0 * theme.metrics.plate_padding;
    let k = |n: u64| Key::indexed("barita-review-banner", id.wrapping_mul(8).wrapping_add(n));
    let head_style = style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi);
    let mut head = view::row(k(0))
        .gap(cx.theme.spacing.sm)
        .child(view::icon(k(1), icon_name, icon::MD).tint(Role::Warning));
    head.style.align_items = AlignItems::CENTER;
    head = head.child(
        view::text(k(2), title, head_style)
            .elide()
            .grow()
            .min_width(0.0),
    );
    head.style.padding.left = LengthPercentage::length(cx.theme.spacing.md);
    let body = note(k(3), "info", text, cx).width(inner);
    let mut rows = vec![head, body];
    if let Some(action) = action {
        let mut bar = view::row(k(4)).width(inner).child(action);
        bar.style.padding.left = LengthPercentage::length(theme.spacing.lg);
        rows.push(bar);
    }
    plate(k(5), rows, width, cx).gap(theme.spacing.sm)
}

/// The foot of the sheet, measured to leave the facts the rest.
pub fn foot_key() -> Key {
    Key::named("barita-review-foot-col")
}

/// The sheet, `Standing` and all, in the room beside the side list.
pub fn view(
    sheet: &Sheet,
    standing: &Standing,
    facts: &Facts,
    last_approved: Option<&str>,
    scroll: &Scroller,
    measured: &Measured,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let (full, height) = page_area(cx);
    let width = column_width(full);
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let review = standing.review();

    let mut blocks: Vec<View> = Vec::new();
    match standing {
        Standing::Loading => blocks.push(
            note(
                Key::named("barita-review-loading"),
                "loader-circle",
                copy::reviews::LOADING,
                cx,
            )
            .width(width),
        ),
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
        blocks.push(
            note(
                Key::named("barita-review-read-only"),
                "info",
                copy::reviews::READ_ONLY,
                cx,
            )
            .width(width),
        );
    }
    if let Some(review) = review {
        blocks.extend(details(review, last_approved, width, inner, cx));
    }
    let content = view::col(Key::named("barita-review-content"))
        .width(width)
        .gap(cx.theme.spacing.sm)
        .children(blocks);

    let head = head(sheet, review, width, cx);
    let foot = match standing {
        Standing::Loading | Standing::Gone => None,
        _ => review.map(|review| footer(sheet, standing, review, facts, width, cx)),
    };
    // Before a layout measured it: a note of two lines and the row of buttons.
    let foot_height = foot.as_ref().map_or(0.0, |_| {
        measured.or(2.0 * theme.metrics.large_row) + theme.spacing.sm
    });
    let viewport = (height - HEAD - cx.theme.spacing.sm - foot_height).max(0.0);
    let mut page = view::col(Key::named("barita-review-page"))
        .size(width, height)
        .gap(cx.theme.spacing.sm)
        .child(head)
        .child(scroll.view(scroll_key(), content, viewport));
    if let Some(foot) = foot {
        page = page.child(foot);
    }
    page
}

/// The title row: the back button, the package and what is being reviewed.
fn head(sheet: &Sheet, review: Option<&PendingReview>, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let sub = review.map_or_else(String::new, |review| {
        let moment = match review.kind {
            PendingKind::Payload => copy::reviews::AFTER_BUILD,
            _ => copy::reviews::BEFORE_BUILD,
        };
        format!("{} · {moment}", clean(&review.version))
    });
    let title = copy::reviews::sheet_title(&sheet.pkgbase);
    let text = view::col(Key::named("barita-review-head-text"))
        .grow()
        .min_width(0.0)
        .clip()
        .child(
            view::text(
                Key::named("barita-review-head-title"),
                &title,
                style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
            )
            .elide(),
        )
        .child(
            view::text(
                Key::named("barita-review-head-sub"),
                &sub,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextLo,
                ),
            )
            .elide(),
        );
    let mut row = view::row(Key::named("barita-review-head"))
        .width(width)
        .height(HEAD)
        .gap(cx.theme.spacing.md)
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
) -> Vec<View> {
    let theme = cx.theme;
    let mut out: Vec<View> = Vec::new();
    let mut facts = vec![
        pair(
            0,
            "package",
            copy::reviews::PACKAGE_BASE,
            &review.pkgbase,
            inner,
            cx,
        ),
        pair(
            1,
            "hash",
            copy::reviews::VERSION_TO_REVIEW,
            &review.version,
            inner,
            cx,
        ),
    ];
    if let Some(version) = last_approved {
        facts.push(pair(
            2,
            "check",
            copy::reviews::LAST_APPROVED,
            version,
            inner,
            cx,
        ));
    }
    if let Some(maintainer) = &review.maintainer {
        facts.push(pair(
            3,
            "info",
            copy::reviews::MAINTAINER,
            maintainer,
            inner,
            cx,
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
        cx,
    ));
    out.push(plate(Key::named("barita-review-facts"), facts, width, cx));

    // The hosts.
    out.push(label(
        Key::named("barita-review-hosts-label"),
        copy::reviews::HOSTS,
        cx,
    ));
    let mut rows: Vec<View> = review
        .hosts
        .iter()
        .enumerate()
        .map(|(at, host)| host_row(host, at as u64, inner, cx))
        .collect();
    if rows.is_empty() {
        rows.push(note_row(10, "globe", copy::reviews::NO_HOSTS, inner, cx));
    }
    if review.hosts_more > 0 {
        rows.push(note_row(
            11,
            "globe",
            &copy::reviews::hosts_more(review.hosts_more),
            inner,
            cx,
        ));
    }
    out.push(plate(Key::named("barita-review-hosts"), rows, width, cx));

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
        out.push(label(Key::named(prefix), title, cx));
        let mut blocks: Vec<View> = found
            .iter()
            .enumerate()
            .map(|(at, w)| warn_block(w, id_of(prefix).wrapping_add(at as u64), inner, cx))
            .collect();
        if !serious && review.warnings_more > 0 {
            blocks.push(note_row(
                12,
                "info",
                &copy::reviews::warnings_more(review.warnings_more),
                inner,
                cx,
            ));
        }
        out.push(plate(
            Key::indexed("barita-review-findings", id_of(prefix)),
            blocks,
            width,
            cx,
        ));
    }
    if review.warnings.is_empty() && review.warnings_more > 0 {
        out.push(
            note(
                Key::named("barita-review-more-hint"),
                "info",
                &copy::reviews::warnings_more(review.warnings_more),
                cx,
            )
            .width(width),
        );
    }

    // What a payload review found after the build.
    if !review.payload_kinds.is_empty() {
        out.push(label(
            Key::named("barita-review-payload-label"),
            copy::reviews::PAYLOAD_HEAD,
            cx,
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
                        interactive: false,
                        selected: false,
                    },
                    cx,
                )
                .width(inner)
            })
            .collect();
        out.push(plate(Key::named("barita-review-payload"), rows, width, cx));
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
    let mut files = view::row(Key::named("barita-review-files"))
        .width(width)
        .gap(theme.spacing.md)
        .justify(Justify::Between)
        .padding_xy(theme.spacing.sm, 0.0)
        .child(open.shrink(0.0))
        .child(
            view::text(Key::named("barita-review-hash"), &hash, ink)
                .elide_middle()
                .min_width(0.0),
        );
    files.style.align_items = AlignItems::CENTER;
    out.push(files);
    out
}

/// A plain line of a card that only says something.
fn note_row(id: u64, icon_name: &'static str, text: &str, width: f32, cx: &ViewCx<'_>) -> View {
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
            interactive: false,
            selected: false,
        },
        cx,
    )
    .width(width)
}

/// The foot of the sheet: what approving does, the typed name, and the two buttons.
fn footer(
    sheet: &Sheet,
    standing: &Standing,
    review: &PendingReview,
    facts: &Facts,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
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
    let foot_note = note(Key::named("barita-review-foot-hint"), "info", &say, cx).width(width);
    let mut row = view::row(Key::named("barita-review-foot"))
        .width(width)
        .gap(theme.spacing.sm);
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
            .height(cx.theme.metrics.field)
            // The buttons stay whole; a narrow window shortens the field.
            .shrink(1.0)
            .min_width(theme.metrics.large_row),
        );
    } else {
        let mut spacer = view::row(Key::named("barita-review-foot-spacer")).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        row = row.child(spacer);
    }
    let go = open && !facts.busy;
    row = row.child(
        button_with_icon(
            reject_key(),
            "x",
            copy::reviews::REJECT,
            ButtonKind::Normal,
            go && facts.can_reject,
            cx,
        )
        .shrink(0.0),
    );
    row = row.child(
        button(
            approve_key(),
            copy::reviews::APPROVE,
            ButtonKind::Main,
            go && facts.can_approve && approvable(review, &sheet.typed),
            cx,
        )
        .shrink(0.0),
    );
    view::col(foot_key())
        .width(width)
        .gap(theme.spacing.sm)
        .child(foot_note)
        .child(row)
}
