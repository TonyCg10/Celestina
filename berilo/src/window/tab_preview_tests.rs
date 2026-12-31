//! The tab preview in the window's own order, on a real painter: the frame that pictures a tab as
//! it leaves the front, what drops it, and the hover card under the pointer. Skipped without a GPU.

use std::time::Instant;

use berilo_core::{Profile, ProfileId, SidebarMode, Space, SpaceId, Tab, TabId, TabState};
use berilo_engine::{
    bridge::{BridgeMessage, FieldKind, FieldRect, FormKind, FrameRef},
    EngineEvent, ViewId,
};
use berilo_vault_io::lock::Signal;
use celestina_app::{
    label_clock::LABEL_DELAY, App, Graveyard, ImageCx, Key, TickCx, UiEvent, VideoCx, Waker,
};
use celestina_paint::{default_font_dirs, Painter, Rect, TextSystem, Theme};
use celestina_ui::{Interaction, KeyMods, PointerEvent, PointerPhase};
use celestina_wayland::{egl::Egl, InputEvent as Window};
use zeroize::Zeroizing;

use super::{bench::*, Message};
use crate::{
    guard::Loaded,
    ui::{k_pin, k_tab},
    web::tab_preview::{self, k_card, TabRef},
};

const HOME: &str = "https://a.example/";
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

fn picture_key() -> Key {
    Key::named("tab-preview-picture")
}

fn painter() -> Option<(Painter, Egl)> {
    let egl = match Egl::headless() {
        Ok(egl) => egl,
        Err(err) => {
            eprintln!("skipped: no headless EGL (no GPU?): {err}");
            return None;
        }
    };
    let Ok(fonts) = TextSystem::new(&default_font_dirs()) else {
        unreachable!("Geist in the checkout");
    };
    match Painter::new(&|name| egl.proc_address(name), Theme::dark(), fonts) {
        Ok(painter) => Some((painter, egl)),
        Err(err) => {
            eprintln!("skipped: no painter: {err}");
            None
        }
    }
}

struct Rig {
    b: Bench,
    pointer: Interaction,
    // The painter goes before its context.
    painter: Painter,
    egl: Egl,
    waker: Waker,
    graveyard: Graveyard,
    now: Instant,
}

/// A window with the tabs 1, 2 and 3, tab 1 in front.
fn rig() -> Option<Rig> {
    let (painter, egl) = painter()?;
    let mut space = Space::new(SpaceId(1), "S");
    for (id, url) in [
        (1, HOME),
        (2, "https://b.example/"),
        (3, "https://c.example/"),
    ] {
        space.tabs.push(Tab::new(TabId(id), url));
    }
    let mut profile = Profile::new(ProfileId("personal".into()), "P");
    profile.spaces.push(space);
    let mut b = Bench::with(profile);
    b.browser.guard.loaded(Loaded::default(), Instant::now());
    let mut rig = Rig {
        b,
        pointer: Interaction::new(),
        painter,
        egl,
        waker: Waker::new(|| {}),
        graveyard: Graveyard::default(),
        now: Instant::now(),
    };
    rig.b.main.draw(&rig.b.browser);
    rig.frame();
    Some(rig)
}

fn tab(id: u64) -> TabRef {
    (ProfileId("personal".into()), TabId(id))
}

impl Rig {
    /// A frame as the host runs one: video, images, tick, view.
    fn frame(&mut self) {
        let browser = &mut self.b.browser;
        let mut video = VideoCx::new(
            &mut self.painter,
            self.egl.handle(),
            (SIZE.0 as u32, SIZE.1 as u32),
            None,
            &self.waker,
            &self.graveyard,
        );
        App::video(browser, &mut video);
        App::images(browser, &mut ImageCx::new(&mut self.painter));
        let main = &mut self.b.main;
        let mut cx = TickCx::new(self.now, true, &mut main.tree, main.view.as_ref());
        App::tick(browser, &mut cx);
        main.draw(browser);
    }

