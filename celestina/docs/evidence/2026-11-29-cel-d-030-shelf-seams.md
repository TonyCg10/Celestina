# Evidence: the seams the window shelf needs (CEL-D-030)

- **Date:** 2026-11-30
- **Scope:** `celestina:` unit `CEL-D-030`: ordinary unit, kind maintenance,
  nothing visible, no preview needed. The seams the shelf of minimized windows
  (`CEL-D-031`) is built on: a tilted picture in the painter, an anchoring to
  the whole left edge, the bake of a window picture, a capture worker with two
  askers, and niri's shelf event, drop-anchor actions and tile-size memory.
- **Environment:** worktree `celestina-CEL-D-030`, from `origin/main`
  `a7d4f8c9`; the checks below ran at `4da70bcc`, the unit's head before this
  evidence commit. Rust 1.97.1 (`celestina/rust-toolchain.toml`). Nested niri
  26.04 `v26.04-70-g616541b1`, the installed patched build
  (`~/.local/lib/celestina/niri --version` and the nest's own version query
  agree). One output, 628 x 672 logical px at scale 1.5.
- **Artifact:** release `celestina` built from `4da70bcc` in the private Cargo
  target `~/.cache/cel-d-030-tgt`. Not installed and not deployed.

## Procedure

### Builds

From `celestina/` at `4da70bcc`, in a plain shell, with
`CARGO_TARGET_DIR=~/.cache/cel-d-030-tgt`:

- `cargo build --release --locked --bin celestina`
- `cargo build --release --locked -p celestina-lock -p celestina-lock-verify`
- `cargo build --release --locked --example fake-mpris-player`
- `cargo build --release --locked --offline --example fake_system_bus`

The fast checks (`cargo fmt`, `clippy`, `test`) were run by the implementers
and the session, not by the task that ran the nest.

### Smoke

