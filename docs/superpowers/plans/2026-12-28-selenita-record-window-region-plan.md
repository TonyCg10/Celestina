# Selenita record window and region — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans, in one session.

**Goal:** `selenita --record-window` and `--record-region`.

**Architecture:** the recorder first *aims* (picker or `slurp`), then prepares
a source: the portal's monitor stream (region, cropped) or niri's Mutter
ScreenCast stream (window). The pipeline gets a `Frame` (crop or fixed size).

**Spec:** `docs/superpowers/specs/2026-12-28-selenita-record-window-region-design.md`

**Unit:** `SEL-7-A` (`suite:`, shell and Selenita), one delivery. Worktree
`CELESTINA.worktrees/suite-SEL-7-A`.

## Global constraints

- **Start only after `SEL-CANCEL-1` is on `main`** (`Report::Cancelled`); then
  `git merge origin/main`.
- Read before code: `python3 scripts/agent-context.py selenita`,
  `docs/standards/rust.md`.
- Per chunk: `cargo check` and filtered `cargo test` only.
  `core`/`engine` live in `celestina-rs/`, the window in `selenita/`.
- No agent records the real session. Tests use fakes (`SELENITA_FAKE=1`).
- No smoke (author's rule, 2026-12-17); evidence says so.
- No new dependencies. Elements used: `videocrop`, `videoscale` (installed).
- Product copy, exact (existing notice component, no new UI):
  - `"No se ha podido capturar la ventana."`
  - `"La zona tiene que estar en un solo monitor."`
  - `"La zona es demasiado pequeña para grabar."`
  - `"No se puede grabar una zona en un monitor girado."`

## Review focus

1. Record key pressed again while the picker is open: dropped, no instant stop (task 1 test).
2. Window closed while recording: file published (task 1 test).
3. Window closed between click and start: notice, idle, no file (task 1 test).
4. Click without drag in `slurp`: "too small" notice (task 2 test).
5. Window resized or menu past its edge: video keeps size (live check).

---

### Task 1: record a window (`SEL-7-A.1`)

**Files** (`CR` = `celestina-rs/crates`):
- Create: `CR/selenita-engine/src/window_cast.rs`
- Modify: `CR/selenita-core/src/{niri,record}.rs`, `CR/selenita-engine/src/{record,recorder,flags,lib}.rs`,
  `selenita/src/{app,main,record/mod,bus/mod}.rs` and their tests

**Interfaces — produces:**

```rust
// core/niri.rs — sends "PickWindow", reads Ok.PickedWindow; None = Escape.
pub fn ask_window(socket: &Path, deadline: Duration) -> Result<Option<Window>, NiriError>;   // 60 s
pub fn parse_picked_window(json: &str) -> Result<Option<Window>, NiriError>;
// core/niri.rs Output gains
pub mode: (u32, u32), pub scale120: u32 /* scale × 120 */, pub transformed: bool,

// core/record.rs
pub enum Frame { Whole, Crop { left: u32, top: u32, right: u32, bottom: u32 }, Fit { w: u32, h: u32 } }
// Pipeline gains `pub frame: Frame`

// engine/window_cast.rs
pub struct WindowCast;                      // Drop calls Session.Stop
pub fn open(window: u64) -> Result<(WindowCast, u32 /* node */), PortalError>;
impl WindowCast { pub fn gone(&self) -> bool; }   // session `Closed` seen

// engine/record.rs
pub enum What { Chosen, Focused, Window, Region { accent: String, background: String } }
// Request.focused: bool  ->  Request.what: What

// engine/recorder.rs
pub struct Aim { pub output: Option<String>, pub window: Option<u64>, pub frame: Frame }
fn aim(&mut self, what: &What) -> Result<Aim, RecordError>;      // may block on the person
fn prepare(&mut self, aim: &Aim, pick: Option<&Path>) -> Result<Prepared, RecordError>;
fn source_gone(&mut self) -> bool;
```

D-Bus, `org.gnome.Mutter.ScreenCast` at `/org/gnome/Mutter/ScreenCast`:
`CreateSession(a{sv} {}) -> o`; `Session.RecordWindow(a{sv} {"window-id": t,
"cursor-mode": u 1, "is-recording": b true}) -> o`; subscribe
`Stream.PipeWireStreamAdded(u)`; `Session.Start()`; node within 10 s;
`Session.Stop()`; signal `Session.Closed`. Source check:
`NIRI-MELIBEA/src/dbus/mutter_screen_cast.rs`. Blocking and deadline pattern as
in `portal.rs::call`.

Rules:
- Window source: `fd: None`; `reopen` returns `Ok(None)`.
- `Frame::Fit` = window size × its output's scale (`niri::output_of`), each side
  even and at least 128. Tokens before the encoder:
  `videoconvert ! videoscale add-borders=true ! video/x-raw,width=W,height=H,pixel-aspect-ratio=1/1 !`.
- `aim` `None` from the picker: `PortalError::Cancelled` (quiet end).
- New `RecordError::Window(String)`, first copy line.
- Worker: `source_gone()` while recording = stop and publish.
- Worker: a `Toggle` asked before the recording began is dropped (same
  mechanism as `stopped_at`).
- Bus: `RecordWindow()`. Flag: `--record-window` → `Launch::RecordWindow`.

- [ ] Write failing tests:
  - `parse_picked_window`: a window → `Some(id 7)`; `null` → `None`.
  - `flags`: `["--record-window"]` → `Launch::RecordWindow`.
  - `record.rs` (core): `Frame::Fit{w:800,h:600}` description contains
    `video/x-raw,width=800,height=600,pixel-aspect-ratio=1/1`; `Frame::Whole` unchanged.
  - worker: `a_picked_window_records_without_the_portal`;
    `escape_in_the_picker_is_cancelled_not_failed`;
    `a_closed_window_publishes_what_was_recorded`;
    `a_window_gone_before_the_start_says_so_and_writes_nothing`;
    `a_toggle_asked_while_picking_is_dropped`.
  - `bus`: `Launch::RecordWindow` ↔ `Request::RecordWindow`.
- [ ] Implement; `Fake` gets `window: Option<u64>` (`None` = Escape) and `gone: bool`.
- [ ] `cargo check -p selenita-core -p selenita-engine` (in `celestina-rs/`), `cargo check` (in `selenita/`); filtered tests pass.
- [ ] Commit (`selenita:` prefix).

**Stop for the author (live check, before task 2):** `cargo build` in
`selenita/`, then they run the debug binary with `--record-window`: record,
resize, open a menu, switch workspace, minimize, close. Stream failure here
reopens the approach.

### Task 2: record a region (`SEL-7-A.2`)

**Files:** Create `CR/selenita-core/src/region.rs`; modify `core/{lib,record}.rs`,
engine `{recorder,record,flags,backend}.rs` (`slurp_cancelled` → `pub(crate)`),
`selenita/src/{app,record/mod,bus/mod}.rs` and tests.

**Interfaces — consumes** `What`, `Aim`, `Frame`, `Output` fields. **Produces:**

```rust
pub const MIN_SIDE: u32 = 128;   // hardware H.264 refuses smaller frames
pub struct RegionCrop { pub output: String, pub left: u32, pub top: u32, pub right: u32, pub bottom: u32 }
pub enum RegionError { SpansOutputs, Transformed, TooSmall }
pub fn crop_for(region: Geometry, outputs: &[Output]) -> Result<RegionCrop, RegionError>;
```

Rules: offsets = (region − output origin) × scale, rounded down; width and
height down to even; `aim` returns `output: Some(..)` so the existing pick
request answers the portal without a dialog; `Frame::Crop` tokens
`videocrop left=L top=T right=R bottom=B !` before `videoconvert`. Request
colours: the same the capture line passes to `slurp`. Bus `RecordRegion()`,
flag `--record-region`.

- [ ] Write failing tests:
  - `crop_for`, output at `1920,0`, logical 2560×1440, mode 3840×2160, scale120 180,
    region `2020,100 400x200` → left 150, top 150, right 3090, bottom 1710.
  - output at `0,120`, 1920×1080 ×1, region `10,130 301x201` → 10, 10, 1610, 870.
  - region across two outputs → `SpansOutputs`; `1x1` → `TooSmall`; transformed → `Transformed`.
  - `flags`: `--record-region`; core pipeline: crop tokens; worker:
    `a_region_asks_the_portal_for_its_output_and_crops`,
    `escape_in_slurp_is_cancelled`, `a_click_without_drag_says_too_small`.
- [ ] Implement; checks and filtered tests as task 1; commit.

### Task 3: capture menu rows (`SEL-7-A.3`)

Approved preview, variant A, 2026-12-28:
<https://claude.ai/artifact/Ad79S7ZkpniQHZh6JEDdbE>.

**Files:** `celestina/src/screenshot/{mod,view,runner}.rs`, `celestina/src/copy.rs`
(its `CAPTURE_*` block) and their tests.

**Interfaces — consumes** the flags of tasks 1 and 2. **Produces**
`CaptureAction::{RecordRegion, RecordWindow}`, `ALL` of 10.

Record group, in order (stopped):

| Action | Label | Icon | Hint | argv |
|---|---|---|---|---|
| `RecordRegion` | `"Grabar una región"` | `crop` | `A` | `selenita --record-region` |
| `RecordWindow` | `"Grabar una ventana"` | `app-window` | `N` | `selenita --record-window` |
| `RecordFocused` | `"Grabar esta pantalla"` | `video` | `R` | `selenita --record-focused` |
| `Record` | `"Grabar: elegir pantalla"` | `film` | `V` | `selenita --record` |

While recording: the stop row (`Record`) alone, with no hint.

- [ ] Failing tests: the record group has these four in this order; each argv
  and hint as above; while recording, one row with an empty hint; the menu fits
  `MENU_SHORT` (no label cut).
- [ ] Implement; `cargo check -p celestina` and `cargo test -p celestina screenshot`
  in `celestina/`; commit.

### Task 4: documents (`SEL-7-A.4`)

- [ ] Ledger row `SEL-7-A` (`suite:`) in the standing suite plan TRK-1, as
  SEL-RUST-3 had; Selenita's roadmap scope row, exclusion "recording one
  window alone" removed.
- [ ] `selenita/README.md` flags; `VALIDATION.md` `VAL-SEL-WINDOW`,
  `VAL-SEL-REGION` (the live cases above); evidence file and inventory.
- [ ] Commit.

### Close

Batch (`cargo fmt`, `python3 scripts/session-checks.py selenita` and `celestina`; also the
engine and core tests in `celestina-rs/`, since Berilo uses `selenita-engine`)
→ `/simplify` → final review `SEL-7-A.R` → landing command for the author.

### After landing: keys (`~/.config/niri/config.kdl`, `binding-mode "tools"`)

Only with the author's yes. No Shift (author, 2026-12-28). `R` and `V` stay.

```kdl
N hotkey-overlay-title="Grabar una ventana" { spawn "selenita" "--record-window"; }
A hotkey-overlay-title="Grabar una región" { spawn "selenita" "--record-region"; }
```

## Models (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| A.1 window | Sonnet 5.6 | medium | D-Bus and worker states, tests with fakes |
| A.2 region | Sonnet 5.6 | medium | geometry with exact cases |
| A.3 menu rows | Sonnet 5.6 | medium | approved preview, exact table |
| A.4 documents | Sonnet 5.6 | low | forms |
| A.R review | Opus 5.6 | high | different from implementer |
