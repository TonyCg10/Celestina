# The third wave of shell improvements — design

- **Date:** 2026-12-04
- **Units:** Celestina `CEL-I-042` to `CEL-I-047` (cel-tracks), Melibea `U11`, style `STYLE-ICONS-7`, documents `CEL-TRACKS-DOCS-30`
- **Approved preview:** `previews/2026-12-04-tercera-ola/index.html` (outside the repository, in `/home/toni/CODIGO/previews/`; published privately as https://claude.ai/artifact/EJvocnJtAKDQt8CwA4urBc), approved by the author on 2026-12-04: removable storage variant A (own piece and sheet), updates variant B (in the session menu), unresponsive windows variant A (a persistent notice), the keyring card as shown
- **Research note:** `side-session-notes/local_306a3d35-.../tercera-ola-hallazgos.md` (summarized under "What exists")

## Intent

The author chose this round on 2026-12-04 from the ideas proposed before: five things a desktop shell is expected to do that Celestina does not yet do, each in the shell's own style, so no GNOME or GTK piece shows up in the session.

1. A USB stick or an external disk is mounted when plugged in, announced, and ejected from the shell.
2. The applications of the last session come back after a login, on their workspaces.
3. The keyring's password prompt is the shell's card, like the polkit prompt, instead of `gcr-prompter`.
4. The shell says when CachyOS has updates. It never updates by itself; it opens a terminal where the author runs `paru`.
5. A window that stops answering is announced with the choice to wait or to force it closed.

Success: the author sees each of these in his live session and none of them needs a GNOME helper.

## What exists

- **Host:** `udisks2` 2.12 runs (`udisksd`). `gnome-keyring-daemon` 51.1 runs with the `secrets` and `pkcs11` components; `/etc/pam.d/greetd` unlocks the `login` keyring at login (`pam_gnome_keyring.so`, `auto_start`), so today the keyring prompt shows only in rare cases (a new keyring, a password change, a keyring other than `login`, an application asking to confirm). `gcr` 3.41 and `gcr-4` 4.4 are installed; `org.gnome.keyring.SystemPrompter.service` activates `gcr-prompter` (GTK). `pacman-contrib` (`checkupdates`, 0.6 s, no root) and `paru` are installed; `paru -Qua` lists every VCS package (`-git`) as `latest-commit`. The default handler of `inode/directory` is Siderita.
- **Autostart already works.** `niri.service` wants `xdg-desktop-autostart.target`, so systemd's generator starts `~/.config/autostart` and `/etc/xdg/autostart` entries as `app-*@autostart.service` (Blueman runs this way today). Nothing is built for autostart; entry 2 is only the restore.
- **Shell:**
  - Polkit agent: system bus, no object server, a 440 px card on a dimmed overlay, a secret field with one dot per character (`src/polkit/view.rs`), the secret moved and never copied (`celestina_ui::Secret`), the process made non-dumpable while a prompt is up (`src/polkit/dumpable.rs`), and `PromptHost` for surfaces and keyboard. `src/polkit/state.rs` is bound to polkit's request types.
  - Shell-owned notices: `Incoming` posted with `NotificationsCommand::Post` (`src/app.rs`, only polkit uses it). Actions are drawn, but invoking one only emits the D-Bus `ActionInvoked` signal: the loop never learns which action of its own notice was chosen.
  - Bar pieces: `Piece::bar` returning `None` hides a piece; a piece opens a sheet through `PieceAction::Sheet` (pattern: `src/pieces/screenshot.rs`, `src/session_menu/`). The session menu is 240 px wide.
  - System-bus workers: `src/connectivity/power.rs` (UPower, `NoAutoStart`, a `Worker`, polling with back-off).
  - Launcher: `src/launcher/spawn.rs` starts programs with `setsid -f`; the terminal is `kitty -e`.
  - The niri provider (`src/providers/niri.rs`) drops the window `pid` that niri sends, and has no close request. Closing exists only for minimized windows, through Melibea.
- **Melibea** (`/home/toni/CODIGO/NIRI-MELIBEA`, main 913b9222): no `xdg_wm_base` ping is sent. smithay 0.7 (rev 54cf9c10) offers `ShellClient::send_ping`, `XdgShellHandler::client_pong` (empty by default) and no timeout: the compositor keeps the timer. `Action::CloseWindow { id }` exists (it sends `close`, which a hung client ignores). The IPC `Window` carries `pid`, `app_id`, `workspace_id` and `layout.pos_in_scrolling_layout`; window rules place by workspace name or output, not by column; `Spawn` takes no workspace.

## Approaches considered

- **Removable storage.** (a) The shell mounts on plug and announces (chosen by the author); (b) announce only and mount on a click; (c) a piece only, no notice. The shell talks to `udisks2` on the system bus; mounting as the user is allowed by udisks' polkit rules for the active session, and when it is not, the shell's own polkit agent asks.
- **Restore.** (a) Applications back on their workspace, column and width approximate, shell only (chosen); (b) exact columns and widths with a new Melibea request; (c) relaunch only; (d) park it.
- **Keyring prompt.** Park it (recommended, since PAM unlocks `login`) or build it; the author chose to build it.
- **Updates.** What is counted: official repositories and AUR without VCS packages (chosen); repositories only; everything with Flatpak. Where it shows: (A) its own piece, (B) a dot on the session piece and a row in the session menu (chosen), (C) a daily notice.
- **Unresponsive windows.** Detection has one sound place, the compositor (only it sees the client's `pong`), so Melibea pings and the shell shows. Shape: (A) a persistent notice (chosen), (B) a centered modal card, (C) a dimmed window with a capsule drawn by Melibea.

## The design

Copy is Spanish and lives in `src/copy.rs`; the strings below are the preview's.

### CEL-I-042 — notices of the shell with their own actions

- A shell-owned notice may carry actions whose choice comes back to the loop: `Incoming` gains an origin owned by the shell (call: a small tag enum, one variant per producer, never a closure across threads), and `Invoke(id, key)` on such a notice sends a `Message` to the loop instead of (or besides) the D-Bus signal. Closing or expiring the notice is reported the same way.
- A notice may be **persistent** (no timeout) and may update in place (same id: the summary, body and actions change, a spinner may replace the actions). A notice may mark one action as **danger** (the red button of the preview, from the `danger` token; today every notice button is neutral).
- Invisible on its own except for the two new looks (danger button, spinner), both in the preview. Prerequisite of CEL-I-044 and CEL-I-045.

### CEL-I-043 — updates in the session menu (variant B)

- A worker counts pending updates without root: `checkupdates` (exit 2 means none) and, when `paru` is present, `paru -Qua` without VCS packages (names ending in `-git`, `-svn`, `-hg`, `-bzr`, `-cvs`, `-darcs`, and any `latest-commit` line). Each run is bounded (120 s), at low priority (`nice`), and its output is parsed, never shown raw.
- When: 2 minutes after the shell starts, then every 6 hours, after a resume, and again when `/var/lib/pacman/local` changes (the author updated; inotify, debounced 10 s). Opening the list when the last check is older than 1 hour starts a check and shows the old list meanwhile.
- The session piece shows the attention dot (7 px, as the notifications piece) while the count is above zero. The session menu gains a row `"14 actualizaciones"` (hidden at zero) that opens a step of the menu, which widens from 240 to 420 px: one row per package (name, old → new version, origin `repo` or `AUR`), a line with the age of the check, and the button `"Actualizar en terminal"`, which runs `kitty -e paru` through the launcher and closes the sheet. Error state: `"Sin conexión: no se pudo comprobar"`, with the last good list kept.
- Never runs `sudo`, `pacman -Sy` or anything that writes to the system; `checkupdates` syncs into its own temporary database.

### CEL-I-044 — removable storage (variant A)

- A system-bus worker follows `org.freedesktop.UDisks2` (`ObjectManager`, `InterfacesAdded` and `InterfacesRemoved`). A device counts when its block is not a system device (`HintSystem` false, `HintIgnore` false), its drive is removable or on USB, and it carries a filesystem. Internal disks never count.
- **On plug** (a device that appears after the shell started; call: nothing is mounted at the shell's start, to avoid surprises after a login): mount it as the user (`Filesystem.Mount` with no options, so udisks picks `/run/media/<user>/<label>`), then post a persistent notice `"USB de 32 GB"` / `"Montado en /run/media/toni/KINGSTON"` with `"Abrir"` (opens the mount point with the `inode/directory` handler, Siderita) and `"Expulsar"`.
- **Eject:** unmount every mounted filesystem of the drive, then `Drive.PowerOff` when the drive can be powered off (`Drive.Eject` for optical media). The notice shows a spinner, then `"Ya puedes quitarlo"`. A busy device (`org.freedesktop.UDisks2.Error.DeviceBusy`) gives `"No se puede expulsar: hay archivos abiertos en KINGSTON"`. An unknown filesystem gives `"Formato no reconocido"`. An encrypted device is announced as encrypted and is not unlocked (call: unlocking is a later entry, after CEL-I-047's card exists).
- **Piece `storage`** in `bar.end`, visible while at least one counted device is mounted, glyph `usb` or `hard-drive`; its sheet lists each device (name, size, a used-space bar, an eject button) and an `"Abrir"` row; states as in the preview: one stick, a stick and a disk, ejecting, busy.
- A device pulled out without ejecting just disappears (udisks cleans up); no warning in this unit.
- Icons `usb` and `eject` are new: they land first in the style unit.

### Melibea U11 — ping and the unresponsive flag

- Melibea pings the client of the focused toplevel every 2 s while it is focused, and the client of any toplevel that receives a close request; a client that has not answered a ping within 5 s is **unresponsive** until its next `pong`. The state lives per client (smithay `ShellClient` user data); `client_pong` clears it.
- The IPC `Window` and `MinimizedWindow` gain `is_unresponsive: bool` (`#[serde(default)]`, the `is_suspended` pattern), sent through `WindowOpenedOrChanged` when it changes. A stock niri never sends it, so the shell sees `false`.
- Melibea does not kill anything and does not disconnect the client.

### CEL-I-045 — the unresponsive notice (variant A)

- The niri provider keeps the window's `pid` and the new flag. When a window becomes unresponsive the shell posts a persistent notice `"Firefox no responde"` / `"Puedes esperar a que vuelva o forzar el cierre; perderás lo que no hayas guardado."` with `"Esperar"` and `"Forzar cierre"` (danger). It goes away by itself when the window answers again or closes.
- `"Esperar"` dismisses it; the same window is announced again only after it has answered and hung again.
- `"Forzar cierre"`: the shell checks that the pid is a process of the session's own user and is neither the shell, its parent, Melibea, PID 1, nor a session leader; sends `SIGTERM`, waits 3 s, then `SIGKILL`; the notice shows a spinner meanwhile. Without a usable pid the notice says `"No se pudo cerrar Firefox"` and offers only `"Descartar"`.

### CEL-I-046 — restore the last session (variant: applications on their workspace)

- The shell keeps a snapshot in `$XDG_STATE_HOME/celestina/session.json`: per workspace (output name, index, name if any), the windows in column order, each with `app_id`, the desktop id it resolves to, and `is_floating`. Written on window changes (debounced 2 s) and on log out; written atomically.
- On the first start of the shell in a session (call: the niri session has no windows yet and the snapshot is newer than the last start), the shell relaunches one instance of each restorable desktop entry, then, for 30 s, moves each new window of that `app_id` to its recorded workspace in recorded order (niri IPC `MoveWindowToWorkspace` by window id). Applications that restore their own windows (browsers) are matched window by window as they open; extra windows stay where they open.
- Not restored: windows with no desktop entry, entries started by XDG autostart, the shell's own windows, and entries with `Terminal=true`. Columns and widths are approximate. A setting `session.restore` (default on) in `shell.json` turns it off.
- No visible surface; no preview.

### CEL-I-047 — the keyring prompt

- The shell owns `org.gnome.keyring.SystemPrompter` on the session bus and serves gcr's prompter protocol (`org.gnome.keyring.internal.Prompter`, with the callback interface the daemon exports), so `gnome-keyring-daemon` asks the shell. If the shell is not running, D-Bus activation still starts `gcr-prompter`: the fallback is today's dialog.
- The password travels from the shell to the daemon through gcr's secret exchange (Diffie–Hellman, then AES), implemented in the shell; the plan fixes the exact group, key derivation and padding from gcr's own source and pins them with known-answer tests.
- Only the daemon may drive the prompter: calls whose sender is not the owner of `org.gnome.keyring` are refused.
- The card is the polkit card's look (approved): title, message, the secret field, an optional checkbox (gcr's choice, `"Desbloquear automáticamente al iniciar sesión"`), a second field for a new password with `"Las contraseñas no coinciden"`, the warning for an empty new password, `"Contraseña incorrecta. Escríbela de nuevo."`, a checking state, and the buttons the daemon names. The checkbox and the second field are new widgets of the card.
- The rules of the polkit prompt hold: the secret is moved and never copied, never enters `Message`, is zeroed after the exchange; the process is non-dumpable while a prompt is up; the keyboard is held exclusively; nothing is shown while the session is locked (the request waits).

## Order and dependencies

By the tracks' rule (small and safe first, then large):

1. `STYLE-ICONS-7`: `usb`, `eject`, `package`, `hourglass`.
2. `CEL-I-042` (notice actions), then `CEL-I-043` (updates). Small; one session.
3. `CEL-I-044` (removable storage). Needs 1 and 2.
4. Melibea `U11`, then `CEL-I-045` (unresponsive). Needs 2 for the notice.
5. `CEL-I-046` (restore). Independent.
6. `CEL-I-047` (keyring). Independent; security unit.

Steps 3, 4, 5 and 6 can be built in parallel in their own worktrees; they land one at a time, and the later landing merges the ledger and `VALIDATION.md` rows by rebuilding them from `main`.

## Constraints

- Tests never write to the real NetworkManager, BlueZ, PipeWire, udisks or keyring: workers are tested against fakes (`crates/celestina-fake-system` or a private bus with `dbus-run-session`), and nests run with `dev-session.sh --own-bus`. Nothing runs `celestina` or `celestina-lock` against the live session, nothing touches `/etc`, and no test mounts or powers off a real device.
- CEL-I-047 and the force close of CEL-I-045 are security paths: up to three review rounds with another model. CEL-I-044 eject is a data path: a device is powered off only after every filesystem is unmounted.
- The light lane applies: one smoke (the landing's), the author tries the look live, nests only when a unit needs them.

## Left to the builder

- The exact shape of the notice origin and its `Message`.
- The parsing details of `checkupdates` and `paru -Qua` output, pinned with recorded samples.
- The udisks properties that decide "counted" on the author's own stick and disk (record them once, read-only, with `udisksctl dump`).
- Melibea's ping timer placement (the calloop timer in `niri.rs` or the focus path).
- The desktop id resolution for restore (the launcher's index is the candidate).
- The gcr protocol's property names and the exchange parameters, read from gcr 3.41's source.

## Pending, not in this wave

- Unlocking an encrypted removable disk with the keyring card: closed by the author on 2026-12-05.
- Restoring exact columns and widths (needs a Melibea request): closed by the author on 2026-12-05.
- Counting Flatpak updates: still wanted; the author asked on 2026-12-05 for its own session, with
  other improvements to the updates step.
