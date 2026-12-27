//! The screen share's output chooser: what `selenita --pick-output`, the
//! ScreenCast portal's `chooser_cmd`, does when no focused recording left a
//! request. It asks which monitor to share.
//!
//! Consent: standard output carries `Monitor: <name>` only after the person
//! chose a monitor and pressed the share button, and niri still lists that
//! monitor. Every other end (cancel, Escape, a closed window, a niri or
//! window error, no outputs) prints nothing and exits 1, which the portal's
//! backend reads as declined. Nothing is preselected and nothing is picked
//! by default.
//!
//! The window claims no bus name. The monitors' pictures are taken before it
//! maps, into a private folder of the runtime folder removed before the
//! answer is printed.

pub mod layout;
pub mod view;

#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
    time::Duration,
};

use celestina_app::{
    controls::ThumbState, mode::Mode, pictures::Loader, App, AppCx, ImageCx, Key, UiEvent, View,
    ViewCx, WindowOptions,
};
use celestina_app_pieces::{cancel_key, confirm_key};
use celestina_core::xdg;
use celestina_paint::IconThemes;
use celestina_ui::{KeyMods, ListKey};
use selenita_core::{
    niri::Output,
    pick::{is_output_name, PickRequest, CHOOSER_PREFIX},
    Target,
};
use selenita_engine::{backend, picker};

use crate::{
    app::{BUS_NAME, FAKE_VARIABLE},
    copy,
    history::Wake,
};

/// The prefix of the chooser's keys.
pub const PREFIX: &str = "selenita-share";

/// The window's size with the monitors in one row, and with one over
/// another. Fixed, so the compositor floats it. Token candidates: no token
/// names a window size.
const ONE_ROW: (u32, u32) = (560, 420);
const STACKED: (u32, u32) = (560, 560);

/// The longest side a monitor's picture is decoded at: twice the widest it is
/// drawn.
const DECODE_SIDE: u32 = 384;

/// The monitor that stands for the node, by its place in niri's list.
pub fn tile_key(at: usize) -> Key {
    Key::indexed("selenita-share-screen", at as u64)
}

/// The share button.
pub fn share_key() -> Key {
    confirm_key(PREFIX)
}

/// How the person ended the question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// They chose this output and pressed the share button.
    Output(String),
    /// Anything else.
    #[default]
    Cancelled,
}

/// One monitor of the chooser.
pub struct Screen {
    pub output: Output,
    /// Its picture's state: [`ThumbState::Failed`] when none could be taken.
    pub thumb: ThumbState,
}

/// What the window's sources send to it.
#[derive(Debug)]
pub enum Message {
    /// The loop runs: the focus goes to `Cancel`.
    Shown,
    /// A picture was decoded.
    Pictures,
}

/// What the window does after an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    None,
    Redraw,
    /// Move the focus to this node and draw again.
    Focus(Key),
    /// Close the window: the answer is settled.
    Close,
}

/// The chooser's window.
pub struct Chooser {
    screens: Vec<Screen>,
    chosen: Option<usize>,
    /// Read by the caller once the window has gone.
    choice: Rc<RefCell<Choice>>,
    loader: Loader,
    wake: Wake,
}

impl Chooser {
    /// A chooser of `outputs`, each with the picture `shots` took of it (in
    /// the same order), decoded by `loader`.
    pub fn new(outputs: Vec<Output>, shots: Vec<Option<PathBuf>>, mut loader: Loader) -> Chooser {
        let wake = Wake::default();
        let ring = wake.clone();
        loader.set_wake(move || ring.call());
        let mut shots = shots.into_iter();
        let screens = outputs
            .into_iter()
            .enumerate()
            .map(|(at, output)| {
                let thumb = match shots.next().flatten() {
                    Some(path) => {
                        loader.request(at as u64, path, decode_size(&output));
                        ThumbState::Loading
                    }
                    None => ThumbState::Failed,
                };
                Screen { output, thumb }
            })
            .collect();
        Chooser {
            screens,
            chosen: None,
            choice: Rc::default(),
            loader,
            wake,
        }
    }

    pub fn screens(&self) -> &[Screen] {
        &self.screens
    }

    pub fn outputs(&self) -> Vec<Output> {
        self.screens
            .iter()
            .map(|screen| screen.output.clone())
            .collect()
    }

    /// The chosen monitor's place; none until the person chooses one.
    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// Where the answer lands, which outlives the window.
    pub fn choice(&self) -> Rc<RefCell<Choice>> {
        Rc::clone(&self.choice)
    }

