# Island live v1: implementation plan

- **Unit:** `CEL-D-049`, one delivery. One chunk, one commit (`suite-maintenance: …`), checked with `cargo check -p` and filtered tests only. No smoke or nest unless the author asks.
- **Approved:** by the author on 2026-12-27, plan and previews as they are. Base: `main` with `CEL-D-048`.
- **Approved previews** (in the author's workspace, outside this repository): `CODIGO/docs/planes/2026-12-27-isla-en-vivo.html` and `CODIGO/docs/planes/2026-12-27-isla-v1-preview/index.html` (the changes, <https://claude.ai/artifact/2oQ6RKKBwosSh7eaipmXFe>). Source rules and plan, in Spanish: `CODIGO/docs/planes/2026-12-27-isla-en-vivo-v1.md` and `-v1-plan.md`.
- **v1 is:** something usable in the real shell that the author adjusts after seeing it. Sizes, times and placement live in settings or tokens, never fixed in code.

## Island rules

1. One piece of glass that grows with its content, with no fixed cap.
2. The time, date and weather never leave.
3. A short dynamic thing goes beside; one that needs room goes below.
4. Notifications appear below without covering the time; earlier ones stack behind (`CEL-D-047`).
5. A new activity is announced, then collapses; a long one need not stay visible.
6. Each activity can be hidden (it stays in `«En vivo»`), sent to the bar as one more piece, returned to the Island, or ended. Hiding and ending are different actions.
7. The `«En vivo»` tab lists everything still running and opens first when something runs.
8. Minimized windows fly to the Island and stay as a numbered stack. Opening it shows the existing thumbnails, with no menu or frame, over an edgeless blur.

## Scope

| In v1 | Data | Actions |
|---|---|---|
| Frame (rules 1-7) | none | hide, to bar, return |
| Music | `PlayerView` (`src/media`) | pause, next |
| Recording | `recording/watch.rs` | pause, stop, discard |
| Incoming Bluetooth file | `TransferState` | cancel; the final notice exists |
| Phone call | `callState`, `callName`, `callNumber` (published by the daemon, not read by the shell) | mute, answer, hang up (`CallAction`) |
| Disk eject | `StorageEvent::Ejecting` | none, no percentage |
| Microphone in use | `pactl` source-outputs (new) | mute |
| Shared screen | niri `Cast` (arrives, dropped today) | stop sharing (`StopCast`) |
| Notices below the time | exists | as today |
| Any program with progress | notification `value` hint (new) | the notification's |
| Windows kept in the Island (rule 8) | `bubbles`, `shelf/pictures.rs` | restore, close |

Later: Siderita copies, Berilo downloads, Malaquita, automatic terminal hook, Calisto permissions and antivirus, phone file progress, camera, drag tray, urgent window (candidate for v1.1), drag to move between bar and Island or to minimize.

## Decisions

1. Place per activity: `island`, `bar` or `hidden`. `bar` is the capsule that already exists (Now Bar, recording, transfer); an activity with no capsule of its own offers no move to the bar in v1.
2. Music, recording and transfer default to the Island, so their capsules stop appearing in the bar. The phone keeps its capsule; its calls go to the Island.
3. Three or more: one on each side, the rest in `«+1»`. Priority: call, recording, transfer, eject, generic progress, music, windows.
4. Trace after collapsing: setting `ring` (default), `dot` or `none`.
5. Microphone and screen are dots that take no side and cannot be hidden.
6. The left shelf (`CEL-D-031`) and the corner dock (`CEL-D-046`) are retired; the thumbnail code is reused. `minimize-drop-zone` leaves `config.kdl`.
7. Blur A (120 px).

## Settings: `shell.json`, key `island` (reloaded live)

Owner: `celestina-settings` (`island.rs`, exported by `shell_file`), in `KNOWN_KEYS`, read leniently (bad value: that key's default).

```json
"island": {
  "places": {"music":"island","recording":"island","transfer":"island"},
  "trace": "ring", "announce_ms": 4000, "hover_open_ms": 120, "hover_close_ms": 400,
  "card_w": 420, "segment_max_w": 180, "segment_gap": 0, "row_gap": 10, "card_padding": 14,
  "grow_ms": 300, "windows_thumb_w": 220, "windows_thumb_h": 140, "windows_gap": 16,
  "windows_offset_y": 8, "scrim_margin": 120
}
```

Colours, radii and type come from `Theme` and `celestina_tokens`. No new metric as a `const` without a key. Fade and blur are tuned in `config.kdl`.

## Compositor (`NIRI-MELIBEA`, separate commit, installed by the author)

M1. `falloff-from "edges"`: alpha is the product of `smoothstep(0, outer, d)` for left, right and bottom, and `smoothstep(0, 0.4*outer, y)` at the top; `inner` is ignored. Files: `niri-config/src/appearance.rs` (`FalloffFrom::Edges`), `src/render_helpers/background_effect.rs` (uniform `2.`), `shaders/postprocess.frag` (branch `falloff_from > 1.5`), the layer-rules wiki page. Tests: `edges_parses`, `edges_uniform_is_two`. Working prototype: `CODIGO/spikes/isla-desenfoque/niri` (diff against `55f82163`). Coordinate with `melibea/popup-shapes`.

`config.kdl`, with the author's permission, at activation:

```kdl
layer-rule {
    match namespace="^celestina-island-scrim$"
    background-effect { blur true; xray false; passes 3; offset 3.2; brightness 0.7; noise 0.01
        falloff-from "edges"; falloff-inner 0; falloff-outer 120 }
}
// bubbles mode (today `minimize-window`, which ignores the anchor):
N { spawn "celestina" "bubbles" "minimize"; }
```

The shell gives the Island's window stack rectangle as the anchor.

## Chunks

### T1: pure domain

`celestina-rs/crates/celestina-shell/src/live.rs`. `Kind`, `Place` and `Places` are defined in `celestina-settings` (the dependency runs from the shell crate to it) and re-exported here.

```rust
pub enum Kind { Call, Recording, Transfer, Eject, Progress, Music, Windows }   // order = priority
pub enum Place { Island, Bar, Hidden }
pub struct Activity { pub id: u64, pub kind: Kind, pub title: String, pub detail: String,
    pub progress: Option<u8>, pub started_ms: u64, pub wide: bool }
pub enum Action { PlayPause, Next, Pause, Resume, Stop, Discard, Cancel, Mute, Answer, HangUp, Hide, ToBar, ToIsland }
pub struct Layout { pub left: Option<u64>, pub right: Option<u64>, pub overflow: usize,
    pub below: Option<u64>, pub trace: Option<u8> }
pub fn actions(kind: Kind, place: Place) -> Vec<Action>
pub fn layout(list: &[Activity], places: &Places, announced: Option<u64>, hovered: Option<u64>) -> Layout
```

Tests: `two_short_activities_take_both_sides_by_priority`, `third_counts_as_overflow`, `hidden_and_bar_are_not_laid_out`, `wide_goes_below_only_while_announced_or_hovered`, `trace_is_the_top_progress_when_collapsed`, `terminate_is_not_hide`.

### T2: settings

`IslandSettings` with the fields above, `Settings::island`, a `set_place(kind, place)` writer through `shell_file::update`; `src/providers/settings.rs` publishes the change. Tests: `island_defaults_when_absent`, `bad_value_falls_back`, `unknown_keys_survive_a_write`.

### T3: the Island frame

New `celestina/src/island/live/{mod,view,geometry}.rs`; do not grow `island/mod.rs`, extract what is touched.

- `IslandState`: the rest state no longer has a fixed height: `set_capsule_size(w: f32, h: f32)`; `rect`, `rest_rect`, silhouette and regions use `h`. `exclusive_zone()` does not change (growing pushes no window).
- The panel surface grows to the requested height (today `BASE_SURFACE_H` 560 and `PAGE_SIZE`), with no cap of its own, clipped to the output.
- View: line (left, clock, right, `«+N»`), card below, trace ring or dot. Announce for `announce_ms`; the pointer opens and closes with `hover_*`; keyboard and accessible roles on every button; no animation under reduced motion.

Tests (`island/tests/live.rs`): `rest_height_grows_with_a_card`, `exclusive_zone_unchanged`, `blur_and_input_follow_the_grown_shape`, `clock_date_weather_present_in_every_layout`, `announce_collapses_after_time`, `every_action_has_a_name_and_a_key`.

### T4: notices below the time

`notifications/{island_notice,banners,handover}.rs`: the notice no longer replaces the capsule; it grows below the line (T3 geometry) with the stack behind, as today (`CEL-D-047`). The level OSD in the Island goes below too. Read what `CEL-D-048` did to the cards first. Tests: `notice_keeps_the_clock_row`, `notice_over_a_live_card_takes_its_place_and_gives_it_back`, `lend_and_release_still_hold`.

### T5: activities whose data is already read

`app.rs` and `island/live/sources.rs`: music, recording, transfer and eject become `Vec<Activity>`; `Action` becomes existing commands (`MediaCommand`, `recording::Command`, `Obex::cancel`). Zones 4, 5 and 7 of `bar/view.rs` draw only under `Place::Bar`. Tests: `each_source_maps_to_one_activity`, `bar_capsule_only_when_place_is_bar`, `discard_keeps_its_double_press`, `gone_source_removes_the_activity`.

### T6: the live tab

`pieces/live.rs` (new `PageId`, first in the table), `island/pages/live.rs`: the preview's rows. Opening the Island with activities goes to `«En vivo»`, otherwise as today. Tests: `opens_on_live_when_something_runs`, `ten_tabs_fit_388px` (`check_fit`), `row_actions_follow_place`, `hidden_can_come_back`.

### T7: new data

- Call: `providers/magnetita.rs` and `celestina-shell/src/phone.rs` read `callState` (empty, `ringing`, `answered`, `missed`), `callName`, `callNumber`; `PhoneRequest::Call(word)` calls `call_action(device, "Mute"|"Answer"|"HangUp")`. A ringing call never collapses.
- Microphone: `celestina-shell/src/audio.rs::parse_pactl_event` handles `source-output`; while the duty is on, captures are always read (not only for the popup); monitors excluded; mute with `toggle_node_mute`.
- Screen: `providers/niri.rs` projects active `casts` into the model; request `StopCast`.
- Generic progress: `providers/notifications.rs` reads the `value` (0-100) and `transient` hints; with `value` the notification is `Kind::Progress` and `replaces_id` updates it.

Tests: `call_states_map`, `ringing_never_collapses`, `monitor_capture_is_not_a_microphone`, `source_output_events_are_read`, `inactive_cast_is_ignored`, `value_hint_is_clamped`, `hostile_names_are_bounded`.

### T8: kept windows

- `Windows` activity (numbered stack). Opening it creates a new surface `celestina-island-scrim` (`shelf/scrim.rs`), centred under the Island, with no blur region (the compositor rule covers it), sized thumbnails plus `scrim_margin`; thumbnails and title only; click restores, middle click closes, Esc or a click outside closes.
- Anchor: the shell sends `SetMinimizeDropAnchor` or `bubbles minimize` with the stack's rectangle; restoring uses the thumbnail.
- Retire `shelf/{mod,layout,paint,scale,state}.rs` of the left column and their tests; keep `pictures.rs` and `shadow.rs`. Update README (the shelf in niri's configuration), STATUS, VALIDATION, ADR.

Tests: `scrim_size_follows_count`, `overflow_rows_fit_output`, `anchor_is_the_stack_rect`, `restore_from_thumbnail_anchor`, `no_compositor_rule_still_shows_thumbnails`.

## Review focus

1. A very long file, song or contact name is cut at `segment_max_w`; the time does not leave the centre of the line (T3).
2. Two monitors: activities and kept windows show where they should; unplugging one leaves no orphan surface (T3, T8).
3. A source that dies silently (app closed, daemon restarted) removes its activity (T5, T7).
4. Locked screen: no activity or caller name visible, no scrim (T3, T7).
5. A burst of progress or a broken `shell.json`: coalesced per frame; defaults, no crash (T2, T7).

## Models (heuristic estimate)

| Chunk | Model | Effort |
|---|---|---|
| M1 | Sonnet 5.5 | low |
| T1, T2, T5, T6, T7 | Sonnet 5.5 | medium |
| T3, T4, T8 | Opus 5.5 | medium |
| Delivery session | Sonnet 5.5 | medium |
| Final review | a model other than the writer's | high |

## Close

`cargo fmt`; `python3 scripts/session-checks.py celestina` once; `/simplify`; evidence (no smoke: not seen on screen); `/code-review`; one landing:

```bash
python3 scripts/land-unit.py unit/celestina/CEL-D-049 --kind milestone
```

Activation order (author): install niri, restart the session, add the `config.kdl` rules, restart the shell. One `VALIDATION.md` row per activity.
