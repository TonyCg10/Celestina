# calisto-client

Client for Calisto's local socket protocol (v1 to v5) for Barita and the shell. Own serde types,
no dependency on Calisto's crates.

- Protocol: `PROTOCOL.md`, `PROTOCOL-V2.md`, `PROTOCOL-V3.md`, `PROTOCOL-V4.md` and `PROTOCOL-V5.md` of Calisto
  (v3 adds the `connections` and `destinations` areas and the `connection_notify` and `destination_ack` actions;
  v4 adds the `aur_pending` area and the `aur_approve` and `aur_reject` actions, with the reasons `changed`,
  `typed_mismatch` and `not_pending`; v5 adds `unit_disable`, `unit_mask` and `unit_stop`, the `protected_by` and
  `triggered_by` service fields and the `unit` effect).
- Fixtures: `proto/fixtures/{v1,v2}` copied from Calisto commit `6c7cf48` (Calisto 0.3; equal to those of `e127a0f`),
  `proto/fixtures/v3` from commit `d22567f`, `proto/fixtures/v4` from commit `b9a8c7a` and `proto/fixtures/v5` from
  commit `b054961` (branch `f6-unit-actions`, to compare before landing), into `fixtures/`. A newer Calisto means
  copying them again and fixing what the tests then show.
- Unknown fields are ignored; unknown enum words are kept as `Other(String)`.
- `Client::spawn` runs one subscription thread per eight areas with reconnection (250 ms doubling, 10 s cap).
  Versions are tried 5, then 4, 3, 2 and 1 (the highest both sides list). Areas newer than the negotiated
  version read as `Unavailable` with `reason = NEEDS_NEWER`. `act` and `undo` use one connection per call at
  the negotiated version; a service that only speaks 1 makes the link `ReadOnly`, and an action newer than the
  negotiated version (v3 to a v2 service, v4 to a v3 one, v5 to a v4 one) is never sent; a unit action with a
  name Calisto would refuse is `Invalid` before sending. A call is never resent at the same version.
- `Source::pending_reviews()` lists the AUR reviews that wait for the person (empty unless the area is ready);
  `PendingReview::approve_action(typed)` and `reject_action()` build the two actions from the review as it was
  read, so a package edited afterwards is refused with `changed`. Any front end of Calisto can use them.
- `destinations` is not subscribed with the rest: `Source::focus_destinations(Some(app))` runs one extra
  thread for that application (a new key replaces it, late messages are dropped), `None` stops it.
- The socket trust check (owner, mode, no link) and the bounded line reader live in
  `celestina_core::user_socket`, shared with `melibea-client`.
- `FakeSource::from_fixtures()` and `FakeSource::preview()` answer without a socket. `preview/` holds the
  approved Barita preview's data (paths anonymized); `preview/units.jsonl` holds the stop, mask and wanted-by
  reach and protected hits per unit for the fake's unit actions (`FakeSource::set_unit_outcome` injects `denied`,
  `no_agent` or `failed` once); `preview/connections.jsonl`, `destinations.jsonl` and `aur_pending.jsonl` are
  synthetic (example.com/example.net names, documentation addresses); `preview()` derives the `flatpak` area from the override
  files and the installed-application list.

```sh
CARGO_BUILD_JOBS=3 cargo test -p calisto-client
```
