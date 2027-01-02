# Berilo extras: design and security design

Date 2027-01-01. Status: **approved by the author on 2027-01-01**, with the recommended answer to E1-E4. Plan:
[`2027-01-01-berilo-extras-plan.md`](../plans/2027-01-01-berilo-extras-plan.md).

Twelve functions in three deliveries. Threat model:
[`2026-12-20-berilo-threat-model.md`](2026-12-20-berilo-threat-model.md); each delivery writes its part of
section 3 below into it. Where this document changes a rule of the threat model, approving it is the
decision the threat model asks for.

Approved visuals (author, 2027-01-01): <https://claude.ai/artifact/HET2bzqYEdAVFbWQ3WuREp>, source and variants in
`CODIGO/docs/planes/2027-01-01-berilo-extras-artefactos.md`. Feasibility:
`CODIGO/docs/estudios/2027-01-01-berilo-extras-estudio.md`; probes in `CODIGO/spikes/2027-01-01-berilo-extras/`.

Built on what BER-29 leaves: `berilo-zoom`, `engine/src/cef/confined.rs` (hidden views with no network),
threat model 6.5, the viewer's message checks.

## 1. Decisions for the author

| Id | Decision | Recommended | Otherwise |
|---|---|---|---|
| E1 | Third-party files (3.1) copied into the repository, exact bytes, about 7.2 MB, 5 MB of them the translation engine | Vendor all; nothing executable is ever downloaded | The engine is downloaded with the first model: smaller repository, a second download path that runs code |
| E2 | Berilo's own isolated world in every page (3.2) needs DevTools calls the threat model forbids | Allow them from one module, closed list | No cookie rejection and no page translation |
| E3 | Language of a page for `"traducir siempre"` | The page's `lang`; `whatlang` (new Rust dependency, MIT) when it is missing or the text disagrees | `lang` alone: a page without it is never offered |
| E4 | Floating video needs a second layer surface in the toolkit (`celestina-wayland`, `celestina-app`) | Do it in delivery C | Drop function 9 |

## 2. Behaviour

Only what the artifact does not say.

| N.º | Decision |
|---|---|
| 1 | The page script takes the keys (capture phase, trusted events, before page scripts): no key while the focus is in an editable, with Ctrl, Alt or Logo, or with no video in the frame. Video: fullscreen one, else under the pointer, else largest playing, else largest. Steps 0.25, 0.25–4.0. Capsule: native, placed by a reported rectangle clamped to the page |
| 2, 3 | `F C G Esc` are Berilo's keys while a viewer is open, as `+ −` are. Save is a download under 5.6 with the page's session. Copy image is `DownloadImage`; GIF and video copy the address. `blob:` cannot be saved |
| 4 | Native grid. The page script only lists `(url, width, height)`; thumbnails come from `DownloadImage` (256 px). Filter 600 px. Destination `<downloads>/<site>`, ASCII registrable domain |
| 5 | 3.3 |
| 6 | Readability runs in the isolated world over a clone; the article is drawn over the page in a shadow root by the same world. The URL does not change. Appearance card is native; Esc or `Ctrl+Alt+R` leaves. Button only where `isProbablyReaderable` |
| 7 | 3.4 |
| 8 | Window only; the page takes no part. A right press on the page is held: 16 px of travel makes it a gesture and the page never sees it; a release before that sends press and release, so the menu and the page's `contextmenu` come on release. Gestures and arrows as the artifact; on by default, one global switch |
| 9 | 3.6 |
| 10 | 3.5 |
| 11 | 3.7 |
| 12 | The off-screen view is made as tall as the page for the shot (at most 16 000 px of the picture), the last frame kept on screen and input held, then `Page.captureScreenshot` of the view and all back. Chromium's PNG is written untouched into Selenita's capture folder (`O_EXCL`, cap 64 MiB), then `selenita --open-capture <path>` |

## 3. Security design

### 3.1 Third-party code and data

Everything is pinned in the repository under a `third-party/` folder with its licence; no rule, script or
catalogue updates itself. An update is a maintenance unit that reads the diff.

