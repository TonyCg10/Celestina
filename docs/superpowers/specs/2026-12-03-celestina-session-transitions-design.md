# Session transitions and synchronized wake — design

- **Date:** 2026-12-03
- **Units:** Celestina `CEL-D-040` to `CEL-D-043` (cel-tracks), Melibea `U07` and `U08`, documents `CEL-TRACKS-DOCS-29`
- **Approved preview:** `previews/2026-12-03-transiciones-sesion/index.html` (outside the repository, in `/home/toni/CODIGO/previews/`), approved by the author on 2026-12-03: variant A (fade to black) for suspend, power off, reboot, log out and the greeter hand-over; variant C (blur) for lock and unlock; "synchronized" on wake
- **Research note:** `side-session-notes/.../session-motion-monitor-sync-findings.md` (summarized under "What exists")

## Intent

The author, 2026-12-03: suspend, power off, the greeter and the lock have no transitions, "muy plano". And on wake each of his three monitors (DP-1 3840×2160 at 1.5, DP-2 1920×1080, HDMI-A-1 1920×1080) shows its picture at its own moment; he wants them to come on and go off together when possible.

Success: every change of session state passes through black or through a blur instead of a cut, and after a suspend, a login or a logout no monitor shows content before the others do.

## What can and cannot be done

- **Cannot:** make the panels give a picture at the same instant. Each panel retrains its DP or HDMI link at its own pace (one to several seconds), and after S3 the kernel (amdgpu) powers the CRTCs, not niri. One joint atomic commit would not change the panel's own delay.
- **Can:** keep every output black until the last one is ready, then fade all of them in together. "Ready" is indirect: the output's first completed page flip after the wake or modeset, plus a fixed margin. The slowest panel sets the pace; the others wait in black.
- **Power off together:** already the case (niri clears every surface in the same tick); when each panel enters standby is the panel's.
- **Greeter ↔ session:** two compositors. The greeter's niri (`/usr/bin/niri`, stock) exits and the session's Melibea starts, with a modeset of every output in between. No crossfade is possible across it; each side fades to or from black, and the gap between them is black.
- **Power off and reboot:** animated up to black; firmware and the board's logo afterwards are out of reach.

## What exists

