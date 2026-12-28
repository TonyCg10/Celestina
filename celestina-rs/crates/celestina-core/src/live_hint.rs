//! The live notification contract between the suite's applications and the
//! shell's Island: the hint, the capability and the action keys.

/// The boolean hint of a `Notify` that is a live activity, with or without
/// the standard `value`: it lasts until it is closed or its sender leaves the
/// bus, and it is never a banner.
pub const HINT: &str = "x-celestina-live";

/// What `GetCapabilities` lists when the server knows [`HINT`]. Without it a
/// producer sends no live notification: each update would be a banner.
pub const CAPABILITY: &str = "x-celestina-live";

/// The action key that cancels the work.
pub const CANCEL: &str = "cancel";
/// The action key that pauses it.
pub const PAUSE: &str = "pause";
/// The action key that resumes it.
pub const RESUME: &str = "resume";
