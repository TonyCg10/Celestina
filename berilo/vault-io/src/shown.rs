//! What the vault panel draws and what a click in it asks.

/// What a click in the panel asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultClick {
    Toggle,
    Unlock,
    Lock,
    Row(usize),
    Confirm,
    Copy(usize),
    Code(usize),
    FillCode,
}

/// The panel's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// Off, with the reason line.
    Off(&'static str),
    Locked,
    /// An unlock or a read runs.
    Busy,
    List,
}

/// What the panel draws, rebuilt by the window from its vault model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelShown {
    pub site: String,
    pub body: Body,
    /// Name and user per row.
    pub rows: Vec<(String, String)>,
    pub fillable: bool,
    /// Why nothing is filled here (a copy string).
    pub refusal: Option<String>,
    pub confirm: Option<String>,
    pub offline: bool,
    pub notice: Option<&'static str>,
    pub code: Option<String>,
}
