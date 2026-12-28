# Island live v2: design and implementation plan

> The niri unit is **U16**, not U15 as the Spanish original says (U15 was already taken). Worktree and branch names below use `u16`.

- **Celestina unit:** `CEL-D-050` (next free), prefix `suite:`, row in `docs/plans/active/2026-11-25-cel-tracks-docs.md`. Base read: `main` `c31d1ccf0`.
- **niri unit:** `U16` in NIRI-MELIBEA. Base read: `main` `0d11cf25`.
- **Approved mockup (visual and text reference):** `/home/toni/CODIGO/docs/planes/2026-12-27-isla-v2-preview/index.html`. Icon = A, drop = 1, tray = A. B, C, drop 2 and tray B are rejected.
- **Landings:** Celestina, **one**, with all chunks. niri goes apart: another repository, installed by the author.
- **No smoke, no nests, no captures.** No chunk touches the security paths of `scripts/landing-tiers.toml`.
- "Adjustable" means a key in the `island` section of `shell.json` (`celestina-settings`). There is no settings screen for that section today and this plan adds none.

## 1. Deliveries and chunks

| Delivery | Chunks | How it arrives |
|---|---|---|
| **E1 · Celestina `CEL-D-050`** | C0–C15 and C.R | one worktree, one branch `unit/celestina/CEL-D-050`, one landing |
| **N · niri `U16`** | N1, N2 | own branch; local merge and `scripts/install.sh`, run by the author |

E1 works with an older niri: the drop slot and the stop button for the new casts do not appear. No mandatory order between E1 and N.

## 2. Order, parallelism and models

Heuristic estimate, not measured. Writing code = subagent; the session does the rest.

| Chunk | What | Depends on | Model | Reasoning | Why |
|---|---|---|---|---|---|
| N1 | drop zone told by the shell | — | Opus 5.5 | medium | compositor interactive move, per-output state |
| N2 | stop ext-image-copy-capture casts | N1 (same repo) | Sonnet 5.5 | medium | short change, API already located |
| C0 | documents and row | — | session | — | text |
| C1 | notice contract, kinds and settings | C0 | Opus 5.5 | medium | notice life cycle, bus races; everything depends on it |
| C2 | `live_notice` client | C1 | Sonnet 5.5 | medium | API closed in this plan |
| C3 | minimized icon | C1 | Sonnet 5.5 | medium | view |
| C4 | drop a window on the Island | C3 | Opus 5.5 | medium | geometry, races with niri, two IPC versions |
| C5 | Siderita copies | C2 | Sonnet 5.5 | medium | producer |
| C6 | Berilo downloads | C2 | Sonnet 5.5 | medium | producer |
| C7 | phone transfers | C1 | Sonnet 5.5 | medium | producer on tokio |
| C8 | Malaquita progress | C2 | Sonnet 5.5 | medium | producer |
| C9 | `"Reinicia"` | C4 | Sonnet 5.5 | medium | local source |
| C10 | antivirus and camera (Calisto) | C9 | Sonnet 5.5 | medium | existing client |
| C11 | window asks for attention, `STOPPABLE` | C10 | Sonnet 5.5 | medium | IPC already read |
| C12 | long terminal command | C11 | Sonnet 5.5 | medium | secret rules closed here |
| C13 | file tray | C12 | Opus 5.5 | medium | drag both ways on a live surface |
| C14 | pull activities out to the bar | C13 | Opus 5.5 | medium | new gesture in pointer dispatch |
| C15 | scroll in `"En vivo"` | C14 | Sonnet 5.5 | medium | reuses the sheets' scroll |
| C.R | final review | all | Sonnet 5.5 on Opus chunks; Opus 5.5 on Sonnet chunks | high | model different from the implementer |

**Parallelism**

