# CEL-I-044 · Removable storage — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development (recommended)
> or superpowers:executing-plans. Steps use `- [ ]`. Read the root `AGENTS.md`, `celestina/AGENTS.md`,
> `docs/standards/verification.md` and the spec first. No per-task reviewer (the session reads each
> diff); the unit ends with `CEL-I-044.R`.

**Goal:** a USB stick or an external disk plugged in after the shell started is mounted as the
user, announced with a persistent notice (`"Abrir"`, `"Expulsar"`), shown in a new `storage` bar
piece with its sheet, and ejected from the shell: every filesystem unmounted, then the drive
powered off.

**Architecture:** a pure domain in `celestina-shell` (the "counted" rule, the state, the notice and
eject decisions); a system-bus worker in `celestina/src/storage/` that reads UDisks2's
`ObjectManager`, diffs snapshots and makes the only writes (`Filesystem.Mount`, `Filesystem.Unmount`,
`Drive.PowerOff`, `Drive.Eject`); a piece and a sheet in the Island's own style; notices through
the shell-origin actions of CEL-I-042. Tests run against a fake UDisks2 added to
`celestina-fake-system`; nothing touches the real udisks.

**Tech stack:** Rust, zbus 5 blocking API (system bus), `rustix::fs::statvfs` (already a
dependency; no new package), `celestina-ui` views, `celestina-fake-system`.

**Spec:** `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`, section "CEL-I-044 —
removable storage (variant A)", "Constraints" and "Order". Approved preview (variant A, outside the
repository): `/home/toni/CODIGO/previews/2026-12-04-tercera-ola/index.html` (source
`template.html`, section "1 · storage"); published privately at
https://claude.ai/artifact/EJvocnJtAKDQt8CwA4urBc. It is the reference of the implementation and of
the review.

**Size and tier (estimates).** Large unit, its own session (several chunks, two crates, a fake
bus). Expected landing tier: `medium`, or `large` if the ledger kind counts as a milestone with
three or more zones; the smoke then runs the phases the paths reach plus `bar` and `overview`, or
the full smoke because `app.rs`, `lib.rs` and the toolkit are shared inputs. Never `critical`: the
unit adds no file under `celestina/scripts/`, `celestina/src/polkit`, `celestina/src/lock` or any
other sensitive path (`docs/standards/verification.md`, "Sensitive paths"), and must not. It is a
data path, not a security path: two review rounds.

## Dependencies

- **STYLE-ICONS-7** lands first: the icons `usb` and `eject`. `hard-drive`, `folder-open` and
  `loader-circle` already exist in `celestina-style/icons`. Until STYLE-ICONS-7 is on `main`, the
  session works on top of it (stacked unit; see the memory note on stacked units: rebuild by
  cherry-pick when the dependency lands).
- **CEL-I-042** (notices with their own actions) lands first. Its plan is
  `docs/superpowers/plans/2026-12-04-celestina-notices-updates-plan.md`; the names below are its
  names, marked "from CEL-I-042". If its code differs when this unit starts, align the names in
  Task 4 and change nothing else.

### Interface from CEL-I-042

| Need | Shape, from CEL-I-042 |
|---|---|
| A shell-owned notice carries an origin | `Incoming.origin: Origin::Shell(ShellOrigin { source: NoticeSource, slot: u64 })`; CEL-I-044 adds the variant `NoticeSource::Storage`; the slot is the per-run ordinal of a drive |
| Invoking an action reaches the loop | `NotificationsEvent::Shell(ShellNoticeEvent::Invoked { origin, key })` inside `Message::Notifications`, routed to `App::shell_notice`; CEL-I-044 fills the dispatch arm for `Storage` |
| Close and expiry reach the loop | `ShellNoticeEvent::Closed { origin, reason }` |
| Persistent | `expire_timeout: 0` on a shell notice never expires and survives routine arrivals |
| Updatable in place | posting again with the same `ShellOrigin` keeps the id and place (`replaces_id` is ignored) |
| Spinner | `Incoming.busy: bool` (the spinner replaces the buttons) |
| Danger button | `Incoming.danger: Option<String>`; unused here (`"Expulsar"` is neutral in the preview) |
| Raise and withdraw | `App::raise_notice(&mut self, incoming: Incoming) -> bool`; `NotificationsCommand::CloseOwn(ShellOrigin)` |

CEL-I-044 adds no field to `Incoming`.

## Global Constraints

- Copy is Spanish and lives only in `celestina/src/copy.rs`; code, comments, tests and this plan's
  prose are English. The strings below are the preview's, plus the ones marked **new** (author to
  confirm).
- Tests never write to the real udisks, NetworkManager, BlueZ, PipeWire or keyring: the worker is
  tested against the fake on a private `dbus-daemon` (`FakeSystem`, skipped when `dbus-daemon` is
  missing). Nothing runs `celestina` or `celestina-lock` against the live session, nothing touches
  `/etc`, no test mounts, unmounts or powers off a real device. The plan's one live-system read is
  `udisksctl dump` and `busctl --system introspect`, read only (done once; results recorded below).
- The worker opens the system bus with `NoAutoStart` on every call (as `power.rs`): the shell never
  starts `udisksd`.
- Eject order is a data-path rule: `Drive.PowerOff` or `Drive.Eject` is called only after every
  filesystem of the drive reports no mount point. A failed unmount stops the sequence.
- Nothing is mounted at the shell's start (spec call): the first read of the bus is the baseline.
- Never `force` an unmount, never `Format`, `Repair`, `SetLabel` or `TakeOwnership`: the worker's
  only writes are the four listed above.
- Text that comes from a device (label, vendor, model) is hostile: control characters dropped,
  length bounded, never used in a command line or a path. Paths for `"Abrir"` come from udisks'
  `MountPoints` and are checked absolute.
- Dark theme only, no tooltips, sizes from `Theme` and tokens (`celestina_tokens::size::ROW_HEIGHT_LG`
  = 52, `linear_track_height` = 4); no literal pixel the preview does not fix.
- Version, ledger row, `VALIDATION.md` row and inventory follow the unit's landing (see "Landing
  records").

## What the live system showed (read only, 2026-12-04)

`udisksctl dump` and `busctl --system introspect org.freedesktop.UDisks2` on the author's machine:

- The two USB disks (`Samsung PSSD T7` on `sda`, `WDC WD40NDZW` in an enclosure on `sdb`) have
  `Drive.Removable` true, `ConnectionBus` `usb`, `CanPowerOff` true, `Ejectable` false,
  `Optical` false; their blocks have `HintSystem` false, `HintIgnore` false, `HintAuto` true, and
  `Filesystem.MountPoints` `/mnt/samsungT7` and `/mnt/wd4t`.
- **Both are in `/etc/fstab`** (`Block.Configuration` holds an `fstab` entry with `nofail`), mounted
  at boot, not by udisks. So under the spec's plain rule both would count, the piece would be there
  permanently, and `"Expulsar"` would unmount and power off the author's backup disks.
- The internal disks: `HintSystem` true or `Removable` false, `ConnectionBus` empty.
- `Filesystem.Size` is 0: the used space is not a udisks property. It comes from
  `rustix::fs::statvfs` on the mount point.
- `Block.IdLabel` is empty on a bare disk node (`sda`) and set on the partition (`sda1`,
  `Samsung T7`); the partition's `Drive` points to the same drive object.
