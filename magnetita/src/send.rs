//! `--send`: sends with no window to the one connected device, or opens the
//! chooser when several are; the exit code says whether the send arrived.

use std::{path::PathBuf, process::ExitCode, sync::Arc, time::Duration};

use celestina_app::{
    controls::{button, ButtonKind},
    worker::{spawn_holding, Posts},
    App, AppCx, Sender, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_paint::{IconThemes, Role, TextStyle, Weight};
use celestina_tokens::{Density, Metrics, Roundness};
use celestina_ui::{view, Key};
use magnetita_client::send::{
    begin_chosen, failed, first_non_file, plan, run_chosen, wait_chosen, Chooser, Plan, SendRequest,
};
use taffy::{Dimension, LengthPercentageAuto};

use crate::{
    app::APP_ID,
    copy,
    source::{Action, Source},
};

/// The chooser's width (spec §Send).
const WIDTH: u32 = 420;
/// A device button's height. Token candidate.
const BUTTON_HEIGHT: f32 = 44.0;
/// Room for the title, the file names line and the status line, and the
/// gaps between rows; the buttons are added per device. Token candidate.
const FRAME_HEIGHT: f32 = 168.0;
/// The name of the worker that sends.
const THREAD_NAME: &str = "magnetita-send";

/// What a `--send` launch does once the daemon has answered.
#[derive(Debug)]
pub enum Step {
    /// Done, or refused: exit with this code and open no window.
    Exit(u8),
    /// Several devices: the window asks which.
    Choose(Chooser),
}

/// Runs `--send` up to the point a person must choose. Blocks on the bus,
/// before any window exists.
pub fn step(request: &SendRequest, source: &dyn Source) -> Step {
    if let Some(path) = first_non_file(&request.paths) {
        eprintln!("magnetita: not a file: {}", path.display());
        return Step::Exit(1);
    }
    let devices = match source.devices() {
        Ok(devices) => devices,
        Err(error) => {
            eprintln!("magnetita: cannot list the devices: {error}");
            return Step::Exit(1);
        }
    };
    let count = request.paths.len();
    match plan(
        devices
            .iter()
            .map(|device| (device.id.as_str(), device.connected)),
    ) {
        Plan::NoDevice => {
            eprintln!("magnetita: no device is connected");
            Step::Exit(1)
        }
        Plan::One(id) if request.dry_run => {
            println!("magnetita: would send {count} file(s) to the one connected device {id}");
            Step::Exit(0)
        }
        Plan::One(id) => match source.act(Action::SendFiles {
            device: id,
            paths: request.paths.clone(),
        }) {
            Ok(()) => Step::Exit(0),
            Err(error) => {
                eprintln!("magnetita: cannot send: {error}");
                Step::Exit(1)
            }
        },
        Plan::Choose if request.dry_run => {
            println!("magnetita: would ask which connected device takes {count} file(s)");
            Step::Exit(0)
        }
        Plan::Choose => Step::Choose(Chooser {
            devices: devices
                .into_iter()
                .filter(|device| device.connected)
                .map(|device| (device.id, device.name))
                .collect(),
            paths: request.paths.clone(),
        }),
    }
}

/// The exit code once the chooser's window is gone: any chosen send still
/// running finishes or fails first; 0 only when none failed (a cancel sent
/// nothing, so it is 0 too).
pub fn exit_status() -> u8 {
    wait_chosen();
    u8::from(failed())
}

/// [`exit_status`] as the process's code.
pub fn exit_code() -> ExitCode {
    ExitCode::from(exit_status())
}

/// How the chooser's window opens: 420 px wide, as tall as its buttons, and
/// that size only (`min_size` = `max_size`), so it floats as a small window.
pub fn window_options(
    devices: usize,
    files: usize,
    exit_after: Option<Duration>,
    metrics: bool,
) -> WindowOptions {
    // The window opens before any theme: the default look's gap.
    let gap = Metrics::of(Density::default(), Roundness::default())
        .spacing
        .md;
    let height = FRAME_HEIGHT + devices as f32 * (BUTTON_HEIGHT + gap);
    let size = (WIDTH, height.ceil() as u32);
    WindowOptions {
        app_id: APP_ID,
        title: copy::send::title(files),
        size,
        min_size: Some(size),
        max_size: Some(size),
        shortcuts: Vec::new(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    }
}

/// What a worker sends the chooser.
#[derive(Debug)]
pub enum Message {
    /// The chosen send finished.
    Sent(Result<(), String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Choosing,
    Sending,
    Failed(String),
}

/// What the chooser asks of its window.
pub trait Exit {
    fn quit(&mut self);
}

impl Exit for AppCx<'_> {
    fn quit(&mut self) {
        AppCx::quit(self);
    }
}

pub fn device_key(index: usize) -> Key {
    Key::indexed("magnetita-send-device", index as u64)
}

pub fn cancel_key() -> Key {
    Key::named("magnetita-send-cancel")
}

/// The chooser window: the files are chosen, the person picks the phone.
pub struct SendWindow {
    chooser: Chooser,
    source: Arc<dyn Source>,
    posts: Posts<Message>,
    state: State,
}

impl SendWindow {
    pub fn new(chooser: Chooser, source: Arc<dyn Source>) -> SendWindow {
        SendWindow {
            chooser,
            source,
            posts: Posts::new(),
            state: State::Choosing,
        }
    }

    /// The door the loop's setup connects, kept before the window moves
    /// into `run`.
    pub fn posts(&self) -> Posts<Message> {
        self.posts.clone()
    }

    /// Called once by the setup of `run`.
    pub fn connect(posts: &Posts<Message>, sender: Sender<Message>) {
        posts.connect(sender);
    }

    /// Sends the files to the device at `index`; the window shows the
    /// outcome and closes only when the files arrived.
    pub fn choose(&mut self, index: usize) -> bool {
        if self.state != State::Choosing {
            return false;
        }
        let Some((device, name)) = self.chooser.devices.get(index).cloned() else {
            return false;
        };
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        let paths: Vec<PathBuf> = self.chooser.paths.clone();
        let source = Arc::clone(&self.source);
        begin_chosen();
        let started = spawn_holding(THREAD_NAME, (), delivery, move |post| {
            let result = run_chosen(|| source.act(Action::SendFiles { device, paths }));
            // A window that is gone has nobody to tell.
            let _ = post(Message::Sent(result));
        });
        if let Err(error) = started {
            eprintln!("magnetita: no thread to send {name}: {error}");
            // The count the worker would have lowered.
            let _ = run_chosen(|| Err("no thread".to_owned()));
            self.state = State::Failed(error.to_string());
        } else {
            self.state = State::Sending;
        }
        true
    }

    /// What a worker said; true when the window changed.
    pub fn update(&mut self, message: Message, out: &mut dyn Exit) -> bool {
        let Message::Sent(result) = message;
        match result {
            Ok(()) => {
                out.quit();
                false
            }
            Err(error) => {
                eprintln!("magnetita: cannot send: {error}");
                self.state = State::Failed(error);
                true
            }
        }
    }

    /// An event; true when the window changed.
    pub fn on_event(&mut self, ev: &UiEvent, out: &mut dyn Exit) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == cancel_key() {
                    return self.cancel(out);
                }
                (0..self.chooser.devices.len())
                    .find(|index| device_key(*index) == *key)
                    .is_some_and(|index| self.choose(index))
            }
            UiEvent::Escape => self.cancel(out),
            _ => false,
        }
    }

    fn cancel(&mut self, out: &mut dyn Exit) -> bool {
        // While the files go, closing would drop the answer.
        if self.state != State::Sending {
            out.quit();
        }
        false
    }

    /// The window's content.
    pub fn content(&self, cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let style = |size: f32, weight: Weight, role: Role| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let margin = cx.theme.metrics.window_margin;
        let width = (cx.size.0 - 2.0 * margin).max(0.0);
        let names: Vec<String> = self
            .chooser
            .paths
            .iter()
            .map(|path| {
                path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                )
            })
            .collect();
        let mut page = view::col(Key::named("magnetita-send"))
            .size(cx.size.0, cx.size.1)
            .padding(margin)
            .gap(cx.theme.spacing.md)
            .child(
                view::text(
                    Key::named("magnetita-send-title"),
                    &copy::send::title(self.chooser.paths.len()),
                    style(scale.title, Weight::Semibold, Role::TextHi),
                )
                .max_width(width),
            )
            .child(
                view::text(
                    Key::named("magnetita-send-files"),
                    &names.join(", "),
                    style(scale.caption, Weight::Regular, Role::TextLo),
                )
                .elide_middle()
                .max_width(width),
            );
        let busy = self.state != State::Choosing;
        for (index, (_, name)) in self.chooser.devices.iter().enumerate() {
            page = page.child(tall(button(
                device_key(index),
                &copy::send::to_device(name),
                ButtonKind::Normal,
                !busy,
                cx,
            )));
        }
        match &self.state {
            State::Choosing => {}
            State::Sending => {
                page = page.child(view::text(
                    Key::named("magnetita-send-status"),
                    crate::copy::devices::SENDING,
                    style(scale.body, Weight::Regular, Role::TextLo),
                ));
            }
            State::Failed(error) => {
                page = page.child(
                    view::text(
                        Key::named("magnetita-send-status"),
                        &crate::copy::devices::send_failed(error),
                        style(scale.body, Weight::Regular, Role::Danger),
                    )
                    .max_width(width),
                );
            }
        }
        let label = if matches!(self.state, State::Failed(_)) {
            copy::send::CLOSE
        } else {
            copy::send::CANCEL
        };
        page.child(tall(button(
            cancel_key(),
            label,
            ButtonKind::Cancel,
            self.state != State::Sending,
            cx,
        )))
    }
}

fn tall(mut node: View) -> View {
    node.style.size.width = Dimension::percent(1.0);
    node.style.min_size.height = LengthPercentageAuto::length(BUTTON_HEIGHT);
    node
}

impl App for SendWindow {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.content(cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.on_event(&ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        if self.update(msg, cx) {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

/// Runs the chooser's window until it closes.
///
/// # Errors
///
/// The window could not run.
pub fn run_chooser(
    chooser: Chooser,
    source: Arc<dyn Source>,
    exit_after: Option<Duration>,
    metrics: bool,
) -> Result<(), celestina_app::AppError> {
    let options = window_options(
        chooser.devices.len(),
        chooser.paths.len(),
        exit_after,
        metrics,
    );
    let window = SendWindow::new(chooser, source);
    let posts = window.posts();
    celestina_app::run(window, options, move |sender| {
        SendWindow::connect(&posts, sender.clone());
    })
    .map(|_| ())
}
