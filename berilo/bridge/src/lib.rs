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
    bridge::{
        BridgeMessage, FieldKind, FieldRect, FloatState, FormKind, FrameRef, Typed, VideoMessage,
        ViewerAct, ViewerSource, ViewerState, ZoomFind, ZoomKind, MAX_CREDENTIAL,
    },
    ViewId,
};
use url::Url;

/// A copy is published only this soon after real input (6.3).
pub const COPY_INPUT: Duration = Duration::from_secs(1);
/// A focused field counts only this soon after real input (7.5).
pub const FIELD_INPUT: Duration = Duration::from_secs(1);
/// A press on the viewer's buttons counts only this soon after real input
/// (6.5).
pub const ACT_INPUT: Duration = Duration::from_secs(1);
/// A video key's capsule counts only this soon after real input (6.1).
pub const VIDEO_INPUT: Duration = Duration::from_secs(1);
/// A new account counts only this soon after real input (6.1).
pub const SIGNUP_INPUT: Duration = Duration::from_secs(2);
/// A frame reports one new account in this time.
pub const SIGNUP_EVERY: Duration = Duration::from_secs(1);
/// The image zoom searches only this soon after the pointer moved over the
/// view (6.1).
pub const SEARCH_MOTION: Duration = Duration::from_secs(2);
/// A view searches once in this time, however much the pointer moves: a bit
/// under the 300 ms the zoom itself waits over an image.
pub const SEARCH_EVERY: Duration = Duration::from_millis(250);
/// Frames whose report is remembered, per view: past it, the oldest goes.
const MAX_SIGNUPS: usize = 16;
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
    /// The person sent a form that makes an account at `origin`; nothing goes
    /// to the page. `user` may be empty.
    Signup {
        view: ViewId,
        frame: String,
        origin: String,
        user: Typed,
        password: Typed,
    },
    /// The form of that frame's last [`Self::Signup`] is gone: its field or
    /// its whole document. Once for each.
    SignupGone {
        view: ViewId,
        frame: String,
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
    ViewerSource {
        source: ViewerSource,
        frame: FrameRef,
    },
    /// A button of the viewer, just after real input.
    ViewerAct {
        act: ViewerAct,
        frame: FrameRef,
    },
    /// The video keys ask the person's keys, or did something after real
    /// input.
    Video {
        message: VideoMessage,
        frame: FrameRef,
    },
    /// What the floating window's video does; of the top document alone.
    FloatState(FloatState),
    /// The top document lists its images.
    GalleryList {
        frame: FrameRef,
        list: String,
    },
    /// The image zoom looks for a sharper picture, after real motion.
    ZoomFind {
        frame: FrameRef,
        search: Box<ZoomFind>,
    },
    /// The frame's last search ended with a picture of this kind.
    ZoomUsed {
        frame: FrameRef,
        kind: ZoomKind,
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
    /// The top document's site; `None` before a commit or without one.
    top: Option<String>,
    /// Real input to the document on show, for a new account.
    signup_input: Option<Instant>,
    signups: HashMap<String, Reported>,
    /// Real pointer motion over the document on show that no search used yet.
    motion: Option<Instant>,
    searched_at: Option<Instant>,
    /// The frame and token of the last search, until its picture is used or
    /// its document goes.
    search: Option<(String, u32)>,
}

/// A frame's last new account; never what it carried.
#[derive(Debug)]
struct Reported {
    at: Instant,
    /// Its form is still there, as far as Berilo knows.
    waits: bool,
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
        let state = self.views.entry(view).or_default();
        state.input_at = Some(now);
        state.signup_input = Some(now);
    }

    /// The window's own pointer moved over the view.
    pub fn pointer(&mut self, view: ViewId, now: Instant) {
        self.views.entry(view).or_default().motion = Some(now);
    }

    /// Whether the last search of the view is this one, still without a
    /// picture and in the document that asked: an answer may go to it.
    pub fn searching(&self, view: ViewId, frame: &str, token: u32) -> bool {
        let search = self.views.get(&view).and_then(|v| v.search.as_ref());
        search.is_some_and(|(id, n)| id == frame && *n == token)
    }

    /// When real input last reached the view.
    pub fn input_at(&self, view: ViewId) -> Option<Instant> {
        self.views.get(&view).and_then(|v| v.input_at)
    }

    /// The top frame committed `url`, perhaps in the same document: the
    /// page's hints reset.
    pub fn committed(&mut self, view: ViewId, url: &str) -> Outcome {
        let state = self.views.entry(view).or_default();
        let had = state.form.take().is_some();
        state.dirty_since = None;
        state.field_input = None;
        state.signup_input = None;
        state.top = site_of(url);
        if had {
            Outcome::Key { view, form: None }
        } else {
            Outcome::Nothing
        }
    }

    pub fn closed(&mut self, view: ViewId) {
        self.views.remove(&view);
    }

    /// `frame` is on a new document, or the top one is (`None`), which takes
    /// every frame with it: the forms reported there are gone.
    pub fn document(&mut self, view: ViewId, frame: Option<&str>) -> Vec<Outcome> {
        let Some(state) = self.views.get_mut(&view) else {
            return Vec::new();
        };
        if frame.is_none() {
            state.motion = None;
        }
        state
            .search
            .take_if(|(id, _)| frame.is_none_or(|f| f == id));
        let left: Vec<_> = state
            .signups
            .extract_if(|id, _| frame.is_none_or(|f| f == id))
            .collect();
        left.into_iter()
            .filter(|(_, reported)| reported.waits)
            .map(|(frame, _)| Outcome::SignupGone { view, frame })
            .collect()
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
            BridgeMessage::Signup { user, password } => {
                match state.signs_up(&frame, &user, &password, now) {
                    Some(origin) => Outcome::Signup {
                        view,
                        frame: frame.id,
                        origin,
                        user,
                        password,
                    },
                    None => Outcome::Nothing,
                }
            }
            BridgeMessage::SignupGone => match state.signups.get_mut(&frame.id) {
                Some(reported) if reported.waits => {
                    reported.waits = false;
                    Outcome::SignupGone {
                        view,
                        frame: frame.id,
                    }
                }
                _ => Outcome::Nothing,
            },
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
            BridgeMessage::ViewerSource(source) => Outcome::ViewerSource { source, frame },
            BridgeMessage::ViewerAct(act) => {
                let pressed = state
                    .input_at
                    .is_some_and(|at| now.saturating_duration_since(at) <= ACT_INPUT);
                if pressed {
                    // One act per input, as a page's copy: it spends it.
                    state.input_at = None;
                    Outcome::ViewerAct { act, frame }
                } else {
                    Outcome::Nothing
                }
            }
            BridgeMessage::FloatState(state) if frame.main => Outcome::FloatState(state),
            BridgeMessage::FloatState(_) => Outcome::Nothing,
            BridgeMessage::GalleryList(list) if frame.main => Outcome::GalleryList { frame, list },
            BridgeMessage::GalleryList(_) => Outcome::Nothing,
            BridgeMessage::Video(message) => {
                let pressed = state
                    .input_at
                    .is_some_and(|at| now.saturating_duration_since(at) <= VIDEO_INPUT);
                if matches!(message, VideoMessage::Cue { .. }) && !pressed {
                    return Outcome::Nothing;
                }
                Outcome::Video { message, frame }
            }
            BridgeMessage::ZoomFind(search) => {
                let since = |at: Instant| now.saturating_duration_since(at);
                let moved = state.motion.is_some_and(|at| since(at) <= SEARCH_MOTION);
                let again = state.searched_at.is_some_and(|at| since(at) < SEARCH_EVERY);
                if !moved || again {
                    return Outcome::Nothing;
                }
                // One search a resting pointer: the next needs new motion.
                state.motion = None;
                state.searched_at = Some(now);
                state.search = Some((frame.id.clone(), search.token));
                Outcome::ZoomFind { frame, search }
            }
            BridgeMessage::ZoomUsed { token, kind } => {
                let own = state
                    .search
                    .take_if(|(id, n)| *id == frame.id && *n == token);
                match own {
                    Some(_) => Outcome::ZoomUsed { frame, kind },
                    None => Outcome::Nothing,
                }
            }
            // No package stores anything yet; the reply would be the
            // package's own value for this site only (6.2).
            BridgeMessage::PkgStorage { .. } => Outcome::Nothing,
        }
    }
}

