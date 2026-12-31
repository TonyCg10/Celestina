//! What Berilo does with page bridge messages (threat model 6.1, 6.3): each
//! one is a hint, checked against real input, committed URLs and native
//! requests. Replies to the page never carry a secret or say whether the
//! vault holds anything.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use berilo_core::site;
use berilo_engine::{
    bridge::{BridgeMessage, FieldKind, FieldRect, FormKind, FrameRef, ViewerState},
    ViewId,
};
use url::Url;

/// A copy is published only this soon after real input (6.3).
pub const COPY_INPUT: Duration = Duration::from_secs(1);
/// A focused field counts only this soon after real input (7.5).
pub const FIELD_INPUT: Duration = Duration::from_secs(1);
/// `form-values` is taken only this soon after Berilo's `read-form` (7.6).
pub const FORM_VALUES_WINDOW: Duration = Duration::from_secs(2);
/// A dirty tab stays awake at most this long.
pub const DIRTY_FOR: Duration = Duration::from_secs(24 * 3600);

/// What the window does with a message.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    /// The key in the address bar lights (or goes dark) for the view.
    Key {
        view: ViewId,
        form: Option<FormKind>,
    },
    /// The page is dark by itself, or not (it only picks auto dark).
    Theme {
        view: ViewId,
        dark: bool,
    },
    /// Publish to the system selection (6.3).
    Copy {
        view: ViewId,
        text: String,
        html: String,
        png: Vec<u8>,
    },
    /// Ask notifications for the top frame's site (5.3), then answer the
    /// frame with `notify-answer`.
    AskNotify {
        view: ViewId,
        frame: String,
        site: String,
    },
    /// A page notification for the shell, after the rate cap.
    Notify {
        view: ViewId,
        site: String,
        title: String,
        body: String,
    },
    /// Login values Berilo asked for, from the frame it asked.
    FormValues {
        view: ViewId,
        frame: String,
        origin: String,
        user: String,
        password: String,
    },
    /// The page asks to read the clipboard; native checks follow (6.3).
    ClipboardRead {
        view: ViewId,
        frame: FrameRef,
        images: bool,
    },
    /// The page asks for a screen share; native checks follow (6.4).
    DisplayMedia {
        view: ViewId,
        frame: FrameRef,
    },
    DisplayStop {
        view: ViewId,
    },
    /// Berilo may show its own list under the field; nothing goes to the page.
    Field {
        kind: FieldKind,
        sure: bool,
        rect: FieldRect,
        frame: FrameRef,
    },
    FieldGone {
        frame: FrameRef,
    },
    Viewer {
        state: ViewerState,
        frame: FrameRef,
    },
}

#[derive(Debug, Default)]
struct ViewBridge {
    input_at: Option<Instant>,
    /// Real input to the document on show that opened no list yet; never a
    /// key that types.
    field_input: Option<Instant>,
    form: Option<FormKind>,
    dirty_since: Option<Instant>,
    scroll: f64,
    /// Frames Berilo sent `read-form`, and when.
    read_form: HashMap<String, Instant>,
}

#[derive(Debug, Default)]
pub struct Bridge {
    views: HashMap<ViewId, ViewBridge>,
}

impl Bridge {
    /// Real input reached the view: a press, a paste or a key that does not
    /// type.
    pub fn input(&mut self, view: ViewId, now: Instant) {
        self.typed(view, now);
        self.views.entry(view).or_default().field_input = Some(now);
    }

    /// A key that types reached the view. It opens no list: a code in one box
    /// a digit moves the focus at each of them.
    pub fn typed(&mut self, view: ViewId, now: Instant) {
        self.views.entry(view).or_default().input_at = Some(now);
    }

    /// When real input last reached the view.
    pub fn input_at(&self, view: ViewId) -> Option<Instant> {
        self.views.get(&view).and_then(|v| v.input_at)
    }

    /// The top frame committed a new document: the page's hints reset.
    pub fn committed(&mut self, view: ViewId) -> Outcome {
        let state = self.views.entry(view).or_default();
        let had = state.form.take().is_some();
        state.dirty_since = None;
        state.field_input = None;
        state.read_form.clear();
        if had {
            Outcome::Key { view, form: None }
        } else {
            Outcome::Nothing
        }
    }

    pub fn closed(&mut self, view: ViewId) {
        self.views.remove(&view);
    }