- Melibea (`/home/toni/CODIGO/NIRI-MELIBEA`): `src/ui/screen_transition.rs` (a captured frame fading out over 500 ms after 250 ms, every output with one shared start time; `Niri::do_screen_transition`, `niri.rs` around 6462); blur already used for glass; fork IPC actions the shell sends as raw JSON (`SetMinimizeDropAnchor`). It does not listen to `PrepareForSleep` (only `LidClosed`, `src/dbus/freedesktop_login1.rs`); after S3 it sees udev events and failing flips, which U02 recovers. `set_monitors_active(true)` does nothing; each output modesets on its first queued frame. An output with no damage never flips, so a dead CRTC behind a static picture is not noticed (the journal of the 2026-12-03 17:04 wake shows DP-1 and DP-2 recovering only when the author's manual black overlays went away).
- Celestina: `src/lock/sleep.rs` holds a logind delay inhibitor and locks before sleep; idle sends `NiriRequest::PowerOffMonitors`; nothing happens on wake. The lock (`crates/celestina-lock`) has no motion by design ("a cut to black"); the greeter has an `Entering` phase that holds the card 600 ms and then fades it.
- `~/.local/libexec/niri-blackout` is the author's manual OLED guard (Mod+1/2/3), unrelated; it stays.

## Approaches considered

1. **Shell only.** The shell draws black layer surfaces and fades them. Rejected: the session lock draws above every layer surface, so on wake (always locked) the shell cannot cover the lock; and only the compositor knows when each output has flipped.
2. **Compositor owns black, clients own their content (chosen).** Melibea owns a session-wide black veil with a synchronized fade-in, a fade-out on request, and the crossfade at lock and unlock. Clients animate only their own pictures (the lock's prompt, the greeter's card). Reason: it is the only layer that sits above the lock and sees every output's flips.
3. **Joint atomic modeset in smithay.** Rejected: large change to the DRM backend, and it does not move the panels' own delays.

## The design

Durations and curve from `celestina-style/tokens.toml`: leaving 350 ms (`motion.slow`), arriving 500 ms (`motion.ceiling`), curve `curveStandard` (0.22, 0.25, 0, 1). Reduced motion: every transition is a cut to black and a cut back, no blur, no scale; the synchronized wait stays (it is not motion).

### Melibea U07 — the veil and the synchronized wake

- A global veil state per session: `Clear`, `FadingOut(start)`, `Black`, `Waiting { since, ready: set of outputs }`, `FadingIn(start)`. Drawn as an opaque black element above everything, the session lock included, on every output, with one shared alpha.
- **Fade out on request:** a new fork IPC action `VeilOut` (no arguments) fades every output to black over 350 ms and stays black; a reply says it was accepted. A second request while black is a no-op.
- **Sleep and wake:** Melibea subscribes to logind `PrepareForSleep`. `true` → `FadingOut` from `Clear`, and nothing when the veil is already fading out or black, so the shell's own `VeilOut` is never cut short (call: Melibea takes no delay inhibitor of its own; the shell's inhibitor already holds the sleep until its fade and lock are done, and without the shell the fade simply may not finish before S3). `false` (resume) → `Waiting`. Activating the session (VT switch back), startup, and turning the monitors back on after `power-off-monitors` (idle; `activate_monitors`) also enter `Waiting` (the author's answer of 2026-12-03: the idle wake waits too). Input is not held while black: the key or click that wakes still reaches the focused client.
- **Taking the session lock does not touch the veil:** a `Black` or `FadingOut` veil stays as it is while the lock appears under it (the suspend path locks after `VeilOut`). Only `Clear` lets U08's crossfade show.
- **Leaving `Black` without a resume:** `Black` lasts at most 8 s of awake time (monotonic; S3 does not count), then the veil fades in. It covers a refused or inhibited suspend, a failed power off or log out, and a shell that died after `VeilOut`. `VeilIn` ends it at once.
- **Who may ask:** `VeilOut` and `VeilIn` come over niri's IPC socket, which only the session's own user reaches; that user can already power the monitors off or quit niri, so the veil adds no new power. The 8 s cap bounds a stuck or hostile request.
- **Ready:** an output is ready at its first completed page flip after entering `Waiting` (U02's recovery included). On entering `Waiting`, Melibea queues a redraw of every output, so a static output flips and a dead CRTC is detected and recovered (fixes the 17:04 case).
- **Fade in:** when every connected, enabled output is ready, wait a margin (default 300 ms) and fade in over 500 ms with one shared start time. A timeout (default 6 s from entering `Waiting`) fades in whatever is ready, so a panel that never answers does not keep the others black. Outputs that appear later join without a fade.
- **IPC `VeilIn`:** fades in now (used by the shell's watchdog and by tests). Config (`melibea {}` block or the fork's existing extension point): margin, timeout, and `off` to disable the veil.
- **Startup:** Melibea starts in `Waiting` and also waits for the shell: the shell sends `VeilIn` once its bar has been presented on every output; without it, a 3 s cap after the outputs are ready (call: an explicit signal instead of guessing which surface is the bar).

### Melibea U08 — lock and unlock crossfade (variant C)

- **Unlock timing:** the capture happens when the lock is released (`unlock_and_destroy`), and the fade does not hold input: the desktop takes input from the first frame of the fade.
- **Lock:** when a session lock is acquired, capture the current frame of every output (the `screen_transition` path) and draw it over the lock surface, blurring from 0 to the lock backdrop's radius and fading out over 350 ms. The lock's own backdrop is the blurred wallpaper, so the desktop reads as blurring into it.
- **Unlock:** when the lock is released, capture the lock's last frame and fade it out over 500 ms over the desktop (the blur sharpens into the desktop).
- Both share U07's alpha machinery; the veil, when black, stays above them.

### Celestina CEL-D-040 — fade before sleep, power off, reboot and log out (variant A)

- Before suspend (inside the existing delay inhibitor, after `PrepareForSleep(true)`): send `VeilOut`, wait for the reply plus 350 ms (bounded, 600 ms), then lock and release the inhibitor as today. The lock's ordering and fail-closed rules do not change: a failed or missing veil never delays the lock past its current bound.
- Power off, reboot, log out from the session menu: `VeilOut`, then the logind call or `Quit` after 350 ms (bounded).
- On a stock niri (no fork action), the shell skips the veil: today's behaviour.

### Celestina CEL-D-041 — the lock's prompt (variant C)

- The lock animates only its prompt: on first show the prompt rises 6 px and fades in over 350 ms after the compositor's crossfade. The black cover and the fade-to-black-when-idle stay cuts.
- On success the lock does not animate: it unlocks at once, as today, and U08's compositor fade (500 ms) carries the exit; input goes to the desktop from that fade's first frame (call: the unlock is never delayed by motion).
- Lock rules stand: the prompt's input is live from the first frame, no secret is drawn.

### Celestina CEL-D-042 — the greeter (variant A, client side)

- The greeter runs under stock niri, so it does everything itself: start with its surfaces black, wait until each output's surface has received its first frame callback plus 300 ms (cap 6 s), then fade in over 500 ms together (the synchronized wake for the login screen).
- On a successful login, replace the 600 ms hold and the card fade with: card fades over 350 ms, then the whole surface fades to black over 350 ms before the greeter hands over to greetd. Failure paths keep today's behaviour.

### CEL-D-043 — closed

Was kept free for a corrective unit of this series (for example tuning the margin after the author's measurement). The author closed it on 2026-12-05 without such a unit; the id stays unused.

## Order and dependencies

1. Melibea U07 (veil, wake, IPC). Independent of Celestina.
2. CEL-D-042 (greeter) — independent of Melibea; can run in parallel with U07.
3. CEL-D-040 (shell) — needs U07's IPC action names fixed in U07's plan.
4. Melibea U08 and CEL-D-041 (lock) — after U07.

## Constraints

- Critical layer: the lock, the greeter and `src/lock/sleep.rs` are security paths: up to three review rounds with another model, no passwords in command lines or logs, no live PAM, rehearsals only (`lock-rehearsal.sh`, `greeter-rehearsal.sh`). Nothing touches `/etc`, greetd or the live niri; Melibea is tested in nested niri and installed with `scripts/install.sh` only with the author's word; it counts from the next login.
- No transition exceeds 500 ms; none may delay the lock taking the screen before sleep, or the unlock.
- The veil must never leave the session black: timeout, `VeilIn`, and a reset when the session lock or a VT switch occurs.

## Left to the builder

- The exact form of Melibea's config keys and IPC replies.
- How to detect "first completed flip" per output in `tty.rs` (U02's flip path is the candidate) and in the winit backend for nests.
- The blur radius of U08 (match the lock backdrop's look; measure in a nest).
- Whether the greeter's first frame callback is a sound "ready" signal under stock niri, checked in a rehearsal.