impl ViewBridge {
    /// The origin a reported new account is of, when it is taken (6.1).
    fn signs_up(
        &mut self,
        frame: &FrameRef,
        user: &Typed,
        password: &Typed,
        now: Instant,
    ) -> Option<String> {
        let sizes = user.as_str().len() <= MAX_CREDENTIAL
            && (1..=MAX_CREDENTIAL).contains(&password.as_str().len());
        let url = Url::parse(&frame.url).ok()?;
        let own = frame.main || (self.top.is_some() && site::site_of(&url) == self.top);
        let fresh = self
            .signup_input
            .is_some_and(|at| now.saturating_duration_since(at) <= SIGNUP_INPUT);
        let again = self
            .signups
            .get(&frame.id)
            .is_some_and(|last| now.saturating_duration_since(last.at) < SIGNUP_EVERY);
        if !sizes || !site::is_authentic(&url) || !own || !fresh || again {
            return None;
        }
        if self.signups.len() >= MAX_SIGNUPS && !self.signups.contains_key(&frame.id) {
            let oldest = self.signups.iter().min_by_key(|(_, last)| last.at);
            if let Some(id) = oldest.map(|(id, _)| id.clone()) {
                self.signups.remove(&id);
            }
        }
        let reported = Reported {
            at: now,
            waits: true,
        };
        self.signups.insert(frame.id.clone(), reported);
        Some(url.origin().ascii_serialization())
    }
}