    fn rect(&self, key: Key) -> Rect {
        let Some(node) = self.b.main.tree.node_by_key(key) else {
            unreachable!("{key:?} is not drawn");
        };
        self.b.main.tree.rect(node)
    }

    fn drawn(&self, key: Key) -> bool {
        self.b.main.tree.node_by_key(key).is_some()
    }

    fn inputs(&mut self, inputs: &[Window]) {
        let main = &mut self.b.main;
        for input in inputs {
            for event in self.pointer.pointer(&mut main.tree, input, Instant::now()) {
                App::event(&mut self.b.browser, event, &mut main.cx());
            }
        }
        main.draw(&self.b.browser);
    }

    /// The middle of `key`, left of a row's close button.
    fn at(&self, key: Key) -> (f32, f32) {
        let at = self.rect(key);
        (at.x + at.w / 3.0, at.y + at.h / 2.0)
    }

    fn motion(&mut self, (x, y): (f32, f32)) {
        self.inputs(&[Window::PointerMotion { x, y }]);
    }

    fn press(&mut self, (x, y): (f32, f32), button: u32) {
        self.motion((x, y));
        self.inputs(&[Window::PointerPress {
            x,
            y,
            button,
            serial: 1,
        }]);
    }

    fn release(&mut self, (x, y): (f32, f32), button: u32) {
        self.inputs(&[Window::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        }]);
    }

    /// Clicks the row of `id`, without a frame after it.
    fn click_row(&mut self, id: u64) {
        let at = self.at(k_tab(TabId(id)));
        self.press(at, BTN_LEFT);
        self.release(at, BTN_LEFT);
    }

    /// A frame after a click on the row of `id`, the pointer away again.
    fn go(&mut self, id: u64) {
        self.click_row(id);
        self.leave();
    }

    fn leave(&mut self) {
        self.motion((SIZE.0 - 40.0, SIZE.1 - 40.0));
        self.frame();
        self.frame();
    }

    /// Rests the pointer on the row of `id` for the label delay.
    fn hover(&mut self, id: u64) {
        let at = self.at(k_tab(TabId(id)));
        self.motion(at);
        self.frame();
        self.now += LABEL_DELAY;
        // The delay ends, the picture goes up, the card is drawn.
        for _ in 0..3 {
            self.frame();
        }
    }

    fn view(&self, id: u64) -> ViewId {
        match self.b.browser.tabs.view_of(TabId(id)) {
            Some(view) => view,
            None => unreachable!("tab {id} has no view"),
        }
    }

    fn events(&mut self, events: Vec<EngineEvent>) {
        self.b.browser.engine.events = events;
        self.b.say(Message::Pump);
        self.b.main.draw(&self.b.browser);
    }

    fn kept(&self, id: u64) -> bool {
        self.b.browser.previews.frames.get(&tab(id)).is_some()
    }

    fn uploaded(&self) -> usize {
        self.b.browser.previews.on_card.len()
    }
}

fn pointer_at(phase: PointerPhase) -> PointerEvent {
    PointerEvent {
        phase,
        pos: (1.0, 1.0),
        button: None,
        mods: KeyMods::default(),
        clicks: 0,
    }
}

fn says(view: ViewId, message: BridgeMessage) -> EngineEvent {
    EngineEvent::Bridge {
        view,
        frame: FrameRef {
            id: "f".into(),
            url: HOME.into(),
            main: true,
        },
        message,
    }
}

fn password_form(view: ViewId) -> EngineEvent {
    says(
        view,
        BridgeMessage::Form {
            kind: FormKind::Login,
            fields: 2,
        },
    )
}

/// A new document in the top frame, and its first paint.
fn new_document(view: ViewId) -> [EngineEvent; 2] {
    [
        EngineEvent::CertState { view, error: false },
        EngineEvent::Frame { view, popup: false },
    ]
}

