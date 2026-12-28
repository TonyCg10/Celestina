//! Pirita's sandbox: which folders a program may see, and the `bwrap` command that shows it only those.

mod bwrap;
mod folders;

pub use bwrap::{wrap, Display, SandboxSpec, WineBinds};
pub use folders::{check_folder, merge_folders, migrated_folders, Folder, FolderRefusal};
