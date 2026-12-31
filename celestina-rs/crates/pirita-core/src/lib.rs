//! Pirita's domain, free of any window: programs, prefixes, runners, settings
//! and the bottle file store. Grows chunk by chunk (plan `2026-12-20-pirita-plan.md`).

pub mod activity;
pub mod bottle;
pub mod catalogue;
pub mod dropped;
pub mod edit;
pub mod ids;
pub mod import;
pub mod launch;
pub mod program;
pub mod runner;
pub mod sandbox;
pub mod settings;
pub mod store;
pub mod version;

pub use activity::{
    Activity, ActivitySource, Failure, Listing, Live, NoActivity, PlayTotals, ScriptFault,
    ScriptMoment,
};
pub use bottle::{Bottle, Dependency, DependencySource};
pub use dropped::{DropPlace, DropQueue};
pub use edit::{
    apply_bottle_edit, apply_edit, program_name, BottleEdit, Edit, Table, DEFAULT_VIRTUAL_DESKTOP,
    PROGRAM_NAME_MAX,
};
pub use ids::{BottleSlug, InvalidSlug, ProgramId};
pub use program::{CoverOrigin, Home, InvalidHome, ListSection, Program};
pub use runner::RunnerId;
pub use sandbox::{check_folder, merge_folders, migrated_folders, Folder, FolderRefusal};
pub use settings::{
    output_name_ok, parse_entry, resolve, BaseSettings, ControllerMode, Effective, EntryError,
    Field, Gamescope, ProgramSettings, Setting, Sync, Version,
};
pub use store::{load, save, BottleFile, StoreError, MAX_FILE_BYTES, SCHEMA};
pub use version::{downgrade, VersionError, WineVersion};