| What | Version | Size | Licence | Runs in |
|---|---|---|---|---|
| Consent-O-Matic engine, `rules-list.json`, `rules/` | commit `8ca8500d26434c586039e126ad091e1bfccd205d` | 82 KB + 1.9 MB | MIT | Isolated world |
| Readability (`Readability.js`, `-readerable.js`) | tag `0.6.0`, `04fd32f72b448c12b02ba6c40928b67e510bac49` | 95 KB | Apache-2.0 | Isolated world |
| `bergamot-translator.wasm` / `.js` | v0.6.0; SHA-256 `a3a89d9a…c2dc` / `faff1ef6…b47d` | 4.96 MB / 100 KB | MPL-2.0 | Translator view |
| Model catalogue (names, sizes, SHA-256; no model) | Firefox remote settings `translations-models`, dated | < 100 KB | MPL-2.0 models | Read by Berilo |
| SponsorBlock | service, nothing vendored | — | CC BY-NC-SA 4.0 | Fetched by Berilo |

Berilo is GPL-3.0-or-later: MIT, Apache-2.0 and MPL-2.0 are compatible. SponsorBlock's data licence asks for
attribution and no commercial use; the settings row names it and Berilo is not sold.

### 3.2 Isolated world and its channel (built once, in B; used by 5, 6, 10)

A new engine module is the only code that sends these DevTools calls. `Engine::cdp` does not expose them.

| Call | Bound |
|---|---|
| `Page.enable` | none |
| `Runtime.addBinding` | one name, `executionContextName` = Berilo's world; sent again at each navigation, since without `Runtime.enable` a new document has no binding |
| `Page.addScriptToEvaluateOnNewDocument`, `Page.removeScriptToEvaluateOnNewDocument` | `worldName` = Berilo's world; source compiled into Berilo |
| `Target.setAutoAttach` (`flatten`, `waitForDebuggerOnStart`, iframes only), `Runtime.runIfWaitingForDebugger` | every attached target is resumed, also when arming fails, within 1 s |
| `Runtime.evaluate` | `contextId` a `Runtime.bindingCalled` of that session carried since its last navigation; expression is one fixed receiver call with a `serde_json` string. Never page text as code |
| `Page.getLayoutMetrics`, `Page.captureScreenshot` | function 12 only; the screenshot without `captureBeyondViewport`, which repeats the view (measured 2027-01-01): the view is enlarged instead, threat model 6.11 |

No debugging port or pipe; 4.2 and `no_remote_debugging` stay. `Runtime.evaluate` in a page's main world,
`Runtime.enable`, `Browser.*`, `Network.*`, `Security.*`, `Page.setBypassCSP` stay forbidden. Function 9 adds
one call, 3.6.

Messages from the world are hints, as 6.1: accepted because they came on the binding in that session, which
CEF puts only in contexts of Berilo's world; closed set, strict JSON, at most 256 KiB, 100 a second a frame. A
compromised renderer can say anything, so nothing it says grants more than what the function already does for
that tab.