fn top_site(frame: &FrameRef) -> Option<String> {
    site_of(&frame.url)
}

fn site_of(url: &str) -> Option<String> {
    Url::parse(url).ok().and_then(|u| site::site_of(&u))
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

/// What a control of the floating window asks of its video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatAct {
    /// Tell its state from now on.
    Watch,
    /// Pause it, or play it again.
    Play,
    Mute,
    /// Seconds, back when negative.
    Skip(i32),
}

/// `float-do`, for the page's top frame.
pub fn float_do(act: FloatAct) -> String {
    let (act, by) = match act {
        FloatAct::Watch => ("watch", 0),
        FloatAct::Play => ("play", 0),
        FloatAct::Mute => ("mute", 0),
        FloatAct::Skip(by) => ("skip", by),
    };
    serde_json::json!({ "act": act, "by": by }).to_string()
}

/// `video-settings`: whether the video keys are on, each action's key (empty
/// for none, in the order back, forward, slower, faster, normal) and the
/// seconds of a skip.
pub fn video_settings(on: bool, keys: [Option<char>; 5], back: u8, forward: u8) -> String {
    let [k_back, k_forward, slower, faster, normal] =
        keys.map(|k| k.map(String::from).unwrap_or_default());
    serde_json::json!({
        "on": on, "back": k_back, "forward": k_forward, "slower": slower, "faster": faster,
        "normal": normal, "back_seconds": back, "forward_seconds": forward,
    })
    .to_string()
}

/// `viewer-words`: the product words the viewer shows, by name.
pub fn viewer_words(words: &[(&str, &str)]) -> String {
    let words: serde_json::Map<String, serde_json::Value> = words
        .iter()
        .map(|(name, word)| ((*name).to_owned(), (*word).into()))
        .collect();
    serde_json::Value::Object(words).to_string()
}

/// `viewer-do` (`pin`, `close`) and `viewer-done` (what came of a copy or a
/// save): one word of a closed set.
pub fn viewer_word(word: &'static str) -> String {
    serde_json::json!(word).to_string()
}

/// `zoom-settings`: whether the image zoom looks for originals, and whether
/// it may read the linked page for them.
pub fn zoom_settings(originals: bool, linked_page: bool) -> String {
    serde_json::json!({ "originals": originals, "linked_page": linked_page }).to_string()
}

