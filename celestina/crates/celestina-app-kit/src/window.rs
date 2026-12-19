//! The second toplevel windows of an app: their ids, what one opens as,
//! whether it carries controls, and the raw input it hands the app otherwise.

/// A second toplevel window of the app (`AppCx::open_window`, which numbers them): the name
/// it is drawn, fed and closed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

/// What a second window opens as: the main window's app id, with this
/// title and size (logical px).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SecondWindowSpec {
    pub title: String,
    /// Logical size used until the compositor configures another.
    pub size: (u32, u32),
    /// The smallest logical size the window accepts, if any.
    pub min_size: Option<(u32, u32)>,
    pub input: WindowInput,
}

/// How a second window's input reaches the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowInput {
    /// Unmapped, to `App::window_input` (a phone mirror).
    #[default]
    Raw,
    /// Through its view's controls as the main window's: hover, focus, keys,
    /// text fields with the input method, and its own dialog, menu and
    /// notice; its events reach `App::window_event`.
    Controls,
}

/// Where the pointer is on a second window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    /// It entered or moved.
    Motion,
    /// It left the window.
    Leave,
}

/// Input on a second window, in its logical px (`App::window_input`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RawInput {
    Pointer {
        x: f32,
        y: f32,
        phase: PointerPhase,
    },
    /// A press or release of the Linux button code `button`.
    Button {
        button: u32,
        pressed: bool,
        x: f32,
        y: f32,
    },
    /// A wheel or touchpad scroll, in logical px.
    Wheel {
        dx: f32,
        dy: f32,
        x: f32,
        y: f32,
    },
    /// A press or release of the key that produced the xkb keysym
    /// `keysym`; repeats are not sent.
    Key {
        keysym: u32,
        pressed: bool,
    },
}
