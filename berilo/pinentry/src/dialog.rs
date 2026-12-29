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
fn k_ok() -> Key {
    Key::named("pin-ok")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Submit,
    Cancel,
}

fn action(ev: &UiEvent) -> Option<Act> {
    match *ev {
        UiEvent::Activate(key) if key == k_field() => Some(Act::Submit),
        UiEvent::Click(key) | UiEvent::Activate(key) if key == k_ok() => Some(Act::Submit),
        UiEvent::Click(key) | UiEvent::Activate(key) if key == k_cancel() => Some(Act::Cancel),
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

/// The answer the window leaves behind: the secret, or `None` (cancel).
pub type Answer = Arc<Mutex<Option<Secret>>>;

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

    pub fn options() -> WindowOptions {
        WindowOptions {
            app_id: "org.celestina.Berilo.Pinentry",
            title: copy::TITLE.to_owned(),
            size: SIZE,
            min_size: Some(SIZE),
            max_size: Some(SIZE),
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
            *answer = Some(self.field.take());
        }
        cx.quit();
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

impl App for Dialog {
    type Message = Msg;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let ts = &cx.theme.type_scale;
        let main = if self.prompt.kind == Some(crate::prompt::Kind::Master) {
            copy::UNLOCK
        } else {
            copy::CONTINUE
        };
        let mut col = view::col(Key::named("pin-card"))
            // The window's root: nothing above it would stretch it.
            .size(cx.size.0, cx.size.1)
            .fill(Role::Card)
            .padding(PAD)
            .gap(GAP)
            .child(view::icon(Key::named("pin-icon"), "lock", ICON).tint(Role::TextHi))
            .child(text(
                "pin-title",
                copy::TITLE,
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
        col.child(
            view::row(Key::named("pin-actions"))
                .gap(GAP)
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
                    main,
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
    use celestina_wayland::{InputEvent, Modifiers};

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