#[test]
fn a_tab_leaving_the_front_is_pictured_once() {
    let Some(mut r) = rig() else { return };
    assert_eq!(r.b.browser.previews.frames.len(), 0, "none for the front");
    let first = r.view(1);
    r.go(2);
    let Some((_, rgba)) = r.b.browser.previews.frames.get(&tab(1)) else {
        unreachable!("no picture");
    };
    assert_eq!(rgba.len(), 576 * 360 * 4);
    assert!(!r.kept(2));
    assert_eq!(r.b.browser.previews.leaving(), 0);
    assert!(!r.b.browser.pictures.contains_key(&(first, false)));
    // Back in front: it has none.
    r.go(1);
    assert!(!r.kept(1) && r.kept(2));
}

#[test]
fn a_private_page_leaves_no_frame_and_drops_the_old() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    r.events(vec![password_form(first)]);
    r.go(2);
    assert!(!r.kept(1));

    // A new document is pictured again; a field that shows up in the back,
    // after the picture, takes it away.
    r.go(1);
    r.events(new_document(first).to_vec());
    r.go(2);
    assert!(r.kept(1));
    let kind = FieldKind::Code;
    let Some(rect) = FieldRect::clamped(0.1, 0.1, 0.2, 0.1) else {
        unreachable!("a sane rectangle");
    };
    let code = BridgeMessage::Field {
        kind,
        sure: true,
        rect,
    };
    r.events(vec![says(first, code)]);
    assert!(!r.kept(1));

    // A certificate exception, and a fill.
    r.go(1);
    r.events(vec![
        EngineEvent::CertState {
            view: first,
            error: true,
        },
        EngineEvent::Frame {
            view: first,
            popup: false,
        },
    ]);
    r.go(2);
    assert!(!r.kept(1), "a certificate exception");
    r.go(1);
    r.events(new_document(first).to_vec());
    r.go(2);
    assert!(r.kept(1));
    r.b.browser
        .vault_outs(vec![crate::vault::control::Out::Send {
            view: first,
            frame: "f".into(),
            kind: "fill",
            payload: String::new().into(),
        }]);
    assert!(!r.kept(1), "a fill");
}

#[test]
fn a_field_reported_between_the_switch_and_the_frame_stops_the_picture() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    r.click_row(2);
    r.events(vec![password_form(first)]);
    r.frame();
    assert!(!r.kept(1));
}

#[test]
fn a_document_that_has_not_painted_is_not_pictured() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    // The texture still shows the page before the commit.
    r.events(vec![EngineEvent::CertState {
        view: first,
        error: false,
    }]);
    r.go(2);
    assert!(!r.kept(1));
}

#[test]
fn full_screen_drops_the_frame() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    r.go(2);
    assert!(r.kept(1));
    r.events(vec![EngineEvent::Fullscreen {
        view: first,
        on: true,
    }]);
    assert!(!r.kept(1));
}

#[test]
fn lock_and_setting_off_clear() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    r.hover(1);
    assert!(r.drawn(picture_key()) && r.uploaded() == 1);
    r.b.say(Message::VaultLock(Signal::Lock));
    assert_eq!(r.b.browser.previews.frames.len(), 0);
    r.frame();
    assert_eq!(r.uploaded(), 0);
    assert!(!r.drawn(picture_key()));
    r.leave();

    // A lock between the switch and the frame.
    r.click_row(1);
    r.b.say(Message::VaultLock(Signal::PrepareForSleep(true)));
    r.leave();
    assert_eq!(r.b.browser.previews.frames.len(), 0);

    r.go(2);
    assert!(r.kept(1));
    let mut off = r.b.browser.settings.clone();
    off.tab_preview = false;
    r.b.browser.apply_settings(off, true);
    assert_eq!(r.b.browser.previews.frames.len(), 0);
    r.go(1);
    r.go(2);
    assert_eq!(r.b.browser.previews.frames.len(), 0);
    r.hover(1);
    assert!(!r.drawn(k_card()), "off: no card");
}

