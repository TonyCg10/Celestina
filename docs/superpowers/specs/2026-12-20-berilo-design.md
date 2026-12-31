# Berilo: design

Date 2026-12-20. The author approved the decisions below in the planning session of that day.
Plan: [`docs/superpowers/plans/2026-12-20-berilo-plan.md`](../plans/2026-12-20-berilo-plan.md).

## Why

The author browses in two Firefox forks: Zen for work (GitHub, Figma, Linear, Meet, some Canva) and
Floorp for everything else (many pinned tabs, several spaces such as a YouTube Music space kept out
of the way, heavy downloading behind an ad blocker and shortener skippers, banks, clinics, the odd
flight or Amazon purchase). Both are foreign to a suite that is now Rust on Wayland, and neither can
host the suite's look or its vault rules.

Berilo is the suite's browser. Engine: CEF (Chromium as a library) in off-screen mode, frames as
dmabuf painted by femtovg in a window of the suite's own toolkit. The name: beryl, the stone of the
first reading lenses (German *Brille*).

Done = the author sets Berilo as default browser, moves both profiles to it and uninstalls Zen and
Floorp without losing a daily task.

## References

- Engine study (decisions §10, §12, §13, §14): `/home/toni/CODIGO/docs/estudios/2026-12-20-navegador-motores.md`.
- Spike report: `/home/toni/CODIGO/docs/estudios/2026-12-20-spike-cef-navegador.md`; throwaway code
  `/home/toni/CODIGO/spikes/cef-navegador/` (sctk window, EGL dmabuf import, femtovg, pump, CDP).
- **Approved preview v2 (2026-12-20)**: `/home/toni/CODIGO/previews/2026-12-20-berilo/index.html`
  (built by `build.py` from `template.html`). Approved: 1A full sidebar **and** 1C compact mode (both
  kept, toggle), 1D/1D2 tab states and "Dormir el espacio", 1F space switching with overflow A (first
  five plus «+N»), 2 address bar, 3A vault panel, 4 packages, 5A permission panel, 6, 7, 8, 9, 10.
  Rejected: 1B, 3B (page-positioned vault menu: clickjacking), 5B, overflow B/C/D. Dark only: the
  liquid glass design excludes a light theme. No screenshots under `docs/evidence/`: the HTML is the
  reference (the browser without GPU on this machine renders no backdrop blur).
- Material: [`2026-12-20-liquid-glass-material-design.md`](2026-12-20-liquid-glass-material-design.md).
  Berilo adds no material value. Controls, row heights and radii as Pirita's approved preview.

## Facts found (2026-12-20)

