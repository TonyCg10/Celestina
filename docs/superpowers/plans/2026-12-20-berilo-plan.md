# Berilo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan chunk by chunk. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Berilo, the suite's browser (CEF off-screen, native UI, two profiles with spaces, native modules, script packages, Bitwarden vault through `rbw`), landed once, so the author can replace Zen and Floorp.

**Architecture:** One branch `unit/suite/BER-1`. Pure domain in `celestina-rs/crates/berilo-core`; app package `berilo/` (own workspace) with the binary `berilo`, the engine seam crate `berilo-engine` (the only one that depends on `cef`) and the binary `berilo-pinentry`. Toolkit gains an external picture fed by a dmabuf. Security and vault parts follow the approved threat model.

**Tech Stack:** Rust (toolchain as `calcita/rust-toolchain.toml`), `celestina-app`, `celestina-app-kit`, `celestina-ui`, `celestina-paint`, `celestina-wayland`, `celestina-core` (activation), `celestina-tokens`, `cef =158.1.1+158.0.7` against `extra/cef` 158.0.7 (`CEF_PATH` as `spikes/cef-navegador/cef-sistema/`), `adblock` (Brave), a public suffix list crate, `lz4_flex`, `zbus` (portals, notifications, logind), `serde`/`serde_json`/`toml`, crypto only as the threat model lists. Host: `rbw` (author installs), `xdg-desktop-portal` (suite's xdpw build for ScreenCast), `selenita-engine` (portal client and PipeWire capture, as Selenita records), Calcita (print).

**Spec:** [`docs/superpowers/specs/2026-12-20-berilo-design.md`](../specs/2026-12-20-berilo-design.md). Look: `/home/toni/CODIGO/previews/2026-12-20-berilo/index.html` (v2, approved 2026-12-20). Engine study and spike: `/home/toni/CODIGO/docs/estudios/2026-12-20-navegador-motores.md` (§12–§14), `/home/toni/CODIGO/docs/estudios/2026-12-20-spike-cef-navegador.md`, code `/home/toni/CODIGO/spikes/cef-navegador/`. Precedent for package, registry, production scripts and plan shape: [`2026-12-20-pirita-plan.md`](2026-12-20-pirita-plan.md).

## Order of work

| Step | What | Who | Lands |
|---|---|---|---|
| 0 | Spec and this plan | planning session (this one) | text lane |
| A | Probe spike: Google sign-in, Meet screen share through the portal, synthetic image paste; report appended to the spike report | session `"BER-A · Sondas en el spike"` (throwaway code in `spikes/cef-navegador/`) | report through the text lane; code never lands |
| B | Security design, threat model and `rbw` audit: `docs/superpowers/specs/2026-12-20-berilo-threat-model.md`, `docs/evidence/2026-12-DD-berilo-rbw-audit.md`; amends chunk text below where it must | session `"BER-B · Modelo de amenazas"` (Fable 5.2, high) | text lane, **after the author approves it** |
| C | Delivery BER-1 (chunks 1–20) | session `"BER-1 · Berilo completo"` | one landing, critical tier |

A and B may run at the same time; B reads A's report when it exists and records what it assumed when it does not. C starts only when B is approved and landed; if A changed a decision, the BER-1 session asks the author before chunk 1.

Prerequisites the author does by hand before C: `sudo pacman -S rbw vaultwarden` (Vaultwarden only for tests, run as a user process on a local port, never a system service).

## Global Constraints

- Repo `/home/toni/CODIGO/CELESTINA`. One session, one worktree: `sh scripts/worktree.sh open suite BER-1`. Never edit the canonical checkout. `python3 scripts/agent-context.py PATH` and `code-map PATH` before an area, then `rg`.
- Ledger: one row in TRK-1 (`docs/plans/active/2026-11-25-cel-tracks-docs.md`), id `BER-1`, prefix `suite:`, born `active`, evidence `docs/evidence/2026-12-DD-ber-1.md`; columns as the `CAL-RUST-1` row. Subjects `suite-milestone:`. Landing is the author's: `python3 scripts/land-unit.py unit/suite/BER-1 --kind milestone --summary "..."`; the session never lands or pushes. **Tier critical** (sensitive path).
- Deliveries (`docs/standards/verification.md`, "Deliveries"): a chunk is a commit checked only with `cargo check` and filtered tests of what it touched. Battery (`cargo fmt`, then `python3 scripts/session-checks.py berilo`, plus `celestina` for the toolkit), `/simplify`, review, landing: once, all chunks done. Any extra landing: ask the author first.
- **No smoke, no nest, no screenshots, nothing in the background** (author, 2026-12-17), except the security tests below, which are part of the battery (sensitive-path exception). Never run `berilo` against the author's session, accounts, real vault or Zen/Floorp profiles. Tests use fixtures, local HTTP(S) servers with test certificates, a local Vaultwarden with a test account, and CEF off-screen in a test harness. No release build.
- Machine: `CARGO_BUILD_JOBS=3`; at most two sessions compiling; never kill a process found by looking up a parent pid.
- No `unsafe` outside `berilo-engine`'s CEF and EGL boundary and the toolkit's EGLImage import; every `unsafe` block has a `// SAFETY:` line. No production `unwrap`/`expect`/`panic!`, no `#[allow]`. New source files start with a 1–2 line header; comments say only what the code does not.
- New dependencies: `cef` (pinned), `adblock`, one public suffix list crate, `lz4_flex`, and the crypto the threat model approves. Nothing else without the author. Every dependency justified in a manifest comment.
- Copy Spanish in `berilo/src/copy.rs` (head `// language-contract: product-copy`), exactly the preview's strings where it shows them.
- No token change. Missing values are named constants marked `"token candidate"`: sidebar 276, tab row 36, pinned tile 44, space chip 28, bottom row 40, profile line 3, interstitial column 560.
- Blocking IO never on the UI thread: `celestina-app-kit::worker`. Every child process and download: timeout and size cap. Every file read from outside bounded (lists 64 MiB, packages 16 MiB, imports 256 MiB decompressed).
- Writes: temp file in the same folder then rename.
- Root `AGENTS.md` at its budget: add nothing without removing as much.
- Subagent prompts start `"Responde en modo caveman: frases cortas, sin relleno"`; carry the chunk text, files, these constraints and the commands; say not to read `docs/contracts/landing.md`, the ledger or the root `AGENTS.md` whole, never to write plans, never `git stash`; they run only `cargo check` and filtered tests and report what they did not verify. No `effort` on subagents.
- Sensitive chunks (marked **S**) follow the threat model's text where it differs from this plan; their deviations go to the author before code.

## Review Focus

- A page that posts any message to the bridge cannot get a credential, learn whether items exist, or trigger a fill (`bridge_never_returns_secrets`, `fill_requires_native_gesture`).
- An item for `bank.example` is never offered or filled into an `evil.example` frame inside a `bank.example` page, nor into a punycode look-alike (`fill_matches_frame_origin_only`, `idn_lookalike_never_matches`).
- An invalid certificate never loads silently; an HSTS host never offers "continue" (`cert_error_blocks`, `hsts_no_bypass`).
- A download of `x.sh` is saved without the exec bit and never opened (`executable_saved_without_exec_bit`).
- A package update with a new permission does not run until approved (`package_update_waits_for_new_permission`).
- No remote debugging port or pipe opens; the sandbox is on (`no_remote_debugging`, `sandbox_on_at_start`).
- Two profiles share no cookie (`profiles_isolated_cookies`).
- A CEF/crate mismatch shows the error window and starts nothing (`cef_mismatch_refuses_start`).

## Deliveries → chunks

| Delivery | Chunks | Landings |
|---|---|---|
| BER-1 · Berilo complete | 1 registry and scaffold; 2 toolkit dmabuf picture; 3 engine seam and CEF core (S); 4 model and session; 5 URL display and input (S); 6 window and sidebar; 7 tab lifecycle, glance, split; 8 address bar, history, bookmarks; 9 site security handlers (S); 10 downloads, file chooser, drag and drop (S); 11 blocker, phishing lists, shortener guard (S); 12 page bridge and packages (S); 13 dark mode; 14 clipboard bridge (S); 15 vault client and panel (S); 16 `berilo-pinentry` (S); 17 DevTools (S); 18 import from Zen and Floorp; 19 print, notifications, default browser, single instance; 20 security harness, docs and validation; 21 screen share by own capture (S) | 1 |

## Model table (heuristic estimate)

| Chunk | Model | Reasoning | Reason |
|---|---|---|---|
| Session A (probe spike) | Opus 5.5 | medium | CEF, portal and clipboard probing; throwaway |
| Session B (threat model, rbw audit) | **Fable 5.2** | high | author's rule for the security layer and the vault (study §13, §14) |
| Session BER-1 | Opus 5.5 | medium (high on S chunks) | sensitive path, many crates |
| 1 registry, scaffold | Sonnet 5.5 (subagent) | medium | Pirita pattern |
| 2 toolkit dmabuf picture | Opus (session) | high | EGL, shared context, painter adoption |
| 3 engine core (S) | Opus (session) | high | pump, OSR, input, sandbox, switches |
| 4 model | Sonnet 5.5 (subagent) | medium | pure types and tests |
| 5 URL display (S) | Opus (session) | high | spoofing rules |
| 6 window, sidebar | Sonnet 5.5 (subagent) | high | many views, two modes |
| 7 tab lifecycle | Sonnet 5.5 (subagent) | high | browser lifetimes |
| 8 address bar, history | Sonnet 5.5 (subagent) | medium | views and a store |
| 9 site security (S) | Opus (session) | high | handlers, portal |
| 10 downloads (S) | Opus (session) | high | files, exec bit, portal |
| 11 blocker (S) | Opus (session) | high | hostile lists, every request |
| 12 bridge, packages (S) | Opus (session) | high | the page boundary |
| 13 dark mode | Sonnet 5.5 (subagent) | medium | CDP calls, CSS packages |
| 14 clipboard (S) | Opus (session) | high | data from pages to the system |
| 15 vault (S) | Opus (session) | high | the critical piece |
| 16 pinentry (S) | Opus (session) | high | master password |
| 17 DevTools (S) | Opus (session) | medium | OSR view, no port |
| 18 import | Sonnet 5.5 (subagent) | high | hostile files |
| 19 print, notifications | Sonnet 5.5 (subagent) | medium | glue |
| 20 harness, docs | Opus (session) | high | security tests in the battery |
| 21 screen share (S) | Opus (session) | high | portal, PipeWire, shared memory into the renderer |
| `.R` review, S chunks | **Fable 5.2** | high | author's rule; 3 rounds |
| `.R` review, other chunks | Opus 5.5 for Sonnet's chunks, Sonnet 5.5 for Opus's | high | a model other than the implementer; `/code-review` |

Raise reasoning before model. Evidence records model, reasoning, rounds and defects per chunk.

---

## Delivery BER-1

### Chunk 1: registry and scaffold

**Files:** `docs/projects.toml` (new `[[projects]]` "Berilo" as Pirita's: `path = "berilo"`, `commit_prefix = "berilo"`, `source_roots = ["berilo/src", "berilo/engine", "berilo/pinentry", "celestina-rs/crates/berilo-core"]`, component scope `berilo-core`, production inputs as Pirita's plus those roots, `artifact_paths = ["celestina/target/release/berilo", "celestina/target/release/berilo-pinentry"]`); `berilo/{Cargo.toml,Cargo.lock,rust-toolchain.toml,AGENTS.md,README.md,STATUS.md,ROADMAP.md,VALIDATION.md,org.celestina.Berilo.desktop}` (desktop entry: `MimeType=x-scheme-handler/http;x-scheme-handler/https;text/html;`); `berilo/engine/{Cargo.toml,build.rs,src/lib.rs}` (`build.rs` as the spike's: `-L/usr/lib/cef`, rpath, `CEF_PATH` from `berilo/engine/cef-sistema/`); `berilo/pinentry/{Cargo.toml,src/main.rs}`; `berilo/scripts/{build,verify,deploy,complete,status}-production.sh` from Pirita's; `berilo/src/{main.rs,lib.rs,copy.rs}`; `celestina-rs/crates/berilo-core/{Cargo.toml,src/lib.rs}`; app icon `celestina-style/icons/apps/org.celestina.Berilo.svg` (beryl crystal on the shared tile; the session draws it and shows the author before commit) and the five ★ icons of the preview; ledger row.

**Interfaces:** `berilo` parses `[URL…]`, `--perfil <id>`, `--ventana-nueva`, `--exit-after`, `--metrics`; `Mode::{Window{profile,urls}}`.

- [ ] Test `args_parse_profile_and_urls`; FAIL; implement; PASS.
- [ ] `bash scripts/check-architecture-contract.sh`; `cargo check --manifest-path berilo/Cargo.toml`.
- [ ] Commit `suite-milestone: Register Berilo and scaffold its package`.

### Chunk 2: toolkit dmabuf picture

**Files:** `celestina/crates/celestina-wayland/src/egl.rs` (EGLImage import from dmabuf planes with modifier; refuse when `EGL_EXT_image_dma_buf_import_modifiers` is missing), `celestina/crates/celestina-paint/src/` (an external picture the painter adopts, the way `celestina-video`'s `VideoTarget` is), tests.

**Interfaces:** `DmabufFrame { width, height, fourcc, modifier, planes: [Plane{fd, offset, stride}; ≤4] }`; `ExternalPicture::update(&DmabufFrame) -> Result<(), ImportError>` (import, blit to an owned texture, release the EGLImage before return); the painter draws an `ExternalPicture` as an image of the widget's rect.

- [ ] Tests: `rejects_more_than_four_planes`, `rejects_zero_size`, `owned_texture_survives_source_close` (GL tests as `celestina-video`'s, skipped with a message without a GPU).
- [ ] Commit `suite-milestone: Add a dmabuf-fed picture to the app toolkit`.

### Chunk 3 (S): engine seam and CEF core

**Files:** `berilo/engine/src/{lib.rs,seam.rs,cef/{mod.rs,app.rs,pump.rs,render.rs,input.rs,client.rs,cdp.rs,version.rs,switches.rs}}`.

**Interfaces:** `trait Engine { fn create_view(&self, ctx: &DataSession, url, size, scale) -> ViewId; fn close(ViewId); fn navigate; fn back; fn forward; fn reload; fn stop; fn resize(ViewId, size, scale); fn set_hidden(ViewId, bool); fn send(ViewId, InputEvent); fn cdp(ViewId, method, params) -> CdpReply; fn data_session(profile_dir) -> DataSession; }`; `EngineEvent` stream (frame ready, popup frame, title, URL, favicon, loading, audio, cursor, crash, dialog, permission, download, cert error, new window request, find result). `DataSession` = one `CefRequestContext` with its `cache_path`.

- `version.rs`: compare the crate's `api_hash` with `/usr/lib/cef`; mismatch → `EngineError::Mismatch{crate, system}`.
- `switches.rs`: the list from the threat model (at least: no component updater except none, no background networking, no metrics, no field trials, no safe-browsing pings, no remote debugging); `no_sandbox = false`.
- `pump.rs`: cefclient's pattern: `OnScheduleMessagePumpWork` + a 1/30 s fallback timer in the calloop loop; reentrancy guard.
- `render.rs`: `OnAcceleratedPaint` → `DmabufFrame` → chunk 2; `OnPaint` CPU fallback behind `BERILO_CPU_FRAMES=1`; popups (`OnPopupShow/Size`).
- `input.rs`: unified API (`SendMouseEvent`, `SendKeyboardEvent`), xkb compose and dead keys (`"á"`, `"ñ"`, `"ü"`), cursors from `OnCursorChange` to `wp_cursor_shape_v1`.

- [ ] Tests (CEF harness, off-screen, `--ozone-platform=headless` with `OnPaint`; if headless refuses, the harness opens a hidden 1×1 toplevel and says so in evidence): `cef_mismatch_refuses_start`, `sandbox_on_at_start` (renderer `/proc/<pid>/status` `Seccomp: 2`), `no_remote_debugging` (no listening socket owned by the tree, no `--remote-debugging-*` in any child's cmdline), `pump_survives_idle_then_load` (the Figma stall shape: idle 5 s, then navigate, frames arrive), `dead_key_composes_a_acute`.
- [ ] Commit `suite-milestone: Add Berilo's engine seam over CEF`.

### Chunk 4: model and session

**Files:** `celestina-rs/crates/berilo-core/src/{profile.rs,space.rs,tab.rs,session.rs,store.rs}`.

- Types as the spec's "Model". `Session::sleep_space(space) -> Undo` (keeps the audio tab), `Session::bottom_row(space_order, active) -> (visible: [SpaceId;≤5 + active], overflow: usize)`.
- [ ] Tests: `sleep_space_keeps_audio_tab`, `sleep_space_undo_restores`, `bottom_row_shows_active_beyond_five`, `session_roundtrip_keeps_unknown_keys`, `restore_wakes_only_active_tab`.
- [ ] Commit `suite-milestone: Add Berilo's profile, space and tab model`.

### Chunk 5 (S): URL display and input

**Files:** `berilo-core/src/{url_display.rs,omnibox.rs,confusables.rs}`.

- Not focused: registrable domain bold + subdomain normal, no path, no scheme; `file:`, `data:`, `blob:`, `about:` shown by kind; IDN shown as Unicode only if the label is single-script and not confusable with a top-site skeleton list, else punycode plus warning (Chromium's IDN policy is the reference; the threat model fixes the list).
- Input: URL, `host:port`, bare word → search; keywords (`g `, `w `, `d `…); DuckDuckGo default.
- [ ] Tests: `path_never_shown`, `subdomain_not_bold`, `paypal_cyrillic_shows_punycode`, `mixed_script_label_warns`, `keyword_search_builds_url`, `bare_word_searches`.
- [ ] Commit.

### Chunk 6: window and sidebar

**Files:** `berilo/src/ui/{window.rs,sidebar.rs,tabs.rs,pins.rs,spaces.rs,profile_menu.rs,space_dialog.rs,compact.rs}`.

- Preview 1A, 1C, 1D, 1D2, 1E, 1F, overflow A; drag to reorder tabs and spaces; context menus (tab: close, sleep, duplicate, move to space, pin; space: sleep, edit, delete); keyboard: Ctrl+T, Ctrl+W, Ctrl+Tab, Ctrl+1…9, Ctrl+Alt+1…9, Ctrl+Alt+←/→, Ctrl+Alt+S, Ctrl+Alt+Z, Ctrl+Alt+N; two-finger swipe on the sidebar.
- [ ] Tests (toolkit view tests): `overflow_chip_counts_hidden_spaces`, `compact_reveals_on_edge`, `profile_switch_keeps_other_state`, `space_dialog_requires_name`.
- [ ] Commit.

### Chunk 7: tab lifecycle, glance, split

**Files:** `berilo/src/tabs/{lifecycle.rs,glance.rs,split.rs}`.

- Sleep = close the browser, keep the tab; wake = recreate, load, restore scroll best effort; inactivity timer per profile (default 30 min), never audio or a tab whose page reported a dirty form; crash → crashed state with reload; `set_hidden` on every non-visible view; frame rate 60 visible, 0 hidden. Glance: a temporary view over the page, Esc closes, `"Abrir como pestaña"` promotes. Split: two live views, focus outline, one model row.
- [ ] Tests with a fake `Engine`: `inactive_tab_sleeps_after_timeout`, `audio_tab_never_sleeps`, `glance_promotes_to_tab`, `split_focus_moves_address`.
- [ ] Commit.

### Chunk 8: address bar, history, bookmarks

**Files:** `berilo/src/ui/{address.rs,suggestions.rs}`, `berilo-core/src/{history.rs,bookmarks.rs}`.

- States of preview §2; suggestions: search, open tabs (switch), history, bookmarks; history `historial.tsv` append-only, compacted at start, 90 days, bounded line length; bookmarks JSON tree.
- [ ] Tests: `history_compacts_beyond_90_days`, `history_rejects_long_lines`, `suggest_open_tab_first`.
- [ ] Commit.

### Chunk 9 (S): site security handlers

**Files:** `berilo/src/security/{permissions.rs,certs.rs,dialogs.rs,popups.rs,protocols.rs,fullscreen.rs,notifications.rs}`, views for 5A, 6, 7.

- Permissions: media (both hooks: `OnShowPermissionPrompt`, then `OnRequestMediaAccessPermission`), geolocation, notifications, clipboard-read, screen share (prompt only; capture is chunk 21), MIDI/USB/HID/serial denied without asking; WebAuthn requests fail fast with `NotAllowedError`; ask with 5A; unanswered = block; decisions per origin in `permisos.toml`; live indicator.
- Certificates: interstitial 6; continue only behind "Detalles", only for this visit, never HSTS.
- Dialogs: sheet 7; mute after three; `beforeunload` sheet.
- Popups and redirects: allow only with a user gesture; redirect guard against the lists' domains.
- External protocols: ask, remember per site, then `xdg-open` with the URL as one argument.
- [ ] Tests: `webauthn_fails_fast`, `unanswered_permission_blocks`, `cert_error_blocks`, `hsts_no_bypass`, `popup_without_gesture_blocked`, `external_protocol_asks`, `usb_denied_without_prompt`.
- [ ] Commit.

### Chunk 10 (S): downloads, file chooser, drag and drop

**Files:** `berilo/src/downloads/*`, `berilo/src/portal/file_chooser.rs`, drag and drop in `berilo-engine` input.

- Panel 8; classification; exec bit stripped; malware-list origins stopped before writing; never auto-open; "Mostrar en la carpeta" through `org.freedesktop.FileManager1`. File chooser through the portal (open, multiple, save). Files dragged from Siderita into a page → CEF drag events.
- [ ] Tests: `executable_saved_without_exec_bit`, `malware_origin_download_stopped`, `download_never_opens`, `portal_chooser_cancel_returns_empty`.
- [ ] Commit.

### Chunk 11 (S): blocker, phishing lists, shortener guard

**Files:** `berilo/src/blocker/{engine.rs,lists.rs,cosmetic.rs,shorteners.rs,panel.rs}`.

- `adblock` engine per profile; lists EasyList, EasyPrivacy, uBO filters and the uBO phishing and badware lists, downloaded as data, size-capped, parsed off the UI thread, swapped atomically; cosmetic CSS and scriptlets through the bridge's injection; per-site switches of the shield panel (preview §2); shortener rules (FastForward, Unlicense) and the timer speed-up scriptlet per site.
- [ ] Tests: `oversized_list_rejected`, `malformed_rule_skipped`, `request_blocked_by_rule`, `site_toggle_disables_blocking`, `phishing_domain_blocks_navigation`.
- [ ] Commit.

### Chunk 12 (S): page bridge and packages

**Files:** `berilo/src/bridge/*`, `berilo/src/packages/*`, `berilo-core/src/package.rs`, house packages under `berilo/paquetes/{ampliador,acortadores,oscuro}/`.

- One bridge channel (CEF process message) with a closed message set from the threat model; page → Berilo only; replies carry no secret and no existence bit. Packages: manifest parse (bounded), permission sheet 4, update waits on new permissions, per profile or space, dev folder mode, storage in its own folder only, network only to hosts in the manifest.
- [ ] Tests: `bridge_never_returns_secrets`, `unknown_bridge_message_dropped`, `package_update_waits_for_new_permission`, `package_storage_confined`, `manifest_rejects_path_escape`.
- [ ] Commit.

### Chunk 13: dark mode

**Files:** `berilo/src/modules/dark.rs`.

- Layer 1 `Emulation.setEmulatedMedia` `prefers-color-scheme: dark`; layer 2 `Emulation.setAutoDarkModeOverride` when the page has no dark theme; layer 3 house CSS fixes; per-site switch; re-applied on every new view and navigation.
- [ ] Tests with a fake CDP: `dark_reapplied_after_navigation`, `site_off_sends_no_override`.
- [ ] Commit.

### Chunk 14 (S): clipboard bridge

**Files:** `berilo/src/clipboard/*`, `berilo-engine` hooks.

- Copy: observe the page's copy (`clipboardData`, `navigator.clipboard.write`) through the bridge, write text, HTML and PNG to `wl_data_device` (and primary selection for text). Paste: read the system offer, text through `Input.insertText`, images and HTML as a synthetic `paste` `ClipboardEvent` with a `DataTransfer`; only on a real Ctrl+V or menu paste; size caps (text 8 MiB, image 32 MiB). The approach is the one probe A proved; if A found a site refusing it, that site keeps the floor (upload, drop).
- [ ] Tests: `paste_only_on_user_gesture`, `oversized_image_refused`, `copy_from_page_reaches_system_selection` (fake data device).
- [ ] Commit.

### Chunk 15 (S): vault client and panel

**Files:** `berilo/src/vault/{rbw.rs,match.rs,fill.rs,panel.rs,lock.rs}`.

- The client, matching, fill mechanism, TOTP, save-new, offline state, lock on idle and on Celestina's lock (`org.freedesktop.login1.Session` `Lock`) exactly as the threat model sets; panel 3A and its states. Secrets held in `zeroize` types, dropped right after the fill.
- [ ] Tests against a local Vaultwarden with a test account (started by the test, port from the OS, data dir in a temp dir): `fill_matches_frame_origin_only`, `idn_lookalike_never_matches`, `fill_requires_native_gesture`, `locked_vault_offers_unlock_only`, `session_lock_locks_vault`, `no_secret_in_logs`.
- [ ] Commit.

### Chunk 16 (S): `berilo-pinentry`

**Files:** `berilo/pinentry/src/*`.

- Assuan subset rbw uses (`SETTITLE`, `SETDESC`, `SETPROMPT`, `SETERROR`, `GETPIN`, `BYE`, `OPTION`), percent-encoding, the dialog of preview §3 as a `celestina-app` window centred with a scrim; password buffer `zeroize`; no clipboard paste into the field unless the threat model allows it.
- [ ] Tests: `assuan_getpin_roundtrip`, `percent_encoding_escapes`, `cancel_returns_error`.
- [ ] Commit.

### Chunk 17 (S): DevTools

**Files:** `berilo-engine` (`ShowDevTools` into an off-screen view), `berilo/src/ui/devtools.rs`.

- F12 / Ctrl+Shift+I opens DevTools for the active tab in a Berilo tab of the same space, labelled with the inspected tab; closes with it. No remote debugging port or pipe (chunk 3 test stays green).
- [ ] Tests: `devtools_opens_for_active_tab`, `no_remote_debugging` (rerun).
- [ ] Commit.

### Chunk 18: import from Zen and Floorp

**Files:** `berilo-core/src/import/{mozlz4.rs,zen.rs,floorp.rs}`, `berilo/src/ui/import.rs`.

- mozlz4 (`mozLz40\0` magic, size header, lz4 block) through `lz4_flex`, size-capped; Zen: `zen-sessions.jsonlz4` (spaces, pinned, tabs), `bookmarkbackups/` newest; Floorp: `workspaces/*.jsonlz4`, `sessionstore-backups/recovery.jsonlz4`, bookmarks; profile found through `profiles.ini` (Zen `~/.config/zen`, Floorp Flatpak `~/.var/app/one.ablaze.floorp/.floorp`); read only.
- [ ] Tests with hand-written fixtures shaped like those files: `mozlz4_rejects_bad_magic`, `mozlz4_rejects_oversize`, `zen_spaces_map_to_trabajo`, `floorp_spaces_flatten_containers`.
- [ ] Commit.

### Chunk 19: print, notifications, default browser, single instance

- Ctrl+P → `Page.printToPDF` → temp file → `calcita <file>`. Page notifications → `org.freedesktop.Notifications` behind permission. Single instance through `celestina-core` activation (URLs from `xdg-open` open in the last active window's profile). Settings page: search engine, sleep timeout, downloads folder or ask, default browser button (`xdg-settings set default-web-browser org.celestina.Berilo.desktop`, only on click).
- [ ] Tests: `second_instance_hands_urls`, `print_writes_pdf_then_opens_calcita` (fake launcher).
- [ ] Commit.

### Chunk 20: security harness, docs and validation

- `berilo/tests/seguridad/`: the S tests above as one target the battery runs (`session-checks.py berilo` includes it); local HTTPS server with a test CA, local Vaultwarden fixture.
- `berilo/AGENTS.md`: the CEF update procedure (spec "CEF updates"), the sensitive files list. `STATUS.md`, `ROADMAP.md`, `VALIDATION.md` rows: first run and import; work sites (GitHub, Figma, Linear, Meet with camera and screen share, Canva); personal sites (YouTube Music space, a bank, a clinic, Amazon); vault fill and lock; downloads and blocker on a shortener; clipboard image into Linear; sleep a space; compact mode; DevTools.
- [ ] Battery, `/simplify`, review rounds, evidence (model, reasoning, rounds, defects per chunk; "no smoke ran"; what nobody saw on screen).
- [ ] Commit.

### Chunk 21 (S): screen share by own capture

Added 2026-12-20 after the probes (spike report, sections `"Sondas"` and `"Compartir pantalla por inyección propia"`); author: in v1. Depends on chunks 3, 9 and 12. Chunk 20's harness and `VALIDATION.md` rows include it.

**Files:** `berilo/src/screenshare/{mod.rs,capture.rs,transport.rs}`, the injected script under `berilo/src/bridge/`.

- The page's `navigator.mediaDevices.getDisplayMedia` is replaced in an isolated world (`Page.createIsolatedWorld` or the threat model's choice); a call without a user gesture or without the origin's 5A permission rejects with `NotAllowedError` before any portal call.
- Berilo opens the ScreenCast portal through `selenita-engine`'s client (sources monitor and window, cursor embedded), reads the PipeWire node as Selenita does, and sends raw frames (no JPEG, no base64) into the renderer through shared memory (`CefSharedProcessMessageBuilder`) or the threat model's transport; the renderer builds `VideoFrame`s for a `MediaStreamTrackGenerator` track. 30 fps cap; frames dropped, never queued, when the renderer lags.
- Track `stop`, tab close, navigation or sleep end the capture and the portal session; no child left (the spike checked no `gst` survived).
- Sharing indicator in the tab and the address bar while it runs; one click stops it.
- [ ] Tests: `display_media_requires_gesture`, `display_media_requires_permission`, `track_stop_ends_portal_session`, `navigation_ends_capture`, `lagging_renderer_drops_frames` (fake portal, fake PipeWire source), renderer memory bounded over 60 s of frames.
- [ ] Commit.

## After landing

The switch (default browser, uninstalling Zen and Floorp) waits for the author's validation of `VALIDATION.md` rows; it is the author's own step, not a landing.