    /// Berilo sent `read-form` to `frame` (a native save request, 7.6).
    pub fn asked_form(&mut self, view: ViewId, frame: &str, now: Instant) {
        self.views
            .entry(view)
            .or_default()
            .read_form
            .insert(frame.to_owned(), now);
    }

    /// Whether the tab must not sleep now (unsaved input, at most a day).
    pub fn keeps_awake(&self, view: ViewId, now: Instant) -> bool {
        self.views
            .get(&view)
            .and_then(|v| v.dirty_since)
            .is_some_and(|since| now.saturating_duration_since(since) < DIRTY_FOR)
    }

    /// The views [`Self::keeps_awake`] holds for.
    pub fn unsent(&self, now: Instant) -> impl Iterator<Item = ViewId> + '_ {
        self.views
            .keys()
            .copied()
            .filter(move |view| self.keeps_awake(*view, now))
    }

    /// The scroll position the page last reported, for waking it.
    pub fn scroll(&self, view: ViewId) -> f64 {
        self.views.get(&view).map_or(0.0, |v| v.scroll)
    }

    pub fn message(
        &mut self,
        view: ViewId,
        frame: FrameRef,
        message: BridgeMessage,
        now: Instant,
    ) -> Outcome {
        let state = self.views.entry(view).or_default();
        match message {
            BridgeMessage::Form {
                kind: FormKind::Code,
                ..
            } => Outcome::Nothing,
            BridgeMessage::Form { kind, .. } => {
                if state.form == Some(kind) {
                    return Outcome::Nothing;
                }
                state.form = Some(kind);
                Outcome::Key {
                    view,
                    form: Some(kind),
                }
            }
            BridgeMessage::Dirty(dirty) => {
                state.dirty_since = if dirty {
                    state.dirty_since.or(Some(now))
                } else {
                    None
                };
                Outcome::Nothing
            }
            BridgeMessage::Scroll(y) => {
                if frame.main {
                    state.scroll = y;
                }
                Outcome::Nothing
            }
            BridgeMessage::Theme { dark } if frame.main => Outcome::Theme { view, dark },
            BridgeMessage::Theme { .. } => Outcome::Nothing,
            BridgeMessage::Copy { text, html, png } => {
                let fresh = state
                    .input_at
                    .is_some_and(|at| now.saturating_duration_since(at) <= COPY_INPUT);
                if !fresh {
                    return Outcome::Nothing;
                }
                // One copy per input: a page cannot overwrite it again.
                state.input_at = None;
                Outcome::Copy {
                    view,
                    text,
                    html,
                    png,
                }
            }
            BridgeMessage::NotifyAsk => match top_site(&frame) {
                Some(site) if frame.main => Outcome::AskNotify {
                    view,
                    frame: frame.id,
                    site,
                },
                _ => Outcome::Nothing,
            },
            BridgeMessage::Notify { title, body, .. } => match top_site(&frame) {
                Some(site) if frame.main => Outcome::Notify {
                    view,
                    site,
                    title,
                    body,
                },
                _ => Outcome::Nothing,
            },
            BridgeMessage::FormValues { user, password } => {
                let asked = state.read_form.remove(&frame.id);
                if !asked.is_some_and(|at| now.saturating_duration_since(at) <= FORM_VALUES_WINDOW)
                {
                    return Outcome::Nothing;
                }
                Outcome::FormValues {
                    view,
                    frame: frame.id,
                    origin: frame.url,
                    user,
                    password,
                }
            }
            BridgeMessage::DisplayMedia { .. } => Outcome::DisplayMedia { view, frame },
            BridgeMessage::ClipboardRead { images } => Outcome::ClipboardRead {
                view,
                frame,
                images,
            },
            BridgeMessage::DisplayStop => Outcome::DisplayStop { view },
            BridgeMessage::Field { kind, sure, rect } => {
                // One list per input: a page moving the focus opens no more.
                let fresh = state
                    .field_input
                    .take()
                    .is_some_and(|at| now.saturating_duration_since(at) <= FIELD_INPUT);
                if !fresh {
                    return Outcome::Nothing;
                }
                Outcome::Field {
                    kind,
                    sure,
                    rect,
                    frame,
                }
            }
            BridgeMessage::FieldGone => Outcome::FieldGone { frame },
            BridgeMessage::Viewer(state) => Outcome::Viewer { state, frame },
            // No package stores anything yet; the reply would be the
            // package's own value for this site only (6.2).
            BridgeMessage::PkgStorage { .. } => Outcome::Nothing,
        }
    }
}