- `org.freedesktop.UDisks2.Filesystem` methods: `Mount(a{sv}) -> s`, `Unmount(a{sv})`.
  `Drive` has `Eject(a{sv})` and `PowerOff(a{sv})`.

## Decisions the plan takes (the author may overrule; see the report)

1. **A block with an `fstab` or `crypttab` entry in `Block.Configuration` does not count.** The
   author declared it permanent. It is never auto-mounted, never listed, never ejectable here. This
   is the one deviation from the spec's literal rule and it is what keeps the piece out of the bar
   on this machine. (If the author wants them listed, delete the `configured` check in
   `Volume::counted`; one test flips.)
2. **Mount on plug needs `HintAuto` true** besides "counted": udisks' own automount hint.
3. **One notice per drive**, not per volume, posted when the drive's volumes have settled (500 ms
   after the last change of that drive). The notice's slot is a per-run ordinal of
   the drive (`ShellOrigin { source: Storage, slot }`), never an object path; the action keys are
   the plain `"open"`, `"eject"` and `"retry"`, and the state maps slot to drive.
4. **Domain in `celestina-shell`, worker and views in `celestina`.** New module
   `celestina-rs/crates/celestina-shell/src/storage.rs` (pure, no D-Bus); product code in
   `celestina/src/storage/` (`mod.rs`, `worker.rs`, `view.rs`, `notice.rs`).
5. **A duty `storage`** (`duties.storage`, `on` by default, lenient like `bubbles`): off means no
   worker, no mounting, no piece. Mounting a device is a side effect worth a switch.
6. **Worker wakes on signals but always re-reads a snapshot.** Signals (`InterfacesAdded`,
   `InterfacesRemoved`, `PropertiesChanged`) only wake it; it calls `GetManagedObjects`, diffs the
   snapshot against the last (pure `diff`), and acts on the changes. A 20 s safety re-read covers a
   missed signal. If the signal pump cannot be ended within the worker's join bound (Task 3, step
   1), fall back to re-reading every 2 s with no pump; the diff, and so every other test, is the
   same.
7. **Eject target:** `Drive.Eject` when the drive is optical; otherwise `Drive.PowerOff` when
   `CanPowerOff`; otherwise only the unmounts (a card reader that cannot power off: the notice
   still says `"Ya puedes quitarlo"`).
8. **Encrypted volumes** (`IdType` `crypto_LUKS`) are announced, not unlocked, not listed in the
   sheet (nothing is mounted). Unlocked encrypted volumes of a drive are not handled: if
   `PowerOff` fails because one is open, the generic eject failure shows.
9. **Size text:** SI units, comma decimal; the title rounds to a whole unit from 10 up, else one
   decimal; free space one decimal with `,0` dropped. A stick that reports 31.9 GB reads
   `"USB de 32 GB"`.
10. **Default layout:** `"storage"` is inserted into `BarLayout::default().end` after `"clipboard"`
    and before `"session"`. The author's own `shell.json` lists its pieces by hand (the same step
    `screenshot` needed): he adds `"storage"` himself; the plan does not write his file.

## Copy (in `celestina/src/copy.rs`, constants unless a function is named)

Preview strings: `PIECE_STORAGE` `"Almacenamiento"`; titles by kind `"USB de {size}"` and
`"Disco externo de {size}"`; mounted body `"Montado en {path}"`; buttons `"Abrir"`, `"Expulsar"`,
`"Reintentar"`; ejecting body `"Expulsando {name}…"`; done `"Ya puedes quitarlo"` with body
`"{name} se ha expulsado."`; busy `"No se puede expulsar: hay archivos abiertos en {name}"`;
unrecognized `"Formato no reconocido"`; sheet caption `"{free} libres"`, ejecting caption
`"Expulsando…"`, last row `"Abrir"` with detail `"Todas las unidades en Siderita"`; accessible
names `"Abrir {name} en Siderita"`, `"Expulsar {name}"`, `"Almacenamiento: {n} montado"`.

