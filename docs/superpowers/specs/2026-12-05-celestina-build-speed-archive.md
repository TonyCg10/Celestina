# Archive: faster shell builds and landings (not planned)

- **Date:** 2026-12-05
- **Status:** archived by the author as not important for now; nothing here is planned. Kept so a later unit can start from the measurements instead of measuring again.
- **Sources:** the shell split study of 2026-12-03 (a planning session, base `341e4a77`; its notes were outside the repository) and the later units of [the landing tiers design](2026-12-02-landing-tiers-design.md).

## What was measured (2026-12-03)

A one-line change in one file per zone, warm cache, 8 cores, no landing running:

| Zone | `cargo check` | release `--bin celestina` | dev `cargo test --no-run` |
|---|---|---|---|
| any shell module (providers, island, app, launcher, connectivity, …) | 1.5–1.6 s | 16.9–24.3 s | 5.6–9.4 s |
| `celestina-ui`, `celestina-paint` | 1.6–2.0 s | 17.7–22.2 s | 6.9–8.6 s |
| `celestina-rs/celestina-shell` | 1.8 s | 26.8 s | 7.0 s |
| `celestina-greeter` (a leaf) | 0.1 s | 0.1 s | 0.4 s |

What a landing pays (release, as `verify-production.sh`): clippy `--release --all-targets` 15 s; `cargo test --release --no-run` 61–65 s, of which the library's test binary is the critical path at 53 s.

Every zone costs the same because the shell is one crate; the dev loop is already incremental. The cost is in what is not incremental: the release build, clippy and the release test binary.

## The split proposal

- 23 modules form one dependency cycle (about 178,000 lines); no crate can leave before the cycle is broken. The knots: `message::Message`, `command::Verb`, `wallpaper::decode`, `energy::logind` and `wire`, `tray::test_bus`, `sheet::subtitle`, `SharedPainter`. Four providers already publish through a closure, the pattern that breaks the `Message` cycle.
- Shape: a centre (app, island, sheet, pieces, bar; about 36 % of today), area crates under it (session, launcher, connectivity, osd with notifications, tray, polkit, media, keymap with overview), and `celestina-system` (providers and protocols) under those.
- Order: break the cycles; extract `celestina-system`; the session group; the launcher; the rest grouped.
- `copy.rs` would be split among the crates, as the lock and the greeter already do: in one common crate every copy change would rebuild everything (27 of 82 commits touch it).
- Estimated saving, proportional to lines and not measured after: about 20 s per medium or larger landing (over 224–462 s); about 56 s for changes in the centre alone; almost nothing in dev. 38 of the 82 commits since 2026-10-25 touch paint, ui or wayland and would rebuild everything anyway.
- Cost: 8 to 10 units, each touching sensitive paths (`smoke-paths`, `landing-tiers.toml`): a critical landing that verifies the 12 projects again (25–30 min) per unit unless grouped.

## Cheaper alternatives noted

- Run the landing's tests in the dev profile with a persistent target instead of release: the test binary would go from 53 s to about 6–10 s for any zone. How much slower the tests run in dev was not measured.
- Remove the smoke's one-minute waits.
- Limit clippy to the touched crates (about 8 s).

## Not checked

- The time after a split.
- The dependency map came from regular expressions: `super::` paths and grouped `use` lines were not all seen.
- What the language and architecture guards do with new crate paths.
