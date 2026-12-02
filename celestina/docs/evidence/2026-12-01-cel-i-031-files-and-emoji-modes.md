# Evidence: the launcher's files and emoji modes and its loader (CEL-I-031)

- **Date:** 2026-12-01
- **Scope:** `celestina:` unit `CEL-I-031`, a milestone unit stacked on `CEL-I-030`;
  `celestina/src/launcher/{state,view,mod,lookup,search/mod}.rs`, `celestina/src/app.rs`,
  `celestina/src/message.rs` and `celestina/src/copy.rs`.
- **Environment:** worktree `celestina-CEL-I-031`, shared target dir of `scripts/worktree.sh`;
  debug profile.
- **Artifact:** not built here: the landing builds it.

The unit wires the sources of `CEL-I-030`: `/b` asks the file search worker and opens the
chosen path, `/e` lists the emoji table and copies the chosen emoji, and a loader replaces the
pill's magnifier while a file search is pending. The design is
`docs/superpowers/specs/2026-12-01-celestina-global-search-design.md` and the plan
`docs/superpowers/plans/2026-12-01-celestina-global-search-plan.md`.

The author approved the preview, variant B, on 2026-12-01:
<https://claude.ai/artifact/P7DBYgpw6d1D1Kwb7TVv6n>.

## Procedure

```sh
cd celestina
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p celestina launcher::
cargo test --workspace --locked
cd ..
bash scripts/check-architecture-contract.sh
python3 scripts/check-language-contract.py
bash scripts/check-documentation-contract.sh
```

## Result

- **Exit:** every command 0. `launcher::`: 251 passed, 0 failed, 1 ignored. The workspace: 3905
  passed, 0 failed, 3 ignored, summed over 49 result lines.
- **Observed:** the tests of the plan pass, over a temporary tree or with results injected
  through `files_news`; no test walks the real home:
  - entering the mode with a query asks the worker once and shows the help line, or an empty
    line while the first answer is under 150 ms away; the current answer becomes rows and
    Enter returns `OpenPath`;
  - news of an older (or a later) generation, or arriving after the mode was left, is ignored;
  - arriving rows keep the selected row by its path, and drop the ring when it is gone;
  - the loader is absent at 149 ms, present at 150 ms and has turned half a turn at 450 ms
    (steps of 15 degrees); a key typed meanwhile keeps the wait and the loader; a worker whose
    thread has ended is given up at 5 s (the searching state and the loader go, the plain "no
    results" line shows), a live one never; a late answer of the current query still shows;
    an answer of another search token with the same generation is ignored; rows the new query
    no longer names are dropped at once and Enter does nothing on them; reduced motion keeps
    the loader at 0 degrees and asks for no frame between the two deadlines;
  - the selector, and the default search, never start the worker;
  - `/e corazon` then Enter returns `Copy` with the red heart, says copied and finishes 350 ms
    later; without the clipboard duty it does nothing; an empty emoji query lists the whole
    table;
  - the view builds a file row by kind (five glyphs), an emoji row (20 px text in a 24 px box,
    its name, the copy word, a check and the copied word once copied) and the pill's loader.
- **Component record:** `lookup.rs` owns the worker, the last query and its generation and the
  pending clock; the state owns the hits and the phase (`FilesPhase`), so rows and notes stay
  pure. `LauncherState::adopt` is the one place where new rows meet the selection, shared by
  `refresh` and the arriving hits. The notify closure holds one `Sender<Message>` and only
  posts `Message::LauncherFiles`.
- **Review:** 1 round (Opus, read only): 5 findings fixed (the loader has its own node and the magnifier is never turned back by the spring; a key keeps the oldest wait and only a dead worker is given up; each launcher's answers carry their own search token; rows the new query no longer names go at once; a long doc line), 1 deferred (the loader redraws at the compositor's rate for at most 5 s; it needs a spinner node in celestina-ui).

## Limits

- Not seen on screen: no nest, no smoke in the session, by the author's fast lane of
  2026-11-30. The loader's turn, its cadence and the emoji glyphs' rendering were not seen.
- `View::rotate` turns on the tree's slow spring, so a loader rebuilt every 37.5 ms keeps the
  tree animating: while it shows, the launcher draws at the compositor's rate, not only on its
  own 33 ms deadline. It shows after 150 ms pending, for as long as the worker is alive and
  has not answered.
- A worker that dies after the 5 s are over is noticed at the next frame or key, not by a
  deadline of its own.
- The real home was never walked; a real search over it, and the deadline at 5 s against a real
  slow disk, are for the author (`VAL-CEL-I-031`).
- `loader-circle` and `smile` are `STYLE-ICONS-6`'s files and are not in this branch: no test
  paints them, and they resolve once the branch is rebased on main.
- The home is read from `$HOME` (absolute only): `celestina_core::xdg` keeps its own copy of
  that read private, and making it public would touch another project.
- Only the `launcher::` tests and the workspace run ran in the session; the landing runs the
  smoke.

## Follow-up

- A spinner node in `celestina-ui`, drawn on the ambient deadline, so the loader no longer
  keeps the tree animating at the compositor's rate.
- The emoji mode builds one row per entry for an empty query (1570); only the rows near the view
  are built as nodes, but the row list is cloned on each keystroke.

## Landing

- **Base revision:** `c26f59c01919b89e952a397177e9a1d6d81c5459`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:9a1ab0e1b3ea8f591517745e7e1f8f21b068e8f92b733e6ebdb4394791cea5bf, verification_fingerprint sha256:fba77c1c89373ff4b4458c37a5292519c89766b08e401071819b064340ab0a49
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
