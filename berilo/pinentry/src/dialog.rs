//! The pinentry's window (preview 3, threat model 7.3): one fixed prompt,
//! the toolkit's password field (paste but no selection or copy, wiped when the
//! keyboard leaves), the vault's email, a Caps Lock mark, Cancel and the
//! main action. No input for 120 s cancels.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use celestina_app::{
    controls::{button, secret_text_field, ButtonKind},
    App, AppCx, Key, Secret, SecretInput, Sender, UiEvent, View, ViewCx, WindowId, WindowOptions,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::view;

use crate::{copy, prompt::Prompt};

pub const IDLE_CANCEL: Duration = Duration::from_secs(120);
const SIZE: (u32, u32) = (420, 300);
/// The next two hold their buttons and lines at the largest text scale, which
/// is not known when the window is made.
const SIZE_THREE_BUTTONS: (u32, u32) = (610, 310);
const SIZE_WARNING: (u32, u32) = (420, 380);
/// Dialog padding and gaps (preview); token candidates.
const PAD: f32 = 24.0;
const GAP: f32 = 12.0;
const ICON: f32 = 28.0;

fn k_field() -> Key {
    Key::named("pin-field")
}
fn k_cancel() -> Key {
    Key::named("pin-cancel")
}
fn k_master() -> Key {
    Key::named("pin-master")
}
fn k_ok() -> Key {
    Key::named("pin-ok")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Submit,
    UseMaster,
    Cancel,
}

fn action(ev: &UiEvent) -> Option<Act> {
    match *ev {
        UiEvent::Activate(key) if key == k_field() => Some(Act::Submit),
        UiEvent::Click(key) | UiEvent::Activate(key) if key == k_ok() => Some(Act::Submit),
        UiEvent::Click(key) | UiEvent::Activate(key) if key == k_cancel() => Some(Act::Cancel),
        UiEvent::Click(key) | UiEvent::Activate(key) if key == k_master() => Some(Act::UseMaster),
        UiEvent::Escape => Some(Act::Cancel),
        _ => None,
    }
}

pub enum Msg {
    /// The loop runs: its sender, for the idle timer.
    Start(Sender<Msg>),
    /// The idle timer of this generation ran out.
    Idle(u64),
}

pub enum Choice {
    Pin(Secret),
    /// The button of the own password's unlock.
    UseMaster,
}

/// The answer the window leaves behind; `None` is a cancel.
pub type Answer = Arc<Mutex<Option<Choice>>>;

pub struct Dialog {
    prompt: Prompt,
    email: String,
    lock_minutes: Option<u32>,
    field: SecretInput,
    answer: Answer,
    sender: Option<Sender<Msg>>,
    generation: u64,
    caps: bool,
}

impl Dialog {
    pub fn new(prompt: Prompt, email: String, lock_minutes: Option<u32>, answer: Answer) -> Self {
        Self {
            prompt,
            email,
            lock_minutes,
            field: SecretInput::pasting(k_field()),
            answer,
            sender: None,
            generation: 0,
            caps: false,
        }
    }

    fn size(prompt: &Prompt) -> (u32, u32) {
        if prompt.offers_master() {
            SIZE_THREE_BUTTONS
        } else if prompt.warning().is_some() {
            SIZE_WARNING
        } else {
            SIZE
        }
    }

    pub fn options(prompt: &Prompt) -> WindowOptions {
        let size = Self::size(prompt);
        WindowOptions {
            app_id: "org.celestina.Berilo.Pinentry",
            title: prompt.title().to_owned(),
            size,
            min_size: Some(size),
            max_size: Some(size),
            shortcuts: Vec::new(),
            exit_after: None,
            metrics: false,
            icon_themes: celestina_paint::IconThemes::System,
            start_hidden: false,
            drop_mime: None,
        }
    }

    fn arm_idle(&mut self) {
        self.generation += 1;
        let (Some(sender), generation) = (self.sender.clone(), self.generation) else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("pinentry-idle".to_owned())
            .spawn(move || {
                std::thread::sleep(IDLE_CANCEL);
                let _ = sender.send(Msg::Idle(generation));
            });
    }

    fn submit(&mut self, cx: &mut AppCx<'_>) {
        if self.field.is_empty() {
            return;
        }
        if let Ok(mut answer) = self.answer.lock() {
            *answer = Some(Choice::Pin(self.field.take()));
        }
        cx.quit();
    }

    fn choose_master(&mut self) {
        self.field.clear();
        if let Ok(mut answer) = self.answer.lock() {
            *answer = Some(Choice::UseMaster);
        }
    }

    fn cancel(&mut self, cx: &mut AppCx<'_>) {
        self.field.clear();
        cx.quit();
    }
}

fn text(key: &'static str, s: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(
        Key::named(key),
        s,
        TextStyle {
            size,
            weight,
            tabular: false,
            role,
        },
    )
}