| Fact | Consequence |
|---|---|
| `extra/cef` 158.0.7-2 is installed, built without GTK, CUPS or VA-API, with proprietary codecs | Engine from the system package; no printing through CUPS; software video decode |
| Crate `cef =158.1.1+158.0.7` links the system CEF through `CEF_PATH` (spike `cef-sistema/`) | Crate version pinned to Arch's CEF; `api_hash` checked at start |
| OSR dmabuf on the RX 9070 XT: 1 plane `AR24`, AMD compressed modifier; import + copy 120–150 µs | Frame path = spike's: EGLImage → blit → femtovg native texture |
| CEF's external pump stalls without a 1/30 s fallback timer (Figma froze) | The pump is part of the engine seam, with that timer |
| Clipboard to and from the system is broken in OSR (CEF #4341); text works through JS + CDP `Input.insertText` | Berilo bridges the clipboard itself (see Clipboard) |
| Dark layers 1 (`Emulation.setEmulatedMedia`) and 2 (`Emulation.setAutoDarkModeOverride`) work per tab | Dark mode = native module, three layers |
| Chromium sandbox works unprivileged (namespaces + seccomp-BPF) with `no_sandbox = false` | Sandbox on, checked at start |
| 5 tabs: 857 MiB PSS against Zen's 1369 MiB; idle CPU 0.4 % | Sleeping tabs matter for Floorp-sized sessions |
| Zen: spaces in `zen-sessions.jsonlz4`; Floorp: `workspaces/*.jsonlz4`, a container bound per space (`floorp-workspace-container-bindings.json`); both: `bookmarkbackups/*.jsonlz4`, history only in `places.sqlite` | Import reads mozlz4 JSON with a pure-Rust lz4 reader; no SQLite, so no history import |
| `rbw` is not installed; the installed `pinentry` programs are GTK, Qt, curses, tty, emacs | Berilo ships its own pinentry |
| Probes (spike report, section "Sondas", 2026-12-20): Google sign-in passes with no "unsafe browser" block; real camera and microphone work in Meet after two permission hooks (`OnShowPermissionPrompt`, then `OnRequestMediaAccessPermission`); image paste by a synthetic `paste` event and copy to `wl_data_device` work | Login and clipboard bridge confirmed |
| Screen share: CEF 158 OSR creates the X11 capturer and never calls the portal; an own capture (portal opened by Berilo, PipeWire frames into a `MediaStreamTrackGenerator` track returned by a replaced `getDisplayMedia`) gave 1920×1080 at 30 fps on the WebRTC sample; base64 over CDP made the renderer peak at 4.6 GB | Screen share is Berilo's own capture, raw frames through shared memory |
| A passkey request (WebAuthn) hangs Google's sign-in: OSR has no authenticator UI | WebAuthn requests fail fast with `NotAllowedError` in v1 |
| `clipboard-read` once granted stays with the origin | The bridge never uses `navigator.clipboard.read()` in the page, or revokes it |
| The vault is on bitwarden.com (author) | rbw talks to the official cloud; tests use a local Vaultwarden with a test account |

## Goals (v1)

- Two profiles, Trabajo and Personal, each isolated (own CEF request context and cache path:
  cookies, storage, history, permissions, downloads list). A window shows one profile; the profile
  switcher changes the window's profile; "Abrir en ventana nueva" shows the other one beside it.
- Spaces per profile (name, icon, ordered tabs), pinned tabs per profile (shared by its spaces), tab
  states: loading, audio, sleeping, unresponsive, crashed. "Dormir el espacio" (button, context menu,
  Ctrl+Alt+Z) sleeps every tab of the space except the one playing audio, with a 5 s undo. Space
  switching: bottom row (first five by the author's order, the active one always, «+N» opens the
  list), the list under the space name, Ctrl+Alt+1…9, Ctrl+Alt+←/→, two-finger swipe on the sidebar.
- Full sidebar and compact mode (Ctrl+Alt+S); the compact sidebar slides over the page from the
  left edge.
- Address bar: registrable domain in bold when not focused, never the path; full URL on focus;
  punycode with a warning for confusable IDN; states of the approved preview. Search: DuckDuckGo by
  default, configurable, with keyword shortcuts.
- Glance (Alt+click; Alt+Enter from the address bar), finder (Ctrl+K), split view of two tabs, tab
  sleeping on demand and after inactivity.
- While the house image viewer is open, `+` and `−` change its size.
- Native modules: blocker (Brave's `adblock` on every request, cosmetic filters and scriptlets),
  window and redirect guard, shortener skipping and wait speed-up (per site), dark mode (site theme,
  Blink auto-dark, per-site CSS fixes), downloads, permissions, certificate handling, page dialogs,
  external protocols, phishing and malware lists (local public lists inside the blocker, nothing
  sent to Google; author, 2026-12-20).
- Vault: Bitwarden through the `rbw` agent; fill only on request from the native panel (3A); the
  master password only in Berilo's pinentry; lock on timeout and on Celestina's session lock.
- Script packages: install from a file or a link with the permission sheet; per profile or space;
  house packages: image hover zoom, shortener rules, dark-mode fixes; a development mode that loads a
  folder.
- Clipboard: text both ways; images and rich data (HTML, PNG) both ways through the bridge where the
  page accepts a synthetic paste; file upload through the portal file chooser and file drag-and-drop.
- DevTools (F12) for the current tab, opened in a Berilo tab or window of its own, no remote
  debugging port (author, 2026-12-20).
- Import from Zen (→ Trabajo) and Floorp (→ Personal): bookmarks, pinned tabs, spaces with their tabs.
- Session restore: every tab comes back asleep except the active one of each window.
- Updates follow Arch: a CEF/crate mismatch at start shows a clear error, and the update procedure is
  written down (see "CEF updates").

## Non-goals (v1)

- Containers inside a profile (the model leaves room; Floorp's per-space containers are flattened).
- Chrome extensions; a `chrome.*` API; background pages.
- Sync between machines; history import (needs SQLite); cookie or password import.
- DRM (Widevine); hardware video decode; printing through CUPS (print = save as PDF, then Calcita).
- IME (fcitx5/ibus are not installed); xkb compose and dead keys are in scope.
- Passkeys and FIDO (Bitwarden, physical keys, platform authenticators): a WebAuthn request fails
  fast with `NotAllowedError` so the site offers another method.
- A light theme.

## Anti-goals

- Any secret (master password, vault key, decrypted item) in Berilo's main process memory longer
  than one fill, in a renderer except the field it fills, on disk, in a log or in a crash report.
- A fill the person did not ask for; a fill into a frame whose origin does not match the item.
- A permission granted by default; an invalid certificate accepted silently; a download opened or
  made executable by itself; another app opened without asking.
- A page able to draw over, position or imitate Berilo's own panels.
- Telemetry or Chromium background services phoning home (component updater, safe-browsing pings,
  metrics, field trials, background networking).

## Approaches (chosen by the author, 2026-12-20)

| Question | Options | Chosen |
|---|---|---|
| Engine | CEF, WPE, Servo, two engines | CEF for both profiles behind an engine seam (study §8) |
| CEF install | Arch package; tarball inside the app | `extra/cef`, crate pinned to it; updates follow Arch |
| Extensions | Chrome extensions; own modules + script packages | Own: native modules + script packages (study §12) |
| Vault | Native client; official SDK; `bw serve`; `rbw` agent | v1 on the `rbw` agent, audited first (study §13) |
| Window layout | 1A sidebar with address; 1B toolbar above page | 1A, plus compact mode 1C |
| Vault fill UI | 3A native panel under the address bar; 3B menu at the page field | 3A |
| Permission prompt | 5A panel at the address bar; 5B strip above the page | 5A |
| Many spaces | A first five + «+N»; B scrolling strip; C small icons; D two rows | A |
| Profiles in windows | one window per profile; switch in one window | both |
| Clipboard images | later; v1 bridge | v1 bridge, with text + upload + drop as the floor |
| Extras | — | hover zoom, split view, tab sleeping, import from Zen/Floorp |
| Search | — | DuckDuckGo, configurable |
| DevTools | v1; later | v1, own tab or window, no remote port |
| Phishing and malware | local lists; Google Safe Browsing; both | local lists |
| Unknowns before code | probe in a throwaway spike; probe inside the delivery | spike first: Google sign-in, Meet screen share, image paste bridge |
| Screen share (CEF does not reach the portal) | own capture in v1; v1 without screen share | own capture in v1 (author, 2026-12-20) |

## Architecture

Processes:

| Process | Runs | Sandbox |
|---|---|---|
| `berilo` (browser) | UI (`celestina-app` window), CEF browser process, modules, profile state | none (user) |
| CEF children | renderers, GPU, network, utility | Chromium's (renderers seccomp + namespaces) |
| `rbw-agent` | vault key, sync, decryption | own process (rbw's) |
| `berilo-pinentry` | master-password dialog, pinentry (Assuan) protocol, started by rbw | own process |

Code:

| Where | What |
|---|---|
| `celestina-rs/crates/berilo-core` | Pure: profile, space, tab, session model; URL display (registrable domain via the public suffix list, IDN confusables, punycode); permission policy; download classification; package manifest and permission diff; blocker rule plumbing types; import mapping (mozlz4 JSON → model); search keywords |
| `berilo/` (own workspace, binary `berilo`) | App: views on `celestina-app`, modules, IO, CEF handlers, import IO, storage |
| `berilo/engine` (crate `berilo-engine`) | The engine seam: a trait for view, frame, input, navigation, data session, dialogs, permissions, downloads, clipboard; its CEF implementation (pump with 1/30 s fallback, OSR dmabuf → EGLImage → femtovg texture, unified input API, CDP calls) |
| `berilo/pinentry` (binary `berilo-pinentry`) | Small `celestina-app` dialog speaking the pinentry protocol on stdin/stdout |
| Toolkit (`celestina-app` and friends) | Additions only where a second app could use them, each with tests: an external picture fed by a dmabuf (EGLImage import into the shared GLES context, adopted by the painter the way `celestina-video`'s `VideoTarget` is), an edge-reveal overlay for the compact sidebar if the toolkit lacks one |

The seam lets WPE or Servo replace CEF later without touching `berilo/src`. Only `berilo-engine`
depends on `cef`.

## Model (`berilo-core`)

- **Profile**: id (`trabajo`, `personal`, user-made slugs), name, colour, data dir, spaces (ordered),
  pinned tabs, settings (search engine, sleep timeout, download folder or ask, packages enabled).
- **Space**: id, name, icon (from the suite's icon set), ordered tabs, position in the bottom row.
- **Tab**: id, URL, title, favicon ref, state (`Live`, `Sleeping`, `Crashed`), last active time,
  audio flag, split partner, scroll position when slept (best effort).
- **Window**: profile id, active space, active tab, sidebar mode (full or compact).
- **Session**: windows + profiles; saved on change (debounced 2 s) and on exit.
- **Permission decision**: origin, kind, `Allow | Block`, scope (`Once` | `Always`).
- **Download**: id, URL, origin, path, size, state, class (`Document`, `Archive`, `Executable`,
  `Media`, `Unknown`) from extension and MIME; `Executable` is saved without the exec bit.
- **Package**: manifest (id, name, version, author, sites, permissions, scripts, styles, run-at),
  source (house, file, link, dev folder), enabled per profile or space.

## Storage

| What | Where |
|---|---|
| CEF root cache | `~/.local/share/berilo/cef/` (one `cache_path` per profile below it) |
| Profile state | `~/.local/share/berilo/perfiles/<id>/{perfil.toml,sesion.json,marcadores.json,permisos.toml,descargas.json}` |
| History | `~/.local/share/berilo/perfiles/<id>/historial.tsv` (append-only, compacted, 90 days) |
| Packages | user `~/.local/share/berilo/paquetes/<id>/`; house `/usr/share/berilo/paquetes/` (read-only) |
| Blocker lists | `~/.cache/berilo/listas/` (downloaded data, verified, bounded) |
| Crash dumps | off |

Every write: temp file in the same folder, then rename. Files carry `schema = 1`; unknown keys kept.

## Flows

1. **Start.** Check CEF version against the crate (`api_hash`); mismatch → a plain native error
   window naming both versions and the update procedure, nothing else starts. Sandbox on; refuse to
   start if `chrome://sandbox` equivalent reports no seccomp (exact probe in the threat model).
2. **Navigation.** The address bar parses input (URL, keyword search, search); Enter navigates,
   Alt+Enter opens Glance. `OnBeforeBrowse` runs the redirect guard; `OnBeforeResourceLoad` runs the
   blocker and the phishing list.
3. **Tabs.** New tab, close, reorder by drag, move to another space, pin, duplicate, reopen closed
   (Ctrl+Shift+T, 20 deep). Sleep = close the CEF browser, keep the model tab; wake = recreate and
   load. Inactivity sleep after a per-profile timeout (default 30 min), never for audio, pinned
   active, or a tab with a form being edited (best effort through a dirty flag from the page script).
4. **Profiles and windows.** Switching a window's profile keeps both profiles' state; the same
   profile in two windows is allowed and shares its model.
5. **Vault fill.** Key lights when the page script reports a login form. Click or Ctrl+Shift+L opens
   3A; items are matched against the frame's origin as CEF reports it; the chosen item is filled into
   that frame only. Locked → "Desbloquear…" → rbw starts `berilo-pinentry`. TOTP shown and filled on a
   second request. Save-new and offline states as in the preview. Exact fill mechanism, matching rules
   and the page bridge are set by the threat model.
6. **Packages.** Install shows the permission sheet; update with new permissions waits for approval;
   scripts inject at document start or end into matching frames; the package bridge offers storage in
   its own folder and nothing else.
7. **Permissions.** `CefPermissionHandler` and media access → 5A panel; default ask, unanswered =
   block; decisions per origin; live camera/mic indicator in the tab and the address bar. Screen share is
   Berilo's own: the page's `getDisplayMedia` is replaced in an isolated world; on a user gesture
   and the 5A permission for the origin Berilo opens the ScreenCast portal (the client Selenita
   already has), reads the PipeWire node and feeds raw frames through shared memory into a
   `MediaStreamTrackGenerator` track; when the page stops the track, capture and portal session
   end; a sharing indicator stays in the tab and the address bar while it runs.
8. **Certificates.** `OnCertificateError` → native interstitial (6); continue only behind "Detalles",
   never for HSTS hosts, for this visit only; the address bar stays red.
9. **Dialogs.** `CefJSDialogHandler` → tab-modal sheet (7) naming the origin; after three in a row,
   the mute option.
10. **Downloads.** `CefDownloadHandler` → panel (8); never opened automatically; exec bit stripped;
    malware-list origins stopped before writing.
11. **Clipboard.** Text: selection read by script on copy, written by Berilo to `wl_data_device`;
    paste reads the system selection and uses `Input.insertText`. Images and HTML: on Ctrl+V Berilo
    reads the system clipboard and dispatches a synthetic `paste` `ClipboardEvent` with a `DataTransfer`
    holding the file; on copy the page's `clipboardData` and `navigator.clipboard.write` are observed
    and forwarded. Floor if a site refuses the synthetic event: text, upload button, drag-and-drop.
12. **File chooser.** `CefDialogHandler` → `org.freedesktop.portal.FileChooser`.
13. **Import.** First start offers 10; reads only, never writes the source profiles; Floorp spaces
    flatten their containers.
14. **Print.** Ctrl+P → `Page.printToPDF` → temp file → open in Calcita.
15. **External protocols** → 5A-shaped ask, remember per site; then `xdg-open`.
16. **Notifications** from pages → `org.freedesktop.Notifications` (Celestina), behind permission.

## CEF updates

Arch moves `extra/cef` about every four weeks. Procedure (in `berilo/AGENTS.md` and STATUS): a
maintenance unit bumps `cef` in `berilo/engine/Cargo.toml` to the build that matches Arch's, runs the
engine tests and lands; until then Berilo refuses to start with the mismatch window (flow 1). The
author may hold the package with `IgnorePkg` if the bump cannot land the same day.

## Security layer (sensitive path)

Everything in study §14 and the vault in §13 is a sensitive path: critical landing tier, Fable 5.2
high for the security design, the threat model and the final review of these parts, three review
rounds, and a threat model approved by the author **before any code**. Scope of that model:

- engine update and sandbox; Chromium background services off (exact switch list);
- permissions, certificates, the address bar's display rules, popups and redirects, downloads,
  external protocols, phishing and malware lists (local lists);
- the page bridge (one message channel for all page scripts: what the page can send, what it can never
  get back), packages and their permission model, cosmetic and scriptlet injection;
- the vault: `rbw` audit (crypto, agent, socket, licence, dependencies), pinentry, fill mechanism,
  origin matching, frames, TOTP, lock on idle and on session lock, memory hygiene (`zeroize`,
  `mlock`), nothing on disk;
- profile isolation (request contexts, caches, permission stores) and the parsing of lists, packages,
  imports and session files;
- DevTools in OSR (own view, same profile), and proof that no remote debugging port or pipe opens.
- Screen share by own capture: the replaced `getDisplayMedia`, its isolated world, gesture and
  permission checks before the portal, the frame transport into the renderer, ending the capture.
- WebAuthn fail-fast and the `clipboard-read` grant left by the bridge.

Threats the model covers at least: malicious page, tampered or malicious package, hostile list or
import file, another local process of the same user, stolen disk, compromised Bitwarden server, a
CEF/rbw API change.

## Screens (approved preview)

As the preview, at the stated sizes: window default 1248×768; sidebar 276 wide (inner 264); top row
48 with profile chip and back, forward, reload; address field 40 high, radius 12; pinned grid 4
columns, 44 high; space header 32; tab rows 36 high, radius 10; bottom row 40 with spaces (28 round),
«+N», downloads with progress ring, settings; page plate radius 20 with the profile colour as a 3 px
inner left line. Popovers: frosted plate radius 20, 8 padding, rows 40. Sheets for page dialogs hang
from the page's top edge. Interstitials (certificate, network) are native, centred column 560 wide.
Motion: compact sidebar slide 250 ms standard curve, out 150 ms; popovers the suite's universal
entrance; reduced motion: fades only. New icons (★ in the preview): split tabs, package piece,
shield with warning, briefcase, moon with «z».

## Constraints

- One landing for the whole program (author's rule), toolkit additions included. Text documents (this
  spec, the plan, the threat model, the rbw audit) enter through the text lane before code.
- Dependencies, each approved by the author: `cef` (pinned), `adblock` (Brave, MPL-2.0), a public
  suffix list crate, `lz4_flex` (import), crypto only as the threat model approves. Everything else in
  the suite's lockfiles at their versions.
- No blocking IO on the UI thread; every child process bounded in time and output; every download and
  every file read from outside bounded.
- Copy Spanish in `berilo/src/copy.rs` (`language-contract: product-copy`), the preview's strings.
- Tests never touch the author's Zen/Floorp profiles, real Bitwarden vault or real sites: fixtures,
  a local Vaultwarden with a test account, local HTTP(S) servers with test certificates.

## Left to the builder

Internal type and module names; history file layout within the stated rules; exact keyword list for
search shortcuts; the inactivity default within 15–60 min; favicon cache format; the order of chunks
inside a phase as long as the plan's dependencies hold.
