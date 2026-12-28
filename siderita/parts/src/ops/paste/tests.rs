//! The paste plan and one paste's write (Qt `controller/paste.rs` tests,
//! moved): a cut into its own folder, a copy beside itself, and a replace
//! that would trash its own source.

use std::{fs, path::PathBuf};

use celestina_core::CancellationToken;

use super::{bytes_to_write, paste_one, plan_paste, ConflictStrategy, Outcome};

/// A scratch folder, removed on drop (also when an assert fails).
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(label: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!(
        "siderita-paste-{label}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = fs::remove_dir_all(&dir);
    assert!(fs::create_dir_all(&dir).is_ok());
    Scratch(dir)
}

fn folder_with_one_file(label: &str) -> (Scratch, PathBuf) {
    let folder = scratch(label);
    let entry = folder.0.join("nota.txt");
    assert!(fs::write(&entry, b"x").is_ok());
    (folder, entry)
}

#[test]
fn a_cut_into_its_own_folder_is_dropped_and_reported() {
    let (folder, entry) = folder_with_one_file("cut-self");
    let plan = plan_paste(vec![entry.clone()], &folder.0, true);
    assert!(plan.sources.is_empty());
    assert_eq!(plan.same_folder_cuts, vec![entry]);
}

#[test]
fn the_same_entry_copied_into_its_own_folder_is_a_duplicate_not_a_collision() {
    let (folder, entry) = folder_with_one_file("copy-self");
    let plan = plan_paste(vec![entry], &folder.0, false);
    assert_eq!(plan.decisions, vec![Some(ConflictStrategy::KeepBoth)]);
    assert!(plan.colliding.is_empty());
}

/// Replacing `a/x` with `a/x/x` would trash the source with its holder: the
/// domain refuses before anything moves, and a cut source stays held.
#[test]
fn replacing_a_folder_that_holds_the_source_is_refused_and_touches_nothing() {
    let folder = scratch("replace-ancestor");
    let holder = folder.0.join("x");
    assert!(fs::create_dir(&holder).is_ok());
    let source = holder.join("x");
    assert!(fs::write(&source, b"inner").is_ok());
    for cut in [false, true] {
        let mut outcome = Outcome::default();
        paste_one(
            &source,
            &folder.0,
            cut,
            ConflictStrategy::Replace,
            &CancellationToken::new(),
            &mut |_| {},
            &mut outcome,
        );
        assert_eq!(outcome.failures.len(), 1);
        assert!(outcome.conflict_touched);
        assert_eq!(fs::read(&source).unwrap_or_default(), b"inner");
        assert!(holder.is_dir(), "the holder was not trashed");
        let expected: Vec<PathBuf> = if cut {
            vec![source.clone()]
        } else {
            Vec::new()
        };
        assert_eq!(outcome.unmoved, expected);
    }
}

#[test]
fn a_copy_adds_up_the_bytes_of_folders_and_skipped_sources_count_none() {
    let folder = scratch("sizing");
    let token = CancellationToken::new();
    let (src, dest) = (folder.0.join("src"), folder.0.join("dest"));
    assert!(fs::create_dir_all(src.join("deep")).is_ok());
    assert!(fs::create_dir(&dest).is_ok());
    assert!(fs::write(src.join("a"), [0u8; 10]).is_ok());
    assert!(fs::write(src.join("deep/b"), [0u8; 5]).is_ok());
    let single = folder.0.join("single");
    assert!(fs::write(&single, [0u8; 7]).is_ok());
    let keep = [ConflictStrategy::KeepBoth, ConflictStrategy::KeepBoth];
    let both = vec![src.clone(), single.clone()];
    assert_eq!(bytes_to_write(&both, &dest, false, &keep, &token), Some(22));
    // A cut inside one volume is a rename: nothing is written.
    assert_eq!(bytes_to_write(&both, &dest, true, &keep, &token), Some(0));
    assert!(fs::write(dest.join("single"), b"x").is_ok());
    let skip = [ConflictStrategy::KeepBoth, ConflictStrategy::Skip];
    assert_eq!(bytes_to_write(&both, &dest, false, &skip, &token), Some(15));
    assert_eq!(
        bytes_to_write(&[folder.0.join("gone")], &dest, false, &keep, &token),
        None
    );
    token.cancel();
    assert_eq!(bytes_to_write(&both, &dest, false, &keep, &token), None);
}