- Mandatory series in the shell: C1 → C3 → C4 → C9 → C10 → C11 → C12 → C13 → C14 → C15. They share `celestina/src/app.rs`, `island/live/*`, `live.rs`, `copy.rs`.
- Can run alongside that series, each on its own branch from the C2 commit (C7 may start from C1's): C5 (`siderita/`), C6 (`berilo/`), C7 (`celestina-rs/crates/magnetitad/`), C8 (`malaquita/`). The session integrates them by `cherry-pick`.
- N1 and N2 run alongside everything.
- **At most two compiling** in total, counting niri. `CARGO_BUILD_JOBS=3` in each.

## 3. Execution rules

- Celestina worktree: `scripts/worktree.sh open celestina CEL-D-050`, from `/home/toni/CODIGO/CELESTINA`. Subagent helper branches: `git worktree add` from the unit branch, in `/home/toni/CODIGO/CELESTINA.worktrees/`, with the unit worktree's `.cargo/config.toml` copied.
- niri worktree: `git worktree add /home/toni/CODIGO/NIRI-MELIBEA.worktrees/u16-isla-soltar -b melibea/u16-isla-soltar main`.
- A chunk is one commit with subject `suite-maintenance: <imperative verb> …`. Test the subject: `echo <path> | python3 scripts/commit_scope.py --check "<subject>"`.
- Per chunk only `cargo check -p` and filtered tests. A filter that runs 0 tests is no proof.
- A subagent does not read the landing contract, does not touch ledger or plans, runs no clippy or battery, and says what it did not check.
- New source file: header comment. Spanish text: only in files with `language-contract: product-copy` (`celestina/src/copy.rs`; in the apps, their `copy.rs`).
- Read before touching: `docs/standards/traps.md`, sections "D-Bus and the compositor" and "Drawing and layout".
- Cap of 20000 lines per package. Headroom: `celestina-app` 15 (**do not touch**), `siderita` 294, `berilo` 547, `malaquita` 1033, `magnetitad` 1236, `celestina-ui` 1306. Check with `python3 scripts/check-crate-size.py`.
- Create no new crates: they force changes to entries in `docs/projects.toml`.
- Never edit `~/.config`: the author gets the block (§8).

## 4. Common design

### 4.1 Notice contract (Island ← producers)

The protocol stays `org.freedesktop.Notifications`.

| Piece | Rule |
|---|---|
| Hint `x-celestina-live` (boolean) | the notice is an activity, with or without `value` |
| Hint `value` (0–100) | progress. Without it, indeterminate activity: no bar, no percentage |
| Capability `x-celestina-live` | the shell publishes it in `GetCapabilities`. A suite producer only sends live notices if present |
| `replaces_id` | updates in place, keeps `started_ms` |
| Actions | the first two with a label, not counting `default`; label cut to 24 characters. Pressing emits `ActionInvoked` and does **not** close the live notice |
| `resident` | also honoured on normal notices: pressing does not close |
| Banner | a live notice is not in `toasts()`, does not count as unread and does not enter history |
| Appearance | the Island shows it once it has been alive `progress_after_ms`, so a short copy does not flicker. The threshold lives only in the shell |
| End | the producer's `CloseNotification`, or the producer leaves the bus |

**What a live notice is** (`Notification::is_live`): it carries `x-celestina-live`, or carries `value` < 100 and is not `transient` and has no `x-canonical-private-synchronous` (volume notices are not activities).

**Expiry**

- With `x-celestina-live`: the sender's unique name is stored. No expiry while it lives; removed on `NameOwnerChanged` to an empty owner.
- With only `value` (third parties): the sender is not watched, because `notify-send` leaves the bus right after sending. Expires `progress_idle_ms` after its last update.
- A `value` = 100, or a replacement without `value` or hint, stops being live and takes the normal path, with its banner.

### 4.2 Activity kinds

`Kind` in `celestina-rs/crates/celestina-settings/src/island.rs`. Declaration order is priority:

`Call, Attention, Recording, Transfer, Scan, Eject, Progress, Command, Restart, Files, Music, Windows`

| Kind | Source | Icon (`celestina-style/icons`) | `has_card` | To bar | Buttons |
|---|---|---|---|---|---|
| `Attention` | niri `is_urgent` | the app's | yes | no | `"Ir"`, dismiss |
| `Scan` | Calisto `scans` | `shield` | yes | yes | stop |
| `Progress` | live notices | the app's; else `hourglass` | yes | yes | up to two from the notice |
| `Command` | zsh hook | `terminal` | yes | yes | `"Ir"` |
| `Restart` | kernel | `rotate-cw` | yes | yes | `"Reiniciar"` |
| `Files` | drag | `files` | yes | no | `"Al móvil"`, `"Analizar"`, `"Vaciar"` |

`Call` and `Windows` do not go to the bar either. The other kinds do not change. All keep "hide" per kind (`Places`).

### 4.3 New settings (`IslandSettings`)

All enter in C1, at once, so no other chunk touches that file. Each key goes in the struct, `Default`, `clamped()` and the list of the manual `Deserialize`. Booleans are read apart from that numeric list.

| Key | Default | Range | Chunk that uses it |
|---|---|---|---|
| `progress_after_ms` | 3000 | 0–60000 | C1 |
| `progress_idle_ms` | 120000 | 10000–3600000 | C1 |
| `kept_icon` | 18 | 12–24 | C3 |
| `kept_overlap` | 6 | 0–16 | C3 |
| `kept_max` | 3 | 1–5 | C3 |
| `drop_enabled` | true | — | C4 |
| `drop_slot_w` | 240 | 160–480 | C4 |
| `drop_slot_h` | 56 | 40–120 | C4 |
| `drop_reach` | 120 | 0–400 | C4 |
| `restart_enabled` | true | — | C9 |
| `scan_enabled` | true | — | C10 |
| `camera_dot` | true | — | C10 |
| `attention_enabled` | true | — | C11 |
| `command_enabled` | true | — | C12 |
| `command_after_ms` | 10000 | 1000–600000 | C12 |
| `command_done_ms` | 8000 | 0–60000 | C12 |
| `files_max` | 20 | 1–50 | C13 |
| `drag_start_px` | 8 | 4–32 | C14 |
| `bar_live_max` | 2 | 1–4 | C14 |

## 5. niri chunks (`U16`)

Context files: `src/layout/drop_zone.rs`, `src/layout/mod.rs` (`minimize_drop_anchors` ~392, per-output cleanup ~1190, reload ~3977, scale and alpha ~3296/3309/5109, `interactive_move_in_drop_zone` ~5587, `interactive_move_pull` ~5612, `set_minimize_drop_anchor` ~5650, `told_rect`, `interactive_move_drop_transition` ~5700), `src/ipc/server.rs` (`MoveSnapshot` ~59, `ipc_refresh_interactive_move` ~1189), `src/input/mod.rs` (`end_interactive_move` ~351, actions ~1483), `niri-ipc/src/lib.rs` (actions ~364–400, events ~2318–2348), `niri-config/src/binds.rs` (~378, ~751), `src/cli.rs` ~178.

### N1 · Drop zone told by the shell

**IPC (`niri-ipc`)**

```rust
SetMinimizeDropArea {
    #[cfg_attr(feature = "clap", command(flatten))]
    area: BubbleAnchor,
    reach: f64,
    #[cfg_attr(feature = "clap", arg(skip))]
    anchor: Option<BubbleAnchor>,
}
ClearMinimizeDropArea { output: String }
```

Events `InteractiveMoveStarted` and `InteractiveMoveChanged` gain `#[serde(default)] near: bool`.

**Behaviour**

- Stored per output. **Survives config reload**; removed by `Clear…` or when the output disappears.
- Validated with `told_rect`; `reach` finite, clamped to ≥ 0. An `anchor` of another output is ignored.
- Works **without** the `minimize-drop-zone` block in `config.kdl`. On an output with a told zone, it replaces the corner.
- `in_zone`: pointer inside the rectangle. `near`: distance to the rectangle ≤ `reach` (inside is also `near`).
- Inactive with the overview open, if the drag started in it, or with `mon.render_above_top_layer()` (fullscreen).
- Soft pull: `t` = 1 inside, linear to 0 at `reach`; scale `1 − 0.14·t`, alpha `1 − 0.15·t`. With a told zone there is **no dock**.
- On release inside, the family is minimized by `minimize_window_with_animation` and travels to `anchor`, or to the area if missing. Outside, the window is placed as always.
- `ipc_refresh_interactive_move` emits if there is a config block **or** any told zone.
- Edge scroll stays still in the zone, as the corner already does.

**Tests** in `src/tests/drop_zone.rs`: `a_told_area_works_without_config`, `a_told_area_survives_a_config_reload`, `a_told_area_leaves_with_its_output`, `near_and_in_zone_follow_the_pointer`, `a_drop_in_a_told_area_minimizes`, `a_drop_outside_places_the_window`, `a_told_area_does_not_dock`, `a_told_area_is_off_over_a_fullscreen_window`. In `niri-ipc`: `drop_area_round_trip` and `a_move_event_without_near_reads_false`.

**Documents:** `docs/wiki/IPC.md`, `docs/wiki/Configuration:-Minimize-Drop-Zone.md`, `MELIBEA-NATIVE-MINIMIZATION.md`.

```bash
CARGO_BUILD_JOBS=3 cargo check -p niri
CARGO_BUILD_JOBS=3 cargo test -p niri drop_zone
CARGO_BUILD_JOBS=3 cargo test -p niri-ipc
```

**Done:** tests pass; with no told zone, the earlier corner tests stay green unchanged.

### N2 · Stop ext-image-copy-capture casts

- `src/niri.rs` and `src/screencasting/mod.rs`: new `fn stop_image_copy(&mut self, id: CastSessionId) -> bool`, outside the feature. Takes the sessions with that `session_id` out of `image_copy_sessions` and `image_copy_cursor_sessions`.
- Before dropping the session, `pending_frame` fails with `Frame::fail(FailureReason::Stopped)`. `Session::stop(self)` and `CursorSession::stop(self)` exist in smithay; dropping them also stops them.
- `stop_cast` calls `stop_image_copy` first, with and without `xdp-gnome-screencast` (today the stub without the feature, `src/niri.rs` ~7105, does nothing).
- The D-Bus part of `stop_cast` stops using `unwrap()`: without `dbus` or without `conn_screen_cast`, it returns.
- After stopping, `queue_redraw_all()` and the IPC cast refresh, so the event arrives.
- Documented limit: the client can open another session.

**Tests:** `stop_cast_ends_image_copy_sessions`, `stop_cast_leaves_other_sessions`, `stop_cast_without_mutter_does_not_panic`. If the `src/tests` harness cannot create a capture session, extract the selection by id into a pure function, test that and declare it.

```bash
CARGO_BUILD_JOBS=3 cargo check -p niri
CARGO_BUILD_JOBS=3 cargo check -p niri --no-default-features --features dbus,systemd
CARGO_BUILD_JOBS=3 cargo test -p niri stop_cast
```

If the build without `xdp-gnome-screencast` already failed on `main`, note it and do not fix it.

**N close, once:** `cargo +nightly fmt --all --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, review, local merge into `main`. No `push` unless the author asks.

## 6. Celestina chunks (`CEL-D-050`)

Paths relative to the worktree. Shell commands run from `celestina/`, shared crate commands from `celestina-rs/`, always with `CARGO_BUILD_JOBS=3`.

### C0 · Documents

- Copy this plan, in English like v1, to `docs/superpowers/plans/2026-12-27-island-live-v2.md`. Spanish product text is quoted as a literal inside code.
- Row `CEL-D-050` open, `suite:`, state `active`, linking `docs/evidence/<date>-cel-d-050-island-live-v2.md`.

**Done:** the documents enter with the unit, not by `scripts/land-text.py`.

### C1 · Notice contract, kinds and settings

| File | Change |
|---|---|
| `celestina-rs/crates/celestina-settings/src/island.rs` | kinds of §4.2 and settings of §4.3; `has_capsule()` follows the "To bar" column |
| `celestina-rs/crates/celestina-settings/tests/shell_file.rs` | list of keys the shell writes |
| `celestina-rs/crates/celestina-core/src/live_hint.rs` (new, no feature) | `pub const HINT: &str = "x-celestina-live"`, `pub const CAPABILITY: &str = "x-celestina-live"`, action keys `CANCEL = "cancel"`, `PAUSE = "pause"`, `RESUME = "resume"` |
| `celestina-rs/crates/celestina-shell/src/notifications.rs` | `live`, `resident` and `updated_ms` in `Incoming`/`Notification`; `is_live()`; `deadline()` per §4.1; `toasts()`, unread and history exclude live ones; `close_owner(...)` |
| `celestina-rs/crates/celestina-shell/src/live.rs` | `Activity.buttons: Vec<NoticeButton { label: String }>` (at most 2) and `Activity.icon: ActivityIcon { Kind, App(String), Apps(Vec<String>, usize) }`; `Action::Notice(u8)`; `actions()` for the new kinds |
| `celestina/src/providers/notifications.rs` | read hints; capability; sender by `header.sender()`; a single subscription to `NameOwnerChanged`; `Invoke` does not close if `is_live()` or `resident` |
| `celestina/src/island/live/sources.rs` | `worked()` uses `is_live()`; filter by `progress_after_ms`; `Ask::Invoke(u32, String)`; the button index is translated to the key here, never in the view |
| `celestina/src/island/live/{mod,view}.rs`, `celestina/src/app.rs` (`live_action` ~1297), `celestina/src/copy.rs` | draw dynamic buttons, indeterminate card, dispatch; `tick` wakes when `progress_after_ms` elapses |

- Each live notice is a row. The tie-break within a kind is age, as today.
- `Action` stays `Copy`: `Notice(u8)` is an index. If the notice changed and the index does not exist, nothing is done.
- For kinds with no source yet, the `match` arms are complete and yield no activity. No `todo!()` is left.

**Tests**

- `celestina-shell`: `a_live_notice_is_no_toast`, `a_live_notice_leaves_with_its_sender`, `a_third_party_progress_expires_when_idle`, `a_synchronous_value_is_no_activity`, `a_finished_progress_is_a_plain_notice`, `an_unknown_bar_place_falls_back`.
- `celestina-settings`: `island_v2_keys_are_clamped`, `old_island_section_reads_with_defaults`.
- `celestina`: `invoking_a_live_action_keeps_the_notice`, `a_short_job_never_shows`, `a_notice_offers_two_buttons_at_most`, `every_action_has_a_name_and_a_key` extended.

```bash
cargo test -p celestina-settings island        # celestina-rs/
cargo test -p celestina-shell live             # celestina-rs/
cargo test -p celestina-shell notifications    # celestina-rs/
cargo check -p celestina                       # celestina/
cargo test -p celestina live                   # celestina/
cargo test -p celestina notifications          # celestina/
```

**Done:** a notice with `value` shows only in the Island, its buttons reach the sender without closing it, and a `notify-send -h int:value:40` does not stay forever.

### C2 · `live_notice` client for the apps

- New `celestina-rs/crates/celestina-core/src/live_notice.rs`, feature `live-notice = ["dep:zbus"]`, next to `activation`. **`magnetitad` does not enable it**: it uses zbus with tokio and must not pull in async-io.

```rust
pub struct LiveNotice { /* channel to the thread */ }
pub struct Face { pub summary: String, pub body: String, pub percent: Option<u8>, pub actions: Vec<(String, String)> }
impl LiveNotice {
    /// One thread per process. `on_action(tag, key)` is called on that thread.
    pub fn spawn(app_name: &str, desktop_entry: &str, on_action: Box<dyn Fn(u64, &str) + Send>) -> Self;
    pub fn show(&self, tag: u64, face: Face);
    pub fn end(&self, tag: u64);
}
```

- `tag` is set by the app (job or download id). The thread stores `tag → notice id`.
- Coalesces updates: at most one every 250 ms per `tag`, always the latest.
- Sends with `x-celestina-live`, `desktop-entry` and `expire_timeout` 0. If `GetCapabilities` lacks the capability, sends nothing. Reads it again when the service changes owner and resends what is still alive.
- `show` and `end` never block. Dropping `LiveNotice` closes the notices, with a 500 ms limit.
- A bus failure is logged once and ignored.

**Tests** (pure logic apart from the bus): `updates_are_coalesced_to_the_last`, `an_end_before_the_id_closes_the_late_notice`, `without_the_capability_nothing_is_sent`, `a_new_server_gets_what_is_alive`.

```bash
cargo check -p celestina-core --features live-notice   # celestina-rs/
cargo test -p celestina-core --features live-notice live_notice
cargo check -p magnetitad                              # celestina-rs/: still without async-io
```

### C3 · Minimized windows icon (A)

- `celestina/src/island/live/view.rs`: remove `stack()` and `STACK_CARDS`. In their place, app icons of `kept_icon` px, overlapped `kept_overlap` px, radius 6, up to `kept_max`; the last kept one in front. Beyond that, `+N`.
- Data: `self.bubbles_state.windows` (oldest first), `Window.icon_name`, already resolved by `bubbles::fill_icons`. No icon: `app-window` glyph.
- `sources::kept(count)` becomes `kept(windows)` and fills `ActivityIcon::Apps`. Accessible name: the number of windows, as today.
- `kept_rect()` returns the rectangle of the icon group; order stays segment → general `+N` → clock.

**Tests:** `the_pile_shows_three_and_counts_the_rest`, `the_last_kept_is_in_front`, `a_window_without_icon_gets_the_glyph`; `anchor_is_the_stack_rect` stays.

```bash
cargo check -p celestina && cargo test -p celestina live
```

### C4 · Drop a window on the Island

**Shortcut.** Read in the code and seen in the journal: `Mod+B`, `N` → `celestina bubbles minimize` → `MinimizeWindow` with `transition: anchored`; on 2026-12-27 at 21:00:55 it answered `Applied`. Not broken in code; the flight still has to be confirmed by eye (VAL-2). Work here: a test fixing that the anchor of `minimize_anchor()` (`celestina/src/app/kept.rs` ~111) is in **output** coordinates even if the surface has a margin. If it is not, fix it there for both paths.

**Events.** Recover the reader removed in v1:

```bash
git show c31d1ccf^:celestina/src/providers/niri_move.rs
git show c31d1ccf -- celestina/src/providers/niri.rs
```

- `celestina/src/providers/niri_move.rs`: `MoveEvent` with `near`, absent = `false`. `Message::NiriMove`.
- `celestina/src/providers/niri.rs`: `NiriRequest::SetMinimizeDropArea` and `ClearMinimizeDropArea`, hand-written JSON lines. Own family in `ForkActions` (`is_drop_area`): a niri that rejects it is not asked again until reconnect.

**Zone.**

- The shell always tells the area **already grown** (resting line + slot), from the output's top edge. So dropping does not depend on the animation having finished.
- `anchor` = `minimize_anchor()` of that output; with zero kept windows, the clock.
- Resent when the resting shape, settings, outputs or kept windows change, and on niri reconnect. Only if the value changed.
- Cleared with duty `bubbles` off, `drop_enabled` false, session locked, Melibea unlinked and on exit.

**View** (`island/live/{mod,view,geometry}.rs`, with `RestShape::deepened`).

- `near`: the Island of that output grows with a slot under the line: height `drop_slot_h`, minimum width `drop_slot_w`, margins 6, radius 14, dashed border, icon and `"Suelta para guardar"`.
- `in_zone`: border, fill and text light up.
- `Ended` or `Lost`: closes with `grow_ms`. With reduced motion, in one step.
- The slot closes open card and privacy dots; it does not cover a ringing call.
- With a page open there is no slot: the zone is withdrawn.
- The exclusive zone does not change.

**Tests:** `the_told_area_is_the_grown_one`, `the_area_is_sent_once_per_change`, `the_area_is_cleared_when_locked`, `an_old_niri_is_asked_once`, `a_move_without_near_shows_no_slot`, `the_slot_lights_when_over_it`, `the_slot_yields_to_a_ringing_call`, `the_minimize_anchor_is_in_output_coordinates`.

```bash
cargo check -p celestina
cargo test -p celestina niri_move
cargo test -p celestina drop_area
cargo test -p celestina live
```

### C5 · Siderita copies

- `siderita/parts/Cargo.toml`: feature `live-notice` of `celestina-core`.
- New `siderita/parts/src/ops/live.rs`: from `JobRow` to `Face`. Summary: `"Copiando 214 archivos a USB"`. Body: `"vacaciones-014.raw · quedan 2 min"`. Actions: `pause` or `resume` by `paused`, and `cancel`.
- Time left comes from the split by number of items (`Jobs` counts entries, not total bytes). Written only with at least 5 s of data and total > 1; otherwise only the name. Declared approximate in the code.
- `Jobs` gains the destination so it can say `a <destino>`; without it, omitted.
- `siderita/src/app/writes.rs`: in `sync_jobs` (~625) `show`/`end`; actions come back through the app's event channel to `toggle_pause` and `cancel`.
- Under 100 new lines in the `siderita` package.

**Tests:** `a_paused_job_offers_resume`, `one_entry_has_no_time_left`, `an_ended_job_closes_its_notice`.

```bash
cargo check --manifest-path siderita/Cargo.toml -p siderita
cargo test --manifest-path siderita/Cargo.toml -p siderita-parts live
```

### C6 · Berilo downloads

- `berilo/downloads/Cargo.toml`: `celestina-core` with `live-notice`. New `berilo/downloads/src/live.rs`: from `Row` to `Face`.
- One activity per download: summary, the name; body `"1,1 de 2,9 GB"`; `value` only with `total`. Without total: `"Tamaño desconocido"`. Action `cancel`.
- `berilo/src/window.rs`: in `downloads_moved` (~1021) `show`/`end`; `cancel` goes by `Task::CancelDownload` (~1292), the same path as the list button.
- `Running` publishes; `Done`, `Cancelled` and `Failed` close. The existing finished-download notice does not change.
- The name comes from the site: it goes through the cleanup the list already uses, without markup (`plain`).
- Private window: Berilo has no such concept today (search with no results). `Face` receives `name: Option<&str>` and with `None` says `"Descarga"`, so the mockup holds when it exists.
- `berilo/downloads/**` is on the sensitive list of `berilo/AGENTS.md`: read the threat model first. This chunk changes no download decisions.

**Tests:** `an_unknown_total_has_no_value`, `a_nameless_download_says_only_download`, `a_failed_download_closes_its_notice`.

```bash
cargo check --manifest-path berilo/Cargo.toml -p berilo
cargo test --manifest-path berilo/Cargo.toml -p berilo-downloads live
```

### C7 · Phone transfers

- `celestina-rs/crates/magnetitad/src/link_wire/share.rs`: `pull` (~462) and `push` (~517) publish progress; `src/notify.rs`: `post_live(...)` over its zbus with tokio, constants from `celestina_core::live_hint`.
- At most one update every 250 ms and only if the percentage changes or 1 s passed.
- Texts: `"Recibiendo VID_2041.mp4"` / `"Enviando …"`; body `"Del Pixel · 410 de 506 MB"` / `"Al Pixel · …"`.
- Cancel: no cancel message was seen in the protocol. The stream is cut (`tokio::select!` with one signal per transfer) and closed with `ShareDone { transfer, complete: false }`. The received partial follows the existing rule for an incomplete transfer.
- `ActionInvoked` is already listened to in `link_wire/notifications.rs` (~238): add there the dispatch by id, without a second subscription.
- If the link drops, the notice closes.

**Tests:** `progress_is_throttled`, `cancel_ends_the_transfer_incomplete`, `a_dropped_link_closes_the_notice`.

```bash
cargo check -p magnetitad          # celestina-rs/
cargo test -p magnetitad share     # celestina-rs/
```

### C8 · Malaquita progress

- `malaquita/Cargo.toml`: feature `live-notice`. New `malaquita/src/panel/live.rs`: from `Current` to `Face`.
- `malaquita/src/app.rs` (~1101, after `panel.apply(id, msgs)`): `show` while `panel.running()`, `end` when done.
- Summary `"Actualizando 18 paquetes"`; body `"Instalando mesa · 8 de 18"`; `value` from `progress_fraction()`. **No buttons**: a package transaction is not cut.
- Only the operation Malaquita runs. `pacman` in a terminal gives no progress; its restart is covered by C9.

**Tests:** `an_update_has_no_buttons`, `an_unknown_stage_has_no_value`, `a_finished_run_closes_the_notice`.

```bash
cargo check --manifest-path malaquita/Cargo.toml -p malaquita
cargo test --manifest-path malaquita/Cargo.toml -p malaquita live
```

### C9 · `"Reinicia"`

- New `celestina/src/providers/restart.rs`, pure except the read.
- At start: running version from `/proc/sys/kernel/osrelease` and `pkgbase` from `/usr/lib/modules/<version>/pkgbase`.
- **Pending** if `/usr/lib/modules/<version>` is missing, or if another directory with the same `pkgbase` and `vmlinuz` is newer. A kernel of another `pkgbase` (LTS) does not count.
- Watch `/usr/lib/modules` with `notify-debouncer-full` (already a dependency), non-recursive; reread on wake from suspend.
- With `/var/lib/pacman/db.lck` present, restart is neither shown nor offered. Checked again every 5 s **only** while the lock exists.
- Segment `"Reinicia"`; card `"Reinicia para terminar"` / `"Kernel nuevo instalado"`; button `"Reiniciar"` → `Verb::Session(PowerAction::Reboot)`, the same path as the session menu (veil and session photo, `app.rs` ~2916). On press the pacman lock is read again.
- Persists until reboot, also if the shell restarts: then it appears as a segment, without repeating the announcement (the announced kernel is remembered in `$XDG_RUNTIME_DIR`).

**Tests** with a temporary directory: `a_removed_running_kernel_asks_for_a_restart`, `a_newer_same_pkgbase_asks_for_a_restart`, `another_kernel_line_does_not`, `a_pacman_lock_holds_the_offer`.

```bash
cargo check -p celestina && cargo test -p celestina restart
```

### C10 · Antivirus and camera

- `celestina/Cargo.toml`: `calisto-client` by path. `docs/projects.toml`: `celestina-rs/crates/calisto-client` in `production_inputs` of `celestina`.
- New `celestina/src/providers/calisto.rs`: `Client::spawn(CalistoConfig::from_env(), &[Area::Sensors, Area::Scans], wake)`. Without Calisto there is no activity or dot, and it is not an error. With `scan_enabled` and `camera_dot` false, the client does not start.
- **Scan:** `ScansItem::Engine(EngineItem)` with `job: Some(Job)` and `kind` `quick`, `path` or `daily`. `arrival` is not shown.
  - `total` `Some`: `"1.204 de 4.460 archivos"` and bar. `None`: `"Contando archivos"`, no bar. `paused`: no animation.
  - Title `"Analizando Descargas"`: last component of `current` or of the scope; never the whole path.
  - Stop: `client.scan_stop()` **blocks**, goes on a thread.
- **Camera:** `SensorItem` with `SensorKind::Camera`. `Privacy.camera: Option<Camera { who: String, since }>`; green dot (`Role::Success`), `camera` glyph, after the microphone. Card `"Cámara en uso"` / `"Chromium · desde las 21:09"`, no button. `who` = `AppRef.name`, if empty `id`. Several apps: one row per app.
- On losing the link with Calisto the dot turns off and it is logged.

**Tests:** `an_arrival_scan_is_not_shown`, `an_unknown_total_has_no_bar`, `the_path_is_never_whole`, `no_calisto_means_nothing`, `the_camera_dot_follows_the_sensor`.

```bash
cargo check -p celestina && cargo test -p celestina calisto && cargo test -p celestina privacy
```

### C11 · Window asking for attention and new casts

- `celestina/src/providers/niri.rs`: `Window.is_urgent: bool` from `niri_ipc::Window.is_urgent` and the event `WindowUrgencyChanged`.
- `Attention` activity per window that is urgent and not focused. Segment: app icon and its name. Card: `"Grafita pide atención"` / window title; `"Ir"` → focus by id (existing `NiriRequest`) and dismiss.
- Dismissal is stored by window id until it stops being urgent. Disappears on receiving focus.
- A minimized window: `"Ir"` restores it by the `open_kept`/Melibea path.
- `celestina/src/providers/niri_casts.rs`: `STOPPABLE` becomes a list: `PipeWire`, `ExtImageCopyCapture`, `ExtImageCopyCaptureCursor`. With a niri without N2 the button would do nothing: the two new ones are offered only if niri accepted an action of the `is_drop_area` family (same binary as N2). With `drop_enabled` false, the shell sends a `ClearMinimizeDropArea` on connect, which serves as a probe. Comment that relation in the code.

**Tests:** `an_urgent_window_is_an_activity`, `focus_clears_the_attention`, `a_dismissed_window_stays_dismissed_until_calm`, `an_image_copy_cast_stops_only_on_a_new_niri`; adapt `a_list_with_an_unknown_kind_is_read_whole`.

```bash
cargo check -p celestina
cargo test -p celestina niri_casts
cargo test -p celestina urgent
cargo test -p celestina attention
```

### C12 · Long terminal command

**Hook** `celestina/contrib/zsh/celestina-live.zsh` (new), with `add-zsh-hook preexec` and `precmd`.

- Installed in `$prefix/share/celestina/shell/celestina-live.zsh`: a line in `celestina/scripts/deploy-production.sh` and `--installed` in `status-production.sh`. `celestina/contrib/zsh` enters `production_inputs`. These scripts are a sensitive path: the landing will be tier `critical`, as in v1; they are not a security path and need no smoke.
- Inactive without `WAYLAND_DISPLAY`, with `SSH_CONNECTION`, in a non-interactive shell or without `celestina` on `PATH`.
- `preexec` → `celestina live command-start <token> <shell pid> <label…>`; `precmd` → `celestina live command-end <token> <status>`. Both with `&!` and output to `/dev/null`: they do not delay the prompt.
- `token`: `$$-$EPOCHREALTIME` without punctuation.

**Secrets.** The full line **never leaves the shell**. The label is built in zsh:

1. A command starting with a space is not sent (`HIST_IGNORE_SPACE`).
2. Leading `VAR=value` and `sudo`, `doas`, `env`, `time`, `nice`, `nohup` are removed.
3. First word: only the program name, no path.
4. Only for the programs in `CELESTINA_LIVE_SUBCOMMANDS` (default: `cargo git npm pnpm yarn make just docker podman pacman paru systemctl go uv zig meson ninja cmake`): also the subcommand, if it matches `^[a-z][a-z0-9:-]*$`, and long options without `=` that match `^--[a-z][a-z-]*$`.
5. Any other argument is dropped. `cargo build --release` shows whole; `mysql -psecreto` stays `mysql`.

**Exclusions** in `CELESTINA_LIVE_SKIP`, editable: `vi vim nvim nano hx emacs less more man top htop btop ssh mosh tmux zellij screen claude yazi ranger watch fg`.

**Shell**

- `celestina/src/command.rs`: `Verb::LiveCommandStart { token, pid, label }` and `Verb::LiveCommandEnd { token, status }`; usage and round-trip tests.
- New `celestina/src/island/live/commands.rs`. Limits: 16 commands, label of 64 characters without controls, `pid` alive and of the same user.
- The two notices may arrive reversed: the last 32 finished `token`s are remembered and a late start is ignored.
- Appears at `command_after_ms`. If the shell dies (pid + start time from `/proc/<pid>/stat` is stored), it is removed.
- Segment: the label. Card: label / `"1 min 12 s"`, no percentage or cancel. On finishing, if it was ever seen: `"Terminado: cargo test"` / `"Bien · 3 min 4 s"` or `"Error 101 · …"`, for `command_done_ms`.
- `"Ir"`: at start, walk up the parents of `pid` to a niri `Window.pid`; if several windows share the pid, the one focused at that moment. No match (tmux), no button. **Read-only access to `/proc`; never signals.**

**Tests:** `an_end_before_its_start_shows_nothing`, `a_short_command_never_shows`, `a_dead_shell_takes_its_command_away`, `a_command_without_window_has_no_go`; and `celestina/tests/zsh_hook.rs`, which runs `zsh -f` on the label function with a table of lines, including `TOKEN=x curl …`, `mysql -psecreto`, `git clone https://user:clave@host/r`, `cargo build --release`. Without `zsh`, the test says so and skips.

```bash
zsh -n celestina/contrib/zsh/celestina-live.zsh
cargo check -p celestina
cargo test -p celestina command
cargo test -p celestina --test zsh_hook
```

### C13 · File tray (A)

- Island surface: `set_drop_mime(Some("text/uri-list"))` (one MIME per surface) with the session unlocked; `None` on lock. Copy only: `set_drop_accepts_moves` is not called.
- `UiEvent`/`InputEvent` `DropMotion`, `DropLeave` and `Dropped`, ignored today in `celestina/src/island/mod.rs` (~2577, ~2878) and `bar_tree.rs` (~999). `DropMotion` opens the same slot as C4, with `"Suelta para guardar"`.
- New `celestina/src/island/live/files.rs`: in-memory list of paths, no repeats, up to `files_max`; what does not fit is counted in a short notice. **Moves and copies nothing and is not saved to disk.** URIs read with `celestina_core::file_uri`; non-local ones are dropped.
- Card: thumbnail if image (the shell's existing loader, with its limits), else glyph by type, and name. A file that no longer exists is dimmed and not sent.
- **Pull out:** press and move `drag_start_px` over a file → `SurfaceCtl::start_drag(serial, "text/uri-list", …)` with that file; from the header, all. Drag icon: the glyph. With `DragEnded { dropped: true }` the file stays in the tray until `"Vaciar"`.
- The Island ignores a drag it started itself.
- **`"Al móvil"`:** new `PhoneRequest::SendFile { device_id, uri }` in `celestina/src/providers/magnetita.rs` → `SendFileUri(device_id, uri)`. Hidden with no phone connected. Progress arrives through C7.
- **`"Analizar"`:** `client.scan(&ScanWhat::Path(ruta))`, blocking, on a thread. Several files, one after another: the next starts when `job` returns to `null`; `busy` retries then; stopping the scan empties the queue. Hidden without Calisto or with `disabled`.
- **`"Vaciar"`:** removes the references.

**Tests:** `a_drop_keeps_references_only`, `the_same_file_is_kept_once`, `a_remote_uri_is_refused`, `the_island_ignores_its_own_drag`, `a_locked_session_takes_no_drop`, `no_phone_hides_the_button`, `a_busy_engine_queues_the_next_file`.

```bash
cargo check -p celestina
cargo test -p celestina files
cargo test -p celestina magnetita
```

### C14 · Pull activities to the bar and return them

- Bar and Island are the same surface: the gesture is a pointer one, **not** a Wayland drag.
- `celestina/src/island/mod.rs` (`dispatch` ~2173) and `bar_tree.rs` (`pointer` ~966): pressing a segment and moving ≥ `drag_start_px` starts the gesture. While it lasts, the other trees get `PointerLeave` and releasing does not count as a click.
- The segment follows the pointer. Release on the bar, outside the Island → `Message::LivePlace(kind, Place::Bar)`. Release a capsule over the resting Island → `Place::Island`. Elsewhere it returns to its place. `PointerLeave`, `FocusLost` and lock cancel.
- Only kinds with `has_capsule()`. `Music` still requires the `media` piece in the bar; without it, the gesture returns to its place.
- **Generic capsule** in `celestina/src/bar/view.rs` for `Scan`, `Eject`, `Progress`, `Command` and `Restart`: icon and short text (`"62 %"`), at the start of the end zone, without touching `bar.end` of `shell.json`. At most `bar_live_max`; the rest stays in the Island. Click: opens `"En vivo"`.
- The place is per kind, as today: pulling one download out pulls all `Progress` ones.
- Keyboard behaviour does not change: the tab buttons `"A la barra"` and `"A la Isla"` remain the mouseless path.

**Tests:** `a_drag_to_the_bar_sets_the_place`, `a_drag_back_returns_it`, `a_small_move_is_still_a_click`, `a_call_cannot_leave_the_island`, `a_lock_cancels_the_drag`, `the_bar_keeps_two_and_the_rest_stay`, and `a_face_text_is_the_string_the_bar_shows` extended.

```bash
cargo check -p celestina
cargo test -p celestina live
cargo test -p celestina bar
```

### C15 · Scroll in `"En vivo"`

- `celestina/src/island/pages/live.rs`: `fitted()` stops removing rows and the note with the count disappears. All rows go in a scroll area, with the same owner and wheel as the sheets (`island.sheets.scroll()`, `scroll_actions` in `island/mod.rs` ~2630). Extract the common part if needed; do not write a second scroll.
- Tab to a hidden row reveals it. When an activity leaves, the position is clamped. On page change, back to the top.
- `check_fit` case with 12 activities.

**Tests:** `every_row_is_reachable_by_scroll`, `focus_brings_its_row_into_view`, `the_offset_is_clamped_when_rows_leave`.

```bash
cargo check -p celestina && cargo test -p celestina pages::live
```

## 7. E1 close

1. All chunks integrated. `cargo fmt` in `celestina/`, `celestina-rs/`, `siderita/`, `berilo/`, `malaquita/`.
2. Battery, once per touched project and in series: `python3 scripts/session-checks.py celestina`, and the same with `siderita`, `berilo`, `malaquita`. For `celestina-rs`: `cargo clippy -p celestina-core -p celestina-settings -p celestina-shell -p magnetitad --all-targets --all-features -- -D warnings` and `cargo test` of those packages. More than two rounds is explained in the evidence.
3. Guards the battery does not run: `python3 scripts/check-crate-size.py`, `python3 scripts/activation_contract.py`, `bash scripts/check-architecture-contract.sh`.
4. `/simplify` in the session, `stop-slop` on documents.
5. Evidence: model and effort per chunk, battery rounds, "no smoke" and what has not been seen on screen. Rows `VAL-CEL-D-050-1..14` in `celestina/VALIDATION.md`.
6. Final review (`C.R`) with `/code-review`: two rounds at most. Focus: notice life cycle (C1), secrets (C12), blocking threads (C10, C13), half-done gesture (C14), old niri (C4, C11).
7. Landing, from `/home/toni/CODIGO/CELESTINA`:

```bash
python3 scripts/land-unit.py unit/celestina/CEL-D-050 --kind milestone --summary "Make the Island take windows and files and show the suite's running work"
```

v1 landed with a maintenance subject: confirm `--kind` against the contract before running it.

## 8. Activation and author changes

| Order | Step | Who |
|---|---|---|
| 1 | `cd /home/toni/CODIGO/NIRI-MELIBEA && scripts/install.sh` after merging `U16` | author |
| 2 | Log out and back in (loads niri) | author |
| 3 | Land E1 and restart the shell, if not done in step 2 | session / author |
| 4 | Restart `magnetitad`, and any open Siderita, Berilo and Malaquita | author |
| 5 | Add the `.zshrc` block and open a new terminal | author |

`~/.config/zsh/.zshrc`, at the end:

```zsh
[[ -r ~/.local/share/celestina/shell/celestina-live.zsh ]] && source ~/.local/share/celestina/shell/celestina-live.zsh
```

`~/.config/niri/config.kdl`: **no change**. The shell tells the zone, `N { spawn "celestina" "bubbles" "minimize"; }` is already in the `bubbles` mode, and so is the `celestina-island-scrim` rule.

## 9. On-screen validation (`VAL-CEL-D-050-n`)

| n | Try | Must happen |
|---|---|---|
| 1 | Drag a window to the Island and drop; repeat outside the slot | the slot opens on approach, lights up over it, the window flies to the pile; outside it is placed normally |
| 2 | `Mod+B`, `N` with a window focused, on each monitor | flies to that monitor's pile |
| 3 | Minimize five windows | three overlapped icons, the last in front, `+2` |
| 4 | Copy of more than 3 s in Siderita; pause, resume, cancel. Another very short one | one activity, no banner; the short one does not appear |
| 5 | Two downloads in Berilo, one without size; cancel one | two rows; the second without bar |
| 6 | Receive and send a video with the phone; cancel | progress both ways; the send is cut |
| 7 | Update with Malaquita | progress without buttons |
| 8 | Update the kernel, also with `pacman` in a terminal | `"Reinicia"` when pacman ends, stays after shell restart, goes on reboot |
| 9 | Quick scan in Barita; stop | count, bar, it stops |
| 10 | Open the camera in the browser | green dot (up to 10 s) and card with the app |
| 11 | An app on another workspace asks for attention; `"Ir"`. Share the screen by portal; stop | goes to the window; the cast ends |
| 12 | `sleep 15`, `cargo build --release`, `nvim`, a command with a leading space | the first two appear from 10 s; `"Ir"` focuses its terminal |
| 13 | Drop three files, pull them to another window, `"Al móvil"`, `"Analizar"`, `"Vaciar"` | the originals do not move |
| 14 | Drag a download to the bar and return it; `"En vivo"` with many rows | stays where dropped after shell restart; the list scrolls |

## 10. Out of scope

- Calisto permissions in the Island: Calisto has no permission notices.
- Settings screen for `island`; edited in `shell.json`.
- Cancelling a terminal command or a package transaction.
- `pacman` or `paru` progress in a terminal; bash and fish.
- Saving the tray between sessions, and types other than files (text, browser images).
- Berilo private windows: they do not exist today.
- Changing the place of a single download: the place is per kind.
- Stopping a capture client from opening another session after being stopped.
- `push` of NIRI-MELIBEA and upstream sync.
