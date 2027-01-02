# Berilo: security design and threat model

Date 2026-12-20. Step B of [`2026-12-20-berilo-plan.md`](../plans/2026-12-20-berilo-plan.md); covers the
"Security layer" section of [`2026-12-20-berilo-design.md`](2026-12-20-berilo-design.md). Model Fable 5.2,
high reasoning. **Status: approved by the author on 2026-12-20, with the recommended answer to D1–D6
and the new dependencies.** Amended by BER-11 (2026-12-25): the person sets most of these values;
section 11 lists every one that lowers a protection, and wins over the text of 4.2, 5, 6.3, 7 and 8.
Amended by BER-19 (2026-12-28, design
[`2026-12-28-berilo-vault-menu-design.md`](2026-12-28-berilo-vault-menu-design.md)): the vault menu
manages every item type, adds an own password and fetches site icons; 4.4 and 7 carry the changes.
Amended by BER-29 (2027-01-01, design
[`2027-01-01-berilo-zoom-original-design.md`](2027-01-01-berilo-zoom-original-design.md)): the image
zoom looks for a sharper original; 6.5 holds the whole of it, and 3, 4.4, 4.5 and 6.1 point there.
Amended by BER-31 (2027-01-01, design
[`2027-01-01-berilo-extras-design.md`](2027-01-01-berilo-extras-design.md), 3.2): Berilo has an isolated world
of its own in pages; 6.7 holds the whole of it, and 3, 4.4 and 6.1 point there.

Inputs: the spec and the plan; engine study §12–§14 and the spike report with its probes
(`/home/toni/CODIGO/docs/estudios/2026-12-20-navegador-motores.md`,
`/home/toni/CODIGO/docs/estudios/2026-12-20-spike-cef-navegador.md`); the `rbw` audit
([`2026-12-20-berilo-rbw-audit.md`](../../evidence/2026-12-20-berilo-rbw-audit.md), findings F1–F17);
`strings` of `/usr/lib/cef/libcef.so` 158.0.7 for switch, feature and preference names; `/proc` of a
running Chromium renderer on this machine (an Electron app) for what the sandbox probe can read: the
renderer shows `Seccomp: 2`, `NoNewPrivs: 1` and its own pid, user and network namespaces, readable by
the parent's user; the GPU and utility processes show `Seccomp: 0` and the parent's namespaces.

Where this document and a chunk of the plan differ, this document wins (plan, "Global Constraints");
section 9 lists each difference as an amendment.

## 1. Decisions for the author

Each one changes the spec or the plan, or adds work. The author chose the recommended answer for all
six on 2026-12-20; the rest of the document assumes it.