/// A button with no plate until the pointer comes: the toolkit's way out
/// outside an app window, which the preview draws in this one.
fn ghost(key: Key, label: &str, cx: &ViewCx<'_>) -> View {
    let mut theme = cx.theme.clone();
    theme.control.cancel_plate = false;
    let cx = ViewCx {
        theme: &theme,
        ..*cx
    };
    button(key, label, ButtonKind::Cancel, true, &cx)
}

impl App for Dialog {
    type Message = Msg;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let ts = &cx.theme.type_scale;
        let mut col = view::col(Key::named("pin-card"))
            // The window's root: nothing above it would stretch it.
            .size(cx.size.0, cx.size.1)
            .fill(Role::Card)
            .padding(PAD)
            .gap(GAP)
            .child(view::icon(Key::named("pin-icon"), "lock", ICON).tint(Role::TextHi))
            .child(text(
                "pin-title",
                self.prompt.title(),
                ts.row_title,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(text(
                "pin-account",
                &copy::subtitle(&self.email),
                ts.caption,
                Weight::Regular,
                Role::TextFaint,
            ))
            .child(text(
                "pin-label",
                self.prompt.label(),
                ts.row_secondary,
                Weight::Regular,
                Role::TextHi,
            ))
            .child(secret_text_field(
                &self.field,
                self.prompt.label(),
                self.prompt.error().as_deref(),
                cx,
            ));
        if let Some(warning) = self.prompt.warning() {
            col = col.child(
                text(
                    "pin-warning",
                    warning,
                    ts.caption,
                    Weight::Regular,
                    Role::TextHi,
                )
                .wrap(),
            );
        }
        if self.caps {
            col = col.child(text(
                "pin-caps",
                copy::CAPS_LOCK,
                ts.caption,
                Weight::Regular,
                Role::TextFaint,
            ));
        }
        if let Some(minutes) = self.lock_minutes {
            col = col.child(text(
                "pin-lock",
                &copy::locks_after(minutes),
                ts.caption,
                Weight::Regular,
                Role::TextFaint,
            ));
        }
        let mut actions = view::row(Key::named("pin-actions")).gap(GAP);
        if self.prompt.offers_master() {
            actions = actions.child(ghost(k_master(), copy::USE_MASTER, cx));
        }
        col.child(
            actions
                .child(view::row(Key::named("pin-space")).grow())
                .child(button(
                    k_cancel(),
                    copy::CANCEL,
                    ButtonKind::Normal,
                    true,
                    cx,
                ))
                .child(button(
                    k_ok(),
                    self.prompt.action(),
                    ButtonKind::Main,
                    !self.field.is_empty(),
                    cx,
                )),
        )
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.arm_idle();
        self.caps = cx.modifiers().caps_lock;
        match action(&ev) {
            Some(Act::Submit) => self.submit(cx),
            Some(Act::UseMaster) => {
                self.choose_master();
                cx.quit();
            }
            Some(Act::Cancel) => self.cancel(cx),
            None => {}
        }
    }

    fn message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Start(sender) => {
                self.sender = Some(sender);
                cx.focus(k_field());
                self.arm_idle();
            }
            Msg::Idle(generation) if generation == self.generation => self.cancel(cx),
            Msg::Idle(_) => {}
        }
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    /// Losing the keyboard drops the focus; coming back with a copied
    /// password, Ctrl+V must reach the field without a click.
    fn window_activated(&mut self, _window: Option<WindowId>, activated: bool, cx: &mut AppCx<'_>) {
        if activated {
            cx.focus(k_field());
        }
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        self.cancel(cx);
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == self.field.key()).then_some(&mut self.field)
    }

    fn secret_changed(&mut self, _key: Key, cx: &mut AppCx<'_>) {
        self.arm_idle();
        self.caps = cx.modifiers().caps_lock;
        cx.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::{Fault, Kind};
    use celestina_app::{controls::testing::texts, ControlSurface, SurfaceLook};
    use celestina_paint::{default_font_dirs, TextSystem, Theme};
    use celestina_ui::Tree;
    use celestina_wayland::{InputEvent, Modifiers};

    const KINDS: [Kind; 11] = [
        Kind::Master,
        Kind::Own,
        Kind::OwnNew,
        Kind::OwnRepeat,
        Kind::ApiId,
        Kind::ApiSecret,
        Kind::CodeApp,
        Kind::CodeEmail,
        Kind::CodeKey,
        Kind::CodeOther,
        Kind::Generic,
    ];

    fn dialog(kind: Kind, fault: Option<Fault>) -> Dialog {
        let prompt = Prompt {
            kind: Some(kind),
            fault,
        };
        Dialog::new(prompt, "a@b.c".into(), None, Answer::default())
    }

    fn size_of(dialog: &Dialog) -> (f32, f32) {
        let (w, h) = Dialog::size(&dialog.prompt);
        (w as f32, h as f32)
    }

    fn drawn(dialog: &Dialog, theme: &Theme) -> View {
        let look = SurfaceLook {
            theme,
            size: size_of(dialog),
            text_scale: 1.0,
            reduced_motion: true,
        };
        let tree = Tree::new(false, theme);
        ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
            dialog.view(cx)
        })
    }

    fn words(dialog: &Dialog) -> Vec<String> {
        let mut out = Vec::new();
        texts(&drawn(dialog, &Theme::dark().windowed()), &mut out);
        out
    }

    #[test]
    fn only_the_own_unlock_offers_the_master_password() {
        for kind in KINDS {
            let has = words(&dialog(kind, None)).contains(&copy::USE_MASTER.to_owned());
            assert_eq!(has, kind == Kind::Own, "{kind:?}");
            let warns = words(&dialog(kind, None)).contains(&copy::OWN_WARNING.to_owned());
            assert_eq!(warns, kind == Kind::OwnNew, "{kind:?}");
        }
    }

    /// With the suite's own font: nothing passes the side padding or the
    /// window's bottom, with an error and the Caps Lock line. The two prompts
    /// with more in them hold at every text scale.
    #[test]
    fn every_prompt_fits_its_window() -> Result<(), Box<dyn std::error::Error>> {
        let mut fonts = TextSystem::new(&default_font_dirs())?;
        for (kind, scale) in KINDS
            .map(|kind| (kind, 1.0))
            .into_iter()
            .chain([Kind::Own, Kind::OwnNew].map(|kind| (kind, 1.15)))
            .chain([Kind::Own, Kind::OwnNew].map(|kind| (kind, 1.3)))
        {
            let theme = Theme::dark().windowed().scaled(scale);
            let mut dialog = dialog(kind, Some(Fault::Mismatch));
            dialog.caps = true;
            let size = size_of(&dialog);
            let mut tree = Tree::new(false, &theme);
            tree.apply(drawn(&dialog, &theme), std::time::Instant::now());
            tree.layout(size, &mut fonts, 1.0);
            for id in tree.paint_order() {
                let (key, r) = (tree.key_of(id), tree.rect(id));
                let inside =
                    r.x >= PAD - 0.5 && r.x + r.w <= size.0 - PAD + 0.5 && r.y + r.h <= size.1;
                assert!(
                    inside || key == Key::named("pin-card"),
                    "{kind:?} at {scale}: {key:?} at {r:?} in {size:?}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn use_master_answers_without_what_was_typed() {
        for event in [UiEvent::Click(k_master()), UiEvent::Activate(k_master())] {
            assert_eq!(action(&event), Some(Act::UseMaster));
        }
        let mut d = dialog(Kind::Own, None);
        d.field.type_key(key('x'));
        d.choose_master();
        assert!(d.field.is_empty());
        let left = d.answer.lock().ok().and_then(|mut a| a.take());
        assert!(matches!(left, Some(Choice::UseMaster)));
    }

    fn key(c: char) -> InputEvent {
        InputEvent::Key {
            keysym: u32::from(c),
            code: 0,
            utf8: Some(c.to_string()),
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 0,
        }
    }

    /// The pointer sends `Click`, Enter and Space send `Activate`.
    #[test]
    fn both_buttons_answer_the_pointer_and_the_keyboard() {
        for (key, act) in [(k_ok(), Act::Submit), (k_cancel(), Act::Cancel)] {
            assert_eq!(action(&UiEvent::Click(key)), Some(act));
            assert_eq!(action(&UiEvent::Activate(key)), Some(act));
        }
        assert_eq!(action(&UiEvent::Activate(k_field())), Some(Act::Submit));
        assert_eq!(action(&UiEvent::Click(k_field())), None);
        assert_eq!(action(&UiEvent::Escape), Some(Act::Cancel));
    }

    #[test]
    fn a_paste_fills_the_field() {
        let mut d = Dialog::new(Prompt::default(), "a@b.c".into(), None, Answer::default());
        d.field.type_key(key('x'));
        d.field.type_key(InputEvent::Paste("pasted".into()));
        assert_eq!(d.field.len(), 7);
    }

    #[test]
    fn buffer_zeroed_after_reply() {
        let mut d = Dialog::new(Prompt::default(), "a@b.c".into(), None, Answer::default());
        for c in "hunter2".chars() {
            d.field.type_key(key(c));
        }
        let taken = d.field.take();
        assert!(
            d.field.is_empty(),
            "the field keeps nothing once the answer is taken"
        );
        let mut out = Vec::new();
        assert!(taken.write_to(&mut out).is_ok());
        assert_eq!(out, b"hunter2");
        // `Secret` is `Zeroizing`; dropping `taken` wipes its buffer.
    }
}