fn top_site(frame: &FrameRef) -> Option<String> {
    Url::parse(&frame.url).ok().and_then(|u| site::site_of(&u))
}

/// Berilo's `config` for a frame: the cosmetic and package style sheet and
/// the notification permission it already holds. Nothing about the vault.
pub fn config(css: &str, procedural: &[String], notify: Option<bool>) -> String {
    let notify = match notify {
        Some(true) => "granted",
        Some(false) => "denied",
        None => "default",
    };
    serde_json::json!({ "css": css, "procedural": procedural, "notify": notify }).to_string()
}

/// The answer to `notify-ask`.
pub fn notify_answer(granted: bool) -> String {
    serde_json::json!(if granted { "granted" } else { "denied" }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: ViewId = ViewId(1);

    fn frame(url: &str, main: bool) -> FrameRef {
        FrameRef {
            id: if main { "m" } else { "f" }.to_owned(),
            url: url.to_owned(),
            main,
        }
    }

    #[test]
    fn bridge_never_returns_secrets() -> Result<(), Box<dyn std::error::Error>> {
        // The only replies Berilo builds for a page: config and the
        // notification answer. Neither depends on the vault.
        let cfg = config(".ad{display:none}", &[], Some(true));
        let parsed: serde_json::Value = serde_json::from_str(&cfg)?;
        let keys: Vec<&str> = parsed
            .as_object()
            .ok_or("value missing")?
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, vec!["css", "notify", "procedural"]);
        assert_eq!(notify_answer(false), "\"denied\"");
        // A login form lights the key and nothing goes back.
        let mut b = Bridge::default();
        let out = b.message(
            V,
            frame("https://a.example/", true),
            BridgeMessage::Form {
                kind: FormKind::Login,
                fields: 2,
            },
            Instant::now(),
        );
        assert_eq!(
            out,
            Outcome::Key {
                view: V,
                form: Some(FormKind::Login)
            }
        );
        // A field on real input is for Berilo alone, and a code field does
        // not even light the key.
        let now = Instant::now();
        b.input(V, now);
        let out = b.message(V, frame("https://a.example/", true), field(), now);
        assert!(matches!(out, Outcome::Field { .. }));
        let code = BridgeMessage::Form {
            kind: FormKind::Code,
            fields: 1,
        };
        let mut b = Bridge::default();
        assert_eq!(
            b.message(V, frame("https://a.example/", true), code, now),
            Outcome::Nothing
        );
        assert_eq!(b.committed(V), Outcome::Nothing, "no key was lit");
        Ok(())
    }

    fn field() -> BridgeMessage {
        let Some(rect) = FieldRect::clamped(0.1, 0.1, 0.2, 0.1) else {
            unreachable!("a sane rectangle");
        };
        BridgeMessage::Field {
            kind: FieldKind::Login,
            sure: true,
            rect,
        }
    }

    fn report(b: &mut Bridge, now: Instant) -> Outcome {
        b.message(V, frame("https://a.example/", true), field(), now)
    }

    #[test]
    fn a_field_without_input_opens_nothing() {
        let mut b = Bridge::default();
        let now = Instant::now();
        assert_eq!(report(&mut b, now), Outcome::Nothing);
        b.input(ViewId(2), now);
        assert_eq!(report(&mut b, now), Outcome::Nothing, "another view's");
        b.input(V, now);
        let late = now + FIELD_INPUT + Duration::from_millis(1);
        assert_eq!(report(&mut b, late), Outcome::Nothing);
        b.input(V, now);
        assert!(matches!(
            report(&mut b, now + FIELD_INPUT),
            Outcome::Field { .. }
        ));
    }

    #[test]
    fn input_before_the_commit_does_not_count() {
        let mut b = Bridge::default();
        let now = Instant::now();
        b.input(V, now);
        b.committed(V);
        assert_eq!(report(&mut b, now), Outcome::Nothing);
        b.input(V, now);
        assert!(matches!(report(&mut b, now), Outcome::Field { .. }));
    }

    #[test]
    fn one_input_opens_one_list() {
        let mut b = Bridge::default();
        let now = Instant::now();
        b.input(V, now);
        assert!(matches!(report(&mut b, now), Outcome::Field { .. }));
        for _ in 0..200 {
            assert_eq!(report(&mut b, now), Outcome::Nothing);
            let gone = b.message(
                V,
                frame("https://a.example/", true),
                BridgeMessage::FieldGone,
                now,
            );
            assert!(matches!(gone, Outcome::FieldGone { .. }));
        }
        b.input(V, now);
        assert!(matches!(report(&mut b, now), Outcome::Field { .. }));
    }

    #[test]
    fn a_key_that_types_opens_no_list() {
        let mut b = Bridge::default();
        let now = Instant::now();
        b.typed(V, now);
        assert_eq!(b.input_at(V), Some(now), "real input all the same");
        assert_eq!(report(&mut b, now), Outcome::Nothing);
        b.input(V, now);
        assert!(matches!(report(&mut b, now), Outcome::Field { .. }));
        b.typed(V, now);
        assert_eq!(report(&mut b, now), Outcome::Nothing);
    }

    #[test]
    fn a_field_gets_no_reply() {
        // The outcome names the frame and what it said; the guard turns it
        // into no message, whichever way it was taken.
        let mut b = Bridge::default();
        let now = Instant::now();
        let from = frame("https://a.example/", true);
        let BridgeMessage::Field { kind, sure, rect } = field() else {
            unreachable!("a field");
        };
        assert_eq!(report(&mut b, now), Outcome::Nothing);
        b.input(V, now);
        assert_eq!(
            report(&mut b, now),
            Outcome::Field {
                kind,
                sure,
                rect,
                frame: from
            }
        );
        // Neither changes what other messages are told.
        assert_eq!(b.input_at(V), Some(now));
    }

    #[test]
    fn form_values_refused_without_request() {
        let mut b = Bridge::default();
        let now = Instant::now();
        let values = || BridgeMessage::FormValues {
            user: "u".to_owned(),
            password: "p".to_owned(),
        };
        assert_eq!(
            b.message(V, frame("https://a.example/", true), values(), now),
            Outcome::Nothing
        );
        b.asked_form(V, "m", now);
        assert_eq!(
            b.message(V, frame("https://a.example/", false), values(), now),
            Outcome::Nothing,
            "another frame"
        );
        assert!(matches!(
            b.message(V, frame("https://a.example/", true), values(), now),
            Outcome::FormValues { .. }
        ));
        assert_eq!(
            b.message(V, frame("https://a.example/", true), values(), now),
            Outcome::Nothing,
            "once"
        );
        b.asked_form(V, "m", now);
        let late = now + FORM_VALUES_WINDOW + Duration::from_millis(1);
        assert_eq!(
            b.message(V, frame("https://a.example/", true), values(), late),
            Outcome::Nothing
        );
    }

    #[test]
    fn copy_without_input_is_dropped() {
        let mut b = Bridge::default();
        let now = Instant::now();
        let copy = || BridgeMessage::Copy {
            text: "t".to_owned(),
            html: String::new(),
            png: Vec::new(),
        };
        assert_eq!(
            b.message(V, frame("https://a.example/", true), copy(), now),
            Outcome::Nothing
        );
        b.input(V, now);
        assert!(matches!(
            b.message(V, frame("https://a.example/", true), copy(), now),
            Outcome::Copy { .. }
        ));
        assert_eq!(
            b.message(V, frame("https://a.example/", true), copy(), now),
            Outcome::Nothing,
            "one per input"
        );
        b.input(V, now);
        assert_eq!(
            b.message(
                V,
                frame("https://a.example/", true),
                copy(),
                now + Duration::from_secs(2)
            ),
            Outcome::Nothing
        );
    }

    #[test]
    fn notifications_only_from_the_top_frame() {
        let mut b = Bridge::default();
        let now = Instant::now();
        assert_eq!(
            b.message(
                V,
                frame("https://ads.example/", false),
                BridgeMessage::NotifyAsk,
                now
            ),
            Outcome::Nothing
        );
        assert_eq!(
            b.message(
                V,
                frame("https://a.example/x", true),
                BridgeMessage::NotifyAsk,
                now
            ),
            Outcome::AskNotify {
                view: V,
                frame: "m".to_owned(),
                site: "https://a.example".to_owned()
            }
        );
    }

    #[test]
    fn dirty_keeps_awake_until_navigation() {
        let mut b = Bridge::default();
        let now = Instant::now();
        b.message(
            V,
            frame("https://a.example/", true),
            BridgeMessage::Dirty(true),
            now,
        );
        assert!(b.keeps_awake(V, now));
        assert_eq!(b.unsent(now).collect::<Vec<_>>(), [V]);
        assert!(!b.keeps_awake(V, now + DIRTY_FOR));
        b.committed(V);
        assert!(!b.keeps_awake(V, now));
    }
}