| Id | Decision | Recommended | Otherwise |
|---|---|---|---|
| D1 | Where `rbw` comes from. The Arch package freezes a TLS stack with 2026 advisories and upstream has been silent since 2025-12-30 (audit F1–F3) | The suite builds `rbw` 1.15.0 from the audited commit with its own refreshed lockfile and two patches (require the MAC; KDF floor), installed as `/usr/lib/berilo/rbw` and `rbw-agent` | Arch package plus removing the emSign anchor from the system store by hand: F1 returns with the next advisory, F2 and F3 stay open |
| D2 | A real item pointed at another host by a hostile server (audit F2, F4, F5) | Optional first-fill confirmation, off by default; author's decision 2026-12-31. Berilo still records each (item, host) pair, and a fill still needs a native click or key on the frame's own site. Defence lost by default (T6): a hostile server can relabel an item's address, and that item is then offered on the other host and fills on one choice, with no line naming both. An item of another site, picked by search, still asks | Turn the confirmation on (section 11, V3): first fill of an item on a host, or every fill, needs one more click that names the item and the host |
| D3 | Invalid certificate. The spec lets the person continue except on HSTS hosts; CEF does not tell Berilo which hosts those are | Continue only on local hosts (private and loopback addresses, `localhost`, single-label names, `.local`, `.lan`, `.home.arpa`, `.internal`, `.test`); never on a public host | Continue on public hosts too: needs an HSTS source Berilo does not have |
| D4 | Locking the vault with the session. Celestina's lock publishes nothing another app can see | The lock sets logind's `LockedHint` when it engages and clears it when it ends (new sensitive chunk 22, in BER-1's landing) | Vault locks on idle, sleep and exit only; a manual session lock leaves it open until the timeout |
| D5 | Copying a password or a one-time code to the system clipboard. The spec's anti-goal keeps a secret in Berilo no longer than one fill | Allowed from the panel on a click; cleared after 30 s if Berilo still owns the selection | No copy: a form Berilo cannot fill has no way out but the web vault |
| D6 | What a package installed by the person may do. Its scripts run inside the page, so its network use cannot be limited | Explicit hosts only (at most 50), never all sites; the sheet says it can read and send what those pages show. House packages may run on all sites | All-sites packages from any source |

New dependencies, approved with this document: `url` (2.5.9 or later), `psl` (public suffix list),
`zeroize` and `sha2` (both already in the suite's lockfiles). Berilo needs no other cryptography and no
HTTP or TLS crate of its own.

Outside Berilo, for the author: `/home` on this machine is not encrypted (`lsblk`, 2026-12-20), so a
stolen disk gives every signed-in session (T5). Use Argon2id and a long master password in the Bitwarden
account.

## 2. Assets and boundaries

| Asset | Lives in | Worst case if lost |
|---|---|---|
| Master password | The person, `berilo-pinentry` while typed, `rbw-agent` during the KDF | Whole vault |
| Vault keys | `rbw-agent` memory, locked | Whole vault while the copy of the cache is held |
| One item's password or code | `rbw` client, Berilo for one fill, the target field | One account |
| Site sessions (cookies, storage) | Profile cache on disk, renderers | Every signed-in account of that profile |
| What the person types and reads | Renderers | Per site |
| The screen (screen share) | The renderer that was granted the share | Everything visible |
| The person's files and other apps | Outside | Through downloads, uploads, external protocols |

| Process | Trust | Notes |
|---|---|---|
| `berilo` | Full: runs as the user, no sandbox | A fault here equals a fault in the engine (study §14). Parses everything in section 8 |
| Renderers | None: hostile content, sandboxed | Everything they send is input to validate |
| GPU and network processes | Chromium's | Outside the renderer sandbox in the spike; recorded, not required |
| `rbw`, `rbw-agent` | Hold the keys | Talk only to Bitwarden's servers |
| `berilo-pinentry` | Holds the master password while typed | Started by `rbw-agent`, not by Berilo |

Terms used below:

- **Native gesture**: a pointer button or key press from the Wayland seat handled by one of Berilo's own
  controls or shortcuts. Nothing a page does can produce one.
- **Real input to a view**: a button or key press from the seat that Berilo forwarded to that view, timed
  by Berilo. Not what the page reports as user activation.
- **Committed URL**: the URL the browser process holds for a frame after navigation commits
  (`OnAddressChange` for the top frame, the browser-side `CefFrame::GetURL()` for any frame). Never a
  URL carried inside a message, a title or a status text.
- **Site**: registrable domain by the public suffix list, on ASCII (A-label) lower-case hosts.

## 3. Threats

| Id | Threat | Can | Controls | What remains |
|---|---|---|---|---|
| T1 | Malicious page | Run script, open frames and windows, ask for permissions, imitate UI, send any bridge message, try engine bugs | Sandbox on and probed (4.1); timely engine (4.3); every site handler denies by default (5); address bar from the committed URL (5.2); bridge messages are hints, never authority, and nothing secret returns (6.1); fill only after a native gesture into a frame matched by committed URL (7.5) | An engine bug newer than the installed CEF; phishing the person accepts after two warnings; a compromised site stealing its own password at fill |
| T2 | Tampered or malicious package | Read and change the sites it runs on and send that anywhere those pages can reach | Explicit hosts, permission sheet, no update without a click, file hashes pinned at install, no remote install trigger, never on Bitwarden's sites (6.2) | A package the person approved betrays those hosts |
| T3 | Hostile list or import file | Malformed or huge input to parsers in the unsandboxed process; rules that inject script or style; rules that unblock | Size, line, count and time caps; typed parsing; only bundled scriptlets, no `trusted-` ones; style injection limited; phishing engine apart from the blocker (5.7, 8) | A list that blocks too much, or stops blocking, until the next update |
| T4 | Another process of the same user | Read and write Berilo's files, `rbw`'s config and socket, start programs, set the environment of a later launch | No debugging port or pipe (4.2); no secret in arguments, environment, files or logs; pinentry only when Berilo asked (7.3); config checked before unlock (7.2); vault locked when not in use (7.4) | **Not defended in full.** While the vault is unlocked it can ask the agent for any item (audit F6). It can replace a file Berilo trusts between check and use. With `ptrace_scope` 0 it can read memory |
| T5 | Stolen disk | Read everything at rest | Nothing decrypted from the vault is ever written; `rbw`'s cache holds only ciphertext and tokens; `own.json` (7.8) holds the vault keys sealed under the own password; state files 0600; no crash dumps, no core files; logs carry no URL beyond the origin (8.3) | Site sessions, history and the icon cache (`iconos.bin`, up to 512 visited hosts; neither is written with history off) and the zoom's memory of sites (6.5) of both profiles are readable unless the disk is encrypted. The encrypted vault can be attacked offline at the cost of the account's KDF, and `own.json` at the cost of the own password, with no limit on tries |
| T6 | Compromised Bitwarden server | Serve any ciphertext, keys and KDF parameters; see sync times and the address | MAC required and KDF floor in the suite's `rbw` build (D1); optional first-fill confirmation, off by default (D2); fill never without a click; the only fetch named by vault data is a site icon (7.9) | Items the server invents (audit F4) and swapped fields (F5) reach the panel; a person who chooses such an item on the wrong host loses that password |
| T7 | CEF or `rbw` API change | Change a default, a handler's meaning or an output format under Berilo | Exact version gates for both (4.1, 7.1); unknown permission type, message, switch result or output shape fails closed; the security tests run in every battery (10) | A behaviour change no test observes |
| T8 | Page abusing the messages of Berilo's world | A page that took its renderer over can say anything the world's scripts can, as often as it likes | Closed set, caps, gestures as 6.1 (6.7) | It can trigger its own function, on its own tab |
| T9 | Vendored cookie rules or engine gone bad | A pinned version can look at and click what the pages that run it show | Pinned commit checked by hash, diff read at update, isolated world, every click judged by house code (6.8) | It clicks or reads what those pages show, and could send it only through the page |
| T10 | Page abusing the messages of the extra functions (BER-32) | Send any of them at any time, with any value | Closed set, size caps, gestures as 6.1; what floats is refused without the person (6.13) | It can trigger its own function |
| T11 | Model or engine file of the translation tampered with, or bad from its source | Answer any text for a page's words; run script in the translator view | Engine pinned in the repository by SHA-256, models checked at download and at each load (6.14); a view with no network, bridge or package (6.15) | Wrong translations |

## 4. Engine

### 4.1 Start gate

Order at start; any failure shows the native error window of the spec's flow 1 and starts nothing else.

1. `setrlimit(RLIMIT_CORE, 0)`, before any thread; children inherit it.
2. Remove `SSLKEYLOGFILE`, `CHROME_DEVEL_SANDBOX`, `CHROME_LOG_FILE`, `LD_PRELOAD` and `LD_LIBRARY_PATH`
   from the process environment.
3. CEF `api_hash` against the crate (spec).
4. Sandbox precondition: `/proc/sys/kernel/unprivileged_userns_clone` reads 1 or does not exist, or
   `/usr/lib/cef/chrome-sandbox` is owned by root with mode 4755.
5. `CefSettings`: `no_sandbox = false`, `command_line_args_disabled = true`, `remote_debugging_port = 0`,
   `log_severity = LOGSEVERITY_DISABLE`. The browser process passes CEF
   only `argv[0]`; Berilo's own arguments never reach Chromium.
6. Sandbox probe, before the first load of anything but `about:blank`: Berilo creates one hidden view on
   `about:blank` and walks its own process tree in `/proc`. A renderer is a descendant whose `exe` is
   Berilo's helper binary and that has the exact argument `--type=renderer`. Each one must show
   `Seccomp: 2` and `NoNewPrivs: 1` in `status`, and `ns/pid` and `ns/net` links different from
   Berilo's; an unreadable link is a failure. Zero renderers within 10 s is a failure. The same check
   runs off the UI thread after each new view; a failure closes every view and shows the error window.
7. The `Seccomp` value of the GPU and network processes is logged once, not required: on Linux Chromium
   runs both outside the renderer sandbox.

### 4.2 Switches

Set in `OnBeforeCommandLineProcessing` for the browser process. Every name below exists as a string in
`libcef.so` 158.0.7 (checked 2026-12-20).

| Pass | Why |
|---|---|
| `disable-background-networking` | No background fetches |
| `disable-component-update` | No component updater at all |
| `disable-sync`, `disable-default-apps`, `no-first-run` | No account, no bundled apps, no first-run fetch |
| `disable-domain-reliability`, `metrics-recording-only`, `disable-field-trial-config` | No reliability or metrics upload, no field trial config |
| `disable-breakpad` | No crash reporter |
| `no-pings` | No hyperlink auditing |
| `enable-features=AutoplayDisableSettings` | Makes `media.block_autoplay` work, so autoplay follows the setting without a restart |
| `disable-features=OptimizationHints,MediaRouter,DialMediaRouteProvider,Translate,SegmentationPlatform,HistoryEmbeddings,Prerender2,PushMessaging` | Services that fetch or load without the person asking |
| `disable-features=…,NetworkTimeServiceQuerying,PreconnectToSearch,LoadingPredictorPrefetch,LoadingPredictorUseOptimizationGuide,AimEnabled,AimServerEligibilityEnabled,AimServerRequestOnStartupEnabled,TranslateRankerQuery,TranslateRankerEnforcement` (same switch) | Found by `idle_makes_no_network_request` on CEF 158: `clients2.google.com/time`, `www.google.com/async/folae` (AI Mode eligibility) and the translate ranker model on `www.gstatic.com`, all from an idle `about:blank` |

No proxy switch: the `proxy` preference is `direct` by default, written to the global manager, to the
global request context (the fetches of no page: filter lists, site icons, search suggestions,
the image zoom's pictures) and to each
profile before its first load, and then ignores the environment's proxy variables; they are read only when
the person picks the system's proxy (11, P4; `proxy_follows_the_policy`, `fetches_follow_the_proxy`).

Preferences set on each profile's request context. Every name exists as a string in the same library; a
name this CEF refuses is a start failure (`prefs_all_accepted`). Measured on CEF 158: a few live in the
global (local state) manager, not the profile's, and are set there; `enable_a_ping` is fixed and passes
only because it already reads false; `background_mode.enabled` is not registered at all (CEF has no
background mode) and is the one name allowed to be absent.

| Value | Preferences |
|---|---|
| false | `safebrowsing.enabled`, `safebrowsing.enhanced` (Safe Browsing is compiled in and would query Google; Berilo's lists replace it), `credentials_enable_service`, `profile.password_manager_leak_detection`, `autofill.profile_enabled`, `autofill.credit_card_enabled`, `payments.can_make_payment_enabled`, `search.suggest_enabled`, `alternate_error_pages.enabled`, `translate.enabled`, `spellcheck.use_spelling_service`, `url_keyed_anonymized_data_collection.enabled`, `signin.allowed`, `enable_a_ping`, `background_mode.enabled`, `privacy_sandbox.m1.topics_enabled`, `privacy_sandbox.m1.fledge_enabled`, `privacy_sandbox.m1.ad_measurement_enabled` |
| set by the person | `dns_over_https.mode` and `.templates`, from the settings: `secure` with Cloudflare (default), Quad9, Mullvad or the person's own `https:` template, or `off` for the system resolver (11, P1). `secure` has no fallback, so a name only the local network knows fails until the person chooses `off`; `automatic` was measured to send the first loads through the system resolver |
| 2 | `net.network_prediction_options`: no preconnect, no prefetch. Turned on (11, P6), speculation rules of a page prefetch; `Prerender2` and `LoadingPredictorPrefetch` stay disabled, so no page runs before it is opened |
| `default_public_interface_only` | `webrtc.ip_handling_policy`; "all" also writes `webrtc.local_ips_allowed_urls`, without which Chromium gives `.local` names |
| blocked | Third-party cookies, since BER-11 (11, P7) |

The person may raise or lower, from the settings only: `net.network_prediction_options`, `webrtc.ip_handling_policy`, the
cookie, autoplay, font size and proxy preferences (section 11). `Engine::set_policy` is the
one path that writes them; a value refused at start stops the start, and one refused later leaves the
old policy. "Never" autoplay is also a script of Berilo's that the renderer runs in each document before
the page's own (`engine/src/cef/autoplay.rs`). A renderer kept without a document while the setting changes
applies the old value to its next document, until the message for that document arrives. The script is a
preference of the person's, not a barrier against a hostile page. The rest of the table is fixed. `prefs_all_accepted` runs over every value.

Never passed, by Berilo or through its arguments or environment; `no_forbidden_switches` reads every
child's command line: `no-sandbox`, `disable-gpu-sandbox`, `disable-seccomp-filter-sandbox`,
`disable-setuid-sandbox`, `disable-namespace-sandbox`, `no-zygote`, `single-process`, `in-process-gpu`,
`disable-site-isolation-trials`, `renderer-process-limit`, `disable-web-security`,
`allow-running-insecure-content`, `ignore-certificate-errors`, `ignore-certificate-errors-spki-list`,
`allow-file-access-from-files`, `unsafely-treat-insecure-origin-as-secure`,
`use-fake-ui-for-media-stream`, `use-fake-device-for-media-stream`, `remote-debugging-port`,
`remote-debugging-pipe`, `remote-allow-origins`, `enable-automation`, `load-extension`,
`disable-popup-blocking`, `enable-logging`, `log-file`, `js-flags`, `host-resolver-rules`,
`proxy-server`, `user-data-dir`, `test-type`, `disable-ipc-flooding-protection`,
`explicitly-allowed-ports`, `auto-open-devtools-for-tabs`. Chromium itself gives its helpers
`--user-data-dir` set to CEF's root; that exact word is not counted. The test harness may pass
`host-resolver-rules`, `ignore-certificate-errors-spki-list` and the two `use-fake-` switches from the
test binary only; the builder of production switches has no path that adds them.

Proof that nothing phones home (`idle_makes_no_network_request`): the harness maps every name to a local
listener (`host-resolver-rules`), starts a blank profile and waits 60 s on `about:blank`; the listener
must have seen no connection. With DevTools (8.1), it would wait 30 s more with one open.

Cost, stated: with the component updater off, Chromium's revocation set and root store move only with
the CEF package. That is the price of the anti-goal "no background services" and makes 4.3 matter.

### 4.3 Updates

- Mismatch window as the spec. Besides it: Berilo reads the build date of the installed `cef` package
  (`/var/lib/pacman/local/cef-*/desc`, `%BUILDDATE%`). Older than 42 days: a standing notice in settings
  and on the shield, `"Motor sin actualizar desde hace N semanas"`. Not a block.
- The CEF bump unit also refreshes the `rbw` lockfile (D1) and reads RustSec for both.

### 4.4 Engine calls from Berilo

- `Engine::cdp` takes a closed enum, not a method string. v1 set: `Emulation.setEmulatedMedia`,
  `Emulation.setAutoDarkModeOverride`, `Page.printToPDF`; BER-11 adds `Storage.clearDataForOrigin`, only
  for an origin of Berilo's own list, sent to a hidden blank view. Adding one is a change to a sensitive file.
  It has no `Runtime.*` and no `Target.*`.
- The isolated world (6.7) has a second closed list, built in `berilo-world` and sent only by
  `engine/src/cef/world.rs`, each call within the bounds of 6.7: `Page.enable`, `Runtime.addBinding`,
  `Page.addScriptToEvaluateOnNewDocument`, `Page.removeScriptToEvaluateOnNewDocument`,
  `Target.setAutoAttach`, `Runtime.runIfWaitingForDebugger`, `Runtime.evaluate`, and for the full-page
  capture alone (6.11) `Page.getLayoutMetrics` and `Page.captureScreenshot`.
- Never in production: `Runtime.enable`, `Runtime.evaluate` meant for a page's main world, any other
  `Runtime.*` or `Target.*`, `WebAuthn.*`, `Browser.*`, `Security.*`, `Network.*`, `Page.setBypassCSP`.
- The main process never decodes an image, font or media file that a page supplied. Favicons and "copy
  image" come from `CefBrowserHost::DownloadImage` as bitmaps (favicons capped at 256×256) and are
  re-encoded by Berilo.
- A vault site icon (7.9) is a network image too: the main process does not decode it. Its bytes go as a
  `data:` URL to `DownloadImage` on a hidden `about:blank` view of the global context, which belongs to
  no profile, so no page shares its renderer. The view is created at the first icon, probed by the
  sandbox probe (4.1) and closed on exit or a probe failure.
- `DmabufFrame` from the GPU process: at most 4 planes, size 1 to 16384 per side, format one of `AR24`,
  `XR24`, `AB24`, `XB24`; anything else is dropped.
- The image zoom (6.5) uses two more hidden `about:blank` views, each with a request context of its own,
  so a renderer of its own: the resolver, which runs third-party rules over one address, and the picture
  view, which decodes pictures a page chose. Neither is the icon decoder's. The main process reads only a
  picture's header, for its size. Their process messages: `berilo-confined-load` (which script) and
  `berilo-confined-loaded` (whether it was read, and how long it took); `berilo-resolver-ask` (number,
  address) and `berilo-resolver-answer` (number, at most 16 addresses of 4096 B each);
  `berilo-sample-look` (number, the picture's bytes) and `berilo-sample-seen` (number, width, height, and
  32 × 32 greys as characters U+0100 to U+01FF). Every answer is hostile input: one of another view, or
  for a number not waiting, is dropped.

### 4.5 Profile isolation

- One `CefRequestContext` per profile with its own `cache_path`; the global context loads no page. A
  view's context is fixed at creation. Glance, split, DevTools and popups use the context of the tab
  they come from.
- Nothing but a URL crosses profiles ("open in the other profile"). Permissions, history, downloads,
  blocker switches and package storage are per profile. The vault and its first-fill record are one for
  both. The zoom's two views (6.5) are one per engine, so both profiles' picture addresses and bytes pass
  through them.
- Tests: `profiles_isolated_cookies` extended to local storage, HTTP cache and a permission decision.
- Cookies at rest: Chromium encrypts them with a key from the session's Secret Service when one exists
  (`password-store`), otherwise with a fixed key. Chunk 3 records which case holds on Celestina. Either
  way T5's residual stands without disk encryption.

## 5. What the person sees and the site handlers

### 5.1 Rules for every native prompt

- Drawn by Berilo outside the page plate, anchored to the address bar (5A) or to the page's top edge
  (sheets). A page cannot position, cover or dismiss one.
- Names the site of the top frame's committed URL, in the address bar's form.
- The accepting button is never the default; Enter and Space do not accept. Buttons ignore input for
  500 ms after the prompt appears.
- Unanswered is refused: navigation, tab close or 60 s end it as a denial.
- Any native security prompt, the vault panel and an unlock request first take the page out of
  fullscreen.
- Page-controlled text inside a prompt (dialog message, HTTP realm, notification text) is plain text,
  truncated (1000 characters; realm 100), never markup.

### 5.2 Address bar

Display always derives from the top frame's committed URL; the one exception is a navigation started in
the bar itself, shown with the loading state and no security mark until it commits.

1. Not focused: host only, the site in bold, subdomains normal; no scheme, path, query, port (unless not
   default) or user information. When it does not fit, elide on the left: the bar stays one line, the subdomains go first and the vault key next, then a port that would leave the site under some six letters, and only then the start of the site, never its end (author, 2026-12-26).
2. Focused: full URL without user information.
3. Unicode display of a label only when every character is `a`–`z`, a digit, `-`, one of the letters in
   `"áàâäãéèêëíìîïóòôöõúùûüñç"`, or `"·"` between two `l`. Any other label is shown as punycode with the
   warning chip. Non-Latin scripts are therefore always punycode. This is stricter
   than Chromium's IDN policy, on purpose: the author reads Latin-script hosts.
4. Known sites: the profile's bookmarks and pinned tabs, hosts visited on 3 or more days, and a house
   list (`berilo-core/data/known-sites.txt`, the first 5000 sites of a public ranking, with its date and
   source in the file's head; chunk 5 confirms the list's licence).
5. Skeleton of a site: strip diacritics, then `rn→m`, `vv→w`, `0→o`, `1→l`, `I→l`. A site whose skeleton
   equals a known site's and that is not that site: punycode when it has non-ASCII characters, and in
   every case the chip `"Se parece a <site>"`.
6. `http:` shows the chip `"No seguro"`. A page loaded past a certificate error stays red for the visit.
7. `about:blank` and `about:srcdoc`, `blob:` and `file:` show their kind (for `blob:`, kind and inner
   site). Top-level `data:` and `javascript:` do not load.
8. Input: a bare host loads as `https://`; if that fails and `http://` answers, a native interstitial
   asks before loading it for the visit. Since BER-11 every top-level `http:` navigation asks, links
   and redirects included, except to a local host (D3); "never" refuses all but loopback (11, P2). User
   information typed in a URL is dropped. Typed text leaves the machine only on Enter, unless the
   person turns remote suggestions on (11, P3).

Tests add to the plan's: `site_never_elided`, `userinfo_never_shown`, `non_latin_label_is_punycode`,
`diacritic_lookalike_of_known_site_warns`, `ascii_lookalike_warns`, `bare_host_upgrades_to_https`.

### 5.3 Permissions

Decisions are keyed by the top frame's site and stored only in `permisos.toml`. After every answer
Berilo sets Chromium's own content setting back to "ask" (`CefRequestContext::SetContentSetting`), and at
start it resets any content setting Berilo's file does not hold (`once_grant_does_not_persist`).

| Kind | Policy |
|---|---|
| Camera, microphone | Ask; once or always; both hooks answer from the same decision; live indicator |
| Notifications | Ask; once or always |
| Screen share through CEF's hook (`0xc`) | Always denied; section 6.4 is the only path |
| Clipboard read asked by a page | Chromium's own always denied. Berilo's (6.3): denied, or asked if the person says so (R4) |
| Geolocation | Denied without asking: Chromium's provider would send nearby networks to Google |
| MIDI, USB, HID, serial, Bluetooth, NFC, sensors, idle detection, window management, local fonts, keyboard lock, storage access, protected media, payment handler, protocol handler registration, file system write access | Denied without asking |
| Fullscreen, pointer lock | Only with real input to the view within 5 s; native notice for 3 s naming the site and `"Esc para salir"`; Esc always leaves |
| Any type not named here | Denied, and logged by number: a new CEF type fails closed |

After three refusals of one kind on one site in a visit, that kind is refused silently for the visit; the
person can set one, or never.

A page's full screen (BER-15) is entered only for the view in front, with real input within those 5 s and
nothing of Berilo over the page; otherwise it is exited at once. It ends on Escape (taken before the page),
a tab switch or close, a top-frame navigation to another site, any sheet, dialog, panel, settings page,
vault prompt or glance, a crash, or the compositor taking the window out of full screen. The notice names the
committed URL's host (for `blob:`, the origin behind it), subdomains cut and the domain whole, never text of
the page; a page with no host to name is refused full screen.

Since BER-11 the person sets a default per kind (11, R1–R6). The order is: what this table denies, the
site's stored decision, the default, the silence after refusals, the prompt. "Block" answers without a
prompt and is not counted as a refusal of the person. "Always allow" exists only for camera, microphone
and notifications, only on an `https:` or loopback top page, never for a kind this table denies, and
keeps the frame rule and the live indicator (the camera or the microphone on the tab and in the bar, from
`OnMediaAccessChange`). Camera and microphone asked together are blocked when either is. Clipboard read
can be moved from "denied" to "ask". The device kinds, geolocation, file system write and unknown types
stay denied whatever the file says.

The settings page lists the stored decisions by site and takes them back. That holds from the next
request: a camera already on stays on until its page lets it go; a notification grant ends at once.

### 5.4 Certificates

- Any error cancels the load and shows the interstitial. Subresource errors are never offered.
- "Continue" exists only behind `"Detalles"`, only for errors of date, name or authority, and only where
  the person's setting allows it (11, C3): a local host (D3, the default), any host, or none. Revoked,
  pinned-key and weak-signature errors are final everywhere, with a remembered exception too.
- An exception is (host, certificate SHA-256), in memory, for that tab, until it leaves the host or
  closes. Written only when the person chose to remember them (11, C4), as the same pair and its date:
  another certificate on that host asks again. One accepted that way marks its tab as any other. The
  entries the settings no longer allow are deleted, and with none left the file is.
- Chromium keeps its own record of passed errors. Berilo clears it when a profile opens, when a tab
  leaves the host or closes, and when either setting changes.
- While an exception is active the vault does not fill, and the bar stays red.
- Tests: plan's `cert_error_blocks`; `hsts_no_bypass` becomes `public_host_never_bypassable`; add
  `exception_dies_with_tab`, `vault_refuses_on_cert_exception`,
  `a_revoked_certificate_fails_in_every_mode`.

### 5.5 Windows, redirects, dialogs, authentication

- `OnBeforePopup`: only with real input to the view within 1 s, one per input; always a tab of the same
  profile and space, never an OS window; requested size and position ignored. Otherwise blocked, with a
  quiet indicator that offers to open it once. The person can block them after input too, or allow them
  without it (11, R6): then at most 20 a minute per tab and 60 per profile, `http:` or `https:` only. A link
  the person opens in a tab (middle or Ctrl click) is not a pop-up.
- Redirect guard and phishing check run on every top-level and frame navigation, redirects included.
- A pop-up a click opens is made by the engine, windowless, and shown as that tab, so the page keeps
  `window.opener` and its `window.close()` closes the tab: sign-ins need both (BER-27). It is made only when
  the settings do not block pop-ups and the address is `http(s):` or blank; Berilo still decides and closes
  the refused. Its first request may leave before that decision. Every other pop-up is cancelled and opened
  by address, without an opener.
- A page's file dialog opens the system's (portal), one at a time; only what the person picks there reaches
  the page. A page's save dialog is answered with nothing: it would skip 5.6.
- JavaScript dialogs: sheet on the tab, naming the site; a background tab queues its dialog and marks
  the tab, it never takes focus; mute after three.
- HTTP authentication: native sheet with site and realm; nothing stored; a request from a cross-site
  subresource is cancelled.
- WebAuthn: the page script makes `navigator.credentials.create` and `get` with `publicKey` reject with
  `NotAllowedError`, and the two availability probes answer false. A bypass only makes the request hang.
- FedCM and digital credentials (`navigator.credentials` with `identity` or `digital`): their features are
  off, so no identity provider or wallet is asked. Their dialogs need a Chrome window and ended the
  browser process (BER-26).

### 5.6 Downloads and external protocols

- Name: from the suggested name keep the last path component; remove control characters and bidi
  overrides, leading dots, trailing dots and spaces; cap 200 bytes; a collision gets `" (1)"`. Create
  with `O_EXCL | O_NOFOLLOW`, write a `.part` file, rename. Never overwrite.
- Class `Executable`: by extension (`.sh .run .bin .AppImage .desktop .py .pl .rb .jar .deb .rpm .apk
  .exe .msi .bat .cmd .ps1 .scr .vbs` and `.pkg.tar.*`) or by content (ELF magic, `#!`). Saved with mode
  0644 at most, a warning row, and no "open" action, only "show in folder".
- Nothing opens by itself. "Open" is a click and goes to the default app for other classes.
- A second download in a tab without new input asks first.
- A fixed download folder is refused when it is hidden, inside Berilo's data, `~/.config`,
  `~/.local/share/applications` or `~/.local/bin`.
- A URL, or any host of its redirect chain, on the malware list stops the download before a byte is
  written.
- External protocols: only from the top frame, only with real input within 1 s, always asked; "remember"
  skips the prompt, not the input rule. The prompt names the scheme and the app that would open. Never
  offered: `file`, `javascript`, `data`, `vbscript`, `ssh`, `sftp`, `smb`, `nfs`, `dav`, `davs`, `afp`,
  `admin`, `trash`, `computer`, `recent`, `network`. The URL is re-serialized, at most 2048 bytes, and
  passed as one argument.
- Notifications to the shell: plain text, title 100 and body 300 characters, the site appended by
  Berilo, at most 10 per minute per site.

### 5.7 Lists

- Sources are the `https:` URLs compiled in and, since BER-11, those the person adds, with the same
  caps, the same scriptlet and style limits and no redirect away from `https:`. A list the person adds
  and the person's own rules feed the blocker only, never the phishing engine. Fetched with CEF's
  network stack in a context without cookies, as often as the person chose (every 6 hours, day or
  week) or when they ask. Integrity is TLS only; no list is signed. A list older than 14 days is
  marked in the shield panel.
- Caps: 16 MiB per list, 64 MiB in all, 8 KiB per line (longer lines dropped), 500 000 rules per list,
  30 s of parsing; over a cap, the list is refused and the previous good one stays. Parsed off the UI
  thread, swapped atomically.
- Two engines. Blocker: failure lets the request through. Phishing and malware: built only from
  host-anchored block rules of its own lists; no exception rule and no `badfilter` from any list can
  touch it. Its interstitial lets the person continue behind `"Detalles"`, because lists are wrong at
  times. With C1 on "block" it does not, and a pass given before stops counting. With C1 off there is
  no interstitial; a frame of another listed site is still cancelled.
- Scriptlets: only those bundled in Berilo at a pinned version, none of uBlock's `trusted-` set. A rule
  naming another one is dropped. Redirect rules only to bundled neutral resources. `replace` and
  response-header rules are not supported; `csp` and `removeparam` are.
- Injected style: plain cosmetic selectors become `display: none !important`. A `:style()` rule is
  dropped when its declarations contain `url(`, `image-set(`, `@import`, `expression` or a backslash.
  Selectors over 1024 bytes are dropped.
- Shortener rules and the timer speed-up are house code, reviewed in the repository, never fetched. A
  destination they extract must be `http:` or `https:` and passes the phishing check.

### 5.8 What a page shows and hands over (BER-15)

- Hovered link and tooltip are page text, cut in the engine to 2048 and 1024 characters and never logged.
  The capsule shows the address through `url_display` (5.2), so look-alikes and `http:` are marked;
  `javascript:` and `data:` are named, not shown. A tooltip loses control and bidi override characters.
  Both are drawn inside the page area only.
- Drag inside a page: the engine takes a drag only while the person holds the left button on that view.
  What re-enters the same view is a copy without file names or file contents. It ends once: drop, Escape,
  leaving the view, tab change, navigation, close, crash, a sheet.
- Files dropped from another application: only `file://` URIs of the drop the person made, at most 256,
  copy only. While the pointer hovers, the page gets a stand-in path that does not exist. A drop is
  refused over Berilo's own pages, sheets and a glance, and counts as real input. A drop the page does not
  take never opens the file: navigation and new-tab requests to `file:` are refused until a navigation the
  person makes through Berilo. A drop reaches only the document the files were over.
- Selected text is page data, at most 1024 characters, never logged; it goes to the search engine only on
  the person's gesture (P3).
- A glance's view follows the rules of a tab's: camera, microphone, pointer lock and screen share are
  denied to it, every other request takes the same guard path, and closing it denies what waits.
- A dimmed page is dimmed by a layer Berilo paints; no page script or style takes part.

## 6. Page bridge, packages, clipboard, screen share

### 6.1 Bridge

Transport and worlds (amends chunk 12 and the probes' proposal of CDP bindings):

- Berilo's code in the renderer (`CefRenderProcessHandler::OnContextCreated`) runs the page script in
  every frame before any script of the page, and hands it one native function as an argument of its
  closure. There is no global name. Messages go as CEF process messages; in the browser process the
  sender is the `CefFrame` CEF attributes the message to, and its committed URL.
- The script runs in the page's main world. No rule here depends on a page being unable to read, change
  or imitate it. It stays there: isolated worlds were proven in CEF 158 later (BER-31), and only the
  functions of 6.7 use one.
- Every message is a hint from an attacker. None grants anything. Authority comes from native gestures,
  real input to the view and committed URLs.

Page to Berilo, closed set. Anything else, or a malformed one, is dropped and counted; over 100 messages
a second from a frame, that frame is ignored until it navigates.

| Message | Carries | Effect | Reply |
|---|---|---|---|
| `form` | kind (login, signup, change), field count | Lights the key in the bar | None, ever |
| `field` | kind (login, user, code), whether that is sure, x, y, w, h as fractions of the viewport | May open Berilo's own list under the field (7.5) | None, ever |
| `field-gone` | nothing | Closes that frame's list | None, ever |
| `viewer` | `ask`, `open` or `closed` | The house image viewer. Taken only with `image_zoom` on and from the view in front (`closed` also from behind); `open` only from the main frame or one whose site equals the top's. The package repeats `open` every 500 ms and Berilo forgets a viewer after 2 s without it. `open` lets Berilo take a real `+` or `−` with no Ctrl, Alt or Logo while the page or glance has the keys, or Ctrl and the wheel over it, to change `image_zoom_percent`; a navigation, a tab switch or `closed` ends it. `ask` is also answered with the zoom's switches (6.5) | To that frame: `viewer-size` (percent, 20 to 90) and, on `ask`, `zoom-settings` |
| `zoom-find` | JSON: token, shown address, its width and height, `link` (an address or empty), `named` ≤ 8 and `page` ≤ 4 addresses | Starts a search for a sharper picture, under 6.5 | `zoom-found` |
| `viewer-source` | JSON: `url` (at most 4096 B; only the scheme when it is not `http(s)`), `media` (`image`, `gif`, `video`) | What the open viewer shows, for its keys and buttons (6.5). Taken as `open` is, from a visible view; kept only for the viewer that frame already has open | None |
| `viewer-act` | `copy` or `save` | A press on a pinned viewer's button (6.5). Taken as above and only within 1 s of real input to that view, for the live viewer of that frame | `viewer-done` |
| `zoom-used` | JSON: token, kind of source | Taken once, for the view's last search and from its frame; goes to the site's memory | None |
| `dirty` | bool | Tab not slept on inactivity (at most 24 h) | None |
| `scroll` | one number | Restored on wake | None |
| `theme` | one bool, main frame only | Whether auto dark runs on that page; the person's switch wins | None |
| `copy` | text ≤ 8 MiB, HTML ≤ 8 MiB, PNG ≤ 32 MiB | Section 6.3 | None |
| `display-media`, `display-stop` | wants audio (ignored) | Section 6.4 | Frames or a rejection, after native checks |
| `clipboard-read` | whether it takes a picture | Section 6.3 | The selection or a refusal, after native checks |
| `signup` | user ≤ 4096 B (may be empty) and password, 1 to 4096 B | Handed to Berilo's window as a possible new account of that frame's origin. Taken only within 2 s of real input to that document's view, from `https:` or loopback, from the top frame or one whose site (scheme included) equals the top's, not on a certificate exception, and once a second per frame | None, ever |
| `signup-gone` | nothing | That frame's last taken `signup` has lost its form. Told once; the page script says it when the password field leaves or is hidden, and on leaving the document. A new document in the frame, or in the top one, counts the same | None, ever |
| `video` | `ask`; or `rate`, `normal`, `back` or `forward`, one number (a speed from 0.25 to 4.0 in steps of 0.25; 1 for `normal`; 2, 5, 10, 15 or 30 seconds) and x, y, w, h as fractions of the viewport | The house video keys. A cue draws Berilo's capsule over that rectangle, clamped to the page, for 800 ms: only with `video_keys` on, within 1 s of real input to that view, and from the view in front. No setting changes by it | To `ask`, that frame: `video-settings` |
| `gallery-list` | JSON text ≤ 2.5 MB: rows of address, width, height | The top frame's images, asked by the page menu (6.6). Taken from the main frame alone, and only by a card that is waiting for one | None |
| `float-state` | paused and muted (bools), time and length in whole seconds, each at most 359 999 | What the floating video does, for Berilo's controls over it (6.13). Taken from the top frame of the tab that floats alone | None |
| `pkg-storage` | package id, op, key ≤ 256 B, value ≤ 64 KiB | Section 6.2 | That package's own stored value for that site |

Berilo to page: `config` (packages and their settings), `fill`, `fill-code` and
`fill-user` (the user name alone) (7.5, 7.6), `paste` and `clipboard-answer` (6.3), screen frames (6.4),
`viewer-size`, `viewer-words`, `viewer-do` (`pin`, `close`, `off`: the person paused the zoom, said to the viewer that is up and after the settings to one that asks), `viewer-done` (`copied`, `saved`, `failed`,
`blob`), `zoom-settings` and `zoom-found` (6.5), `video-settings`, `gallery-find` (6.6) and `float-do` (6.13:
`watch`, `play`, `mute` or `skip` with whole seconds), these two to the main frame. Nothing else. No reply or timing depends on whether the vault is unlocked or holds an item
for the site: the key lights on `form` alone.

Tests: plan's `bridge_never_returns_secrets`, `unknown_bridge_message_dropped`; add
`bridge_sender_is_cef_frame` (a frame claiming another origin in its payload is ignored),
`bridge_flood_ignored`, `a_signup_without_input_is_dropped`, `a_signup_of_a_foreign_frame_is_dropped`,
`a_signup_over_http_is_dropped`, `an_oversized_signup_is_dropped`, `a_signup_gets_no_reply` and, in the
CEF harness, `a_scripted_submit_reports_nothing`.

New account (`signup`):

- The password crosses from the renderer to Berilo before the person says yes to anything, whenever they
  send a form that looks like a sign-up, also with the offer off, no vault set up or a site never asked
  about: the page must not be able to tell those apart. Berilo's window then drops it without a copy. The
  page already had it: it was typed into its own field.
- The script posts only for a trusted click on the button that sends, a trusted Enter in a field, or a
  submit within 1 s of the person acting in that form. Where no submit button sends the fields, any named
  button after them counts, also one that shows the password or cancels: the last report replaces the
  others, and Berilo offers nothing until the form goes. This keeps an honest page's own `requestSubmit` or
  `click()` quiet. It is no defence: the script runs in the page's world, so a hostile page can post any
  pair, or keep a real one from being posted, whenever the native conditions above hold.
- All a hostile page gains is to offer a pair for its own origin: the origin is the committed URL's, never
  the page's word. It learns nothing: taken, dropped, vault locked or setting off look the same to it.
- In Berilo's code both texts are held in a buffer wiped on drop, whose `Debug` prints no text, and go to
  no log. Not wiped: the page's own strings, V8's and Chromium's message buffers and CEF's strings on both
  sides, as with a fill (7.7).

A page cannot write a setting through `viewer`: only the key does. Forging it costs the page its own `+`
and `−` and tells it the size, which it can measure on a picture anyway. A frame of another site cannot
take those keys from the page around it.

Video keys (house package `video`). The page script hands each trusted key without Ctrl, Alt or Logo to the
package from a listener older than the page's, and the package takes it (the page never hears it) only when
nothing types and the frame holds a video. A focused custom element
with no open shadow root counts as typing, in this package and in the zoom. The zoom's `blob:` video is a
mirror, so the keys act on the page's own. All of it runs in the page's world: a page can forge the package's
events, its settings and its cues, or read them. It gains no more than it had, which is its own videos, and
learns the five keys and the two skips the person chose. A forged cue shows only Berilo's own words with a
number from the closed set, and only just after the person acted in that page. With `video_keys` off the
package is not run, and a script already in a page is told so and gets no capsule. A video inside a frame of
another origin has no place Berilo can trust or know: the capsule goes to the top of the page. Tests:
`rate_steps_and_limits`, `a_video_message_changes_no_setting` and, in the CEF harness,
`typing_keeps_its_letters`, `no_video_keeps_the_key`.

### 6.2 Packages

- What a script package is: code that runs as the page on the sites it lists. It can read and change
  those pages, what is typed in them, and send it wherever those pages can connect. The permission sheet
  says exactly that, per host. The plan's "network only to hosts in the manifest" cannot be enforced and
  is dropped.
- Manifest (bounded at 64 KiB, unknown keys refused): id, name, version, author, `sites`,
  `permissions`, `scripts`, `styles`, `run-at`. `permissions` has one value in v1, `storage` (the
  bridge storage below); an unknown value refuses the package. `sites` are `https://host/*` or
  `https://*.site/*`; `http:` only for `localhost`.
  A package from a file, a link or a development folder lists at most 50 hosts and no pattern for all
  sites (D6). House packages under `/usr/share/berilo/paquetes/` may run on all sites.
- No package runs on `bitwarden.com`, `bitwarden.eu`, the person's own vault server or their subdomains, in DevTools views or on
  `file:` pages.
- Styles-only packages are a lower class on the sheet (`"cambia el aspecto"`); their CSS is refused when
  it contains `url(`, `image-set(` or `@import`.
- Install: from a file the person picks or an `https:` link the person pastes in settings. A page cannot
  open the install sheet: no scheme, no MIME type, no bridge message does. Archive: at most 16 MiB
  packed and unpacked, 256 entries, regular files only, no absolute path, no `..`, no link.
- At install Berilo records the SHA-256 of each file in the profile's state, outside the package
  folder. A file that no longer matches at load disables the package with a notice.
- No automatic update. A new version is installed by the person; new hosts, a new permission, or
  scripts added to a styles-only package, show the difference and wait
  (`package_update_waits_for_new_permission`).
- Storage through the bridge is per package and per site, 1 MiB each. A page on one site cannot read
  what the package stored on another.
- Development mode: off by default, per profile; a mark stays in the address bar while a development
  package is active; hashes are not pinned.
- Tests add: `user_package_rejects_all_sites`, `archive_rejects_escape_and_links`,
  `tampered_package_file_disables_it`, `package_storage_partitioned_by_site`,
  `package_never_runs_on_vault_site`.

### 6.3 Clipboard

- Copy: the page script captures what is copied (the `copy` and `cut` events' data, or the selection as
  text and HTML when the page set none; the items of `navigator.clipboard.write` and `writeText`) and
  sends it in `copy`. Berilo publishes it to the system selection only when there was real input to that
  view within 1 s, with that input's serial. "Copy image" is native and uses `DownloadImage`.
- The page's menu is drawn by Berilo from what CEF reports under the click: link, image, up to 1024
  characters of selection, field state. All of it is page data: only `http:` and `https:` addresses open
  or save, a `javascript:` link is not offered, and picking a row is the native gesture for its copy, cut,
  paste or save. A page cannot open the menu or read which row was picked.
- Chromium's own clipboard read is always denied, so no read grant can stay in the engine. The page
  script answers `navigator.clipboard.read` and `readText` through Berilo (`clipboard-read`): only from
  the top frame or a same-site frame of a visible tab whose top page is `https:` or loopback, and only
  after a stored "always" or the prompt; "once" is one read. The page gets text, or for `read` a picture
  first. Nothing is given while the selection carries a password manager's secret mark (7.5), checked
  before the read and when it arrives.
- Paste: only on a native Ctrl+V, Ctrl+Shift+V, the context menu's paste or a middle click. Berilo reads
  the system offer off the UI thread (2 s, text 8 MiB, image 32 MiB) and sends `paste` to the focused
  frame. First a synthetic `paste` event; text not handled falls back to insertion; an image or HTML not
  handled falls back to loading CEF's internal clipboard and sending a real Ctrl+V.
- Clipboard content never appears in a log, an error or a metric (probe A's lesson).
- Tests: plan's three; add `copy_without_input_is_dropped`, `page_clipboard_read_denied`.

### 6.4 Screen share

- The page script replaces `getDisplayMedia` in the top frame and in same-site frames; in a cross-site
  frame it rejects.
- On `display-media`, in this order, any failure rejects with `NotAllowedError` and calls no portal:
  real input to that view within 5 s; the tab is the visible one; the top frame is `https:`; one request
  pending per tab; the 5A prompt, **every time**, with no "always"; then the ScreenCast portal.
- After two refusals in a visit, further requests are rejected without a prompt.
- Frames: raw, through `CefSharedProcessMessageBuilder` to the renderer of the granted frame only; at
  most 30 a second and 1920×1080; dropped, never queued. No audio in v1.
- Ends on: `display-stop`, any committed navigation of the top frame, tab close or sleep, renderer
  crash, the indicator's stop button, session lock, Berilo's exit. Ending closes the portal session and
  leaves no child process.
- While any share is active the vault menu shows no secret, the one-time code included (fill and copy still work; 7.5).
- Tests: plan's six; add `display_media_always_prompts`, `session_lock_ends_capture`,
  `cross_site_frame_cannot_share`.

### 6.5 Sharper pictures in the image zoom

The house viewer asks Berilo for a larger copy of the picture it shows. Two settings, both on:
`image_zoom_originals` (`"Buscar la imagen original"`) and `image_zoom_linked_page` (`"Mirar la página
enlazada"`, without effect while the first is off). With `image_zoom` or the first one off, no search is
acted on: nothing is resolved or fetched. The page hears a change at its next rest over an image.

**Who may ask.** `zoom-find` and `zoom-used` are hints with no authority.

- Strict JSON of at most 64 KiB: exactly the keys above; addresses `http(s)`, without credentials, at most
  4096 B; sides 1 to 65535. The flood limit of 6.1 applies.
- Taken only with `image_zoom` on, from a visible view (and, in the window, the one in front), from its top
  frame or a frame of the top's site.
- The gesture is the window's own pointer motion over that view within 2 s, not anything the page says. One
  search per motion, and 250 ms between two of a view. A message the bridge refuses uses up no motion. One
  it passes does, also when Berilo then drops it (the switch just turned off, the view no longer in front)
  or answers it empty.
- An answer goes only while the view is in front and that search is still its last one, to the frame that
  asked. A newer search, the viewer's `closed` from that frame, or the view closing or crashing, cancels
  the older one's fetches.
- A source that is not `https:` is answered empty: no resolver, no fetch.

**Videos** (BER-30). A video the page shows clearly smaller than the viewer would opens too, muted and looping
(still with reduced motion), as the page's own element under the page's rules: Berilo fetches and searches
nothing for it. A `blob:` video is mirrored with `captureStream`.

**Pin, copy and save** (BER-30). While a viewer is open (the same condition as `+` and `−`), a real `F`,
`C`, `G` or Esc with no Ctrl, Alt, Logo or Shift is Berilo's and the page never gets it; leaving full screen
and closing a glance keep Esc first. Everything the page says about the viewer is hostile.

- The address is used only if it is `http(s)`, without credentials, on a public host (the rule of the
  fetch below, `http` allowed) and at most 4096 B; never `file:`, `data:`, a private or local address.
  Anything else is refused and the viewer says so.
- Save is the page's own kind of download, with the page's session, under 5.6 whole: name, class, malware
  list, `O_EXCL`, and the question for a second download without new input. The key counts as the press
  for the downloads' rule alone; it gives the page no input. `blob:` is not saved.
- Copy of an image is Chromium's image download **without cookies and past the cache**: a page can name
  another site's address, and a signed-in picture of it must not reach the clipboard, from where a page
  with clipboard read would take it. An image behind a sign-in does not copy. One picture is on its way to
  the clipboard at a time, the menu's or the zoom's: a later request replaces it, and an answer is
  published only within 5 s and with its view still in front. A GIF or a video copies the address; a
  `blob:` video copies the address of its frame, as Berilo holds it.

Residual risks: a page can claim a viewer is open and show Berilo any public address, so the person's
`F`, `C`, `G` or Esc meant for the page does that instead: a file saved or the clipboard written, which
the page could do itself on that key. A button's message can be forged just after real input: one act for one input, which it spends, as a
page's own copy does. The address rule is checked once: a redirect of the download is Chromium's and the malware list's,
and a public name that leads to a private address passes. Tests: `viewer_keys_need_a_viewer`,
`save_goes_through_the_download_rules`, `blob_is_not_saved`, `a_credentialed_address_is_refused`,
`a_button_needs_real_input`, `a_viewer_button_spends_its_input`,
`a_late_picture_answer_is_dropped`, `a_picture_is_taken_only_in_time_and_in_front`.

**The linked page** is read by the page script, not by Berilo: only a same-origin link that names no
image, a GET in `same-origin` mode (no redirect to another origin) without cookies or HTTP credentials
(the author's decision, 2027-01-01), once per link, 5 s, 2 MiB, read as text and never parsed as HTML. It is a
visit the site sees without a click, but not one in the person's session, so a link such as `/logout` does not
act on it; a page behind a sign-in names no picture. A site that acts on a bare GET of a link still does.

**Resolver.** Image Max URL (Apache-2.0, vendored, never edited; its SHA-256 is in the design, no test
checks it) and Berilo's own generic rewrites make addresses from the shown one. The third-party code runs
only in the resolver view, never in a page or the browser process. The view has no network, by two layers:

1. A resource handler on its context and browser cancels every request; it navigates only to
   `about:blank`, opens no window and no external program; dialogs, permissions, downloads and file
   choosers are denied.
2. Its proxy is `http://255.255.255.255:9`, loopback included, which the kernel refuses before any packet.
   It is needed: WebSockets do not pass the resource handler (measured).

WebRTC is taken out of every window of the view before a script runs. Limited as in 4.2 its sockets do stop
at the proxy, but the name of a TURN server or of a candidate was first looked up by the machine's resolver
(measured 2027-01-01), and a name carries data out. Nothing of the context is on disk, and the view gets no
page script, package or bridge. It opens only once the sandbox is proven (4.1). At most 32 questions wait;
one unanswered for 5 s closes the view. A search waits 1 s for it.

**Fetch.** Berilo itself fetches the shown picture and at most 4 candidates that need a comparison (the
link and `srcset` entries need none): a GET in the global context, so no cookies, credentials or cache,
through the person's proxy and DNS choice. `https:` only, at most 5 redirects, and every hop is refused
when it carries credentials or its host is `localhost`, a single label, `.local`, `.lan`, `.internal`,
`.home.arpa`, `.test`, or a literal loopback, private, link-local, carrier-grade NAT, `0/8`, multicast or
`240/4` address, also inside an IPv6 one. The same rule filters every candidate answered. 8 MiB and 5 s a
picture; at most 10 samples at once in all windows.

**Picture view.** Berilo reads the header of each picture. PNG, JPEG, GIF and WebP of at most 16 Mpx
(16 × 1024 × 1024) go, one at a time, to the picture view, confined as the resolver is, which runs only
Berilo's own script; AVIF, HEIC and larger ones are never decoded. It answers size and greys; Berilo takes
them only when the size is the header's (or it turned), and computes the difference itself. A decode over
3 s closes the view, as do 20 s with nothing to do. Measured peak of its renderer on the largest picture
taken: 333 MB for one decode; the author accepted the cap and that peak on 2027-01-01. The whole search is
answered within 6 s, or 3 s when a link or `srcset` entry is among the candidates. The winning picture is
then loaded by the page itself, as any image of it, under the page's rules.

**Memory per site.** `perfiles/<p>/ampliador.toml` (0600): domain of the frame's address as Berilo holds
it, the kind of source that gave its picture and when, at most 512 sites. The kind is the page's word and
only changes the order of candidates. A browsing trace: not written with history off, cleared and pruned
with the history; `"clear at exit"` removes cookies and cache only, so it stays. A glance writes nothing.

**Residual risks.**

- A public name that resolves to a private address is fetched: no DNS check. It is a GET without cookies,
  over `https:` with a valid certificate, and the page learns only whether the address was answered.
- A hostile page can learn whether two public pictures, fetched without cookies, look alike.
- The servers of the shown picture and of the guesses see requests from this machine that the page alone
  would not have made.
- Berilo's fetch is not passed through the blocker or the phishing and malware lists.
- A picture that takes the decoder over can lie about later ones until the view closes; steady searches
  keep it open. Worst case a wrong picture in the zoom: it has no network and no vault icons.
- That removal is the renderer's. A decoder exploit that runs native code in the picture view could still ask
  the browser process to look a name up, and so send out a few bytes at a time of the pictures it sees.
- The resolver view stays open for the engine's life. It has no network, but rules gone hostile could put
  what they saw, of either profile, into an address they answer, and Berilo fetches it.
- A candidate that could not be looked at passes on the shape and the file name alone; the page checks
  its size as it loads.
- The page's events between the viewer and Berilo's script can be forged: a page can ask for a search
  (under the gesture rules above), or tell its own viewer the switches are on and have it read a linked
  page. It gains nothing it could not do itself; neither switch limits what a site can do.

Tests: `a_search_without_pointer_input_is_dropped`, `a_search_of_a_foreign_frame_is_dropped`,
`a_search_from_behind_is_dropped`, `an_oversized_search_is_dropped`, `one_search_a_resting_pointer`,
`a_picture_is_fetched_from_public_hosts_only`, `with_originals_off_a_search_asks_and_fetches_nothing`,
`nothing_is_noted_with_history_off`, `it_is_cleared_with_the_history`; in the CEF harness
`resolver_runs_rules_with_no_network`, `samples_are_decoded_with_no_network`,
`a_logo_never_replaces_the_thumbnail`.

### 6.6 Gallery download

The page menu asks the top frame for its images. The collector (`paquetes/galeria/recoger.js`, part of
the bridge script, started by `gallery-find` alone, no event of the page) scrolls so that deferred images
load and answers with addresses and sizes. Its answer is the page's word. The rules are `berilo-gallery`'s:

- Addresses: `http(s)`, no credentials, at most 500 and 4096 B each, and a public host or the page's own
  on the page's own port.
- The list is read only by a card that is still searching, and of it at most 2000 rows.
- Thumbnails, of the tiles in and about the grid's view alone: `DownloadImage` at 256 px by the page's renderer, without cookies. Berilo decodes none.
- Nothing is downloaded without the press on "Descargar". That one press covers every chosen image: the
  second-download question (5.6) is not asked again for them.
- Each download takes 5.6's name, class, malware list and `O_EXCL` rules, into `<downloads>/<site>`
  (ASCII registrable domain; a link or a file under that name is refused). Only an answer typed JPEG,
  PNG, GIF, WebP, AVIF or BMP is kept, with an extension of its type, which survives the cut of a long
  name. SVG is not: opened, it runs script.
- Four at a time; an address with neither download nor refusal for 60 s counts as failed.
- A stopped gallery's addresses not yet answered are still its own after another press: their answer is
  dropped for those 60 s. A file being reserved when the gallery stops is removed, with no download row.
- "Reintentar" is another press, over the failed addresses alone, with every rule above again. A stopped
  download is not retried.
- "Cambiar…" takes a folder from the system's dialog, for that gallery alone; no setting changes. 5.6's
  refused folders are refused at the dialog's answer and again where the file is reserved, and a chosen
  folder that is gone fails the image: no other folder takes it.
- A download the malware list stops before Berilo is asked is reported (`DownloadRefused`), so the gallery
  and the viewer (6.5, `viewer-done failed`) do not wait for a request that never comes.

Residual: a redirect of a chosen address is followed as for any download. One that answers after its 60 s
is an ordinary download of the page, under 5.6's second-download question.

Tests: `only_http_images`, `five_hundred_at_most`, `folder_from_site`, `a_non_image_answer_is_dropped`,
`nothing_downloads_without_the_press`, `a_retry_holds_the_failed_addresses_alone`,
`a_refused_save_tells_the_viewer`, `a_long_name_keeps_the_image_extension`,
`a_stopped_gallery_s_late_answers_are_dropped_after_the_next_press`,
`a_gallery_stopped_while_a_file_is_reserved_leaves_no_row`.

### 6.7 Berilo's isolated world

The scripts of cookie notices, reading mode, and later SponsorBlock and translation run in one isolated world
of Berilo's own in the page's renderer. They share its one binding (world to Berilo) and its one receiver
(Berilo to world). No debugging port or pipe (4.2); DevTools messages go in process.

| Call | Bound |
|---|---|
| `Page.enable` | none |
| `Runtime.addBinding` | one name, `executionContextName` the world's; sent again at each navigation |
| `Page.addScriptToEvaluateOnNewDocument`, `Page.removeScriptToEvaluateOnNewDocument` | `worldName` the world's; source compiled into Berilo. One of them is a line that has the documents there say hello, added after each binding and removed at once |
| `Target.setAutoAttach` | `flatten`, `waitForDebuggerOnStart`, iframes only; only while a script runs in frames |
| `Runtime.runIfWaitingForDebugger` | each attached frame, after its arming and waiting for none of its answers, so a failed arming holds no frame. Sent once the message that told of the frame has returned: inside it the frame does not wait yet, and would then wait for ever (measured) |
| `Runtime.evaluate` | `contextId` a hello carried since the last navigation; the expression is one call of the receiver with a `serde_json` string. Never page text as code |
| `Runtime.evaluate` with `userGesture` | the same call, with one fixed word, to the floating video's script alone (6.13). Only from the person's press on Berilo's button or menu row: no message of a page or of the world leads to it. Only to a document that said hello since the last navigation; otherwise it is refused, never held |

- **`Runtime.enable` is never sent** (the author's decision, 2027-01-01): a page notices it. Without it CEF
  announces no context and puts the binding in no new document, so Berilo sends `addBinding` again after
  each navigation and has every document of that session say hello.
- **Sender.** A message is taken because it came on the binding in that session: CEF puts it only in contexts
  with the world's name, and a page has no way to make one. The session says which view, and whether it is
  its top process. Everything inside a message, the address and "I am the top frame" included, is the
  renderer's word.
- **Messages.** Strict JSON of at most 256 KiB in a closed set: `hello` (document token, top, address of at
  most 4096 B) and `say` (feature, text). `say` counts only from a document that said hello and for a feature
  that is on in that view; each feature reads its text against its own closed set. Over 100 a second from a
  document, it is ignored until it navigates; a new token on the same context number keeps the old one's
  count. At most 256 frames' sessions a view and 256 documents each.
- **None grants anything**, as 6.1. A script's click is no input of the person (5.5).
- **To the world.** Context numbers are integers that start again when a page changes process. So: every
  number is dropped at each navigation of its frame, and all of the session's when it is not known which
  frame it was; a message goes only to a document that said hello since, and waits for that, at most 8 of each
  function and, of the translation, 4 MiB; what waits is dropped with its document. No secret of Berilo's ever
  goes in one; the translation's `put` carries text of the page itself (6.16). The receiver's name is 128 random
  bits of each run.
- **Frames.** A script says where it goes: the top page alone, or also the inner frames whose address it
  names. A cross-site frame gets a script only once it has committed such an address; the others get none.
  Nothing but `http(s)` documents run one.

Residual risks:

- A message sent just as the page changes process can reach another context with the same number, a page's
  main world included. Inferred from the numbering (measured: world 8 and main 7, then main 1 and world 2
  after another site), not reproduced. There it is a call of an unknown name, and it fails.
- The random name is cheap, not a full control: a page can trap the lookup of an unknown global through
  its prototype chain, learn the name then and read that message. Hence no secret in any. A `put` read this way
  tells the next page a translated text of the one before it, perhaps of another site. From the start of a
  navigation to the next hello none is sent, so only one already on its way can be.
- A renderer that was taken over can forge every DevTools event and message of its frames: it gets calls of
  the table above sent to itself, and the function of T8.
- The call that lends a gesture, sent just as the page changes process, can reach another context with the same
  number: the receiver's name is unknown there and nothing floats, but that page has a gesture of the person
  for a few seconds, as after a click on it. Inferred, not reproduced.
- Each cross-site frame waits, while a script runs in frames, for one answer of Berilo before it loads. A page
  could time that; not measured.

Tests: `no_call_outside_the_table`, `only_the_persons_press_lends_a_gesture`, `a_navigation_drops_every_number`,
`a_message_waits_for_the_next_hello`, `a_translation_waits_whole_and_takes_no_room_of_others`,
`an_oversized_message_is_dropped`, `a_reused_number_is_another_document`,
`a_flooding_document_is_ignored_until_it_navigates`, `a_feature_that_is_off_is_not_heard`,
`a_text_is_never_code`, `an_attached_frame_is_always_resumed`; in the CEF harness
`page_sees_neither_world_nor_binding`, `patched_prototypes_do_not_reach_it`,
`a_cross_site_and_nested_frame_are_armed`, `an_attached_frame_never_hangs`, `a_main_world_message_is_dropped`,
`runtime_enable_is_never_noticed`, `a_frame_gets_the_script_by_its_address`,
`a_document_answers_for_as_long_as_it_stays`, `a_page_already_open_gets_the_script`,
`the_real_scripts_share_the_world`, `no_remote_debugging`.

### 6.8 Cookie notices

The script rejects a page's cookie notice: each platform's own reject button first, then the rules and engine
of Consent-O-Matic, vendored at a pinned commit and never edited. On by default, with one switch, and off for
each site the person chooses.

- **Where.** The tab's page and the `https` frames of a house list of consent platforms (`runs_in`). A frame
  of the page's own site also gets the source, and its first lines end it there.
- **Who decides.** At its start the script only says `ready` and waits. Berilo answers `go` or `stop` by the
  person's rule for the host the browser process says the tab committed, never for one the page names: a top
  document that claims another host waits. Turned off while it runs, it is told `stop`, which ends it for
  that document. Before `go` nothing of the page is looked at.
- **Which button.** A platform's own ids and classes. A name any page could use (`#declineButton`,
  `.rejectAll`) counts only inside that platform's container or frame.
- **Clicks.** One function clicks, and house code judges each target: one that reads as accepting is refused;
  a save needs every optional switch to read as off first. A refused click ends the run as failed.
  Pay-or-accept walls are left. A click of the script is no input of the person (5.5): it grants no gesture,
  pop-up or permission.
- **The script's word is a hint.** `rejecting`, `sent`, `refused` and `pay` are the closed set, and count only
  from a document that was told to go. None says that anything was rejected.
- **The result is read** in the browser process, from the cookies the committed address of the top page gets
  (`HttpOnly` included), at most 512. Of those only the named cookies of OneTrust, Cookiebot, Didomi,
  CookieInformation and TCF are copied, each parsed within 4096 B; the engine hands over one of four words
  and no cookie. At most 4 reads a hint and 12 a document. An answer for an earlier document is dropped.
- **What is said.** Rejected takes two reads that agree. One stored optional consent is a failure: an orange
  dot, the shield's card, and one capsule of 6 s. Nothing known stored, or unclear, is "not checked". A run
  that goes quiet is read after 15 s.
- **Ways out.** The card leaves the site to the person, or deletes its cookies and storage by the same path
  as the settings. The result it showed goes only if the deletion did.

Residual risks:

- A changed site can still store an acceptance. It is shown when its storage is one Berilo reads, and is "not
  checked" otherwise. Nothing is shown when no reject button and no rule matched: the notice stays there.
- A page can imitate a platform, have its own elements clicked, and store a cookie that reads as rejected.
  It deceives about itself only.
- An acceptance kept elsewhere (`localStorage`, the platform's own domain, its server) is not read.

Tests: `an_accept_click_is_refused`, `a_bare_button_of_a_page_is_left`,
`documents_left_to_the_person_leave_room_for_the_next_site`, `save_with_a_toggle_on_is_refused`, `pay_wall_is_left`,
`ad_frames_get_no_script`, `nothing_runs_before_berilo_says_so`, `a_stop_ends_the_run`,
`the_engine_clicks_only_where_the_adapter_judges`, `the_vendored_files_are_upstreams_bytes`,
`done_is_not_a_result`, `stored_acceptance_is_failed`, `rejected_needs_two_reads_that_agree`,
`damaged_and_endless_cookies_say_nothing_clear`, `a_page_that_speaks_before_its_commit_waits_for_it`,
`an_earlier_documents_answer_is_nothing`, `a_page_of_endless_frames_and_hints_asks_for_little`,
`a_site_left_to_the_person_is_never_told_to_go`, `rejected_is_said_only_after_the_storage_was_read`,
`a_failure_stays_until_the_storage_is_gone`; in the CEF harness `each_platform_ends_rejected_or_failed`,
`a_notice_that_only_accepts_is_left`, `a_site_left_to_the_person_is_not_touched`.

### 6.9 Reading mode

Readability, vendored at a pinned commit and never edited, reads a clone of the page in the isolated world; the
same world draws the article over the page in a closed shadow root. The address does not change.

- **Where.** The tab's own `http(s)` page; no inner frame.
- **What is drawn.** Every element is made anew from a closed list of names and attributes: no handler,
  script, style, form or frame of the page comes along, no HTML text is parsed, and links and pictures keep
  only `http(s)` addresses.
- **Words.** To the script: `check`, `enter`, `look`, `leave`, with the look's closed values. From it:
  `readable`, `unreadable`, `reading`, `left`, `failed`, taken only from the top frame. After each check
  the script looks again four times within 10 s, and speaks only if the answer changed.
- **Who decides.** A page has the button only while the address the browser process committed is `http(s)`.
  A change of that address, its fragment aside, leaves the article and asks again.
- **The words are hints.** None does more than move the button or show that there is no article.
- **Look.** Face, size, width and background are kept as one word of `ajustes.toml`, read back only if each
  part is one of the card's.

Residual risks:

- A page can hide or cover the reader's element with its own styles or scripts, and can show a fake reader.
  It deceives about itself only.
- The article's pictures are fetched again if the page had not loaded them.

Tests: `only_the_closed_words_are_messages`, `a_command_is_one_json_object`,
`handlers_and_scripts_are_stripped`, `leaving_restores_the_page`, `button_only_with_an_article`,
`a_page_its_script_draws_is_looked_at_again`,
`a_change_of_address_leaves_and_asks_again`, `the_vendored_files_are_upstreams_bytes`; in the CEF harness
`reading_mode_draws_an_article_and_leaves`.

### 6.10 SponsorBlock

Skips the sponsored parts of a watched video with the SponsorBlock service. Off from the factory; off, there is
no request and no script.

- **Where.** YouTube watch pages. The video id is read from the address the browser process committed, never
  from the page: a script that names another video is not asked about.
- **The request.** `GET https://sponsor.ajay.app/api/skipSegments/<first 5 hex of SHA-256(id)>` for the
  `sponsor` category and `skip` action, made by the browser process in the global context: no cookies or
  credentials, the person's proxy and DNS, 5 s, 1 MiB, no redirect off the host.
- **The answer** is hostile input: only the exact id is read, times are finite, ordered and inside the video,
  at most 64 segments. Only those numbers reach the page.
- **Memory.** Answers are kept by id for the run, at most 128; a failed request counts as no segments, so a
  page cannot make Berilo ask again. Nothing goes to disk.
- **The script** runs in the isolated world of the top page of the video site. Its words, `video` and
  `skipped`, are hints: the first only says a length, the second only shows the capsule with its undo, over
  the tab in front while it is on a watch page.

Residual risks:

- The service learns this address, the time and a 5-character prefix. It can make a video skip.
- The page can fake the video's length, its player state and the jump. It deceives about itself only.
- An advert is told apart by the player's own class; a site change could let a jump land in an advert.

Tests: `off_fetches_nothing`, `only_the_exact_id`, `bad_times_are_dropped`, `prefix_is_five_hex`,
`only_the_closed_words_are_reports`, `it_skips_and_goes_back`, `an_advert_and_another_video_are_left`,
`another_site_gets_nothing`, `off_there_is_no_script_and_no_request`,
`the_committed_video_is_asked_once_skipped_and_undone`.

### 6.11 Full-page capture

The page menu's full-page capture row: one PNG of the whole page, opened in Selenita.

- **The way.** `Page.captureScreenshot` past the view (`captureBeyondViewport`) repeats the visible part down
  the picture (measured, CEF 158). So Berilo makes its off-screen view as tall as the page for the shot:
  `Page.getLayoutMetrics`, the view's height, 500 ms for the page to lay out, the metrics again, then
  `Page.captureScreenshot` of the view as it is. Then the view and the scroll go back.
- **Bounds.** At most 16 000 pixels of the picture tall, whatever the screen's scale (under the 16 384 of
  4.4); the width is the window's. One capture at a time in all windows, 30 s at most. The answer is read up
  to the base64 of 64 MiB, checked again after decoding; it must start as a PNG.
- **Meanwhile.** The screen keeps the last frame: no frame of the tall view is imported into Berilo. New
  input to the page waits (releases and focus pass). A resize, a hidden view, a navigation, a crash, a
  closed tab (by its own page too), the cancel button or Esc gives the capture up and restores the size.
- **Scroll.** A fixed line with two numbers, `window.scrollTo`, runs in the page's main world: to the top
  before the shot, back after it. Not a DevTools call.
- **The file.** Chromium's bytes untouched, into Selenita's captures folder, `O_EXCL | O_NOFOLLOW`, mode
  0644, its name from the date alone: nothing of the page is in it. A page taller than the picture is said
  before anything is written.
- **Selenita.** `selenita --open-capture <path>`, absolute, no shell; `/usr/bin` first, then
  `~/.local/bin`. Without it the file stays and the card says where.
- **No decoding** in Berilo: base64 to bytes only.

Residual risks:

- The page notices: it is resized to its own height, so it can load what was out of sight, count it as seen,
  or draw something else for the picture.
- A part sized to the view (`100vh`) grows with it, and what that pushes down is cut; the card says so.
- GPU memory for the shot is the renderer's and the GPU process's: width × height × 4 bytes a buffer, about
  250 MB at 3840 × 16 000.
- Measured with the CPU paint of the headless harness only; the GPU path is not verified.

Tests: `the_view_grows_to_the_page_within_the_cap`, `the_picture_is_asked_once_the_view_is_tall`,
`a_screenshot_longer_than_other_messages_is_read_up_to_its_bound`,
`a_screenshot_that_cannot_come_says_so`, `a_capture_is_written_as_it_came_and_overwrites_nothing`,
`what_is_no_png_or_too_long_leaves_nothing`, `a_link_where_the_name_would_go_is_not_followed`; in the CEF
harness `a_tall_page_is_captured_whole`, `a_shot_given_up_leaves_the_view_as_it_was`,
`a_page_that_closes_itself_ends_its_shot`.

### 6.12 Send to the phone

Menu rows on a page, a link and an image, over `org.celestina.Devices1`: `SendText` (at most 4096 B, the
wire's bound) puts an address on the phone's clipboard, `SendFileUri` sends an image. The rules are
`berilo-phone`'s:

- Only a native menu row starts it; no page message does. One phone gets the row, two or more a submenu.
- An address is `http(s)` without credentials, at most 4096 B; no row for any other.
- An image is downloaded with the page's session under 5.6's name, class and `O_EXCL` rules into
  `~/.cache/berilo/telefono/` (0700, no link). Only an image type is taken, and content that is a program
  is not sent. A listed host is refused whatever the dangerous-files setting says. The download has no row
  in the panel.
- The file is removed after an hour or at exit; what a run that did not end well left is removed at a
  later start or send, once an hour old.
- The phone's name is its own word: shown as one line, 40 characters at most.

Residual: any process of the user can already call the interface (T4). The sending daemon reads the file
when the phone accepts, so an exit can cut a transfer.

Tests: `a_credentialed_address_is_refused`, `the_cached_image_is_removed`,
`only_an_awaited_image_answer_is_taken`, `text_over_the_cap_is_refused`, `it_goes_as_share_text`.

### 6.13 Floating video

`documentPictureInPicture` alone; the video's own `requestPictureInPicture` does not exist in off-screen CEF.

- CEF tells such a window from a pop-up by its disposition (11). The engine makes it windowless and holds
  it, and only when the page had a gesture. Berilo takes it when the person asked from Berilo's own controls
  within 2 s and the document they asked says it is its video's, or, for the site's own
  button, within 1 s of real input to that view, one per input as 5.5, and never when the settings block
  pop-ups. Any other is closed. A view that is not a tab (a glance, the floating window) gets none.
- **Berilo's own request.** A script in the isolated world (6.7) of the page and every `http(s)` frame says
  `playing` or `idle`, which only shows or hides the button and the menu row; a video that is hidden or taken
  out is no longer offered. The press sends the call with the gesture, to one document: while that one
  navigates, nothing is sent and no other document's video takes its place. The script says `floats` and opens
  the window, which spends the gesture before code of that document runs (measured: it never saw it active,
  sampled every 50 ms), then moves the video and puts it back when the window closes. When it finds no video it
  spends the gesture all the same, with a window or a full screen it closes at once, and says nothing of
  floating, so Berilo takes neither (measured: a page that tries every 5 ms gets nothing). A request can be
  refused before it takes the gesture, as an open popover's for the full screen is: such a video is not offered
  in a frame, and if the gesture is still there after any request the script says `stays`, which undoes its
  `floats`, and spends it on an element of its own. Where the video was it leaves a box with a button that
  brings it back.
- **A video of an inner frame**, which may not open such a window, fills its view instead, by the same call.
  When that full screen comes after the frame's `floats` and within 2 s of the press, the tab's own view goes to
  the layer at the layer's size, and the page area shows Berilo's words and a button. No input reaches that view
  until it is back. Leaving full screen, by Berilo or by the page, ends it.
- One at a time: a new one closes the one there.
- It shows in a layer of Berilo's on `Overlay`, with no keyboard, under the session lock. Berilo sets its
  size (480×270, at most 960×540) and place and draws the site's name and the controls over it. What the
  page asked for is not read, and it can neither move nor resize it. No input reaches the floating page.
- Its page asks for nothing: every request of it is denied, its messages are dropped, and another address
  than `about:blank` closes it.
- The tab stays visible to CEF and does not sleep while its video floats. Its next document, its close or
  its crash closes the window, and the page takes its video back.
- The controls go to the tab's top frame as `float-do`, and its `float-state` only draws them. Without it
  there are no playback controls; going back, closing, moving and stretching never depend on the page, nor on
  it having drawn a picture.

Residual risks:

- A page whose video was floated by Berilo counts from then on as one the person used, as after any click: it
  may start sound, for one. Inferred, not measured.
- In the 2 s after the press on a frame's video the page can put its own full screen in the layer, in place
  of the video.
- A frame of another site shares the gesture with the pages above it, which are other processes: under load one
  can see it active for the instant before it is spent (seen in the harness; the two messages of Chromium that
  cause it are inferred). Berilo arms nothing for that page, and pop-ups and full screen go by Berilo's own
  input clock; what only Chromium gates could use the instant.
- A frame's video has no playback controls in the layer.
- The layer is on `Overlay`, as the shell's own consent surfaces are, and its picture is a page's: it can imitate
  one of them or, where the person or its opening place put it, cover part of one. It takes no keyboard, its
  size is bounded, and Berilo's rim, and its name and controls under the pointer, are over it. No input on it
  reaches the page.
- A renderer that was taken over can keep the gesture of the press for its own use, and say `floats` of anything.
- A site's button can float something else than a video, under the site's name. The page can lie about its
  time and ignore the controls. While it floats, its tab runs as one in front.

Tests: `a_page_without_input_gets_no_window`, `one_at_a_time`, `the_size_is_berilos`,
`navigation_returns_the_video`, `a_floating_window_needs_the_person`,
`the_floating_page_asks_for_nothing_and_its_tab_is_commanded`,
`a_tab_whose_video_floats_neither_hides_nor_sleeps`, `a_video_that_plays_is_offered_and_only_the_person_asks`,
`a_press_while_the_page_navigates_floats_no_other_video`, `a_window_without_a_picture_can_be_left`,
`a_document_that_is_gone_offers_nothing`, `a_frames_video_fills_the_tabs_own_view_in_the_window`; in the CEF
harness `the_persons_press_floats_the_video`, `a_cross_site_video_fills_the_small_view`,
`a_press_without_a_video_leaves_no_gesture`, `a_sites_own_button_floats_after_a_click`.

### 6.14 Translation models

Pages are translated on this machine with Firefox's models, which Berilo downloads. The rules are
`berilo-translate`'s; the engine fetches and the window keeps.

- What exists is the catalogue compiled into Berilo: pairs, sizes and SHA-256 of Firefox's list at a date,
  taken over `https` without checking Mozilla's signature of it. It never updates itself; its script
  (`berilo/translate/scripts/catalogue.py`) writes a new one, whose diff is read in a maintenance unit.
- The fetch takes a file of the catalogue, not an address. `https` on
  `firefox-settings-attachments.cdn.mozilla.net` alone, each redirect included, in the global context: no
  cookies, credentials or cache, through the person's proxy and DNS. It stops past the catalogued size, after
  30 s without a byte, or after an hour. One file at a time.
- Nothing is fetched before the person presses the button of a native card that says the size and the source. A
  page chooses when it comes up, so its buttons ignore input for 500 ms after it appears, moves or changes, and
  Enter and Space do not accept it, only refuse (5.1). The same question in the settings' dialog, which only the
  person opens, waits the 500 ms after it appears or changes, and takes the keyboard.
  Leaving the page closes the question; a download already allowed goes on. Cancel stops it.
- A rule to always translate that was added with its download carries that yes until the download ends: with
  no network or a server error (5xx) it is tried again at the next page in that language, without asking. A file
  that is not the catalogue's or that the server refuses (4xx) ends the yes, and the card says so; the download's
  success ends it too: a model deleted or damaged later is asked for again.
- Size and SHA-256 are checked before anything is written, so a wrong file never reaches the disk, and again on
  the bytes read each time a model is loaded; one that fails is removed and not handed over.
- Kept in `~/.local/share/berilo/traduccion/` (0700, files 0600), for all profiles. Files of no catalogued
  model are removed at start.
- Each profile's rules and its languages never offered are `traduccion.toml` in its folder (0600). They are
  settings, not a trace: clearing the history keeps them.
- The page's language is its `lang` or, when it has none or its text clearly disagrees, the one read from at
  most 4096 characters of it, on this machine. Both are the page's word: a page can have itself offered, or
  translated by a rule, and make a waiting rule's download go on.

Residual: the CDN learns this address, the time and the pair of languages. Another process of the person can
read the models and change the rules (T4). A snapshot taken over a broken `https` would pin bad models; they
are data for an engine with no network.

Tests: `nothing_downloads_without_yes`, `nothing_is_fetched_before_the_press`, `a_wrong_hash_is_deleted`,
`a_longer_file_is_refused`, `other_host_redirect_is_refused`, `a_models_redirect_stays_on_its_host`,
`a_tampered_model_does_not_load`, `a_wrong_file_ends_the_yes`,
`a_question_takes_no_press_in_its_first_half_second`, `the_card_arms_in_the_frames_and_no_key_accepts_it`,
`the_settings_question_arms_in_the_frames`, `a_waiting_rule_stops_at_a_refusal_and_says_so`, `one_target_per_source`.

### 6.15 Translator view

Firefox's engine (`bergamot-translator` v0.6.0, MPL-2.0, never edited, pinned by a test of its SHA-256) runs
only in the translator view, never in a page or the browser process.

- The view is confined as the resolver is (6.5): the same refusing handler and dead proxy, no WebRTC, no
  page script, bridge or package, nothing on disk, open only once the sandbox is proven.
- It needs no request. The engine, its glue and the models go in from Berilo by process message in shared
  memory. The glue, text of Berilo's own binary, is the one thing the view evaluates as script; a page's
  text goes in as a string value.
- One view for the whole browser, with one pair of languages: another pair gets a new one. It closes after
  2 minutes with nothing to do.
- In: at most 256 blocks and 256 KiB a batch, 16 KiB a block, 32 batches waiting. One block at a time.
- Out: one string for the block asked. An answer to anything else, over 8 times the source and 1 KiB,
  with a control character the source had not, or none, is dropped and closes the view, as do 30 s over a
  block or a model. The block stays untranslated and a new view goes on; a batch that loses three ends.
- What passes is still hostile: text for the page's existing nodes, never an element or an attribute.

Residual: a bad engine or model can answer false text, also of a page of the other profile while the same view
is open. As in the picture view (6.5), native code run in this renderer could still ask the browser process to
look a name up, and so send out a few bytes at a time of the texts it is given.

Tests: `the_engine_is_the_pinned_one`, `too_much_text_is_refused_whole`,
`an_answer_that_is_no_translation_is_not_kept`, `a_view_that_dies_costs_its_block_and_a_few_end_the_batch`,
`a_model_that_does_not_load_is_asked_for_again`; in the CEF harness `translator_has_no_network`,
`it_closes_when_idle` and, with models in `BERILO_TEST_MODELS`, `it_translates_a_fixture`.

### 6.16 Translation in the page

The script of `berilo-translate` runs in the isolated world (6.7) of the tab's own `http(s)` page; no inner frame,
so a frame's text stays as it was. It asks for nothing and its text goes only to the translator view (6.15).

- **What is read.** Text nodes of the page and its open shadow roots, what is on screen first. Never a field's
  value, an option, an `output`, editable content, a field by its `role`, code, or what the page marks
  `translate="no"`; neither a script, a style nor media. The same check runs again before each write.
- **Words.** To the script: `check`, `take`, `put`, `restore`. From it, strict JSON taken only from the top
  frame: `language` (`lang` of at most 64 characters, a sample of at most 4096) and `blocks` (run, at most 500
  numbered texts of 16 KiB, more). A report past a bound, or with a number twice, is dropped whole.
- **How much.** At most 16384 blocks and 4 MiB a run, counted by Berilo and by the script, text that the page
  adds or changes later included. One message each 100 ms.
- **What is written.** The `data` of text nodes that are there, and only while each still has the text that was
  read. No element or attribute is made and no HTML is parsed: the script knows its own numbered marks and the
  five basic entities; any other tag in the translator's answer is shown as text.
- **Back.** The original is put back in every node that still has Berilo's text. What the page wrote since
  stays.
- **Which document.** A commit drops the page's translation and its batch. A document that spoke before its
  commit was told of is asked again. Answers of another run are dropped on both sides, and nothing is sent to
  a document that is gone. While the page navigates, texts wait for the same document (6.7); one it cannot take
  ends the translation as failed, with the page's own text back.

Residual: a text sent just as the page changes process can reach the next one (6.7), which then may read a
translated text of the page before it. The site sees its text replaced, so it can read the translation and learn
that, and into which language, the person translates. An editor that draws its text in plain elements, with no
editable element or role, is read as page text. A sample of each page's text is read to know its language, on
this machine, also with the offers off.

Tests: `only_the_two_reports_are_taken`, `a_report_over_a_bound_is_dropped`, `a_translation_goes_as_one_string`,
`see_original_restores`, `no_page_hands_over_more_than_its_share`, `another_document_is_another_page`,
`a_frame_or_a_made_up_report_is_not_heard`, `a_text_the_page_does_not_take_is_a_failure`,
`what_the_page_does_not_take_is_seen`, `leaving_stops_the_translation`; in the CEF harness
`field_values_are_never_sent`, `output_creates_no_element`, `see_original_restores_the_page`,
`text_that_comes_later_is_given`, `a_long_page_is_given_in_messages`.

### 6.17 Page turner

The `>`, `<` and `v` mouse gestures (BER-36, BER-38) go to the page's own next or previous page, or press
its "load more". A script of Berilo's runs in the isolated world (6.7) of the top page of views opened while
`mouse_gestures` is on, and words are taken from the top frame alone.

**To it**, only from the person's gesture or key: `{"go":"next"|"prev"|"more","sig":…,"accent":…,"ink":…}`,
`{"pick":n}` and `cancel`. **From it**: `ready`, `none`, `more`, `ask n`, `lost`, `picked signature` and
`closed`. Berilo believes `none`, `more`, `ask` and `lost` only as the answer to a gesture that waits,
`ask` for 2 to 9 controls (1 after `lost`), and `picked` only while its own question for that view is on
screen. Anything else is ignored.

**What it presses.** A `rel` link, the number beside the current one, a link or pager button named so, or a
button or link whose words are "load more" or their like; never a button that submits a form, a carousel's
control, a first or last page, or a "see more" that leads to another address; outside a pager, only a link
named by a word that leads to another address. A `<link>` is followed only where no control shows, and only
to `http(s)`. A page chooses where its own controls lead, so a hostile one gains nothing a click on them
would not give it: no gesture is lent (`userGesture` is never set) and nothing of Berilo's is sent.

**The question.** With several controls, the script frames each in a closed shadow root of a host it adds to
the page; the page is not dimmed. Only a trusted click picks, by the frame under the pointer, and the
listeners registered at the document's start keep it from the page (a script armed on a page already loaded
comes after the page's own listeners, which then see a click on an unnamed element). A trusted press
elsewhere closes the question. While Berilo's capsule asks, it takes `1`–`9` and `Esc` before the page;
any other key, a second gesture, a page that goes elsewhere, another tab in front, a glance, a sheet or the
keyboard leaving the page closes it, and no key is taken once the capsule no longer shows the question.

**What is stored** (`paginador.toml`, 0600, at most 512 entries and 256 KiB, per profile): by site and path
with digit runs as `#`, the signature of the picked paginator and of the picked "load more" — tags, ids and
classes without digits or state words down to it, its kind, the fixed "load more" phrase and, among several
alike, which one of how many (one that goes changes the count, so Berilo asks again). Berilo refuses a
signature over 512 bytes or with a control character, quote or backslash. With history off it is kept only
until Berilo closes. Clearing history, the retention age, the page menu's row and a settings row remove it.

**What a hostile page can do.** It can move, hide or remove the host, or reshape its own elements so that a
remembered signature names another of its controls: the person then presses, or Berilo presses for them, one
of the page's own controls, which the page could have done itself. It cannot forge the script's words, pick
without a trusted click or key, or write anything but a bounded signature.

## 7. Vault

### 7.1 Interface with `rbw`

The command line, not the agent's socket: the socket protocol is internal, tied to the exact version and
would make Berilo parse `rbw`'s cache file.

- Binaries by absolute path: `/usr/lib/berilo/rbw`, with `RBW_AGENT=/usr/lib/berilo/rbw-agent` (D1).
  Built without default features (no `arboard`, no clipboard in the agent). `PATH` is never searched.
- Own profile: `RBW_PROFILE=berilo`, so config, cache, socket and agent are apart from any `rbw` the
  author uses in a terminal.
- Environment of every call: cleared, then `HOME`, `XDG_RUNTIME_DIR`, the `XDG_*_HOME` that are set,
  `WAYLAND_DISPLAY`, `RBW_PROFILE`, `RBW_AGENT`, `PATH=/usr/bin`, `PINENTRY_USER_DATA` (7.3).
- Standard input closed (except `add`). Output into a fixed, locked, zeroized buffer; standard error
  captured (4 KiB) and mapped to an error class, never shown or logged.

| Call | When | Output cap | Timeout |
|---|---|---|---|
| `--version` | Start of the vault module; must print `rbw 1.15.0` | 64 B | 2 s |
| `suite` | First opening of the menu or of the vault settings; `berilo-2` enables the rows below | 64 B | 2 s |
| `config show`, `config set <key> <value>` | Setup; before every unlock (7.2) | 4 KiB | 2 s |
| `unlocked` | Before any call below; never starts the agent | — | 2 s |
| `register`, `login` | Setup, from settings | — | 300 s |
| `unlock` | Only from the native unlock gesture | — | 120 s |
| `sync` | After unlock; from the menu | — | 30 s |
| `list --raw` | Before a fill or a code; the menu's list with an older `rbw` | 16 MiB | 20 s |
| `item list` | Each time the menu opens or reloads | 16 MiB | 20 s |
| `item meta <uuid>`, `item folders` | An item or a form opens | 64 KiB | 20 s |
| `item get <uuid> <field>`, `item history <uuid> <n>` | `"Mostrar"`, copy, an item's non-secret rows, an edit | 64 KiB | 120 s |
| `item save` | `"Guardar"`; the request as JSON on standard input, 256 KiB at most. A creation that times out may be on the server: the form says to check the list first | 4 KiB | 90 s |
| `item trash <uuid>`, `item restore <uuid>` | The person's click | — | 30 s |
| `generate` | The generator | 4 KiB | 5 s |
| `own status` | A locked menu; the vault settings page | 64 B | 20 s |
| `own set [--memory]` | Settings, with the vault open | — | 300 s |
| `own remove` | Settings | — | 30 s |
| `unlock --own` | Only from the native unlock gesture, when an own password is set | — | 300 s |
| `get <uuid> --field password` | One fill or one copy | 4 KiB | 5 s |
| `code <uuid>` | One code | 64 B | 5 s |
| `lock`, `stop-agent`, `purge` | 7.4; "disconnect the vault" | — | 5 s |

No other command. The `item`, `suite`, `own` and `unlock --own` commands are the suite's patches 0003 and
0004; a stock `rbw` answers `suite` with an error and the menu then shows logins only, with
`"Actualiza la bóveda para gestionarla"`. Secrets go on standard input and output only; argv carries ids
and field names. No `item` command unlocks or asks to unlock, and none calls `DELETE /ciphers`. An edit
is a read-modify-write of the server's JSON that replaces only the keys in `changes`; a stale revision
is refused and nothing is written. Stock `rbw edit` and `add` are not called. A timeout kills the child Berilo started. Any output that does not parse as expected
is a failure of that call, shown as `"La bóveda no responde"`; nothing is guessed. A version other than
the audited one disables the vault with a notice and leaves the browser working.

Because every call but `unlocked` can start a prompt, Berilo calls them only inside a flow a native
gesture started. Lighting the key never calls `rbw`.

### 7.2 Setup and configuration

- Settings page, native: the account's email; then `config set` of `email`, `pinentry`
  (`/usr/bin/berilo-pinentry`), `lock_timeout` (setting, 60–3600 s, default 900), `sync_interval`
  (setting: 900, 3600 or 21600 s, default 3600); then `register` (Bitwarden's cloud asks for the personal API key first) and `login`.
- Server: the official cloud, or since BER-11 one `https:` origin the person typed and confirmed
  (11, V5). The other URLs derive from it; the check before each unlock compares with what Berilo
  wrote. With the official cloud `base_url`, `identity_url`, `ui_url`, `notifications_url` and
  `client_cert_path` must be unset. Only a test build (cargo feature `harness`) accepts a server without
  TLS; the production binary has no such switch, argument or variable.
- `rbw` 1.15.0 derives `<base_url>/api`, `/identity`, `/notifications` and the web address from
  `base_url`, and names its cache file after it. The account file records the server the account was
  connected to; it is only ever compared with the settings.
- A server change moves nothing, whatever way it arrives (the page, an imported copy, the factory
  reset, "restore all", an edited file). While the settings and the account's record differ, the vault
  is locked, its menu is empty, and the worker refuses every job but the disconnect: no prompt, no
  configuration, no call to either server. Disconnecting takes its own two clicks and purges the old
  server's copy. Naming the old server again needs no disconnect.
- Before every unlock Berilo reads `config show` and refuses, with a notice and a reset button, when the
  email, the pinentry path or any URL differs from what the settings and the account say (audit F7).
  The two times are put back to the settings' values. This catches accidents and
  slow tampering, not a racing attacker (T4).

### 7.3 `berilo-pinentry`

- Started by `rbw-agent` as `berilo-pinentry --timeout 0 [--ttyname T] [--display D]
  [--no-global-grab]`; the arguments are accepted and ignored.
- First act: `setrlimit(RLIMIT_CORE, 0)`, `prctl(PR_SET_DUMPABLE, 0)`, lock the password buffer. It
  reads no file, writes no log and prints nothing but the protocol.
- Expected prompt: every `rbw` call gets a fresh random nonce in `PINENTRY_USER_DATA`. Berilo marks a
  nonce as allowed to prompt only for `unlock`, `register`, `login`, `get`, `code`, `item get`,
  `item history`, `own set` and `unlock --own`, only inside a
  flow a native gesture started, and only while that child process runs. `berilo-pinentry` asks the
  running Berilo over its single-instance channel, with a check of the peer's user, whether its nonce
  is allowed. No Berilo, no nonce, a spent nonce or a "no": it answers cancel and shows no window.
  The agent reuses the environment of its last client for a prompt nobody's call started (its SSH
  socket, audit F12); that nonce is spent by then, so no dialog appears.
- Assuan: greeting `OK`; `SETTITLE`, `SETPROMPT`, `SETDESC`, `SETERROR`, `SETOK`, `SETCANCEL`, `OPTION`
  answer `OK`; `GETPIN` shows the dialog and answers `D <data>` then `OK`, or `ERR 83886179` on cancel;
  `BYE` answers `OK` and exits; on the own password's prompt, the button
  `"Usar la contraseña maestra"` answers `ERR 83886194`, which `rbw` reports as `use-master`; anything else `ERR 536871187`. Input lines over 1000 bytes and more than
  16 commands end the process. One `GETPIN` per process. In `D`, `%`, CR and LF are percent-encoded.
- Text from `rbw` is never drawn. Prompt and description select one of a fixed set of Spanish strings
  (master password, API key id, API key secret, each two-factor provider); `(attempt N/3)` in the error
  selects `"Contraseña incorrecta (intento N de 3)"` (`N/5` for the own password); anything unknown selects a generic line (audit
  F9).
- The own password's prompts (unlock, new, repeat) are further fixed strings. The creation prompt says
  that whoever copies the vault's files can try passwords without limit.
- `use-master`, `own-gone` and "no own password" end the `unlock --own` call; Berilo then starts
  `rbw unlock` itself, a new call with a new nonce, inside the same gesture. A nonce is never reused.
- Field: its own control. Bytes go straight into a fixed 1024-byte locked buffer, zeroized on exit and
  on cancel. It draws dots, exposes no text to accessibility beyond "password field", and has no reveal,
  selection, copy, cut, drop, undo or input method. It takes a paste (author's decision, 2026-12-28): the
  master password then passes through the clipboard, where other applications and the clipboard history
  can read it; accepted risk. Dead keys and compose work (`"ñ"` and
  accented letters). A
  Caps Lock mark is shown.
- Window: an `xdg-toplevel` with app id `org.celestina.Berilo.Pinentry`, focused with an activation
  token Berilo passes in `PINENTRY_USER_DATA`; Berilo dims its whole window, sidebar included, while the
  request is pending, which a page cannot imitate. It shows the vault's email. No input for 120 s
  cancels.
- Tests: plan's three; add `unexpected_prompt_is_refused`, `rbw_text_never_rendered`,
  `injected_assuan_line_is_refused`, `second_getpin_refused`, `a_paste_fills_the_field`,
  `buffer_zeroed_after_reply`.

### 7.4 Lock

The vault is locked (`rbw lock`) on each of:

| Event | Source |
|---|---|
| Inactivity | `rbw-agent`'s own `lock_timeout`, which each request that uses the keys restarts. Berilo asks the vault's state that long after the last such answer, then each minute while it is still open, and wipes the menu once it is locked. Idleness of the session is not watched |
| Session lock | logind `LockedHint` becoming true (D4, chunk 22) or the session's `Lock` signal |
| Sleep | logind `PrepareForSleep(true)` |
| The person | `"Bloquear ahora"` in the menu or the settings |
| Berilo starts | Always: a vault left open by a crash is locked |
| Last window closes, Berilo exits | `stop-agent` |

If `lock` fails or times out Berilo runs `stop-agent`. If that fails too, it ends the agent named in
`rbw`'s pid file (`$XDG_RUNTIME_DIR/rbw-berilo/pidfile`): it opens a pidfd for that pid, checks that
`/proc/<pid>/exe` is `/usr/lib/berilo/rbw-agent` and that the owner is the user, and signals through
the pidfd. It never signals a pid it derived any other way. A forged lock signal can only lock.

Since BER-11 the person can turn off the session-lock and the sleep rows (11, V1, V2). Start, exit,
inactivity (60 minutes at most) and the menu's button cannot be turned off.

A session lock, a sleep and `"Bloquear ahora"` wipe the menu at once, before `rbw lock` has run; an answer
to something asked earlier brings nothing back.

`lock` keeps a memory-only own password (7.8); `stop-agent` loses it.

Locked state: the menu offers `"Desbloquear…"` and nothing else; no item name is shown. A lock drops an
open form, its typed values included, and says so.

### 7.5 Menu, matching and fill

Opening: click on the key or its keys, Ctrl+Shift+L from the factory and
changeable in Ajustes. Neither the chosen keys nor Ctrl+Shift+L is sent to the page. The menu is native
and hangs under the key: list of every item type, detail, create and edit (login, note, card, identity),
generator and trash. No page or bridge message reaches it. It shows names and user names; a secret field
is dots until `"Mostrar"`, which shows that one field for 30 s at most and no longer than the menu is open
and the vault unlocked. While the screen is shared (6.4) nothing is revealed, what was shown is hidden
and the one-time code is not read. Notes in an open form, in clear otherwise, turn to dots and leave the
editor; the edit is kept. A share Berilo did not start is not detected. A secret typed in the menu goes into a
locked, zeroized field like the pinentry's (notes: the toolkit's editor, not zeroized). Trash asks first,
default `"Cancelar"`; there is no permanent delete.

List under a field (setting `"Mostrar cuentas al enfocar un campo"`, default on): the second and last
route to a fill. A `field` report may make Berilo show its own list over the page; only a click or a key
on that list fills, by the same steps 1 to 5.

- It opens for the tab in front of the active window with nothing of Berilo over the page, within the
  guard's window of real input to that view, one list per input, and only for a frame that passes the
  four conditions below. A key that types is no such input: a press, a paste, Tab and the like are.
- The rectangle is hostile: fractions clamped to 0–1, a value that is not finite drops the report. It
  only places the card, always inside the page area. Same-origin frames add their offsets; a frame that
  cannot read its parent sends no rectangle and gets no list.
- The target is the frame that reported, as CEF names it, with its committed URL and commit count at the
  report. Both are checked again at the choice and before anything is sent, also for the menu that the
  list's `"Buscar en la bóveda…"` opened.
- The list arms 500 ms after each appearance, move, change of rows and first-fill line. A click before
  that does nothing and does not reach the page.
- Up, Down and Escape are the list's while it is up, and Enter only with a row selected; no row starts
  selected. The page gets neither those keys nor their repeats and release, and an Enter held down accepts
  nothing more. Any key that types closes the list and goes to the page.
- It closes on Escape, a press outside, the wheel, typing, the field's blur or removal, navigation, a
  change of tab or window, a resize, a zoom, a lock, a share starting or stopping, and the menu opening.
  The pinentry of the person's own choice takes the keyboard without closing it.
- Accepted: the page can see the pointer leave its area over the card. It learns nothing of the vault. A
  hostile script on the site itself gains only what the menu's fill already gives it.

Target frame: the frame that reported the focused login form or field, taken from CEF. Fill is possible only when
all hold:

1. The frame's committed URL is `https:` (or `http:` on `localhost` or a loopback address).
2. The frame is the top frame, or its site equals the top frame's. A form in a cross-site frame gets the
   menu's `"Este formulario es de <a> dentro de <b>"` and no fill.
3. No certificate exception is active for the tab.
4. The tab is not a DevTools view.

Matching an item to the frame, on ASCII lower-case hosts after IDNA; never on Unicode:

- Only items of type login are offered to a fill. An item URI is parsed with `url`; `http:` and `https:` count as the same
  host; a URI without a scheme is read as a host; other schemes are ignored.
- Offered: items with a URI whose site equals the frame's; under the exact host setting, whose whole host
  does, and another host of the same site is then another site for the first fill. IP hosts and non-default ports must match
  exactly. Path, query and Bitwarden's own match type are ignored (audit F14).
- Search over every item is possible; choosing one whose site differs is a first fill with a stronger
  warning that names both sites, default button cancel.

First fill (D2): Berilo keeps `~/.local/share/berilo/boveda/vistos.toml` (0600): item id, host, date. Each
fill records its pair. The confirmation is off unless set (11, V3; author's decision 2026-12-31). With it
on for the first fill, a pair (item, host) not in the file needs one more native click on a line that reads
`"Vas a enviar la contraseña de «<name>» a <host>"`, then the pair is recorded; it can also be asked at
every fill. With it off, nothing names the host before the password is sent: the address bar and the list's
head are what the person has, and an item whose address a hostile server relabelled (T6) fills there.

Fill, on the click:

1. `rbw list --raw` again; the item id must still be listed (audit F11).
2. Re-read the frame: same frame identifier, same committed origin, no navigation committed since the
   menu opened. Otherwise stop with `"La página ha cambiado"`.
3. `rbw get <uuid> --field password` into the locked buffer.
4. One `fill` process message to that frame with the user name and the password. The renderer-side
   handler sets them in the reported fields, only fields that are visible, and never a field marked
   `autocomplete="new-password"`.
5. Zeroize the buffer. The password was in Berilo for one call.

A load, a focus or a bridge message never fills. A focus report may make Berilo show its own list; only a
click or a key on that list fills. Also never: a fill of more than one item; a fetch of
anything named by vault data other than a site icon (7.9); a vault string in a log.

Copy (D5): `"Copiar"` on a row puts the password or code on the system selection with the hint
`x-kde-passwordManagerHint=secret`, never on the primary selection, and clears it after 30 s (setting: 10 s,
30 s, 2 min or never) while the selection still carries the hint. The locked buffer is wiped as soon as
the toolkit takes the offer; for as long as the selection stands, the toolkit's own plain copy serves it,
under every value.

Tests: plan's six; add `first_fill_asks_once_per_host`, `cross_site_frame_never_filled`,
`fill_aborts_if_frame_navigated`, `fill_refused_on_http`, `stale_item_id_refused`,
`item_uri_never_fetched`, `copied_secret_cleared_after_30s`, `locked_panel_shows_no_item`.

### 7.6 One-time codes, saving, offline

- Code: a second request on the item. `rbw code <uuid>`; filled into a reported one-time-code field of
  the same frame under the rules of 7.5 (first-fill line and recheck included), or shown in the item's
  detail with copy. The seed leaves `rbw` only when the person writes a new one in the form; it is
  never read back.
- Code in the list under a code field: read as the list opens, for three accounts of the site at most and
  without leave to show a dialog, so an item with reprompt fails that read. Its row says
  `"<name> · código"` and the click asks. A code is wiped when its time is over.
- Two-step login: under a field for the user name alone, the choice sends `fill-user` with the user name.
  No password is read and no pair is recorded in `vistos.toml`.
- Save and edit: started by the person, never by a page event. `item save` on standard input; nothing of
  the item is in the process list. The one exception is the card of a sign-up (6.1, `signup`): a page
  event may bring the card up, and only a native click on it, half a second after it appears, saves.
  - It comes up when the form goes, within 30 s, over its own tab: never for a glance, with the setting
    `"Ofrecer guardar cuentas nuevas"` off, for a host answered `"No preguntar en este sitio"`, or for a
    user or password with a line break or NUL. While a screen is shared it hides.
  - It says the host of the frame's origin and the user as the page sent it, cut to one line and without
    control or bidirectional characters; never the password. The page hears nothing of the card.
  - With the vault open, an account of the same site (as a fill matches it) and user brings up no card;
    with no user, any account of the site. A locked vault is read after the unlock, before writing. A
    retry reads again, as a save that timed out may have arrived.
  - The item gets the frame's own origin, `http:` on loopback included.
  - **Accepted risk:** a page can bring up the card with a user and password it made up. A click then
    saves a useless account of that site, and nothing else.
- In the menu, `"Tomar de la página"` puts the target frame's origin in the item's address and reads
  nothing from the page.
- Offline: `rbw` works from its encrypted cache; a failed `sync` leaves the menu read and copy only.
- Master password reprompt set on an item in Bitwarden is enforced by the agent and shows the pinentry
  inside the fill flow.

### 7.7 Memory and disk

- Secret type in Berilo and in `berilo-pinentry`: a fixed-capacity buffer, page-aligned, `mlock`ed
  through `rustix`, wrapped in `zeroize::Zeroizing`, never reallocated, with no `Debug`, `Display` or
  `Clone`. Used for the password, the code, a copied value and the pinentry field. `mlock` failing is an
  error, not a warning.
- The item list (names, user names, URIs, trashed ones included) is held while the menu is open, in a
  zeroized buffer, and dropped when it closes. Not locked: it can exceed the lock limit (8 MiB here).
- The list under a field reads the item list as it opens, keeps the site's logins and wipes the rest at
  once; what it kept, codes included, is wiped at every close. Its icons come from memory only: a focus
  makes no request. The read restarts the agent's idle time, but needs real input first.
- Unavoidable copies, stated: Chromium's own message buffers and the page's field hold the password
  after a fill; `rbw` holds decrypted fields in plain strings (audit F8).
- `RLIMIT_CORE` 0 for the whole tree (4.1). `PR_SET_DUMPABLE` 0 on the main process is tried in chunk 3
  and kept only if the sandbox probe and the site list still pass; with `ptrace_scope` 0 the vault
  settings show a warning.
- The account of a sign-up is held by the window, one per tab: the user in a zeroizing buffer, the
  password in the secret type. Wiped 30 s after the report if the form stays, 2 minutes after the card
  appears or was last answered, and at once when it is saved, found in the vault, refused, or its tab,
  window, profile or engine goes, the account is disconnected, the setting is turned off, the session
  locks or the machine sleeps. The save request is a zeroizing buffer that lives until `rbw` answers.
  Not wiped: the user as drawn, and Chromium's message buffers.
- `~/.local/share/berilo/boveda/sin-ofrecer.toml` (0600): the hosts never asked about, 500 at most.
  Ajustes empties it.
- Disk: nothing from the vault but `vistos.toml` and `rbw`'s own encrypted cache. This machine swaps to
  zram only.
- The menu holds what it has read (items, folders, revealed values) in zeroizing buffers until it closes
  or the vault locks. Not locked: a save request and a note exceed the 4 KiB secret type. The toolkit's
  plain text fields, its notes editor and the drawn text of a revealed value are not zeroized.
- Cryptography in Berilo: none for the vault. `sha2` for package hashes, `zeroize` for buffers, the
  kernel's random source for nonces. No other crypto crate.
- The suite's `rbw` build (D1) runs `rbw`'s own tests plus, in Berilo's harness against Vaultwarden:
  unlock and decrypt with a PBKDF2 account and an Argon2id account, `macless_cipherstring_rejected`,
  `weak_kdf_refused_at_login`, the `item` commands and the own password.

### 7.8 Own password

A second way to unlock, at least 8 characters, set from Ajustes with the vault open. `own set` asks the
master password again; both are typed in `berilo-pinentry` and Berilo sees neither.

- The agent writes `$XDG_CACHE_HOME/rbw-berilo/own.json` (0600): account, Argon2id parameters (64 MiB,
  3, 4), salt, the user and organisation keys as a MAC'd cipherstring, the count of tries and a SHA-256
  of `protected_key`. A file with other parameters counts as none.
- Five wrong tries delete it; the count is written before the try, and no try is made if it cannot be
  written. It is also deleted on disconnect, purge, and when a sync finds another `protected_key`
  (master password or key changed).
- `"Pedir la maestra al abrir Berilo"` (default off): the blob lives only in the agent's memory and
  `lock` keeps it; `stop-agent` (Berilo exits) loses it. Turning it on runs `own remove` when the own
  password is on disk, and so does a start with it on; until that is done the unlock asks the master.
  Ajustes says it was removed and has to be created again, or that it could not be removed. Turning it off
  moves nothing.
- Items with master password reprompt still ask the master password.
- **Accepted risk:** whoever copies `own.json` can guess without limit; the five tries only stop the
  dialog. Argon2id and the 8-character floor set the cost. A master password changed elsewhere leaves
  the old file opening the old local copy until a sync.

### 7.9 Site icons

`https://icons.bitwarden.net/<host>/icon.png`, or `<server>/icons/<host>/icon.png` for an own server.
Setting `"Mostrar los iconos de los sitios"`, default on.

- Only for item URIs that are `https` or scheme-less, a DNS name under a known public suffix: no IP,
  localhost, `.local`, `.lan`, `.internal`, `.home.arpa` or `.onion`.
- Only for rows on screen, with the vault open. A GET with no cookies and no credentials, cache
  disabled, redirects only within the same origin, 64 KiB, 10 s, decoded as 4.4 says.
- Memory only, never on disk. Dropped when the status leaves open, at a disconnect, a server change or
  the setting turned off; the agent's own idle lock is noticed as 7.4 says.
- The fetch follows the person's proxy (11, P4), also after it changes (`fetches_follow_the_proxy`), and
  the DNS choice, which is set for the whole browser (read, not measured for a fetch).
- **Accepted risk:** the icon service learns the vault's domains.

## 8. DevTools, files and logs

### 8.1 DevTools

Berilo has no DevTools. CEF 158 cannot give the off-screen view this section asks for (BER-11):
`ShowDevTools` ignores the windowless request and makes a native Chrome window. Measured: the browser it
made reported window rendering on, its page loaded, and no frame came in 10 s; CEF's source says
`"Windowless rendering is not supported for this DevTools window"`. That window is outside every rule
below, so there is no setting and F12 goes to the page. The rules hold for the day an engine can do it:

- `ShowDevTools` into an off-screen view Berilo hosts as a tab of the same profile. In process: no TCP
  port, no pipe, no `DevToolsActivePort` file.
- A DevTools view is privileged. Its address is a fixed label (`"DevTools · <site>"`), it cannot be
  navigated, gets no page script, no package, no vault key, no bridge message is accepted from it, and a
  link clicked in it opens in an ordinary tab. It closes with the inspected tab.
- `no_remote_debugging` checks, before and after opening DevTools: no listening socket in any process of
  the tree except Chromium's process singleton (`SingletonSocket`, always opened beside the root; what
  arrives on it is dropped by `on_already_running_app_relaunch`, `singleton_relaunch_opens_nothing`), no `remote-debugging` in any command line, no `DevToolsActivePort`. The idle network test of
  4.2 runs with DevTools open.

### 8.2 Files Berilo reads

| Input | From | Rules |
|---|---|---|
| Session, profile, permissions, bookmarks, downloads | Berilo, or whoever edited them | 16 MiB; typed `serde` structures, never `serde_json::Value`; at most 100 spaces and 5000 tabs per profile; URL 8 KiB, title 1 KiB |
| History | Berilo | 64 MiB; bounded lines; tab and newline escaped on write |
| Zen and Floorp files | Other browsers, possibly hostile | Plan's 256 MiB after decompression, enforced while decompressing, not from the header; typed structures; read-only |
| Lists, packages | Network, the person | 5.7, 6.2 |
| Certificate exceptions (`certificados.toml`) | Berilo, or whoever edited it | 256 KiB, 500 hosts, a regular file only its owner writes; anything out of shape and the whole file remembers nothing |
| URLs from another instance or `xdg-open` | Any app of the user | Peer's user checked |

A tab, bookmark or pinned tab restored, imported or received may only be `http:` or `https:` (and
`about:blank`); anything else is dropped. `file:` loads only from Berilo's own command line; such a page
gets no vault, no permission and no package.

Berilo's lockfile needs `serde_json` 1.0.157 or later and `url` 2.5.9 or later (RUSTSEC-2026-0650,
-0592). Berilo's data directory is 0700, its files 0600.

`ajustes.toml` (0600, 16 MiB) is read field by field: a missing, unknown or out-of-range value takes that
field's default, which is the safe one, and the window says so once. The file is not signed: another
process of the user can lower any row of section 11 without the confirmation (T4). The settings page
counts every lowered row at its top, so the change shows there. A copy the person imports goes through the
same reader, and before anything is applied a sheet lists the rows it lowers, each address it brings
(filter lists and search engines included), its new rules and the sites packages would come back to; Enter
does not accept such a copy. A file with an error stays as `ajustes.toml.malo` beside the next save.

### 8.3 Logs

- Off by default beyond errors; under `~/.local/state/berilo/`, 0600, 1 MiB by three files.
- Never in a log, an error text, a metric or a panic message: a URL beyond its origin, a title,
  clipboard or form content, a bridge payload, `rbw` output, a CDP payload, an item name.
- `no_secret_in_logs` runs a fill, a copy, a paste, a save-new and a failed unlock with canary strings
  and then searches the logs, standard error, the state, cache and runtime directories and every child's
  command line.

## 9. Amendments to the plan

| Where | Change |
|---|---|
| Prerequisites | With D1 the author installs only `vaultwarden`; `rbw` is built by the suite |
| Chunk 1 | Registry gains the `rbw` build (source at commit `e673049e`, the suite's lockfile, two patches, no default features) and its two artifacts under `/usr/lib/berilo/`. New dependencies `url`, `psl` |
| Chunk 3 (S) | Section 4 whole. `Engine::cdp` takes a closed enum. The engine crate gains the renderer-side handler of 6.1. Tests add `no_forbidden_switches`, `prefs_all_accepted`, `idle_makes_no_network_request`, `argv_never_reaches_cef`; `sandbox_on_at_start` checks 4.1 step 6 |
| Chunk 4 | Restore drops any URL that is not `http:` or `https:` (8.2) |
| Chunk 5 (S) | 5.2 replaces "Chromium's IDN policy is the reference": Latin allow-list, known sites, skeleton |
| Chunk 9 (S) | 5.1, 5.3, 5.4, 5.5. Geolocation and clipboard read denied; the CEF screen-share hook denied; content settings reset; `hsts_no_bypass` becomes `public_host_never_bypassable` |
| Chunk 10 (S) | 5.6: name rules, content sniffing, `.desktop` as executable, folder rules |
| Chunk 11 (S) | 5.7: lists fetched through CEF, two engines, scriptlet and style limits, caps of 16 and 64 MiB |
| Chunk 12 (S) | 6.1 and 6.2: process messages from a native function in the main world; the closed set above; "network only to hosts in the manifest" removed; host limit for user packages; file hashes; storage per site |
| Chunk 14 (S) | 6.3: copy content travels in `copy`; no `navigator.clipboard.read()`; publish only with recent input; fallback order |
| Chunk 15 (S) | Section 7: command-line interface, own profile, lock table, first-fill record, matching, frame rules, copy, user-started save |
| Chunk 16 (S) | 7.3: expected-prompt check, fixed strings, own field control; paste allowed since 2026-12-28 |
| Chunk 17 (S) | 8.1 |
| Chunk 18 | 8.2: scheme filter, cap enforced while decompressing, typed structures |
| Chunk 19 | Single-instance channel checks the peer's user and carries the pinentry check; URLs filtered as 8.2 |
| Chunk 20 | The harness holds every test named in this document; `berilo/AGENTS.md` lists the sensitive files and the `rbw` refresh procedure |
| Chunk 21 (S) | 6.4: main world, native checks in order, prompt every time, no audio, ends on session lock |
| New chunk 22 (S) | D4: Celestina's lock calls `SetLockedHint(true)` on its session when it engages and `false` when it ends; a failure of the call never delays or blocks the lock. Tests with the fake logind. Model Opus, high; reviewed with the S chunks |
| Review Focus | Add: first fill asks once per host when set to; a page cannot open the unlock dialog; no request leaves an idle browser; a public host with a bad certificate cannot be passed |

Spec lines this document narrows:

| Spec | Here |
|---|---|
| Anti-goal: no secret in the main process longer than one fill | D5: 30 s for a value the person copied |
| Flow 7: permissions default to ask | 5.3: geolocation and the device kinds are denied without asking, clipboard read unless the person turns the question on |
| Flow 7: `getDisplayMedia` replaced in an isolated world | 6.4: main world, with every check native |
| Flow 8: continue past a certificate error, never for HSTS hosts | D3: only on local hosts |
| Flow 11: paste | 6.3: a page's own paste button (`navigator.clipboard.read`, `readText`) fails unless the person turns the question on (R4); Ctrl+V and the menu work |

## 10. Assumed, unproven, and left

What probe A left open and this design rests on; each is the first thing its chunk checks, and a failure
goes to the author before more code:

| Assumption | Chunk | If false |
|---|---|---|
| `cef` 158.1.1 lets the app run `OnContextCreated` in renderers and send process messages per frame | 3, 12 | Fall back to CDP bindings; 6.1's rules stand, the sender check must be redone |
| The browser-side `CefFrame::GetURL()` is the committed URL, also for out-of-process frames | 12, 15 | No fill in subframes at all |
| `SetContentSetting` clears a grant CEF stored | 9 | Camera and microphone grants are "always" only, and said so |
| `CefSharedProcessMessageBuilder` carries 1080p frames at 30 a second; Meet accepts the generated track | 21 | Author decides: lower rate, or no screen share in v1 |
| `command_line_args_disabled` holds for every switch of 4.2's forbidden list | 3 | Strip them in `OnBeforeCommandLineProcessing` |
| Dead keys reach `berilo-pinentry` (the machine has a US layout only) | 16 | Fix before landing: the master password may need them |

Not covered by this model: IME (not installed), DRM, passkeys, sync between machines, a light theme
(spec non-goals); the security of sites themselves; a compromised kernel, compositor or root.

Residual risks the author accepts by approving: T1 engine bugs between Arch updates; T4 as stated; T5
without disk encryption; T6 invented items and a fill chosen on the wrong host; frozen
revocation data between CEF updates (4.2); `rsa` timing advisories inside `rbw` with no patched release
(audit).

## 11. What the person can lower (BER-11)

The author's decision of 2026-12-25: no behaviour needs a code change, and lowering a protection is
never blocked. Each row shows its risk in orange, asks once, and is counted at the top of the settings
page with one button that restores all of them. Defaults are the values of sections 4 to 8 except P2
and P7, which are stricter than before. A test in `berilo-settings` checks that no default is a lowered value.

| Id | Setting | Default | Lowered value | What remains |
|---|---|---|---|---|
| P1 | Secure DNS | Cloudflare | Off | The network operator sees and can forge names. The person's own template must be `https:` without user information; its operator sees every name |
| P2 | HTTPS only | Ask | Allow | The network reads and changes `http:` pages. The `"No seguro"` chip and the fill rules of 7.5 stay |
| P3 | Suggestions of the search engine | Off | On | The engine gets each prefix typed in the bar. Never sent: text that reads as an address or the start of one, holds `@`, `:`, a slash or a line break, or is longer than 100 characters; nothing while a glance is open. Only DuckDuckGo, Google, Wikipedia and YouTube, without cookies. The answer is plain text, at most five lines, and is only ever searched |
| P4 | Proxy | None | Manual | The proxy sees every host and all `http:` traffic. TLS checks are unchanged. No user or password is stored |
| P5 | Address in calls | Public only | All | Sites read the local network's addresses |
| P6 | Preload links | Off | On | Connections to hosts the person has not opened; the blocker and the phishing check still run |
| P7 | Third-party cookies | Block | Allow | Cross-site tracking |
| R1 | Camera, microphone | Ask | Always | Any `https:` site records without asking; the live indicator stays |
| R2 | Notifications | Ask | Always | Any site notifies; the rate and length caps stay |
| R4 | Clipboard read | Block | Ask | A granted site reads the last copy while it has focus. A secret copied from the vault is not answered |
| R6 | Pop-up windows | After a click | Allow | Pages open tabs alone, always in the same profile, never an OS window, within the caps of 5.5 |
| C1 | Scam and malware sites | Warn | No warning | The person enters such sites unwarned. The lists still load, and the download row (D2) is separate |
| C2 | Lookalike names | On | Off | 5.2's chip is gone; punycode and the true host stay |
| C3 | Certificate errors | Local hosts | Any host | Whoever controls the network impersonates a site the person passes. Revoked, pinned-key and weak-signature errors stay final; the bar stays red and the vault does not fill |
| C4 | Remember exceptions | Until the tab closes | 7 days, always | The same certificate is accepted again on that host without the interstitial |
| C5 | Engine age notice | 6 weeks | 3 months | Known holes stay unnoticed longer |
| B1 | Blocker | On | Off | Ads and trackers load; the phishing engine is not affected |
| B2 | A list that feeds the phishing engine (uBlock badware, URLhaus, phishing filter) | On | Off | Its sites stop being warned about; the other malware lists stay |
| D1 | Several downloads in a row | Ask | Allow | A site fills the folder. The name, folder and mode rules of 5.6 stay |
| D2 | Files from dangerous sites | Stop | Warn | The file reaches the disk, 0644 at most, before the person decides. Its row is marked and never offers to open it |
| D3 | Open PDFs when done | Off | On | A site makes the default viewer parse its file. Only a file whose content and name are a PDF's, that the person started, from no listed host; never the class `Executable` |
| V1 | Lock the vault on sleep | On | Off | The vault is open after waking, within its idle time |
| V2 | Lock the vault with the session | On | Off | The vault stays open behind the lock screen, within its idle time |
| V3 | Confirm a fill | Never (author, 2026-12-31) | Never | D2 is off: a hostile server or a lookalike in the item list gets the password on one click. An item of another site still asks |
| V4 | Clear a copied secret | 30 s | Never | The password stays in the clipboard, readable by any app |
| V5 | Vault server | Bitwarden | Own | That server holds the encrypted vault and can do what T6 says. `https:` only. The connected account stays locked until the person disconnects it (7.2) |

Google Safe Browsing has no row: with the component updater off, `safebrowsing.enabled` changed nothing
(BER-11, CEF 158: in twelve minutes of use, with the address of Google's own test page among the loads,
no Google host was asked).

Geolocation (R3) and pointer lock (R5) have no row either: neither can work on this engine (BER-11, CEF
158, both granted by hand through the content setting). For a position Chromium asks only
`www.googleapis.com`, whose service refuses a request without an API key (403), and CEF ships no key.
Pointer lock fails in a windowless view with the permission granted and the page focused.

Raised values carry no risk and no confirmation: "never" for certificates and `http:`, "block" for any
kind, a full block of dangerous sites, a confirmation at every fill, the exact host in the vault.

Passkeys (5.5) have no row: without a prompt of its own in windowless mode the engine never answers. With
the refusal of 5.5 lifted (BER-11, CEF 158, headless platform, no key plugged in), `get` with and without
`allowCredentials` and `create` were still pending 35 s after a click, past their own 15 s timeout, with
no window and no event. DevTools has none either (8.1).

Fixed whatever the settings say, because the option gives the person nothing and gives a page or a
program a lot: the sandbox and every switch of 4.2's forbidden list, with no free Chromium switches;
profile isolation (4.5); no fill without a click, over `http:` or into a cross-site frame (7.5); revoked
certificates (5.4); no opening of downloaded programs and no system folders (5.6); the true host in the
bar and Escape from fullscreen (5.2, 5.3); USB, HID, serial and file system write (5.3); lists that inject
code (5.7).