    /// What a click, a key or Escape does.
    pub fn react(&mut self, ev: &UiEvent) -> Step {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.press(*key),
            UiEvent::Escape => Step::Close,
            UiEvent::Key(from, arrow, mods) if *mods == KeyMods::default() => {
                self.arrow(*from, *arrow)
            }
            _ => Step::None,
        }
    }

    fn press(&mut self, key: Key) -> Step {
        if key == cancel_key(PREFIX) {
            return Step::Close;
        }
        if key == share_key() {
            // The button takes no input with nothing chosen; this holds it
            // for any other source of the event.
            let Some(screen) = self.chosen.and_then(|at| self.screens.get(at)) else {
                return Step::None;
            };
            *self.choice.borrow_mut() = Choice::Output(screen.output.name.clone());
            return Step::Close;
        }
        match (0..self.screens.len()).find(|&at| tile_key(at) == key) {
            Some(at) => {
                self.chosen = Some(at);
                Step::Redraw
            }
            None => Step::None,
        }
    }

    /// What a message of the loop does.
    pub fn on_message(msg: &Message) -> Step {
        match msg {
            Message::Shown => Step::Focus(cancel_key(PREFIX)),
            Message::Pictures => Step::Redraw,
        }
    }

    /// An arrow chooses the monitor that way from the focused or chosen one
    /// and takes the focus to it; with neither, the first or the last in
    /// niri's left-to-right order. It never shares.
    fn arrow(&mut self, from: Key, arrow: ListKey) -> Step {
        let forward = match arrow {
            ListKey::Right | ListKey::Down => true,
            ListKey::Left | ListKey::Up => false,
            _ => return Step::None,
        };
        let focused = (0..self.screens.len()).find(|&at| tile_key(at) == from);
        let to = match (focused, self.chosen) {
            (Some(at), _) => layout::neighbour(&self.outputs(), at, arrow),
            (None, Some(at)) => Some(at),
            (None, None) if forward => (!self.screens.is_empty()).then_some(0),
            (None, None) => self.screens.len().checked_sub(1),
        };
        match to {
            Some(at) => {
                self.chosen = Some(at);
                Step::Focus(tile_key(at))
            }
            None => Step::None,
        }
    }

    fn apply(step: Step, cx: &mut AppCx<'_>) {
        match step {
            Step::None => {}
            Step::Redraw => cx.redraw(),
            Step::Focus(key) => {
                cx.focus(key);
                cx.redraw();
            }
            Step::Close => cx.quit(),
        }
    }
}

impl App for Chooser {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::window(self, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let step = self.react(&ev);
        Self::apply(step, cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        Self::apply(Self::on_message(&msg), cx);
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        for (at, state) in self.loader.poll(cx) {
            if let Some(screen) = self.screens.get_mut(at as usize) {
                screen.thumb = state;
            }
        }
    }
}

/// The size `output`'s picture is decoded at, in its own shape.
fn decode_size(output: &Output) -> (u32, u32) {
    let (w, h) = (output.logical.w.max(1), output.logical.h.max(1));
    let side = |length: u32| {
        let scaled = u64::from(length) * u64::from(DECODE_SIDE) / u64::from(w.max(h));
        u32::try_from(scaled).map_or(DECODE_SIDE, |scaled| scaled.max(1))
    };
    (side(w), side(h))
}

/// Removes the picture folders in `parent` of choosers that are gone: a
/// signal ends one before [`Shots`] is dropped. Only a real folder named
/// `choose-<pid>` is touched; a link is neither followed nor removed.
fn sweep(parent: &Path, alive: impl Fn(u32) -> bool) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let pid = name
            .to_str()
            .and_then(|name| name.strip_prefix("choose-"))
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|digits| digits.parse::<u32>().ok());
        // `file_type` is the entry's own: a link is not a folder here.
        let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if let Some(pid) = pid.filter(|&pid| folder && !alive(pid)) {
            if let Err(error) = std::fs::remove_dir_all(entry.path()) {
                eprintln!("selenita: old pictures were not removed: {error} ({pid})");
            }
        }
    }
}

/// The pictures' own folder in the runtime folder, removed when dropped.
struct Shots(PathBuf);

impl Shots {
    /// `None`, said on stderr, without a private folder to write to.
    fn new() -> Option<Shots> {
        let made = xdg::runtime_dir().and_then(|runtime| {
            let parent = runtime.join("selenita");
            xdg::ensure_private_dir(&parent)?;
            sweep(&parent, |pid| {
                Path::new("/proc").join(pid.to_string()).exists()
            });
            let own = parent.join(format!("choose-{}", std::process::id()));
            xdg::ensure_private_dir(&own)?;
            Ok(own)
        });
        made.map_err(|error| eprintln!("selenita: no folder for the pictures: {error}"))
            .ok()
            .map(Shots)
    }
}

impl Drop for Shots {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("selenita: the pictures were not removed: {error}");
        }
    }
}

