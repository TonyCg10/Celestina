# calisto-client

Client for Calisto's local socket protocol (v1 to v11) for Barita and the shell. Own serde types,
no dependency on Calisto's crates.

- Protocol: `PROTOCOL.md`, `PROTOCOL-V2.md`, `PROTOCOL-V3.md`, `PROTOCOL-V4.md`, `PROTOCOL-V5.md`,
  `PROTOCOL-V6.md` to `PROTOCOL-V9.md` of Calisto (v3 adds the `connections` and `destinations` areas and the `connection_notify` and
  `destination_ack` actions; v4 adds the `aur_pending` area and the `aur_approve` and `aur_reject` actions, with the
  reasons `changed`, `typed_mismatch` and `not_pending`; v5 adds `unit_disable`, `unit_mask` and `unit_stop`, the
  `protected_by` and `triggered_by` service fields and the `unit` effect).
- Version 6 is Calisto's F7, network blocks: area `net_rules`, requests `net_rule_add`, `net_rule_remove`, `net_keep`,
  `net_revert` and `net_resume`, reply `net_result`, error `refused` with a `reason`, the `cut`, `blockable` and `why`
  fields of `connections`, `blocked` of `destinations` and the `paused` or `bad_file` detail of `hello`. Version 7 is F8, the antivirus:
  areas `scans` and `quarantine`, requests `scan` and `scan_stop`, the actions `quarantine_restore`, `quarantine_move`,
  `scan_allow_revoke`, `scan_path_add` and `scan_path_remove`, reason `busy`, the `quarantine`, `scan_allow` and
  `scan_path` effects and `overview.antivirus`.