/// `zoom-found`: the answer to the search `token`, best first.
pub fn zoom_found(token: u32, urls: &[(String, ZoomKind)]) -> String {
    let urls: Vec<_> = urls
        .iter()
        .map(|(url, kind)| serde_json::json!({ "url": url, "kind": kind.name() }))
        .collect();
    serde_json::json!({ "token": token, "urls": urls }).to_string()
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
        assert_eq!(
            b.committed(V, "https://a.example/"),
            Outcome::Nothing,
            "no key was lit"
        );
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
        b.committed(V, "https://a.example/");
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

    const PAGE: &str = "https://a.example/alta?ref=x";

    fn signup(user: &str, password: &str) -> BridgeMessage {
        BridgeMessage::Signup {
            user: user.into(),
            password: password.into(),
        }
    }

    /// A bridge whose view shows `top` and just got real input.
    fn on_page(top: &str, now: Instant) -> Bridge {
        let mut b = Bridge::default();
        b.committed(V, top);
        b.input(V, now);
        b
    }

    fn signs_up(b: &mut Bridge, from: FrameRef, now: Instant) -> Outcome {
        b.message(V, from, signup("ana", "clave"), now)
    }

    #[test]
    fn a_signup_names_its_origin_and_nothing_more_of_the_page() {
        let now = Instant::now();
        let mut b = on_page(PAGE, now);
        assert_eq!(
            signs_up(&mut b, frame(PAGE, true), now + SIGNUP_INPUT),
            Outcome::Signup {
                view: V,
                frame: "m".to_owned(),
                origin: "https://a.example".to_owned(),
                user: "ana".into(),
                password: "clave".into(),
            }
        );
    }

    #[test]
    fn a_signup_without_input_is_dropped() {
        let now = Instant::now();
        let mut b = Bridge::default();
        b.committed(V, PAGE);
        assert_eq!(signs_up(&mut b, frame(PAGE, true), now), Outcome::Nothing);
        b.input(ViewId(2), now);
        assert_eq!(
            signs_up(&mut b, frame(PAGE, true), now),
            Outcome::Nothing,
            "another view's"
        );
        b.input(V, now);
        let late = now + SIGNUP_INPUT + Duration::from_millis(1);
        assert_eq!(signs_up(&mut b, frame(PAGE, true), late), Outcome::Nothing);
        b.input(V, now);
        b.committed(V, PAGE);
        assert_eq!(
            signs_up(&mut b, frame(PAGE, true), now),
            Outcome::Nothing,
            "input to the document before"
        );
        b.typed(V, now);
        assert!(matches!(
            signs_up(&mut b, frame(PAGE, true), now),
            Outcome::Signup { .. }
        ));
    }

    #[test]
    fn a_signup_of_a_foreign_frame_is_dropped() {
        let now = Instant::now();
        let mut b = on_page(PAGE, now);
        for foreign in ["https://ads.example/", "about:blank", "about:srcdoc", ""] {
            assert_eq!(
                signs_up(&mut b, frame(foreign, false), now),
                Outcome::Nothing,
                "{foreign}"
            );
        }
        let same = frame("https://cuentas.a.example/alta", false);
        assert!(matches!(
            signs_up(&mut b, same, now),
            Outcome::Signup { origin, .. } if origin == "https://cuentas.a.example"
        ));
        // A secure frame inside a page the network can write.
        let mut b = on_page("http://a.example/", now);
        assert_eq!(signs_up(&mut b, frame(PAGE, false), now), Outcome::Nothing);
    }

    #[test]
    fn a_signup_over_http_is_dropped() {
        let now = Instant::now();
        for (url, taken) in [
            ("http://a.example/", false),
            ("http://192.168.1.1/", false),
            ("http://localhost:8080/", true),
            ("http://127.0.0.1/", true),
        ] {
            let mut b = on_page(url, now);
            let out = signs_up(&mut b, frame(url, true), now);
            assert_eq!(matches!(out, Outcome::Signup { .. }), taken, "{url}");
        }
    }

    #[test]
    fn an_oversized_signup_is_dropped() {
        let now = Instant::now();
        let most = "\u{f1}".repeat(MAX_CREDENTIAL / 2);
        let over = format!("{most}a");
        for (user, password, taken) in [
            ("ana", "", false),
            ("ana", over.as_str(), false),
            (over.as_str(), "clave", false),
            ("", "c", true),
            (most.as_str(), most.as_str(), true),
        ] {
            let mut b = on_page(PAGE, now);
            let out = b.message(V, frame(PAGE, true), signup(user, password), now);
            let sizes = (user.len(), password.len());
            assert_eq!(matches!(out, Outcome::Signup { .. }), taken, "{sizes:?}");
        }
    }

    #[test]
    fn a_frame_signs_up_once_a_second() {
        let now = Instant::now();
        let mut b = on_page(PAGE, now);
        let mut taken = |at: Instant, main: bool| {
            matches!(
                signs_up(&mut b, frame(PAGE, main), at),
                Outcome::Signup { .. }
            )
        };
        assert!(taken(now, true));
        assert!(!taken(now + Duration::from_millis(999), true));
        assert!(taken(now, false), "another frame's");
        assert!(taken(now + SIGNUP_EVERY, true));
    }

    #[test]
    fn a_signup_gets_no_reply() {
        // Taken or not, the outcome only names the frame: nothing in it is a
        // message for the page, and no other message is told differently.
        let now = Instant::now();
        let mut b = on_page(PAGE, now);
        assert!(matches!(
            signs_up(&mut b, frame(PAGE, true), now),
            Outcome::Signup { .. }
        ));
        assert_eq!(signs_up(&mut b, frame(PAGE, true), now), Outcome::Nothing);
        assert_eq!(b.input_at(V), Some(now));
        assert!(matches!(report(&mut b, now), Outcome::Field { .. }));
    }

    #[test]
    fn a_signup_goes_once_with_its_field_or_its_document() {
        let now = Instant::now();
        let gone = |id: &str| Outcome::SignupGone {
            view: V,
            frame: id.to_owned(),
        };
        let says_gone = |b: &mut Bridge, main: bool| {
            b.message(V, frame(PAGE, main), BridgeMessage::SignupGone, now)
        };
        let mut b = on_page(PAGE, now);
        assert_eq!(says_gone(&mut b, true), Outcome::Nothing, "none reported");
        signs_up(&mut b, frame(PAGE, true), now);
        assert_eq!(says_gone(&mut b, false), Outcome::Nothing, "another frame");
        assert_eq!(says_gone(&mut b, true), gone("m"));
        assert_eq!(says_gone(&mut b, true), Outcome::Nothing, "once");
        assert!(b.document(V, None).is_empty());

        // An address moved without a document is no navigation.
        signs_up(&mut b, frame(PAGE, true), now + SIGNUP_EVERY);
        b.committed(V, "https://a.example/#error");
        assert!(b.document(V, Some("f")).is_empty(), "another frame's");
        assert_eq!(b.document(V, None), [gone("m")]);
        assert!(b.document(V, None).is_empty());

        let mut b = on_page(PAGE, now);
        signs_up(&mut b, frame(PAGE, false), now);
        assert_eq!(b.document(V, Some("f")), [gone("f")]);
        let mut b = on_page(PAGE, now);
        signs_up(&mut b, frame(PAGE, false), now);
        assert_eq!(b.document(V, None), [gone("f")], "with the page around it");
    }

    #[test]
    fn a_signup_is_not_printed() {
        let now = Instant::now();
        let message = signup("ana", "clave");
        let mut shown = format!("{message:?}");
        let mut b = on_page(PAGE, now);
        shown += &format!("{:?}", b.message(V, frame(PAGE, true), message, now));
        shown += &format!("{b:?}");
        assert!(shown.contains("Signup"));
        assert!(
            !shown.contains("ana") && !shown.contains("clave"),
            "{shown}"
        );
    }

    #[test]
    fn a_viewer_button_spends_its_input() {
        let mut b = Bridge::default();
        let now = Instant::now();
        let act = || BridgeMessage::ViewerAct(ViewerAct::Copy);
        b.input(V, now);
        assert!(matches!(
            b.message(V, frame("https://a.example/", true), act(), now),
            Outcome::ViewerAct { .. }
        ));
        assert_eq!(
            b.message(V, frame("https://a.example/", true), act(), now),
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
        b.committed(V, "https://a.example/");
        assert!(!b.keeps_awake(V, now));
    }

    #[test]
    fn only_the_top_document_tells_of_the_floating_video() {
        let mut b = Bridge::default();
        let state = FloatState {
            paused: true,
            muted: false,
            at: 84,
            length: 250,
        };
        let mut said = |main| {
            let frame = frame("https://a.example/", main);
            b.message(V, frame, BridgeMessage::FloatState(state), Instant::now())
        };
        assert_eq!(said(true), Outcome::FloatState(state));
        assert_eq!(said(false), Outcome::Nothing);
        assert_eq!(float_do(FloatAct::Skip(-5)), r#"{"act":"skip","by":-5}"#);
    }
}