**New, author to confirm:** optical title `"Disco óptico"`; encrypted body `"Disco cifrado"`
(the preview's `"Cifrado: desbloquéalo para abrirlo"` promises an unlock the spec defers); mount
failure body `"No se pudo montar {name}"`; generic eject failure `"No se pudo expulsar {name}"`;
several volumes in one drive `"{n} volúmenes montados"` (the open action then opens the user's
`/run/media/<user>` directory).

Functions: `storage_title(kind, size_bytes) -> String`, `storage_size(bytes) -> String` (rule 9),
`storage_free(free_bytes) -> String`.

## Review Focus

1. **A device unplugged mid-eject or mid-mount:** the drive vanishes while `Unmount` or `PowerOff`
   is in flight. Expected: no panic, no stuck spinner, the notice ends (`"Ya puedes quitarlo"`
   only if the unmounts finished; otherwise the failure text), the piece drops the device. Tests:
   Task 3 `drive_removed_during_eject_ends_the_eject`, Task 1 `removed_drive_clears_its_ejecting_flag`.
2. **Unmount refused as busy:** nothing is powered off, the other volumes' state stays true, the
   notice says which drive, `"Reintentar"` repeats the whole sequence. Tests: Task 3
   `busy_unmount_never_powers_off`, Task 4 `retry_runs_the_eject_again`.
3. **Hostile label or model:** control characters, newlines, a 4 KiB label, bidi marks, `../`, a
   leading `-`. Expected: sanitized, bounded, never in a path or argv. Tests: Task 1
   `hostile_names_are_sanitized`, Task 4 `open_uses_the_mount_point_only`.
4. **Filesystem interface appears after the block** (udisks probes, then adds `Filesystem`) and
   **a block that appears already mounted** (by another program): mounted exactly once, never
   twice, never a device that was there at start. Tests: Task 3 `filesystem_added_later_mounts_once`,
   `devices_present_at_start_are_not_mounted`, `already_mounted_block_is_not_mounted_again`.
5. **udisksd absent, restarted, or a bus that dies:** the worker publishes unavailable once,
   retries with backoff, never starts udisks, and recovers when it returns. Tests: Task 3
   `absent_udisks_is_unavailable_and_never_activated`, `udisks_that_returns_is_picked_up`.
6. **Several partitions on one stick, one of them unreadable:** one notice for the drive, the
   readable volumes mounted, the unreadable one named in no mounted list. Test: Task 1
   `partial_drive_counts_only_what_is_mounted`.

## Files

Create:
- `celestina-rs/crates/celestina-shell/src/storage.rs` — pure domain and its tests.
- `celestina/src/storage/mod.rs` — `StorageHandle`, `StorageEvent`, `StorageCommand`, loop-side
  reducer glue.
- `celestina/src/storage/worker.rs` — the bus worker.
- `celestina/src/storage/notice.rs` — builds the `Incoming` of each notice state.
- `celestina/src/storage/view.rs` — the sheet's views and sizes; `StorageCore` (body of the sheet).
- `celestina/src/pieces/storage.rs` — the piece.
- `celestina/docs/evidence/2026-12-0X-cel-i-044-removable-storage.md` (date of the landing).

Modify:
- `celestina-rs/crates/celestina-shell/src/lib.rs` (`pub mod storage;`),
  `.../settings.rs` (`Duties.storage`, default layout).
- `celestina/crates/celestina-fake-system/src/lib.rs` (fake UDisks2).
- `celestina/src/lib.rs` (`pub mod storage;`), `src/message.rs` (`Message::Storage`),
  `src/app.rs` (duty, state, notices, reducer, open), `src/copy.rs`.
- `celestina/src/pieces/mod.rs` (`pub mod storage;`, `SheetKind::Storage`, `PieceAction::Storage`,
  `PIECES`, a `BarCx` slice, the table tests), `src/island/sheets.rs` and `src/sheet/body.rs`
  (`SheetBody::Storage`, one arm in each match that lists `SheetBody::Screenshot`),
  `src/island/mod.rs` (hold the state, push it to an open sheet), `src/island/bar_tree.rs` (fixture
  slice).
- Fixture literals of `Services {` in `celestina/tests/connectivity_bus.rs` and
  `celestina/src/connectivity/power.rs` (add `udisks: false`).
- Records: `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, `celestina/VALIDATION.md`,
  `celestina/README.md` only if it lists pieces (grep first).

## Models and chunks

The table is a heuristic estimate, not a measurement.

| Chunk | Model | Reasoning | Why |
|---|---|---|---|
| CEL-I-044.1 · pure domain | Opus | high | the counted rule, eject plan and notice state decide the data path |
| CEL-I-044.2 · fake UDisks2 | Sonnet | medium | protocol surface is mechanical once the recorded properties are fixed |
| CEL-I-044.3 · bus worker | Opus | high | concurrency, signals, ordering of unmount and power off |
| CEL-I-044.4 · loop wiring, notices, open | Sonnet | medium | plan fixes the messages; follows CEL-I-042's names |
| CEL-I-044.5 · piece, sheet, copy | Sonnet | medium | views follow the preview's file:line values |
| CEL-I-044.6 · records and wording | Sonnet | low | ledger, VAL, evidence; `/simplify` and `stop-slop` first |
| CEL-I-044.R · final review | Fable | high | not the implementers' models; `/code-review`, up to two rounds |

.1 first; .2 may run alongside .1 (different crates, no shared files); .3 needs .1 and .2; .4 needs
.1, .3 and CEL-I-042; .5 needs .1 and STYLE-ICONS-7 and can run alongside .3 in its own worktree
(no shared files with .3; both touch `pieces/mod.rs` only through .5). The session reads each diff;
no reviewer per chunk. Subagents answer in caveman mode and say what they did not check.

## Verification (proportional)

- Per chunk: the named tests only.
- Before review: `python3 scripts/session-checks.py celestina` from the worktree root, and for the
  pure crate, from `celestina-rs/`: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo test --workspace --locked` (the `celestina` workspace does not run the domain crate's
  tests). Then `bash scripts/check-architecture-contract.sh`.
- One smoke: the landing's, at its tier. No nest unless chunk .5's sheet cannot be judged from the
  unit tests; if one is needed, `celestina/scripts/dev-session.sh --own-bus` with the fake bus
  (never the live bus), one capture of the sheet.
- The author tries it live: `VAL-CEL-I-044`. **Left unseen by the session:** the real udisks
  (mount, polkit prompts, power off of a real device), the look of the piece, the sheet and the two
  notices on screen, the hand-off to Siderita, the author's own `shell.json`.

---

## CEL-I-044.1 · Pure domain

### Task 1: the storage state in `celestina-shell`

**Files:**
- Create: `celestina-rs/crates/celestina-shell/src/storage.rs` (tests in-module)
- Modify: `celestina-rs/crates/celestina-shell/src/lib.rs` (`pub mod storage;`)

**Interfaces:**
- Produces (all `Clone, Debug, PartialEq, Eq` unless noted):
  - `pub struct DriveId(String)` with `DriveId::new(path: &str) -> Option<DriveId>` (must start with
    `/org/freedesktop/UDisks2/drives/`, at most 256 bytes) and `as_str()`.
  - `pub struct BlockId(String)` likewise under `/org/freedesktop/UDisks2/block_devices/`.
  - `pub enum Kind { Usb, Disk, Optical }`.
  - `pub enum FsState { Mounted(Vec<PathBuf>), Unmounted, Encrypted, Unrecognized }`.
  - `pub struct Volume { pub block: BlockId, pub label: String, pub size: u64, pub state: FsState }`.
  - `pub struct Device { pub drive: DriveId, pub name: String, pub kind: Kind, pub size: u64,
    pub can_power_off: bool, pub ejectable: bool, pub volumes: Vec<Volume> }`.
  - `pub struct RawBlock { pub id: BlockId, pub drive: Option<DriveId>, pub hint_system: bool,
    pub hint_ignore: bool, pub hint_auto: bool, pub id_usage: String, pub id_type: String,
    pub id_label: String, pub size: u64, pub mount_points: Option<Vec<Vec<u8>>> /* None: no
    Filesystem interface */, pub configured: bool /* fstab or crypttab entry */, pub is_container:
    bool /* has PartitionTable */ }` and `pub struct RawDrive { pub id: DriveId, pub vendor: String,
    pub model: String, pub size: u64, pub removable: bool, pub connection_bus: String, pub optical:
    bool, pub can_power_off: bool, pub ejectable: bool }`.
  - `pub struct Snapshot { pub drives: Vec<RawDrive>, pub blocks: Vec<RawBlock> }` (what the worker
    reads, bounded: at most 64 drives, 256 blocks).
  - `pub fn counted(drive: &RawDrive, block: &RawBlock) -> bool`.
  - `pub fn devices(snapshot: &Snapshot) -> Vec<Device>` (counted blocks grouped by drive, sorted
    by drive id; only drives with at least one counted block).
  - `pub fn clean_text(raw: &str, max_chars: usize) -> String` (drops control and bidi-format
    characters, trims, cuts at `max_chars`).
  - `pub enum Change { Appeared(Device), Gone(DriveId), Changed(Device) }`;
    `pub fn diff(old: &[Device], new: &[Device]) -> Vec<Change>`.
  - `pub enum PlugAction { Mount(BlockId), Announce(Device), None }`;
    `pub struct Baseline` (set of block ids and drive ids present at the first read) with
    `Baseline::new(snapshot: &Snapshot) -> Baseline`, `fn is_new(&self, block: &BlockId) -> bool`.
  - `pub fn mountable_on_plug(baseline: &Baseline, mounted_once: &BTreeSet<BlockId>, drive:
    &RawDrive, block: &RawBlock) -> bool` (counted, `hint_auto`, has a Filesystem interface with no
    mount point, not in the baseline, not yet in `mounted_once`).
  - `pub enum EjectStep { Unmount(BlockId), PowerOff(DriveId), Eject(DriveId), Done }`;
    `pub fn eject_plan(device: &Device) -> Vec<EjectStep>` (one `Unmount` per mounted volume, in
    listed order, then `Eject` if optical, else `PowerOff` if `can_power_off`, else `Done`); and
    `pub fn power_allowed(device: &Device) -> bool` (true only when no volume is `Mounted`).
  - `pub enum EjectError { Busy, Denied, Gone, Failed }` and
    `pub fn eject_error_of(dbus_error_name: &str) -> EjectError` (`...Error.DeviceBusy` -> `Busy`;
    `...Error.NotAuthorized*` and `org.freedesktop.DBus.Error.AccessDenied` -> `Denied`;
    `...Error.NotFound` and `...UnknownObject` -> `Gone`; anything else `Failed`).
  - `pub enum MountError { Unrecognized, AlreadyMounted, Failed }` and
    `pub fn mount_error_of(dbus_error_name: &str) -> MountError` (`...Error.NotSupported` ->
    `Unrecognized`; `...Error.AlreadyMounted` -> `AlreadyMounted`).
  - `pub struct StorageState { pub devices: Vec<Device>, pub ejecting: BTreeSet<DriveId>,
    pub failed: BTreeMap<DriveId, EjectError>, pub available: bool }` with `fn apply(&mut self,
    changes: &[Change]) -> bool` (returns whether anything shown changed), `fn mounted_devices(&self)
    -> impl Iterator<Item = &Device>` (those with at least one `Mounted` volume: what the piece and
    sheet show), `fn start_eject(&mut self, drive: &DriveId)`, `fn end_eject(&mut self, drive:
    &DriveId, result: Result<(), EjectError>)`.

- [ ] **Step 1: Write the failing tests** (names and the assertions that matter):
  - `fixed_internal_disks_never_count`: `hint_system: true` -> false; `hint_ignore: true` -> false;
    drive not removable and bus empty -> false (the recorded NVMe properties).
  - `the_authors_usb_disks_are_configured_so_they_do_not_count`: the recorded T7 properties with
    `configured: true` -> false; the same with `configured: false` -> true.
  - `a_removable_or_usb_drive_with_a_filesystem_counts`: `removable: true, bus: ""` -> true;
    `removable: false, connection_bus: "usb"` -> true; `id_usage: ""` and no crypto -> false.
  - `encrypted_blocks_count_as_encrypted_and_never_mountable`: `id_type: "crypto_LUKS"` gives
    `FsState::Encrypted`; `mountable_on_plug` false.
  - `devices_group_volumes_by_drive_and_name_falls_back_to_the_model`: label of the first volume,
    else `vendor model`, else `"Disk"` (English fallback; Spanish text is the view's).
  - `hostile_names_are_sanitized`: `clean_text("a\u{0}b\n\u{202e}c", 32) == "abc"`; a 4096-char label
    is cut at 32 chars; a name made only of controls becomes empty (the fallback applies).
  - `devices_present_at_start_are_not_mountable`: block in the baseline -> `mountable_on_plug` false;
    a block added later -> true; after it enters `mounted_once` -> false.
  - `already_mounted_block_is_not_mountable`: `mount_points: Some(vec![b"/mnt/x".to_vec()])` -> false.
  - `partial_drive_counts_only_what_is_mounted`: a drive with two volumes, one `Mounted`, one
    `Unrecognized`: `mounted_devices` yields it with one mounted volume; with none mounted it
    yields nothing.
  - `eject_plan_unmounts_every_volume_before_powering_off`: two mounted volumes and
    `can_power_off` -> `[Unmount(a), Unmount(b), PowerOff(d)]`; optical -> ends in `Eject(d)`;
    neither -> ends in `Done`; an unmounted volume gets no `Unmount`.
  - `power_is_not_allowed_while_anything_is_mounted`: `power_allowed` false with a `Mounted` volume,
    true after every volume reads `Unmounted`.
  - `error_names_map_to_kinds`: the six names above, plus an unknown name -> `Failed`.
  - `diff_reports_appeared_gone_and_changed_once`: equal lists -> no changes; a new device ->
    `Appeared`; mount points changed -> `Changed`; a drive missing -> `Gone`.
  - `removed_drive_clears_its_ejecting_flag`: `start_eject(d)`, then `apply([Gone(d)])` -> `ejecting`
    empty and `failed` empty.
  - `a_failed_eject_is_kept_until_the_next_try`: `end_eject(d, Err(Busy))` -> `failed[d] == Busy`;
    `start_eject(d)` clears it.
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell storage` -> FAIL (module
  missing).
- [ ] **Step 3: Implement** the items above in `storage.rs`; bounds: names at 64 chars, labels at
  64, mount paths at 4096 bytes and only absolute (relative paths are dropped); at most 16 volumes
  per drive. Mount point bytes are the NUL-terminated `aay` of udisks: convert with
  `Path::new(OsStr::from_bytes(..))` after trimming the NUL.
- [ ] **Step 4:** the same command -> PASS; then `cargo clippy -p celestina-shell --all-targets
  --locked -- -D warnings` -> exit 0.
- [ ] **Step 5: Commit** `celestina-maintenance: Add the removable storage domain` (the landing
  applies the real kind).

### Task 2: the duty, the layout and the default end

**Files:**
- Modify: `celestina-rs/crates/celestina-shell/src/settings.rs` (`Duties.storage: Duty` with
  `#[serde(deserialize_with = "lenient_duty_on")]`, default on; the shell writes every duty, so the
  serialized map gains one key; `BarLayout::default().end` gains `"storage"` after `"clipboard"`)
- Test: the module's tests

- [ ] **Step 1: Write the failing tests:** `storage_duty_defaults_on_and_a_typo_stays_on`,
  `storage_duty_round_trips_off`, `the_default_end_zone_lists_storage_between_clipboard_and_session`
  (assert the exact list `["tray","network","bluetooth","volume","brightness","clipboard","storage",
  "session"]`), and fix the existing default-layout and duty-list tests that enumerate every duty.
- [ ] **Step 2:** `cd celestina-rs && cargo test -p celestina-shell settings` -> FAIL.
- [ ] **Step 3:** implement; update the head comment of `BarLayout::default` (the zone's order).
- [ ] **Step 4:** PASS. **Step 5: Commit** `celestina-maintenance: Add the storage duty and its place in the bar`.

---

## CEL-I-044.2 · Fake UDisks2

### Task 3a: the fake on the private bus

**Files:**
- Modify: `celestina/crates/celestina-fake-system/src/lib.rs`; update its head comment and the
  crate `description`
- Modify: the `Services {` literals listed under "Files" (add `udisks: false`)
- Test: in-module tests of the fake (a few: it serves, it records, it removes)

**Interfaces:**
- Produces:
  - `Services.udisks: bool`; `Services::all()` and `none()` set it false; new
    `Services::with_udisks() -> Services` (`none()` plus `udisks: true`). `FakeSystem::serving()`
    lists `"org.freedesktop.UDisks2"` when served.
  - `pub const UDISKS_NAME: &str = "org.freedesktop.UDisks2"`.
  - `pub struct FakeDrive { pub name: &'static str, pub vendor: &'static str, pub model:
    &'static str, pub size: u64, pub removable: bool, pub bus: &'static str, pub optical: bool,
    pub can_power_off: bool, pub ejectable: bool, pub volumes: Vec<FakeVolume> }` and
    `pub struct FakeVolume { pub name: &'static str, pub label: &'static str, pub id_type:
    &'static str, pub size: u64, pub hint_auto: bool, pub configured: bool, pub mounted_at:
    Option<&'static str>, pub filesystem_interface: bool }`; constructors `FakeDrive::usb_stick()`
    (`KINGSTON`, 31_914_983_424 bytes, one `vfat` volume, the recorded flags of the author's T7:
    removable true, bus `usb`, can_power_off true, ejectable false) and `FakeDrive::internal_nvme()`.
  - On `FakeSystem`: `udisks_add_drive(&self, drive: FakeDrive) -> Result<(), FakeError>` (exports
    `/org/freedesktop/UDisks2/drives/<name>` and `block_devices/<volume>` objects and emits
    `InterfacesAdded` through zbus' `ObjectManager` served at `/org/freedesktop/UDisks2`),
    `udisks_add_filesystem_later(&self, volume: &str)` (adds the `Filesystem` interface in a second
    signal), `udisks_remove_drive(&self, name: &str)`, `udisks_script_unmount_error(&self, volume:
    &str, name: &'static str)` and `udisks_script_mount_error(...)` (the next call fails with that
    D-Bus error name), `udisks_mount_points(&self, volume: &str) -> Vec<String>`.
  - Fake behaviour: `Filesystem.Mount` sets `MountPoints` to `/run/media/fake/<label>`, emits
    `PropertiesChanged`, returns that path, never mounts anything; `Unmount` clears it;
    `Drive.PowerOff` and `Drive.Eject` **refuse with `org.freedesktop.UDisks2.Error.DeviceBusy`
    while any volume of the drive still has a mount point** (and record `PowerOff(refused)`), else
    record `PowerOff`, remove the drive's objects and emit `InterfacesRemoved`.
  - Every call is recorded in `Calls` as `UDisks2.Mount <volume>`, `UDisks2.Unmount <volume>`,
    `UDisks2.PowerOff <drive>`, `UDisks2.Eject <drive>`; `GetManagedObjects` is `UDisks2.GetManagedObjects`.

- [ ] **Step 1: Write the failing tests:** `the_fake_udisks_serves_the_manager_and_lists_a_stick`
  (`GetManagedObjects` returns the drive and block objects with the recorded properties),
  `mount_and_unmount_change_mount_points_and_are_recorded`,
  `power_off_is_refused_while_mounted_and_removes_the_drive_after`.
- [ ] **Step 2:** `cd celestina && cargo test -p celestina-fake-system udisks` -> FAIL.
- [ ] **Step 3:** implement with the crate's existing pattern (`serve`, `#[zbus::interface]`
  structs holding `Calls` and shared state in `Arc<Mutex<..>>`); properties exactly as recorded
  above. `Properties` for `Drive`: `Vendor, Model, Size, Removable, ConnectionBus, Optical,
  CanPowerOff, Ejectable`; for `Block`: `Drive` (object path, `/` if none), `HintSystem, HintIgnore,
  HintAuto, IdUsage, IdType, IdLabel, Size, Configuration` (`a(sa{sv})`, an `fstab` entry when
  `configured`); `PartitionTable` is exported on a whole-disk block only when it has partitions.
- [ ] **Step 4:** PASS; `cargo test -p celestina --test connectivity_bus` still passes (no change in
  behaviour for the other fakes).
- [ ] **Step 5: Commit** `celestina-maintenance: Add a fake UDisks2 to the fake system`.

---

## CEL-I-044.3 · The bus worker

### Task 3: `celestina/src/storage/worker.rs`

**Files:**
- Create: `celestina/src/storage/mod.rs` (types below), `celestina/src/storage/worker.rs`
- Modify: `celestina/src/lib.rs` (`pub mod storage;`)
- Test: in-module tests of `worker.rs` against `celestina_fake_system::FakeSystem`

**Interfaces:**
- Consumes: Task 1's domain, Task 3a's fake. Pattern: `celestina/src/connectivity/power.rs`
  (`Worker`, `Bus`, `CALL_TIMEOUT` 3 s, `TICK` 200 ms, `NoAutoStart`, `clip`, journal tokens
  never carry bus text, backoff 5 s to 60 s).
- Produces:
  - `pub enum StorageCommand { Eject(DriveId) }` (a bounded queue of 4, as `PowerProvider`).
  - `pub enum StorageEvent { Available(bool), Changes(Vec<Change>), Mounted { drive: DriveId,
    mount_points: Vec<PathBuf> }, MountFailed { drive: DriveId, error: MountError }, Unrecognized {
    drive: DriveId }, EncryptedFound { drive: DriveId }, Ejecting(DriveId), Ejected(DriveId),
    EjectFailed { drive: DriveId, error: EjectError } }`. `Changes` carries the diff against the
    last snapshot the loop saw, so the reducer applies it with `StorageState::apply`.
  - `pub struct StorageProvider` with `pub fn request(&self, command: StorageCommand) ->
    Result<(), StorageCommand>`; `pub fn spawn(shutdown: &Arc<AtomicBool>, publish: impl
    FnMut(StorageEvent) -> bool + Send + 'static) -> io::Result<(StorageProvider, Worker)>` and
    `spawn_with(bus: Bus, timing: Timing, ...)` (`Timing { safety_poll, settle, retry_start,
    retry_max }`, defaults 20 s, 500 ms, 5 s, 60 s). `Bus` is reused from `connectivity::power`.

- [ ] **Step 1: Decide the wake source (spike, 30 minutes at most).** Write the test
  `shutdown_is_seen_within_a_bound_with_no_signals` first: a worker on a quiet fake bus, `Worker`
  joined within `JOIN_WAIT` (2 s). Build the signal pump as a second thread on its own connection
  with `zbus::blocking::MessageIterator` for the three match rules (manager `InterfacesAdded` and
  `InterfacesRemoved`; `PropertiesChanged` under `path_namespace=/org/freedesktop/UDisks2`), ended
  by dropping its connection. If that test passes, keep the pump. If the iterator cannot be ended
  in bound, remove the pump and re-read every 2 s (decision 6); write this in the evidence.
- [ ] **Step 2: Write the failing tests** (each on a private bus; skipped when `dbus-daemon` is
  missing, as the power tests):
  - `devices_present_at_start_are_not_mounted`: stick added before `spawn`; after the first
    `Changes`, `Calls::count("UDisks2.Mount") == 0`.
  - `a_stick_plugged_later_is_mounted_as_the_user_and_announced`: add after start; events
    `Changes([Appeared])`, `Mounted { mount_points: ["/run/media/fake/KINGSTON"] }`; exactly one
    `UDisks2.Mount`.
  - `filesystem_added_later_mounts_once`: block added without `Filesystem`, then
    `udisks_add_filesystem_later`; one `Mount`.
  - `already_mounted_block_is_not_mounted_again`: `mounted_at: Some(..)` -> zero `Mount`, a
    `Changes` with the volume `Mounted`, no `Mounted` event.
  - `configured_blocks_are_never_listed_or_mounted`: `configured: true` -> no `Appeared`, no `Mount`.
  - `an_unreadable_block_is_announced_unrecognized`: `id_type: ""`, no filesystem interface, no
    partition table; after `settle` an `Unrecognized` event; no `Mount`.
  - `mount_not_supported_is_unrecognized_and_other_errors_fail`: scripted `...Error.NotSupported`
    -> `MountFailed { Unrecognized }`; scripted `...Error.Failed` -> `MountFailed { Failed }`.
  - `an_encrypted_block_is_announced_and_never_unlocked`: `id_type: "crypto_LUKS"` ->
    `EncryptedFound`, zero `Mount`, zero calls to `Unlock`.
  - `eject_unmounts_every_volume_then_powers_off`: two mounted volumes; the recorded calls, in
    order, are `Unmount a`, `Unmount b`, `PowerOff d`; events `Ejecting`, then `Ejected`; the
    drive disappears (`Changes([Gone])`).
  - `busy_unmount_never_powers_off`: scripted `...Error.DeviceBusy` on volume b -> `EjectFailed {
    Busy }`, `Calls::count("UDisks2.PowerOff") == 0` (the fake would also have refused: the worker
    must not even ask), the already unmounted volume a stays unmounted.
  - `optical_drives_are_ejected_not_powered_off` and `a_drive_that_cannot_power_off_ends_after_the_unmounts`.
  - `drive_removed_during_eject_ends_the_eject`: remove the drive after the first `Unmount` ->
    `Ejected` is **not** sent; `EjectFailed { Gone }` is.
  - `eject_of_an_unknown_drive_is_refused_without_calls`.
  - `absent_udisks_is_unavailable_and_never_activated`: `Services::none()` with `udisks` an
    activatable name (`start_activatable`) -> `Available(false)` once, `FakeSystem::activated()`
    empty.
  - `udisks_that_returns_is_picked_up`: bus up with no UDisks2, then a drive; `Available(true)`
    and the drive appears; the backoff doubles from 5 s to 60 s (`Timing` shrinks it in the test).
  - `the_queue_is_bounded_and_refuses_the_rest`.
- [ ] **Step 3: Implement `worker::run`** as the power worker's shape. Each wake: `GetManagedObjects`
  (all calls `NoAutoStart`, 3 s timeout), parse into `Snapshot` with bounds (64 drives, 256 blocks,
  property types checked, a wrongly typed property drops that object), `devices()`, `diff()` against
  the last, publish `Changes` if non-empty, then act: for each new block `mountable_on_plug` ->
  `Mount` with an empty option map (udisks chooses `/run/media/<user>/<label>`) on the worker
  thread, one at a time; remember the block in `mounted_once` whether it succeeded or not. After a
  mount, re-read once so the next `Changes` shows the mount points. `Eject(drive)`: re-read first,
  build `eject_plan` from the fresh device, execute steps in order, after the last `Unmount`
  re-read and check `power_allowed`, only then `PowerOff` or `Eject`; each error name goes through
  `eject_error_of`; a `Drive` that vanished mid-sequence is `Gone`. Publish `Ejecting` before the
  first call. Unrecognized: a block seen new, with no `Filesystem`, no crypto, not a container,
  still without them `settle` later.
- [ ] **Step 4:** `cd celestina && cargo test -p celestina storage::worker` -> PASS (after Step 2's
  FAIL run), then `cargo clippy -p celestina --all-targets --locked -- -D warnings`.
- [ ] **Step 5: Commit** `celestina-maintenance: Add the storage worker`.

---

## CEL-I-044.4 · Loop wiring, notices, Abrir

### Task 4: duty, state, notices and open

**Files:**
- Create: `celestina/src/storage/notice.rs`
- Modify: `celestina/src/storage/mod.rs` (`StorageHandle`: provider plus `DutyWorker`, like
  `phone::PhoneHandle`; run-numbered news), `celestina/src/message.rs` (`Message::Storage(StorageNews)`
  with the run number), `celestina/src/app.rs` (state `storage: StorageState`, `storage_news`,
  `apply_storage` beside `apply_phone_and_bubbles`, the notice handlers below), `celestina/src/copy.rs`
- Test: `celestina/src/storage/notice.rs` tests; the app-level test where `apply_phone_and_bubbles`
  is tested (find with `grep -n "phone_news\|apply_phone" celestina/src/app*`)

**Interfaces:**
- Consumes: Task 3's events and `StorageProvider`; from CEL-I-042: `ShellOrigin`, `Origin::Shell`,
  `NoticeSource` (this task adds `Storage`), `Incoming.busy`, `ShellNoticeEvent`,
  `App::raise_notice`, `NotificationsCommand::CloseOwn`.
- Produces:
  - `pub enum NoticeState { Mounted, Ejecting, Ejected, Busy, Unrecognized, Encrypted, MountFailed,
    EjectFailed }` and `pub fn incoming(state: NoticeState, device: &Device, slot: u64) -> Incoming`
    (title by kind, body and actions as the copy section lists: `Mounted` -> actions `"open"`
    `"Abrir"` and `"eject"` `"Expulsar"`; `Ejecting` -> `busy: true`, no actions; `Busy` ->
    `"retry"` `"Reintentar"`; `Ejected`, `Unrecognized`, `Encrypted`,
    `MountFailed` -> no actions; every state except `Ejected` persistent (`expire_timeout: 0`),
    `Ejected` the default timeout).
  - `pub fn parse_key(key: &str) -> Option<NoticeAction>` with `enum NoticeAction { Open, Eject,
    Retry }` (any other key -> `None`).
  - `pub fn open_target(state: &StorageState, drive: &DriveId) -> Option<PathBuf>`: the first
    mounted volume's first absolute mount point of a one-volume drive; for several volumes the
    parent directory common to them if it is absolute, else the first.

- [ ] **Step 1: Write the failing tests:**
  - `a_mounted_notice_has_open_and_eject_and_stays`: summary `"USB de 32 GB"` for the 31.9 GB stick,
    body `"Montado en /run/media/fake/KINGSTON"`, actions `["open", "Abrir", "eject", "Expulsar"]`,
    `expire_timeout == 0`, origin `Shell { source: Storage, slot: 1 }`.
  - `an_ejecting_notice_updates_in_place_with_a_spinner`: same `ShellOrigin`, `busy` true, no actions.
  - `busy_offers_retry_and_names_the_drive`: body `"No se puede expulsar: hay archivos abiertos en
    KINGSTON"`.
  - `ejected_says_it_can_be_removed_and_expires_normally`.
  - `unrecognized_and_encrypted_have_no_actions`.
  - `keys_parse_and_garbage_is_ignored`: `parse_key("eject") == Some(Eject)`,
    `parse_key("eject:../x") == None`, `parse_key("") == None`.
  - `open_uses_the_mount_point_only`: a volume labelled `"-rf"` or `"../x"` still opens the
    udisks mount point; `launcher::spawn::open_argv(path)` is `["setsid","-f","xdg-open",<path>]`
    (existing function; assert it with a path starting with `/`).
  - app level: `storage_duty_off_starts_no_worker_and_clears_the_state`,
    `a_late_news_of_a_stopped_run_is_dropped` (run number), `eject_action_sends_the_command_for_the_drive_of_its_slot`,
    `an_action_for_an_unknown_slot_does_nothing`, `closing_the_notice_forgets_its_slot_but_not_the_device`,
    `ejected_removes_the_device_from_the_state_and_updates_the_notice`.
- [ ] **Step 2:** `cd celestina && cargo test --locked storage::` -> FAIL.
- [ ] **Step 3: Implement.** On `Mounted`: assign the next slot, raise `NoticeState::Mounted`
  through `App::raise_notice` (its `Incoming` carries the storage origin), keep `slot -> DriveId`.
  `ShellNoticeEvent::Invoked` with source `Storage`: `NoticeAction::Open`:
  `launcher::spawn::open(path)` for `open_target`, log the failure kind only; `Eject` and `Retry`:
  `provider.request(Eject(drive))` and re-raise the notice as `Ejecting`; a refused request (queue
  full) shows `EjectFailed`. `Closed`: forget the slot. Events map: `Ejected` -> notice
  `Ejected`, `EjectFailed{Busy}` -> `Busy`, other errors -> `EjectFailed`, `MountFailed` ->
  `MountFailed` or `Unrecognized`, `EncryptedFound` -> `Encrypted`. No notice for devices already
  mounted at start. Copy: add the constants and the three functions of the copy section, with their
  tests in `copy.rs`'s test module (`storage_size(31_914_983_424) == "32 GB"`,
  `storage_size(2_000_398_934_016) == "2 TB"`, `storage_free(19_500_000_000) == "19,5 GB"`,
  `storage_free(78_000_000_000) == "78 GB"`, `storage_free(0) == "0 B"`).
- [ ] **Step 4:** the same command -> PASS.
- [ ] **Step 5: Commit** `celestina-maintenance: Mount, announce and eject removable storage`.

---

## CEL-I-044.5 · The piece and its sheet

### Task 5: the `storage` piece

**Files:**
- Create: `celestina/src/pieces/storage.rs`
- Modify: `celestina/src/pieces/mod.rs` (`pub mod storage;`, `SheetKind::Storage`, `PIECES` entry
  between `&screenshot::Screenshot` and `&session::Session`, so the tab order holds; a
  `BarCx` field `storage: &'a StorageState`; update the table-order test, the key-uniqueness
  fixture `tests_support::Everything`, and `src/island/bar_tree.rs` fixture)
- Test: in-module, as `pieces/screenshot.rs`

**Interfaces:**
- Produces: `pub struct Storage;` implementing `Piece`; `PieceId("storage")`,
  `name() == copy::PIECE_STORAGE`; `pub fn face(count: usize) -> Face` (icon `"hard-drive"`, text
  none); node key `Key::named("storage")`.

- [ ] **Step 1: Write the failing tests:**
  - `the_piece_is_hidden_while_nothing_is_mounted`: `bar(cx)` is `None` with an empty state, with a
    device whose volumes are all `Unmounted`, and with the duty off (`storage` slice empty).
  - `the_piece_is_a_16px_hard_drive_glyph_in_a_28px_capsule`: `Semantic("hard-drive")`,
    `Role::TextHi`, size 16, width 28 (`conn_glyph::LONE_W`), as `pieces/screenshot.rs`; one or
    two mounted devices draw the same view.
  - `a_click_opens_the_sheet_and_other_gestures_do_nothing`: `Gesture::Primary` ->
    `PieceAction::Sheet(SheetKind::Storage)`; middle, context and scroll -> `PieceAction::None`.
  - the table tests: ids list gains `"storage"` before `"session"`; no two pieces draw the same key.
- [ ] **Step 2:** `cd celestina && cargo test --locked pieces::` -> FAIL.
- [ ] **Step 3:** implement like `pieces/screenshot.rs`. `Piece::page()` is `None`; `face()` returns
  the subtitle's icon `hard-drive` and the text `"Almacenamiento"` through `copy::PIECE_STORAGE`.
- [ ] **Step 4:** PASS. **Step 5: Commit** `celestina-maintenance: Add the storage piece`.

### Task 6: the sheet

**Files:**
- Create: `celestina/src/storage/view.rs` (`StorageCore`, views, sizes)
- Modify: `celestina/src/sheet/body.rs` (`SheetBody::Storage(Box<StorageCore>)` and one arm in each
  match that lists `SheetBody::Screenshot`: size, layout, paint, tree, animating, node rect, input),
  `celestina/src/island/sheets.rs` (open arm for `SheetKind::Storage`, as `SheetKind::Screenshot` at
  ~463), `celestina/src/island/mod.rs` (hold the `StorageState`; push it to an open sheet whenever
  it changes: `StorageCore::set_state(&mut self, state: &StorageState, now: Instant) -> bool`),
  the `PieceAction::Storage(StorageAction)` arm
- Test: in-module tests of `view.rs`; an Island test beside `island/tests/` for open and live update

**Interfaces:**
- Produces: `pub const SHEET_W: f32 = 360.0` (preview `.win.page` width 360; the Island's page-sheet
  padding applies); `pub enum StorageAction { Eject(DriveId), Open(DriveId), OpenAll }`;
  `pub enum Outcome { None, Action(StorageAction) }`; `StorageCore::new(theme, reduced, state,
  now)`, `size()`, `input(ev, now, fit) -> Outcome`, `set_state`, `layout_in`, `paint`, `tree`,
  `is_animating`, `node_rect`, with the shape of `SessionCore` and `CaptureCore`.
- Node keys: `Key::indexed("storage-row", n)`, `"storage-eject"`, `"storage-open-all"`,
  `"storage-note"`, `"storage-track"`.

Values from the preview (`template.html`, CSS comments carry the file:line of the code they copy):
subtitle `sheet/subtitle.rs` (`SUBTITLE_H` 40, icon 22) with icon `hard-drive` and the text
`"Almacenamiento"`; one row per mounted device, `ROW_HEIGHT_LG` (52), padding `md` 12 sides, gap
`md` 12, radius `radius_md` 12, interactive and focusable: a 24 px glyph tile (the device's icon,
`usb` for `Kind::Usb`, `hard-drive` otherwise, tinted `Role::GlyphDevice`, as `rows.rs` `GLYPH`),
the title `"{name} · {kind} · {size}"` with the tail in `TextLo`, body 13; under it a 4 px track
(`theme.linear_track_height`, `ControlFill` background, accent fill, `Role::Warning` fill above 90 %
used), then the caption 11 `TextLo` `"{free} libres"`; at the right a 32 px square eject button
(`radius_button` 10, `eject` icon, hover `ControlFill`), disabled and `TextFaint` while ejecting,
with a 14 px `loader-circle` spinner (the launcher's, `launcher/view.rs:508`) left of it and the
caption `"Expulsando…"`. A failed eject adds a note row under the device: 40 high, left padding 48,
caption 11 `Role::Danger`, the failure text of the notice. Then a divider (as the session menu's),
then the row `"Abrir"` with the `folder-open` icon and the detail `"Todas las unidades en Siderita"`.
Clicking a device row opens its mount point; the eject button ejects; `"Abrir"` opens the user's
media directory (`/run/media/<user>`, taken from the first mount point's parent). The sheet closes
by itself when the last device goes (the piece is gone), through the Island's existing
"anchor vanished" path.

- [ ] **Step 1: Write the failing tests:**
  - `one_device_has_one_tall_row_a_divider_and_the_open_row`: size is `SUBTITLE_H + 52 + divider +
    40 + paddings` exactly as the formula in `list_size(theme, devices, notes)`; two devices add one
    52 row; a failed eject adds 40.
  - `a_usb_row_shows_the_usb_glyph_in_the_device_tone_and_a_disk_the_hard_drive`.
  - `the_track_turns_warning_above_ninety_percent`: fills 0.39 and 0.92 (the preview's two drives).
  - `an_ejecting_row_shows_the_spinner_and_a_disabled_button`: clicking the button then yields
    `Outcome::None`.
  - `clicks_map_to_actions`: row -> `Open(drive)`, eject button -> `Eject(drive)`, last row ->
    `OpenAll`; a click on a `note` -> `None`.
  - `a_hostile_name_cannot_widen_the_sheet`: a 4 KiB name is cut by the domain; the title text node
    is ellipsized at the row's width (the width stays `SHEET_W`).
  - Island: `the_piece_opens_the_storage_sheet_and_the_sheet_follows_the_state` (state changes
    while open: a row appears, a row goes, the last row closes the sheet), `reduced_motion_stops_the_spinner`.
- [ ] **Step 2:** `cd celestina && cargo test --locked storage::view island::` -> FAIL.
- [ ] **Step 3:** implement (the geometry and tints above; text from `copy.rs`; no literal pixel the
  preview does not give). `PieceAction::Storage` turns into the loop's `Message` handled by Task 4's
  open and eject paths.
- [ ] **Step 4:** PASS, then `python3 scripts/session-checks.py celestina` from the worktree root
  (exit 0).
- [ ] **Step 5: Commit** `celestina-maintenance: Add the storage sheet`.

---

## CEL-I-044.6 · Records, wording, review

### Task 7: before the review

- [ ] **Step 1:** `/simplify` on the code, in this session, no subagents.
- [ ] **Step 2:** `stop-slop` on this unit's documents (the evidence text, the ledger text, the
  VALIDATION row, code comments that read as prose). Spanish stays only in `src/copy.rs`; run the
  language guard that the repository's architecture check includes
  (`bash scripts/check-architecture-contract.sh`).
- [ ] **Step 3:** from `celestina-rs/`: fmt, clippy `-D warnings`, `cargo test --workspace --locked`
  (exit 0 each); from the worktree root: `python3 scripts/session-checks.py celestina` (exit 0,
  stamp written).
- [ ] **Step 4:** write the evidence file (below) with the exact commands, exits and limits.
- [ ] **Step 5:** count the diff outside documents and record it in the evidence.

### Task R: `CEL-I-044.R · Final review`

- [ ] Model Fable, reasoning high, `/code-review`, against this plan, the spec section and the
  approved preview. Round 1 reads the whole diff. Round 2 reads only the fixes of round 1. After
  round 2, a defect of the unit's objective (a power-off before an unmount, a mount at start, a
  hostile label reaching a path) is fixed and checked by the session without another reviewer;
  anything else goes to the pending list of the evidence. No third round unless the author asks.
- [ ] Ask the author's word in chat before landing. Land with `scripts/land-unit.py` only on it;
  never two landings or smokes at once (`pgrep -af 'land-unit.py unit'`);
  `timeout -k 60 2700` around a smoke. Push only on his direct word.

## Landing records

The unit writes these at landing, as CEL-I-041 and CEL-D-040 did (the landing appends its own
"Landing" section to the evidence; the ledger row and the VAL row are the unit's).

**Ledger row**, `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, after the last row, columns
as the table's header (`Unit`, `Commit prefix`, `Status`, `Files / areas`, `Diffstat`, `Intended
change`, `Automated evidence`, `Author validation`): `CEL-I-044`, `celestina:`, `done`, the
inventory link `../../inventories/2026-11-25-cel-tracks/CEL-I-044.numstat.tsv`, the diffstat the
landing computes, and the intended change:

> Add removable storage: a system-bus worker follows UDisks2, mounts a USB stick or external disk
> plugged in after the shell started (never one listed in `fstab` or present at start), announces it
> with a persistent notice with `"Abrir"` (the `inode/directory` handler) and `"Expulsar"`, shows
> mounted devices in a new `storage` bar piece with its sheet (variant A), and ejects by unmounting
> every filesystem and then powering the drive off; a busy device, an unrecognized format and an
> encrypted device get their own notices, and a `duties.storage` switch turns the whole feature off
> (the author's request of 2026-12-04; third wave preview variant A approved 2026-12-04; design
> `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`; plan
> `docs/superpowers/plans/2026-12-04-celestina-removable-storage-plan.md`)

with evidence `../../evidence/2026-12-0X-cel-i-044-removable-storage.md` and `VAL-CEL-I-044`.

**`celestina/VALIDATION.md`**, appended after the last row:

> ## VAL-CEL-I-044 — A USB stick is mounted, announced and ejected from the shell
>
> - **Status:** pending
> - **Related implementation:** CEL-I-044 (UDisks2 worker, the `storage` piece and sheet, the
>   notices with `"Abrir"` and `"Expulsar"`)
> - **Requires:** the deployed shell after the landing of CEL-I-044 and CEL-I-042, STYLE-ICONS-7,
>   a new login, `"storage"` added to `bar.end` in the author's `shell.json`, a spare USB stick
>   (not one of the `fstab` disks)
> - **Procedure:** (1) With the shell running, plug the stick in. (2) Click `"Abrir"` in the
>   notice. (3) Open the piece's sheet: check the name, size and used space. (4) Open a file from
>   the stick in a terminal's directory (`cd` into it) and press `"Expulsar"`. (5) Leave the
>   directory, press `"Reintentar"`. (6) Plug in a stick with an unknown format. (7) Look at the bar
>   with only the `fstab` disks mounted. (8) Set `duties.storage` to `"off"`, plug the stick
> - **Pass condition:** (1) a notice `"USB de ..."` and the stick mounted under `/run/media/<user>`,
>   the piece appears. (2) Siderita opens that directory. (3) a row with the usb glyph, the used
>   bar and an eject button. (4) a notice that says files are open on the stick, the stick still
>   mounted. (5) a spinner, then `"Ya puedes quitarlo"`, the piece gone, the stick's light off.
>   (6) `"Formato no reconocido"`. (7) no `storage` piece. (8) nothing is mounted or announced
> - **Result:** not run
> - **Evidence:** none

**Evidence**, `celestina/docs/evidence/2026-12-0X-cel-i-044-removable-storage.md`: the repository's
template (header, Procedure, Result, Limits, Follow-up, Landing). Limits to write: nothing ran
against the real udisks; the fake's behaviour is the recorded properties of the author's two USB
disks and the stick fixture; the polkit prompt for an unmount of another user's mount was not
exercised; the look was judged from unit tests and the approved preview only (or one nest capture,
if one was made); the spike's outcome for the signal pump.

## Self-review (done by the plan's author)

- Spec coverage: worker with `ObjectManager` and the filter (Tasks 1, 3); mount on plug as the user
  (3); notice with `"Abrir"`, `"Expulsar"` (4); eject order, PowerOff and Eject, busy,
  unrecognized, encrypted (1, 3, 4); piece in `bar.end` with sheet and states one stick, a stick
  and a disk, ejecting, busy (5, 6); `Abrir` with the `inode/directory` handler (4: `xdg-open`,
  checked live as `org.celestina.Siderita.desktop`); icons from STYLE-ICONS-7 (dependency);
  nothing mounted at start, a pulled device simply disappears (3).
- Not in the spec, added: the `fstab` rule, the `HintAuto` condition, the duty, the worker's
  snapshot-diff, the several-volume notice. Each is listed under "Decisions" or "Copy".
- Names checked across tasks: `DriveId`, `BlockId`, `Device`, `Volume`, `Snapshot`, `Change`,
  `StorageState`, `EjectStep`, `EjectError`, `MountError`, `StorageEvent`, `StorageCommand`,
  `StorageProvider`, `NoticeState`, `StorageAction`, `StorageCore`.
- The size of this plan is long for its spec because the unit crosses two crates and a fake bus;
  bodies are left to the implementer wherever the signature and the tests fix them.