Context numbers are integers that start again when a page changes process. So every stored number is dropped
at each navigation of its frame (all of the session's when unsure), a message goes only to a document that
has said hello since, no message carries a secret, and the receiver's name is random in each run. What
remains is in the threat model, 6.7.

Isolation, proven by the spike and repeated as harness tests: the page sees neither the world's variables nor
the binding; the page's patched prototypes do not reach the world; a cross-site and a nested frame are armed.

**Gate, closed 2027-01-01.** `Runtime.enable` is never sent (the author's decision). Measured on CEF 158: with
it a page sees `Error.prepareStackTrace` run for `console.debug(new Error)`, more reads of an error's
`name`, and `console.debug` of large objects four times slower; without it, none of that.

### 3.3 Cookie notices

- On by default, one switch, plus off per site from the shield.
- Runs in the top frame and in frames whose host is on the house list of consent platforms; nowhere else.
- Order: the platform's explicit reject button (house list), then the pinned rules in `rechazar`.
- Guard, in house code around the vendored engine (the files are not edited): a click whose target reads as
  accepting (house word list) is refused; a save click needs every optional toggle read as off first. A
  refused click ends the run as `"fallo"`.
- Pay-or-accept walls are recognised and not touched.
- Result: the engine's "done" is not a result. Berilo reads the stored consent itself, in the browser process,
  from the cookie manager (OneTrust, Cookiebot, Didomi, CookieInformation, TCF), with a bounded parser.
  States: rejected and checked; not checked; failed (acceptance stored: orange dot and one 6 s capsule);
  pay or accept; rejecting. Never "rejected" without a read.
- A script click is not trusted input: it grants no gesture, pop-up or permission.

Residual: a changed site can still end up accepted; it is shown when its storage is one Berilo reads, and is
`"sin comprobar"` otherwise. A hostile page can imitate a platform and have its own elements clicked.

### 3.4 SponsorBlock

- Off from the factory. On: only for YouTube watch pages, video id read from the committed URL.
- `GET https://sponsor.ajay.app/api/skipSegments/<first 5 hex of SHA-256(id)>?categories=["sponsor"]&actionTypes=["skip"]`
  in the global context (no cookies or credentials, the person's proxy and DNS), 5 s, 1 MiB, no redirect off
  the host. Only the exact id is taken; times are finite, ordered and inside the video.
- Cached in memory for the run; nothing on disk.

Residual: the service learns this address, the time and a 5-character prefix. It can make a video skip.

### 3.5 Translation

- The engine runs in a third confined view (6.5's proxy and refusing handler, no bridge, no package). Engine,
  glue and model bytes go in by process message from Berilo, so the view needs no request at all. One view,
  closed after 2 minutes idle.
- The world script collects text blocks, visible first; never values of fields, passwords, or editable
  content. Text goes to the translator view and back; nothing leaves the machine.
- Output is hostile: parsed inertly, and only its text is moved into the page's existing nodes. No element or
  attribute is created from it.
- Models only after a card with the size and the person's yes. Host fixed to
  `firefox-settings-attachments.cdn.mozilla.net`, `https`, global context, no redirect to another host, read
  capped at the catalogued size, SHA-256 checked before the rename, and again at load. Kept in
  `~/.local/share/berilo/traduccion/` (0600).
- A rule `"traducir siempre"` added with its download is the consent for that retry; no other download is
  automatic.
- Rules and `"No ofrecer nunca"` are settings the person wrote; they are stored per profile.

Residual: the site sees its text replaced and can read the translation. The CDN learns which language pair.

### 3.6 Floating video

- `documentPictureInPicture` only. Berilo tells a PiP pop-up by `disposition=11`; it is adopted when the
  person asked from Berilo's button or menu within 2 s, or, for the site's own button, within 1 s of real
  input (5.5). Else closed. One at a time.
- The request from Berilo's button is `Runtime.evaluate` with `userGesture` in Berilo's world: a press the
  person made on a Berilo control, lent to one fixed call.
- Layer `Overlay`, no keyboard; Berilo sets size (480×270, at most 960×540) and position, and draws the
  controls and the site's name over it. The page can neither move nor resize it. Session lock covers it.
- A cross-site frame's video uses fullscreen into that view. The tab stays visible to CEF and is never
  discarded while it floats. Navigation, close or crash of the tab closes it and returns the video.

**Gate, closed 2027-01-01.** Both work in CEF 158, headless harness: the request from the isolated world opens
the window and moves the video there and back; a cross-site frame's video fills its view at 480×270.

### 3.7 Send to the phone

- Magnetita gains `SendText(device_id, text)` on `org.celestina.Devices1` (additive, 4096 B, the wire bound), sent as the
  existing `ShareText`; Android already puts it on the clipboard. No Android change.
- Only from a native menu row. An address is `http(s)` without credentials. An image is downloaded under 5.6
  into `~/.cache/berilo/telefono/` and sent with `SendFileUri`; the file is removed after an hour or at exit.
- Any process of the user can already call the interface (T4).

### 3.8 Gallery, capture, save

Page-given addresses are `http(s)`, at most 500, 4096 B each; each download takes 5.6's name, class, malware
list and `O_EXCL` rules, and a gallery keeps only answers with an image type. One press starts a gallery and
names the count and the folder. Berilo decodes none of it. Selenita opens only a regular `.png` inside its
capture folder, not a link.

### 3.9 New rows of T-table

| Threat | Control | What remains |
|---|---|---|
| Vendored rules or engine gone bad | Pinned commit, diff read at update, isolated world, click guard | A bad pinned version clicks or reads what the pages show, with no way to send it but through the page |
| Model or engine file tampered | SHA-256 at download and load; view with no network | Wrong translations |
| Page abusing the new messages | Closed set, caps, gestures as 6.1 | It can trigger its own function |