#[test]
fn hover_shows_after_the_delay_and_leave_hides() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    let row = r.at(k_tab(TabId(1)));
    r.motion(row);
    r.frame();
    r.frame();
    assert!(!r.drawn(k_card()), "before the delay");
    r.now += LABEL_DELAY;
    for _ in 0..3 {
        r.frame();
    }
    assert!(r.drawn(k_card()) && r.drawn(picture_key()));
    assert!(!r.drawn(Key::named("tab-preview-asleep")));
    let (card, plate) = (r.rect(k_card()), r.rect(k_tab(TabId(1))));
    assert!(card.x >= plate.x + plate.w, "beside the row");
    assert!(card.x + card.w <= SIZE.0 && card.y + card.h <= SIZE.1);
    r.leave();
    assert!(!r.drawn(k_card()));
}

#[test]
fn the_icon_column_and_a_pin_have_the_card_too() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    r.b.browser.ui.set_mode(SidebarMode::Rail);
    r.leave();
    r.hover(1);
    let (card, tile) = (r.rect(k_card()), r.rect(k_tab(TabId(1))));
    assert!(card.x >= tile.x + tile.w && r.drawn(picture_key()));
    r.leave();
    App::event(
        &mut r.b.browser,
        UiEvent::Pointer(k_tab(TabId(3)), pointer_at(PointerPhase::Enter)),
        &mut r.b.main.cx(),
    );
    r.frame();
    r.now += LABEL_DELAY;
    r.frame();
    r.frame();
    assert!(r.drawn(k_card()), "title and host without a picture");
    assert!(!r.drawn(picture_key()));

    r.leave();
    r.b.browser.ui.set_mode(SidebarMode::Full);
    r.b.browser.profile.pin_tab(TabId(1));
    r.leave();
    let at = r.at(k_pin(TabId(1)));
    r.motion(at);
    r.frame();
    r.now += LABEL_DELAY;
    for _ in 0..3 {
        r.frame();
    }
    assert!(r.drawn(k_card()) && r.drawn(picture_key()));
}

#[test]
fn a_press_or_drag_hides_it() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    r.hover(1);
    assert!(r.drawn(k_card()));
    let at = r.at(k_tab(TabId(1)));
    r.press(at, BTN_LEFT);
    r.frame();
    assert!(!r.drawn(k_card()), "pressed");
    assert_eq!(r.uploaded(), 0);
    r.inputs(&[Window::PointerMotion {
        x: at.0,
        y: at.1 + 60.0,
    }]);
    r.frame();
    assert!(!r.drawn(k_card()), "dragged");
    r.release((at.0, at.1 + 60.0), BTN_LEFT);
    r.leave();
    // The pointer rests on the row it pressed: nothing until it leaves.
    r.hover(1);
    assert!(r.drawn(k_card()));
    let at = r.at(k_tab(TabId(1)));
    r.press(at, BTN_RIGHT);
    r.release(at, BTN_RIGHT);
    r.now += LABEL_DELAY;
    r.frame();
    r.frame();
    assert!(!r.drawn(k_card()), "a menu's press");
}

#[test]
fn a_sleeping_tab_says_so() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    // Switched away and put to sleep before any frame: still pictured, and
    // the view closes after it.
    r.click_row(2);
    let at = r.at(k_tab(TabId(1)));
    r.press(at, BTN_RIGHT);
    r.release(at, BTN_RIGHT);
    App::menu_picked(&mut r.b.browser, k_tab(TabId(1)), 1, &mut r.b.main.cx());
    let state = |r: &Rig| r.b.browser.profile().tab(TabId(1)).map(|t| t.state);
    assert_eq!(state(&r), Some(TabState::Sleeping));
    assert!(
        r.b.browser.engine.pictures.contains_key(&first),
        "open still"
    );
    r.leave();
    assert!(r.kept(1));
    assert!(!r.b.browser.engine.pictures.contains_key(&first), "closed");
    r.hover(1);
    assert!(r.drawn(Key::named("tab-preview-asleep")));
    assert!(r.drawn(picture_key()));
}

