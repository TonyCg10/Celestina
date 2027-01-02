# Berilo — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
Berilo's constraints; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md), and
  [VALIDATION.md](VALIDATION.md)
- [The design](../docs/superpowers/specs/2026-12-20-berilo-design.md),
  [the vault menu](../docs/superpowers/specs/2026-12-28-berilo-vault-menu-design.md),
  [the threat model](../docs/superpowers/specs/2026-12-20-berilo-threat-model.md)
  and [the plan](../docs/superpowers/plans/2026-12-20-berilo-plan.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)
- [Architecture](../docs/standards/architecture.md)
- [Rust](../docs/standards/rust.md)
- [Verification](../docs/standards/verification.md)
- [Visual design](../celestina-style/DESIGN.md) for visual changes

## Local boundary

- Berilo is the suite's browser: CEF drawn off-screen, a native interface on
  `celestina-app`, two profiles with spaces, script packages and the
  Bitwarden vault through rbw.
- `celestina-rs/crates/berilo-core` owns the pure domain. It has no window.
- `engine/` is the only crate that links CEF and the only one that may use
  `unsafe`, at the CEF/EGL boundary, each use with a `// SAFETY:` comment.
- `src/` owns the window and the modules on `celestina-app`; the interface views are the package
  `berilo-ui` in `ui/`.
- No blocking IO on the UI thread. Processes are started without a shell and
  with an explicit argv.

## Sensitive files

These follow the threat model; read it before changing them, and a change
that weakens one of its rules needs the author's decision first:

- `berilo/engine/**`
- `berilo/src/instance.rs`, `berilo/src/window/page_read.rs`
- `berilo/page/src/{notify,suggest}.rs`, `berilo/page/src/clipboard/**`
- `berilo/{guard,vault-io,prompts,bridge,blocker,share,downloads,packages,dark}/**` (own packages)
- `berilo/pinentry/**`
- `berilo/consent/**` (the script that answers cookie notices, its vendored rules, its click guard and what
  a site stored)
- `berilo/world/**` (the isolated world's DevTools calls, its messages and who may send them)
- `berilo/reader/**` (the script that draws a page's article, its vendored library and what it keeps of the page)
- `berilo/sponsor/**` (what may be asked of SponsorBlock, what of its answer is believed and the script that
  skips)
- `berilo/zoom/**` (which hosts the image zoom may fetch, the header parser, vendored third-party rules)
- `berilo/rbw/**` (the suite's `rbw` build and its patches)
- `celestina-rs/crates/berilo-core/src/{url_display,confusables,site,secret,instance,permissions}.rs`,
  `celestina-rs/crates/berilo-core/src/{package,import}/**`
- `celestina/src/lock/**` and `celestina/src/energy/logind.rs` (`SetLockedHint`)

## CEF updates

Arch moves `extra/cef` about every four weeks. Berilo refuses to start when
the installed CEF is not the build `berilo/engine/Cargo.toml` pins (the
mismatch window). A maintenance unit bumps `cef` and `cef-dll-sys` there to
the build matching Arch's, refreshes the `rbw` lockfile (below), reads RustSec
for both, runs the engine tests and the security harness, and lands. The
author may hold the package with `IgnorePkg` until it lands.

## The suite's `rbw`

`berilo/rbw/build.sh <out>` clones `rbw` 1.15.0, checks the audited commit,
applies `patches/` in order (`0001` MAC required, `0002` KDF floor, `0003` item
commands, `0004` own password), copies `berilo/rbw/Cargo.lock`,
runs `rbw`'s own tests and builds without default features. The author
installs the result with
`sudo install -Dm755 <out>/rbw <out>/rbw-agent -t /usr/lib/berilo/`.
Refreshing it: update `Cargo.lock` in a clone with the patches applied
(`cargo update`), read RustSec, rebuild, run the vault harness, land the new
lockfile. A new `rbw` version is a new audit first (threat model D1);
`vault::rbw::version_ok` names the one Berilo accepts, and `rbw suite` must print
`vault::items::SUITE` for the menu to manage items. The pinentry Berilo's `rbw`
runs is `/usr/bin/berilo-pinentry`, which `deploy-production.sh` does not update:
after a change to `pinentry/`, `sudo install -Dm755
celestina/target/release/berilo-pinentry /usr/bin/berilo-pinentry`.

## Local verification

- `berilo/scripts/build-production.sh`
- `berilo/scripts/verify-production.sh`
- `berilo/scripts/status-production.sh`
- `berilo/scripts/security-harness.sh`: the CEF harness
  (`cargo test -p berilo-engine-harness --features cef-harness --test cef_harness`,
  a package of its own in `engine-harness/`) and
  the vault harness, a package of its own in `vault-harness/`
  (`BERILO_TEST_RBW_DIR=/usr/lib/berilo cargo test -p berilo-vault-harness
  --features vault-harness --test vault_harness`, local `vaultwarden`).
  `verify-production.sh` runs it; it fails when the `rbw` build or
  `vaultwarden` is missing. Filter one CEF case by naming it after `--`.

The battery is `python3 scripts/session-checks.py berilo`: what
`verify-production.sh` checks (`cargo fmt --all --check`, workspace clippy and
tests, `security-harness.sh`, and `fmt`, clippy and tests of `berilo-core` in
`celestina-rs/`). `scripts/test-session-checks.py` fails when verification runs a check the
battery lacks.

Closing a bug or milestone runs `berilo/scripts/complete-production.sh`.
Real browsing on the session belongs in `VALIDATION.md`.