`timeout -k 60 2700 sh env-run.sh sh scripts/smoke.sh --binary
<target>/release/celestina --only bar,overview,phone`, where `env-run.sh` is
the kit's `env -i` wrapper: private home, fake `wpctl` and `pactl`,
`CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, no system bus. It waited for the
host-wide nest lock, held by another session's nest, then ran.

### Nest probe

One nest, through `scripts/dev-session.sh --own-bus --monitor none --scale 1.5
--once --probe` inside `scripts/nest-run.sh`'s host lock, under `env -i` with
the same private home and fakes, a guard that aborts when the display, socket
or bus is the host's, and `RUST_LOG=info,celestina=debug`. The installed
patched niri ran, with no override. The nest ended through `celestina quit`
from inside the probe, so no signal was sent.

- **Pointer.** The virtual pointer (`zwlr_virtual_pointer_v1`): right click on
  the workspaces piece opens the menu. Escape comes from `wtype` on the nest's
  display.
- **Windows.** Small GTK 4 programs painted one colour with a darker top band
  and a white bottom band, titles starting with `TT-`. Workspace 1: red and
  green. Workspace 2: blue. Workspace 3: two windows whose app ids a nest
  window rule blocks out of `screencast` and `screen-capture`.
- **Captures.** `grim` on the nest's display only, cropped to the menu. The
  colour checks read the menu's pixels in memory and print only yes or no.
- **Log.** The shell's output and error files of the run.

## Result

- Baseline at `a7d4f8c9`, before any edit, `cargo test --workspace --locked`, exit 0 in both:
  `celestina/` 3359 passed, 0 failed, 2 ignored; `celestina-rs/` 2329 passed, 0 failed,
  4 ignored.
- After the unit, measured by the implementers and the session, exit 0 in
  both: `celestina/` 3408 passed, 0 failed; `celestina-rs/` 2339 passed, 0
  failed. That is 49 and 10 more tests.
- Changed lines outside `docs/`, `git diff --numstat origin/main...HEAD` at
  `4da70bcc`: 17 files, 2576 added, 291 removed.
- Builds: the four release commands each exit 0.
- Smoke `--only bar,overview,phone`: exit 0, last line `smoke: OK (only:
  bar,phone,overview)`, all three phases on the first attempt. `bar`: 1097
  frames, `rest_frames=0`, `late=0`. `phone`: 734 frames, `rest_frames=0`,
  `late=0`, one window subscribed, the corner showing. `overview`: both verbs
  answered, the capture shows the open window and the blocked one black, and
  no frame at rest after the panel closed.
- Nest: one run, exit 0, probe exit 0, probe printed `probe done`. Five windows
  listed by niri. The nest's niri sent no `MinimizeShelfChanged`: it is the
  U05 build, without `U06`, so the expected result for check 4 is the one
  below. It was read from the shell's log, which holds no such line, and not
  from the event stream.

| Check | Result |
|---|---|
| 1 Tiles show their window's colour, active and hidden workspace | seen |
| 2 A `block-out-from` window keeps its icon | seen |
| 3 Closing and reopening the menu gives fresh pictures | seen |
| 4 Log: no title, no pixel, no `shelf` line, no skip line | seen |

1. **Colours: seen.** On workspace 1 the red and the green tile (the focused
   one, with its outline) show their window's colour and its darker top band.
   On workspace 2, hidden, the blue tile does the same. This is the menu lane
   after the seam moved. [open](2026-11-29-cel-d-030-shelf-seams/open-1.5.png)
2. **Blocked windows: seen.** Both tiles on workspace 3 keep the icon, for
   `screencast` and for `screen-capture`: the probe found no picture colour in
   either. The same capture shows them.
3. **Fresh pictures: seen.** After closing the menu, repainting the green
   window orange, closing the blue one and opening a violet one, the next
   opening shows the orange and the violet tile, no green and no blue.
   [reopen](2026-11-29-cel-d-030-shelf-seams/reopen-1.5.png)
4. **Log: seen.** The shell's output and error files hold no `TT-` title, no
   `rgb(`, `rgba(`, `#rrggbb`, `0xrrggbbaa`, `pixel` or `mean colour`, no line
   with `shelf` in any case, and no `MinimizeShelfChanged` line. Counts: 0, 0,
   0, 0. The failing captures of the two blocked windows are logged as before,
   by window id only.

## Corrections to the plan

The plan was written without building anything. What differs from it:

- **Test numbers:** none. Every hand-computed number of Tasks 1 and 3 matched
  its formula (the strip counts 40, 34, 34 and 42; the projection 133.017 and
  0.89665; the fitted sizes; alpha 184; the composited colours).
- **Line anchors:** they are of `198baad4` and had moved by a few lines in
  `app.rs`, `message.rs` and `providers/niri.rs`; each site was found by the
  name quoted beside its anchor.
- **Decision 5, the menu's wait.** The plan says a menu opening waits for a
  shelf shot already in flight, at most 400 ms. The worker does not interrupt a
  turn, so the wait is the shelf's whole turn: opening its link when it has
  none (the Wayland shooter bounds that at 1 s), the shot (400 ms) and the
  bake. The head of `capture/windows.rs` says what the code does. Nothing asks
  for a shelf picture in this unit, so no menu waits for one yet.
- **`ShotsLink`** has a hand-written `Default` (the shelf's generation starts
  at 1); `RawShot` has `frame()` and a hand-written `Debug` only.
- **`NiriRequest::line`** has no fallback arm: a typed request is the encoding
  of `action()`.
- **A fork action answered with a reply other than `Handled`** logs one
  `debug` line; the plan did not name the case.
- **Added, not in the plan:** the private trait `Wish` and the generic `Lane`
  and `serve` that the two lanes share; the test `a_menu_wish_is_shrunk_on_the_worker_and_tagged_with_its_opening`,
  which pins the moved seam; the test-only `link::testing::Counting`.
- **Stand-ins that followed the seam**, with no assertion changed: `Fake`,
  `Shared`, `Rig` and `windows_of` in `capture/windows.rs` (three tests read
  their reply through the new `menu_reply`), `Idle` in `link.rs`.

## Review

- **Simplification:** the session read every production diff and removed the
  unreachable arm of the request line (`4da70bcc`); no subagent.
- **`CEL-D-030.R`:** one round, by another model than the implementers', at
  high effort, on `origin/main...27317d6e`, against the plan and the design's
  section 7. No critical and no important finding; nine minor ones. Two were
  fixed here: the head of `capture/windows.rs` promised the menu a wait of one
  shot (see above), and the `warn` of a typed request with no socket had lost
  niri-ipc's words. Seven are under "Follow-up". No second round ran: the fixes
  are a comment and an error text.
- After the fixes, from `celestina/`: `cargo fmt --all -- --check` exit 0,
  `cargo clippy --workspace --all-targets --locked -- -D warnings` exit 0,
  `cargo test --workspace --locked` 3408 passed, 0 failed. The run before it
  had one failure, `providers::brightness::tests::after_the_piece_leaves_a_redetection_reads_nothing`,
  a five-second wait in a file this unit does not touch; it passed three times
  alone and in the full rerun.

## Limits

- Nothing on screen is new in this unit, so the nest only shows that the menu
  lane, which was moved onto the new worker, behaves as before.
- No check here reaches `Painter::picture_tilted`, `Anchoring::LeftTall`, the
  shelf lane of the capture worker against a real compositor, the shelf event,
  or the drop-anchor actions against a niri with `U06`. They have no caller or
  no peer until `CEL-D-031` and `U06`. Unit tests and stand-ins are their only
  proof.
- The nest's niri has no `U06`, so the case where niri does send
  `MinimizeShelfChanged` and the shell must parse it did not run in a nest.
- The nest was one run at scale 1.5, one output, with flat-colour stand-in
  windows and virtual input. A swapped channel or a wrong scale that keeps the
  colour would not show. The colour test needs 400 device pixels within 14 of
  the window's colour.
- The log check searches for the named patterns only, not every encoding of a
  pixel. The `shelf` search is case-insensitive over the shell's output and
  error files.
- The nest and the smoke ran at `4da70bcc`. The two fixes after the review
  change a comment and one error text; neither was run in a nest.
- Scale 1.0, stock niri, resident memory and the resize cases of the
  CEL-D-023 evidence were not repeated.
- No production script ran, no `land-unit.py`, nothing installed.

## Follow-up

- The decision record for the shelf as a second capturing surface is
  `CEL-D-031`'s.

From the review, for `CEL-D-031`, which is the first caller of each:

- `ShotsLink::ask_shelf` returns the generation also when the wishes were
  dropped (the worker gone, a start that failed, a generation given up), and
  wishes past 64 or for a window already waiting are dropped with no reply. A
  shelf that asks once per window must be able to ask again.
- `drop_shelf` runs on every lock status line, the unlock's included; the
  shelf asks again only after the unlock line was handled.
- The shelf's link is not pumped while the menu is served.
- Any refusal that starts with `error parsing request` marks the fork's
  actions absent until the shell restarts; an anchor must be built with
  `BubbleAnchor::new`, which refuses a number that is not finite.
- `tilt_strips` at widths near 1e9 can give a strip of no width; the shelf's
  widths are a few hundred.
- The shelf lane's `dead` flag is written and never read.
- `TileSizes`: the bound is soft while one model holds more than 1024 windows,
  and eviction cannot tell a minimized window from a closed one.

## Landing

- **Base revision:** `a7d4f8c9f2f053a18bb8f8ef54ecfdda04f254f5`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:30d4d7be89dfa4aeab043d0aabc18044dd8e46aee7dc25453e6e6d82d40f5218, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:275babd696996d9a4dbcd3c673ae1cec0c53687d45a29a3de3d7983c0762d1e4, verification_fingerprint sha256:bdf1f01d055fc0616141444c2e06baaf7d79efae197885f3f16168729c9be91b
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