/// One picture per output in `folder`, each on a thread and an engine
/// backend of its own; `None` for one that could not be taken.
fn shoot(outputs: &[Output], folder: &Path, fake: bool) -> Vec<Option<PathBuf>> {
    std::thread::scope(|scope| {
        let taken: Vec<_> = outputs
            .iter()
            .enumerate()
            .map(|(at, output)| {
                let path = folder.join(format!("{at}.png"));
                scope.spawn(move || {
                    let target = Target::Screen {
                        output: output.name.clone(),
                    };
                    match backend::make(fake).grab(&target, &path) {
                        Ok(()) => Some(path),
                        Err(error) => {
                            eprintln!("selenita: no picture of {}: {error}", output.name);
                            None
                        }
                    }
                })
            })
            .collect();
        taken
            .into_iter()
            .map(|thread| thread.join().ok().flatten())
            .collect()
    })
}

/// The line that answers the portal: the fresh request's, with no question,
/// else what `ask` got from the person.
pub fn answer(fresh: Option<PickRequest>, ask: impl FnOnce() -> Option<String>) -> Option<String> {
    fresh.map_or_else(ask, |request| Some(request.chooser_line()))
}

/// Asks the person which of niri's outputs to share; `show` runs the window.
/// `Some` only when they chose one, pressed the share button and niri still
/// lists it. Blocks; `outputs` is asked before the window and after it.
pub fn ask(
    mut outputs: impl FnMut() -> Result<Vec<Output>, String>,
    shoot: impl FnOnce(&[Output]) -> Vec<Option<PathBuf>>,
    show: impl FnOnce(Chooser) -> Result<(), String>,
) -> Option<String> {
    let mut listed = || -> Option<Vec<Output>> {
        let mut list = outputs()
            .map_err(|error| eprintln!("selenita: no outputs to offer: {error}"))
            .ok()?;
        // A name that would not stay one line cannot be answered.
        list.retain(|output| is_output_name(&output.name));
        Some(list)
    };
    let offered = listed()?;
    if offered.is_empty() {
        eprintln!("selenita: no outputs to offer");
        return None;
    }
    let shots = shoot(&offered);
    let chooser = Chooser::new(offered, shots, Loader::new(2));
    let choice = chooser.choice();
    show(chooser)
        .map_err(|error| eprintln!("selenita: the chooser's window failed: {error}"))
        .ok()?;
    let Choice::Output(name) = choice.take() else {
        return None;
    };
    if !listed()?.iter().any(|output| output.name == name) {
        eprintln!("selenita: {name} is gone, nothing is shared");
        return None;
    }
    Some(format!("{CHOOSER_PREFIX}{name}"))
}

/// How the chooser's window opens for these monitors: a fixed size, which
/// the compositor floats.
pub fn window_options(
    outputs: &[Output],
    exit_after: Option<Duration>,
    metrics: bool,
) -> WindowOptions {
    let stacked = layout::rows(outputs).iter().any(|&row| row > 0);
    let size = if stacked { STACKED } else { ONE_ROW };
    WindowOptions {
        app_id: BUS_NAME,
        title: copy::SHARE_TITLE.to_owned(),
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

/// Runs the chooser's window until it closes.
fn show(chooser: Chooser, exit_after: Option<Duration>, metrics: bool) -> Result<(), String> {
    let options = window_options(&chooser.outputs(), exit_after, metrics);
    let wake = chooser.wake.clone();
    let summary = celestina_app::run(chooser, options, |sender| {
        let pictures = sender.clone();
        wake.connect(move || {
            // A loop that is gone has nobody to tell.
            let _ = pictures.send(Message::Pictures);
        });
        let _ = sender.send(Message::Shown);
    })
    .map_err(|error| error.to_string())?;
    if let Some(summary) = summary {
        eprintln!("{summary}");
    }
    Ok(())
}

/// The portal's whole question, from the request to the printed line.
pub fn run(exit_after: Option<Duration>, metrics: bool) -> ExitCode {
    let line = answer(picker::answer_request(), || {
        let fake = Mode::from_env(FAKE_VARIABLE) == Mode::Fake;
        let mut session = backend::make(fake);
        let folder = Shots::new();
        ask(
            || session.outputs().map_err(|error| error.to_string()),
            |outputs| {
                folder
                    .as_ref()
                    .map_or_else(Vec::new, |folder| shoot(outputs, &folder.0, fake))
            },
            |chooser| show(chooser, exit_after, metrics),
        )
        // The pictures go with `folder`, before the line is printed.
    });
    let Some(line) = line else {
        return ExitCode::FAILURE;
    };
    let mut out = std::io::stdout().lock();
    match writeln!(out, "{line}").and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("selenita: cannot answer the portal: {error}");
            ExitCode::FAILURE
        }
    }
}
