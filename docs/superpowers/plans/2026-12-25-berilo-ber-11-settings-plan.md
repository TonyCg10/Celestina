# BER-11: Berilo's complete settings

One delivery, one landing, after BER-10. Large unit: own session, worktree `berilo-BER-11`, branch
`unit/berilo/BER-11`.

- **Goal (author, 2026-12-25):** no behaviour of the browser, security included, needs a code change.
- **Approved preview:** `/home/toni/CODIGO/previews/2026-12-25-berilo-ajustes-completos/index.html`,
  variant A (flat list with search). It fixes sections, rows, choices, defaults, risk texts and copy
  (`app.js`, table `PG`): copy them, do not redesign.
- **Inventory with file and line of every fixed value:**
  `~/.config/Claude/side-session-notes/local_6c7320b4-1bdc-4f45-85cb-aa8ae1e1209b/berilo-ajustes-inventario.md`
- **Security rules:** `docs/superpowers/specs/2026-12-20-berilo-threat-model.md`, amended in chunk S0.

## Decisions

| # | Decision |
|---|---|
| 1 | A choice that lowers a protection is never blocked: orange text on its row, one confirmation, a count at the top of the page and one button that restores every lowered one |
| 2 | Section 2 of the preview stays fixed: sandbox and free Chromium switches, profile isolation, fill without a click or into `http:` or cross-site frames, revoked certificates, running downloads and system folders, the real address and Escape from fullscreen, USB/HID/serial/disk write, lists that inject code |
| 3 | Settings are the browser's, in `ajustes.toml`; per site and per profile stores (`permisos.toml`, `escudo.toml`, `oscuro.toml`, `protocolos.toml`) stay where they are and gain lists to view and edit |
| 4 | The file reads field by field: a bad or unknown value takes that field's default and the window says so once. A missing field is its default. Defaults are the safe values |
| 5 | Another process of the user can edit the file (T4); that residual goes in the threat model, no signature |
| 6 | One registry describes every setting; the page, search, risk count, restore, export and import are generic over it. No page code per setting |
| 7 | Defaults that change today's behaviour: third-party cookies blocked, HTTP asks before opening, remembered window size. The rest keep today's value |

## Shapes

New crate `berilo/settings` (the `berilo` crate is near the line cap):

```rust
pub struct Setting {
    pub id: &'static str,          // the TOML key
    pub section: Section, pub group: &'static str, pub icon: &'static str,
    pub title: &'static str, pub note: &'static str,
    pub kind: Kind,                // Switch | Choice(&[&str]) | Text(TextRule) | Action(ActionId) | Shortcut(ShortcutId)
    pub get: fn(&Settings) -> Value,
    pub set: fn(&mut Settings, Value) -> bool,   // false: refused, nothing changed
    pub risk: fn(&Value) -> Option<&'static str>, // the orange text of a lowered value
}
pub static ALL: &[Setting];
```

- `Settings` is a plain struct with one typed enum per choice; consumers read fields, never ids.
- Engine side: `Engine::set_policy(&Policy)`, one struct with everything Chromium must know; applied at
  start before the first profile, on change, and again for every new `RequestContext`.
- Spanish copy stays in `berilo/src/copy.rs`; the crate takes it as a table argument so the language guard holds.

## Chunks

A chunk is a commit. While working: `cargo check -p <crate>` and the module's filtered tests, from
`berilo/`, `CARGO_BUILD_JOBS=3`. No smoke, nests or captures.

| # | Chunk | Files | Done when |
|---|---|---|---|
| S0 | Threat model: sections 4.2, 5.2–5.7, 6.3, 7.4, 7.5, 8.2 say which values the person sets, their default and residual | spec | every orange row of the preview has a row there |
| S1 | Crate `berilo/settings`: struct, registry, tolerant load, 0600 save, migration of today's file | `berilo/settings`, `settings-io` removed or reduced to xdg calls | tests: every id once, defaults carry no risk, a bad field keeps the others, round trip, today's file loads |
| S2 | Page: list, search (accents ignored), generic rows, menus, risk confirm, summary, restore, scroll kept per section | `berilo/src/ui/settings/` | `every_page_fits` over all sections at 720×600; a risky pick changes nothing before the confirmation |
| S3 | Browser behaviour: General, Appearance, Tabs, Search (own engines), Home, Downloads, Printing | `berilo/src`, `berilo-core::omnibox`, `downloads`, `tabs`, `print` | one test per setting on its consumer |
| S4 | Engine policy: DNS own server, HTTPS only, proxy, WebRTC, preload, third-party cookies, Safe Browsing, search suggestions, zoom per site, minimum font, frame rate, autoplay | `engine`, `src/host.rs` | `prefs_all_accepted` for every value; `idle_makes_no_network_request` with defaults and DNS off; a harness case for cookies, zoom and HTTPS only |
| S5 | Permissions: defaults per kind, popups, geolocation and clipboard read as "ask", silence count, list of sites to view and forget | `prompts`, `page`, `engine/src/cef/requests.rs` | "block" never prompts, "allow" never reaches a kind fixed by decision 2 |
| S6 | Security: phishing mode, lookalike warning, certificate mode and memory, engine age notice, DevTools on F12, passkeys | `prompts`, `blocker`, `berilo-core::site`, `engine` | `public_host_never_bypassable` holds with defaults; revoked fails in every mode |
| S7 | Blocker: global switch, each list, own list by address, own rules, refresh period and "now" | `blocker`, `page/shield` | own lists keep the caps and lose `trusted-` scriptlets; the malware engine ignores their exceptions |
| S8 | Data: history retention, clear by range, clear on exit, data per site, export, import, factory reset | `berilo-core::history`, `engine`, `session-io` | clearing one site leaves the others; clearing history also empties `iconos.bin` (it names visited hosts); import shows which protections it lowers before applying |
| S9 | Vault: suspend and session lock, fill confirmation, exact host, clipboard time, sync period, own server | `vault-io`, `src/vault` | with defaults every BER-1 vault test passes unchanged |
| S10 | Shortcuts: record, conflict text, reset; labels derived from the map | `src/ui/mod.rs`, hand-written labels in `spaces.rs`, `rail.rs` | paste, Escape and the vault gesture never reach the page |

Order: S0 → S1 → S2, then S3–S10 in any order. S4, S5, S6 share `engine/src/cef`: one writer at a time.

First step of S4, S6 and S8 is a harness probe, at most an hour each: proxy with `no-proxy-server` gone,
passkeys in windowless CEF, data size per site. A probe that fails takes its row out of the page and the
author is told; no row that does nothing.

## Models (heuristic estimate)

| Chunk | Model | Effort | Why |
|---|---|---|---|
| S0, S5, S6, S9 | Opus | medium, high on S6 and S9 | security decisions, vault |
| S1, S2, S3, S7, S8, S10 | Sonnet | medium | clear shapes and tests |
| S4 | Opus | medium | engine boundary, probes |
| Final review | Fable or Sonnet, not the implementer | high | sensitive paths; three rounds at most |

## End

Battery `python3 scripts/session-checks.py berilo` once, `/simplify`, evidence
`docs/evidence/<date>-ber-11.md`, VAL rows by section, review, landing command for the author.