#[test]
fn a_view_gone_before_the_frame_is_not_drawn() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    r.click_row(2);
    // The engine freed the texture on its own.
    r.b.browser.engine.pictures.remove(&first);
    r.frame();
    assert!(!r.kept(1));
    assert_eq!(r.b.browser.previews.leaving(), 0);
}

#[test]
fn a_closed_tab_or_another_site_drops_the_frame() {
    let Some(mut r) = rig() else { return };
    let first = r.view(1);
    r.go(2);
    assert!(r.kept(1));
    r.events(vec![EngineEvent::Url {
        view: first,
        url: "https://other.example/".into(),
    }]);
    r.frame();
    assert!(!r.kept(1), "another site");

    r.go(3);
    assert!(r.kept(2));
    let at = r.at(k_tab(TabId(2)));
    r.press(at, BTN_MIDDLE);
    r.release(at, BTN_MIDDLE);
    assert!(r.b.browser.profile().tab(TabId(2)).is_none());
    assert!(!r.kept(2), "closed");
}

#[test]
fn sharing_hides_the_picture() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    r.hover(1);
    assert!(r.drawn(picture_key()));
    let front = r.view(2);
    r.b.share(front);
    r.b.browser.guard.share_started(front, true);
    assert!(r.b.browser.screen_is_shared());
    r.frame();
    r.frame();
    assert!(r.drawn(k_card()), "title and host stay");
    assert!(!r.drawn(picture_key()));
    assert_eq!(r.uploaded(), 0);
}

#[test]
fn each_picture_is_released_once() {
    let Some(mut r) = rig() else { return };
    r.go(2);
    r.hover(1);
    let Some((_, shown)) = r.b.browser.previews.on_card.get(&None).copied() else {
        unreachable!("no texture");
    };
    let blank = |painter: &mut Painter| {
        let to = tab_preview::cover(shown.size);
        match painter.render_offscreen(tab_preview::SIZE, |p| p.image(shown.id, to, 1.0)) {
            Ok(picture) => picture.rgba.iter().all(|b| *b == 0),
            Err(err) => unreachable!("{err}"),
        }
    };
    // More frames neither upload again nor release it.
    r.frame();
    assert_eq!(
        r.b.browser.previews.on_card.get(&None).map(|c| c.1.id),
        Some(shown.id)
    );
    r.leave();
    assert_eq!(r.uploaded(), 0);
    assert!(blank(&mut r.painter), "released");
    r.frame();
    assert_eq!((r.uploaded(), r.b.browser.previews.leaving()), (0, 0));
}

/// The picture is the page's, top up, and the readback's time.
#[test]
fn readback_keeps_the_top_and_says_its_time() {
    let Some((mut painter, _egl)) = painter() else {
        return;
    };
    let (w, h) = (1440_u32, 852_u32);
    let mut page = Zeroizing::new(vec![0_u8; (w * h * 4) as usize]);
    for (i, px) in page.chunks_exact_mut(4).enumerate() {
        let top = (i as u32 / w) < h / 2;
        px.copy_from_slice(if top {
            &[255, 0, 0, 255]
        } else {
            &[0, 0, 255, 255]
        });
    }
    let Ok(id) = painter.upload_rgba(&page, w, h) else {
        unreachable!("no upload");
    };
    let to = tab_preview::cover((w, h));
    let from = Instant::now();
    let shot = painter.render_offscreen(tab_preview::SIZE, |p| p.image(id, to, 1.0));
    eprintln!("tab picture readback: {:?}", from.elapsed());
    let Ok(shot) = shot else {
        unreachable!("no readback");
    };
    let pixel = |x: usize, y: usize| &shot.rgba[(y * 576 + x) * 4..(y * 576 + x) * 4 + 4];
    assert_eq!(pixel(288, 10), [255, 0, 0, 255]);
    assert_eq!(pixel(288, 350), [0, 0, 255, 255]);
}
