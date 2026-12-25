# calisto-client

Client for Calisto's local socket protocol (v1 and v2) for Barita and the shell. Own serde types,
no dependency on Calisto's crates.

- Protocol: `PROTOCOL.md` and `PROTOCOL-V2.md` of Calisto.
- Fixtures: copied from Calisto commit `6c7cf48` (Calisto 0.3; the fixtures equal those of `e127a0f`), `proto/fixtures/{v1,v2}`
  into `fixtures/`. A newer Calisto means copying them again and fixing what the tests then show.
- Unknown fields are ignored; unknown enum words are kept as `Other(String)`.
- `Client::spawn` runs one subscription thread per eight areas with reconnection (250 ms doubling, 10 s cap).
  `act` and `undo` use one connection per call, v2 first; a service that answers `incompatible_version`
  with `supported_versions:[1]` makes the link `ReadOnly`. A call is never resent.
- The socket trust check (owner, mode, no link) and the bounded line reader live in
  `celestina_core::user_socket`, shared with `melibea-client`.
- `FakeSource::from_fixtures()` and `FakeSource::preview()` answer without a socket. `preview/` holds the
  approved Barita preview's data (paths anonymized); `preview()` derives the `flatpak` area from the override
  files and the installed-application list.

```sh
CARGO_BUILD_JOBS=3 cargo test -p calisto-client
```