- Version 8 is F5, isolated profiles: areas `profiles` and `profile_candidates`, request `profile_find`, the actions
  `profile_create`, `profile_set`, `profile_path`, `profile_portal`, `profile_bus`, `profile_remove` and `panic`, the
  `profile`, `desktop_entry` and `panic` effects and `overview.profiles`. `panic` only writes or removes the profiles
  flag; cutting the network is `calisto panic --off` in a terminal. Version 9 is F5-B, AppImage: area `appimages`, the
  `appimage_*` actions, status `accepted` with `job`, the `appimage` and `trash` effects and `overview.appimages`.
  `Source::appimage_inspect(path)` (the answer, or Calisto's refusal reason) and `appimage_check(name)` are
  Malaquita's; a relative path is `Invalid` before sending.
- Version 10 is what an isolated application was handed through the document portal: request `handed`, the action
  `handed_withdraw` (never undoable) and the `handed` effect. `Source::handed(name)` asks for the list; nothing
  announces a change, so a page asks again. The fake holds the approved preview's three documents for `obsidian`
  (`preview/handed.jsonl`; `set_handed`, `set_portal_silent`).
- Version 11 is an X server of its own per profile: `values.x11` (absent when off), the `x11` key of `profile_set`,
  never sent below 11, and `overview.profiles.x11_ready`. `x11_ready` absent is a Calisto before 0.12 (or an area
  that is not ready), never "the programs are missing". The fake starts with them (`set_x11_ready`).
- Fixtures: `proto/fixtures/v11` from commit `c3275f8` (Calisto 0.12.0), `proto/fixtures/v10` from commit `f80c689` (Calisto 0.11.0), `v8` and `v9` from commit `923a05b` (Calisto 0.10.2); `proto/fixtures/{v1,v2}` copied from Calisto commit `6c7cf48` (Calisto 0.3; equal to those of `e127a0f`),
  `proto/fixtures/v3` from commit `d22567f`, `proto/fixtures/v4` from commit `b9a8c7a`, `proto/fixtures/v5` from
  commit `b054961` (branch `f6-unit-actions`, to compare before landing) and `proto/fixtures/v7` from commit `7fa76f6`
  (Calisto 0.8.0, `main`) and `proto/fixtures/v6` from commit `0fdbbed` (`main`), into `fixtures/`, byte for byte. A newer Calisto means copying them again and fixing what
  the tests then show.
- Unknown fields are ignored; unknown enum words are kept as `Other(String)`.
- `Client::spawn` runs one subscription thread per eight areas with reconnection (250 ms doubling, 10 s cap).
  Versions are tried 11, then 10 down to 1 (the highest both sides list). Areas newer than the negotiated
  version read as `Unavailable` with `reason = NEEDS_NEWER`. `act` and `undo` use one connection per call at
  the negotiated version; a service that only speaks 1 makes the link `ReadOnly`, and an action newer than the
  negotiated version (v3 to a v2 service, v4 to a v3 one, v5 to a v4 one, a `scan`, `scan_stop` or antivirus action
  below 7, a profile call below 8, an AppImage action below 9, a `handed` call or withdrawal below 10, a `profile_set x11` below 11) is never sent; a unit action with a name Calisto would refuse, or an antivirus id, hash, signature or path
  out of bounds, a profile or AppImage name, path, bus name or digest out of bounds, is `Invalid` before sending. A call is never resent at the same version.
- `Source::net(&NetRequest)` is one blocking net request, for a worker and never the UI thread; below 6 it is never
  sent, and out-of-bound ids, names and addresses are `Invalid`. The session takes a keep or revert only from the
  connection that got the change id, so the client holds that connection open until the keep, the revert, the removal
  of its rule or 90 s; with none held the call is `ChangeLost` and nothing is sent. `classify_destination` turns typed
  text into `{addr}` or `{name}`; `Source::net_detail()` is the `net_rules` detail, asked again when the window opens
  or closes.
- `Source::pending_reviews()` lists the AUR reviews that wait for the person (empty unless the area is ready);
  `PendingReview::approve_action(typed)` and `reject_action()` build the two actions from the review as it was
  read, so a package edited afterwards is refused with `changed`. Any front end of Calisto can use them.
- `Source::profiles()`, `profile_candidates()`, `appimages()` (empty unless the area is ready), `panic_on()` and
  `profile_find(name)` are what the isolation pages read; `AppimageItem::accept_key_action(typed)` and
  `reject_key_action()` build the key review's actions.
- `destinations` is not subscribed with the rest: `Source::focus_destinations(Some(app))` runs one extra
  thread for that application (a new key replaces it, late messages are dropped), `None` stops it.
- The socket trust check (owner, mode, no link) and the bounded line reader live in
  `celestina_core::user_socket`, shared with `melibea-client`.
- `FakeSource::from_fixtures()` and `FakeSource::preview()` answer without a socket. `preview/` holds the
  approved Barita preview's data (paths anonymized); `preview/units.jsonl` holds the stop, mask and wanted-by
  reach and protected hits per unit for the fake's unit actions (`FakeSource::set_outcome` injects `denied`,
  `no_agent`, `failed` or a refusal once, for unit and antivirus actions; `set_occupied` makes a restore go to
  `name (devuelto).ext`); `preview/scans.jsonl` and `quarantine.jsonl` hold the F8 preview's values;
  `preview/connections.jsonl`, `destinations.jsonl` and `aur_pending.jsonl` are
  synthetic (example.com/example.net names, documentation addresses); `preview/net_rules.jsonl` is synthetic too; `preview/profiles.jsonl`,
  `profile_candidates.jsonl`, `appimages.jsonl` and `found_folders.jsonl` hold the F5 and F5-B previews' examples. The
  fake creates, edits and removes profiles, moves panic, rolls back, removes and reviews AppImages (it downloads
  nothing; a rollback answers `accepted` and is journaled; an install or update is a job that `advance_job`,
  `fail_job` and `review_job` move, after `set_inspected`; `set_checked` overrides the check), with `set_outcome` for these actions too. The fake runs the whole window (`set_now` and `advance` move its
  clock past the 60 s deadline, `set_net_detail` pauses the rules, `set_outcome` injects `denied`, `no_agent`,
  `failed` or a refusal reason once); `preview()` derives the `flatpak` area from the override
  files and the installed-application list.

```sh
CARGO_BUILD_JOBS=3 cargo test -p calisto-client
```
