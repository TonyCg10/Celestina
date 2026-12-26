//! The helper's fixed log and failure texts. Technical English only: the
//! helper speaks typed events and the window owns every word a person reads.

pub const NOT_ROOT: &str = "malaquita-helper must run as root through pkexec";
pub const NO_CALLER: &str = "PKEXEC_UID is missing or not a number";
pub const NOT_UTF8_ARGUMENT: &str = "an argument is not valid UTF-8";
pub const IMPORT_KEY_REFUSED: &str =
    "a package signing key is missing; Malaquita never imports keys, fix the keyring in a terminal";
pub const QUESTION_TIMED_OUT: &str = "no answer within the question deadline; cancelling";
pub const NOTHING_TO_DO: &str = "there is nothing to do";
pub const NO_ORPHANS: &str = "there are no orphaned packages";
pub const SESSION_IDLE: &str = "the AUR session was idle too long; closing";
pub const PARTIAL_UPGRADE: &str =
    "the system is behind its sync databases; installing now would be a partial upgrade";
pub const XFER_COMMAND_IGNORED: &str = "XferCommand is ignored; libalpm's own downloader is used";
pub const KERNEL_OWNER_UNKNOWN: &str = "no installed package owns the running kernel's modules";
pub const FOREIGN_MAKEDEPS: &str = "the session did not install these packages as dependencies";
pub const SETSID_FAILED: &str = "setsid failed; the helper keeps its session";
