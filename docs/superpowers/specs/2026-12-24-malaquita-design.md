# Malaquita design: the suite's software store and update centre

Status: draft for the author's approval, 2026-12-25. Size: a project in two repositories: two code deliveries
(E1 in Calisto, E2 in Celestina, E1 lands first) plus one local pacman package the author builds. Replaces Shelly
3.4.3 (CachyOS, GTK4). The second landing is the author's choice of 2026-12-25 ("aprobar sin terminal").

Approved look: the preview approved on 2026-12-24 (`/home/toni/CODIGO/docs/planes/2026-12-24-malaquita-preview-artefactos/`,
decisions in `2026-12-24-malaquita-preview-resumen.md`). It is the reference for the implementation and the final review.

Where this document goes: it stays here until approved; with the plan it is copied to
`CELESTINA/docs/superpowers/specs/2026-12-24-malaquita-design.md`.

Inputs: Celestina root `AGENTS.md`, `docs/standards/architecture.md` ("Rust applications"), ADR 0010 (one-shot
privilege through polkit), the shell's updates domain (`celestina-rs/crates/celestina-shell/src/updates.rs`,
CEL-I-043/053) and spawn (`celestina/src/launcher/spawn.rs`, `UPDATE_ARGV*`), Barita and Hematita as they stand,
Calisto `DESIGN.md` §6.1–6.2 and F2 (paru hooks); the author's machine on 2026-12-24 (pacman 7.1.0, libalpm.so.16,
paru 2.2.1, flatpak 1.18.6, archlinux-appstream-data, Flathub AppStream for user and system installations).

## 1. Intent

One window of the suite for all software: find and install packages from the official repositories (Arch and
CachyOS), the AUR and Flathub; discover applications through their AppStream cards; update the whole system with
honest progress; clean what the system piles up. It replaces Shelly and the shell's terminal update (kitty + paru).

Calisto keeps the security role: AUR packages are reviewed and built in its bubblewrap gate (F2 paru hooks), and its
review state shows next to every AUR package. Flatpak permissions open in Barita.

## 2. Goals, non-goals, anti-goals

Goals

- The five pages of the approved preview over live data: Explorar, Instalados, Actualizaciones, Mantenimiento,
  Historial; the search in the top bar; the application card and the technical card.
- Install, remove and update for repositories, AUR and Flatpak; "Actualizar todo" and per-group update.
- One password per privileged operation, through polkit and the shell's agent; nothing privileged stays running.
- Typed progress (download, verify, install N of M) in the bottom panel; pacman's questions answered in a dialog.
- Cleanup with the size shown before anything is removed.
- The shell's update action opens Malaquita on Actualizaciones instead of a terminal.
- AUR packages reviewed and approved in a window, without a terminal, through Calisto (§5.9).

Non-goals

- AppImage (waits for Calisto F5). Isolated running of anything.
- Editing `pacman.conf`, mirrors, repositories, keyrings or `paru.conf`. Downgrades. Flatpak remotes management.
- Ratings, reviews, download counts (no local data). A light scheme (tokens have only `[scheme.dark]`).
- Replacing Calisto's review: Malaquita never decides an AUR approval; Calisto records it (§5.9).
- Uninstalling Shelly: the author does it after validation.

Anti-goals (a failure even if it works)

- A partial upgrade: refreshing the sync databases without upgrading the system in the same transaction.
- A root path a user-level process can alter (helper, policy or anything the helper reads as code).
- Anything removed without the person seeing what and how much first.
- A daemon, a cached credential, a setuid binary, or a helper that accepts free-form commands.
- Hanging the window on a long operation, or losing an operation's outcome when the window closes.

## 3. Constraints

- Celestina root `AGENTS.md`: ledger row before editing, one landing for the delivery, compile rules, comments rule.
- Architecture template: `malaquita` (window, views, copy) in `CELESTINA/malaquita/`; `malaquita-core` (domain, no
  toolkit) in `celestina-rs/crates/`; 20,000-line cap per crate; one integration test binary per crate.
- Dependencies (author approves each in the plan): `alpm` (binds the system's libalpm, already installed with
  pacman; no new system footprint; the version that binds libalpm.so.16 is checked in chunk 1, and a git revision or
  the `generate` feature, which needs clang at build time, goes back to the author first), `pacmanconf` (paru's
  author, wraps `pacman-conf`), `quick-xml` and `flate2` (already in the shell's lockfile), `serde_json`
  (already there). Network fetches (Arch news, screenshots) through `curl` as a child, as Calisto does: no HTTP crate.
- ADR 0010 governs privilege; this design is its "revisit" case (own polkit action with its own message).
- Sensitive path (privilege): three review rounds; Opus implements the helper; final review with `/code-review`.
- Calisto E1 follows `CALISTO/AGENTS.md`: a new protocol version with its own document, the inverse recorded before
  every action, `dry_run` honoured, clippy pedantic workspace lints, no commit/push/install without the author.

## 4. Approaches (decided)

| | Approach | Verdict |
|---|---|---|
| A | `pkexec pacman …` / `paru --sudo pkexec`, parsing text | Rejected: several prompts per operation, progress guessed from text, pacman questions answered blind |
| **B** | Unprivileged reads with `alpm`; one-shot root helper with libalpm, JSON lines | **Chosen by the author** |
| C | Through `calistod` | Rejected: makes Calisto a package manager with standing root |

AppImage: the author chose to leave it out until Calisto F5 (pulling F5's AppImage part forward was rejected).

AUR, after the builder check showed Calisto approves only on a terminal: "AUR en la terminal" (kitty + paru, one
landing) was recommended; the author chose **"aprobar sin terminal"** (Calisto change E1, second landing).

## 5. Architecture

```
malaquita (window, user)
 ├─ malaquita-core: alpm read-only handle on /var/lib/pacman (sync + local DBs), AppStream catalog,
 │                  flatpak CLI parsing, pacman.log + flatpak history, cleanup sizing, updates (reuses
 │                  celestina-updates, moved out of celestina-shell)
 ├─ child: paru (as the user) for AUR search (-Ss --aur via AUR RPC through paru), PKGBUILD fetch and build
 ├─ child: flatpak (as the user) for install / uninstall / update; flatpak itself asks polkit for system installs
 ├─ child: curl for Arch news and screenshots (cached under $XDG_CACHE_HOME/malaquita)
 └─ child: pkexec /usr/lib/malaquita/malaquita-helper   ← root, one operation, then exits
```

### 5.1 The helper

- Binary `malaquita-helper`, own package `CELESTINA/malaquita-helper/` (its own small crate: `alpm`, `pacmanconf`,
  `serde`, `serde_json`; nothing else). Shipped as a local pacman package (`malaquita/packaging/PKGBUILD`, built and
  installed by the author with `makepkg -si`): files owned by pacman, root-owned `0755` at
  `/usr/lib/malaquita/malaquita-helper`, removable with `pacman -R`. *(builder check 7)*
- The request is the argv, never stdin: `malaquita-helper <operation> [names…]`. Names are validated
  (`[a-z0-9@._+-]`, ≤ 128 bytes, ≤ 500 names) before libalpm is opened. One polkit action per operation, picked by
  `org.freedesktop.policykit.exec.argv1` (`org.celestina.malaquita.upgrade`, `.install`, `.remove`,
  `.remove-orphans`, `.clean-cache`, `.vacuum-journal`), each `auth_admin` (no `_keep`) with its own Spanish message;
  the dialog's details show the argv, so the package names are visible. A process that pipes a different request
  gets the prompt of the operation it really asks for. *(builder check 2)*
- The helper reads `PKEXEC_UID` to know the caller; it reads no file the user controls.
- Configuration: `/etc/pacman.conf` through the `pacmanconf` crate (it runs `/usr/bin/pacman-conf`, so CachyOS's
  patched `Architecture = auto` resolves to `x86_64 x86_64_v2 x86_64_v3 x86_64_v4`). The helper applies everything
  libalpm leaves to the front end: Architecture, CacheDir, HookDir, GPGDir, LogFile, SigLevel per repository,
  IgnorePkg/IgnoreGroup, NoUpgrade/NoExtract, HoldPkg, DownloadUser (sandbox), ParallelDownloads. *(builder check 6)*
- Closed set of operations (anything else is `refused` before libalpm is opened):
  - `upgrade [names…]`: refresh sync DBs and full system upgrade in one transaction; optional names are installed in
    the same transaction (the sanctioned `-Syu <names>`). The only operation that refreshes.
  - `install <names…>`: repository packages by exact name from the current sync DBs, no refresh. If a download
    returns 404 or a target is missing from the sync DB, the outcome is `needs-upgrade` and the window offers
    "Actualizar todo e instalar" (= `upgrade <names…>`). *(builder check 8)*
  - `remove <names…>` and `remove-deps <names…>`: `-R` / `-Rs`.
  - `remove-orphans`: `-Rns` of what `-Qdtq` gives at that moment; the window showed the list before.
  - `clean-cache`: removes package files from `CacheDir` keeping the 2 latest of each package, plus partial
    downloads; own logic in Rust (no `paccache` script as root).
  - `vacuum-journal`: `/usr/bin/journalctl --vacuum-size=200M`, fixed argv.
- Protected set, checked on the **resolved** remove list after `trans_prepare` for every operation (including the
  removals an upgrade's replace/conflict answer adds): every HoldPkg, `base`, `pacman`, `glibc`, `systemd`, `sudo`,
  `polkit`, `linux-api-headers`, the package that owns the running kernel's `/usr/lib/modules/$(uname -r)`, and
  `malaquita-helper` itself. A hit cancels the transaction with `protected { names }`. *(builder check 10)*
- Output: JSON lines on stdout: `progress { stage, package, done, total, bytes }`, `log { line }`,
  `question { id, kind, choices }`, `result { outcome }`. Answers come back on stdin as JSON lines; the helper waits
  with a deadline (no answer = cancel).
- Question kinds (all of libalpm's): provider choice, replace package, conflict removal, corrupted package removal,
  `install_ignorepkg` and `remove_pkgs` go to the dialog; import key is always answered "no" and reported (Malaquita
  never imports keys; the person fixes keys in a terminal). *(builder check 11)*
- Outcomes (typed, ADR 0010 shape): `done`, `no-agent`, `denied`, `cancelled`, `locked` (db.lck held: another
  pacman runs), `needs-upgrade`, `conflict { files }`, `protected { names }`, `failed { message }`, `refused`.
  The helper's own exit codes avoid 126 and 127; those are pkexec's (126 dismissed or not authorised = `denied`;
  127 = `no-agent` when pkexec's stderr says no agent, else `failed`). *(builder check 15)*
- Missing or broken helper (not installed, wrong owner or mode, fails to load after a libalpm soname change): every
  privileged button says why, with the command to fix it, and "Actualizar todo" falls back to the terminal update
  the shell uses today (`kitty -e sudo pacman -Syu`), so the machine can always be upgraded. *(builder check 7)*
- Cancellation: the window can cancel during download; once libalpm commits, cancel is refused (said in the panel).
- The helper calls `setsid` and ignores write errors on stdout once the commit started, so closing the window
  does not interrupt a commit; the outcome is written to `/var/log/pacman.log` as usual and Historial reads it next
  time.

### 5.2 AUR

Decided by the author on 2026-12-25 after the builder check: AUR packages are approved **without a terminal**
(option "aprobar sin terminal" over "AUR en la terminal"). This needs a Calisto change (§5.9) and its own landing in
Calisto, before Celestina's.

- Search and info: `paru -Ssa <words>` and `paru -Sia <names>` (paru speaks to the AUR RPC). Results cached per query
  for the session. If `paru` is missing, AUR rows and search are hidden with a line saying why.
- Install / update: Malaquita runs, as the user,
  `paru -S --noconfirm --skipreview --batchinstall --nopgpfetch --sudo <prefix>/libexec/malaquita/paru-sudo <names>`
  (or `-Sua` for updates). `--skipreview`: Calisto's gate is the review. `--nopgpfetch`: a missing key stops with a
  terminal instruction, Malaquita never imports keys (builder check 12). Calisto's `PreBuildCommand` and `Makepkg`
  hooks run as configured; Malaquita never touches `paru.conf`.
- **One password per AUR operation.** Before starting paru, Malaquita starts
  `pkexec malaquita-helper aur-session` (polkit action `org.celestina.malaquita.aur`, `auth_admin`, the package names
  in the argv). That root process lives only for this operation: it serves requests relayed by Malaquita on its
  stdin and exits when Malaquita closes the session, when its stdin closes, or after 30 minutes idle. It is not a
  daemon: one operation, one password, then gone.
- **The bridge.** `paru-sudo` is an unprivileged shim (installed with the app in `~/.local/libexec/malaquita/`; it
  holds no privilege, so its location needs no root ownership). It connects to the Unix socket Malaquita creates for
  this operation in `$XDG_RUNTIME_DIR/malaquita/` (mode 0700, path passed in `MALAQUITA_BRIDGE`), sends its argv,
  relays the helper's JSON lines back to paru as text on stdout/stderr and exits with the helper's status. Malaquita
  accepts a connection only from a process whose ancestry reaches the paru child it started (`SO_PEERCRED` pid,
  checked under `/proc`), and forwards it to the session helper. Questions and progress go to the window's dialog and
  panel, never through paru (builder check 5).
- **What the session helper accepts** — paru's real sudo calls, each mapped to a typed operation; anything else is
  `refused` (builder check 3; the exact argv shapes are pinned in chunk 1 by a logging shim over a real `paru -S`):
  - `pacman -S --asdeps --needed [--noconfirm] <names>` → `install { names, reason: dependency }`
  - `pacman -U [--asdeps] [--noconfirm] <files>` → `install_files { paths, reason }`
  - `pacman -D --asdeps|--asexplicit <names>` → `mark { names, reason }`
  - `pacman -Rsu [--noconfirm] <names>` → `remove-deps`, only for packages this session installed as dependencies
    (RemoveMake)
  - `-v` / `-n true` (SudoLoop probes) → answered without doing anything
- **Built package files** (builder check 9): the helper opens each path with the caller's filesystem uid
  (`setfsuid(PKEXEC_UID)`) through `openat2` with `RESOLVE_NO_SYMLINKS`, requires a regular file owned by the
  caller with a `.pkg.tar.zst` name, copies it into a root-only temporary directory and installs the copy. No
  location check: `PKGDEST` and `CloneDir` stay the user's choice. Trust boundary, stated in the threat model: a
  package the user built is installed as the user's choice; Calisto's gate is what reviewed it, and a process
  running as the user could already run paru with the stock makepkg.
- **Review stop.** When Calisto's gate stops the build for review (§5.9), paru exits non-zero; Malaquita reads the
  pending review through `calisto-client` and the panel stops on `"Calisto necesita tu revisión"` with `"Revisar"`
  (opens the review, D5 in the preview) and `"Cancelar instalación"`. The session helper stays open while the person
  reviews. On approval Malaquita runs paru again with the same names; on refusal the operation ends `cancelled`.
  Calisto not running: the panel says the review needs Calisto and offers only cancel.
- "Actualizar todo": `upgrade` (one password), then, if there are AUR updates, one `aur-session` (a second password).

### 5.3 Flatpak

- Catalog: AppStream of every configured installation (user and system). Install goes to the installation where the
  remote is configured, user first.
- `flatpak install|uninstall|update --noninteractive -y <ref>` as the user, progress parsed from its output lines;
  system installations: flatpak asks polkit itself.
- Permissions summary on the card read from `flatpak remote-info --show-metadata`; "Abrir en Barita" opens
  `barita --page permisos --app <id>` (activation). Barita's activation gains `--page` and `--app` in this same
  delivery (today it only raises the window). *(builder check 13)*
- Unused runtimes: flatpak's own rule decides (pins, SDK extensions, references across user and system
  installations). Dry run: `flatpak uninstall --unused` per installation without `-y`/`--noninteractive`, its list
  parsed, and `n` written to its stdin at the prompt; a test pins that it never proceeds. If the list cannot be
  parsed, the row shows "no se pudo calcular" and stays off. Removal passes the parsed refs to `flatpak uninstall`.
  *(builder check 14)*

### 5.4 Catalog and search

- Apps: AppStream from `/usr/share/swcatalog/xml/*.xml.gz` (repos; components map to package names) and each
  Flatpak installation's `appstream.xml.gz`. Parsed once at start on a worker thread into an index (name, summary,
  keywords, categories, icon path, package or ref); cached under `$XDG_CACHE_HOME/malaquita/` keyed by the source
  files' mtimes.
- Packages: sync DB search through `alpm` (name, description, provides).
- Merged list (D2 A): apps with an AppStream card first, ranked by name match; then packages; chips of origin.
  "Apps" / "Todos los paquetes" switch. One app present in several origins is one row (D3 A); the card's origin
  selector recommends the repositories ("se actualiza con el sistema").
- Technical card (added + 1): for packages without AppStream: `-Si`/`-Qi` fields, files (installed only), required by,
  optional deps.
- Explorar: featured (a fixed list in `malaquita-core`, editable in code), categories with counts, "Novedades en
  Flathub" by latest release date. No popularity (no data).
- Screenshots: AppStream URLs fetched with `curl` on demand, cached, bounded size; a placeholder while loading or when
  offline.

### 5.5 Updates

- Pending lists reuse the shell's updates rules (`parse_list`, `parse_flatpak`, outcomes), moved out of
  `celestina-shell` into a small crate `celestina-updates` in `celestina-rs/crates/` so Malaquita does not pull the
  shell's polkit agent, lock and clients; the shell depends on it; Malaquita runs the same
  checks on open and on "Comprobar". The shell keeps its own schedule; both read the same tools.
- Reboot notice when the transaction touches `linux*`, `systemd`, `mesa`, `nvidia*`, `glibc` (fixed list).
- Arch news: `https://archlinux.org/feeds/news/`, fetched with `curl` when the page opens, items newer than the last
  upgrade in `pacman.log` shown above "Actualizar todo", with "Leer" (opens the browser). Fetch failure: silent line.
- Shell: the session menu's update action runs `malaquita --page actualizaciones` (activation raises the running
  window). `UPDATE_ARGV*` and `FLATPAK_UPDATE_ARGV` go; the fallback when Malaquita is not installed stays kitty + the
  current argv (the shell must not depend on Malaquita being present).

### 5.6 Maintenance

Rows, each with its real size computed before showing, and a checkbox:

| Row | Size from | Action | Default |
|---|---|---|---|
| Pacman cache | files kept beyond 2 per package + partial downloads | helper `clean_cache` | on |
| Paru cache | `~/.cache/paru/clone/*` of packages no longer installed | delete as the user | on |
| Orphans | `-Qdtq` with sizes | helper `remove_orphans` | on |
| Runtimes de Flatpak sin uso | §5.3 | `flatpak uninstall` | on |
| Registro del sistema | `journalctl --disk-usage` | helper `vacuum_journal` 200 MB (disabled when under) | off |
| User cache | top-level dirs of `~/.cache` with size; owner guessed from installed apps' ids | delete as the user | off, each dir chosen by hand |

"Limpiar seleccionado" opens a confirm dialog listing what goes and the total; the privileged rows run in one helper
call each, in order; user rows after. `~/.cache` deletions are permanent and the dialog says so.

### 5.7 History

`/var/log/pacman.log` (read-only, last 500 transactions, grouped by `[ALPM] transaction started/completed`) plus
`flatpak history`. Each row expands to its packages and versions.

### 5.8 Window

Template of the suite (`celestina-app`): single instance, activation with `--page <name>`, the shell's top bar,
sidebar, tables and controls exactly as the preview. Operations run on worker threads; the bottom panel (D4 A) shows
one operation at a time and queues the next. Closing the window with an operation running asks to confirm; the
helper finishes anyway (§5.1).

### 5.9 Calisto: approval without a terminal (delivery E1, Calisto repository)

Today the gate (`calisto aur gate`, DESIGN §6.1) asks on the terminal and refuses without one. E1 changes only that:

- **Pending review.** Without a terminal, a gate that would ask writes a pending review instead of refusing, then
  exits non-zero (a distinct exit code paru reports as a failed PreBuildCommand). The record:
  `$XDG_STATE_HOME/calisto/aur/pending/<pkgbase>.json`, mode 0600, written like `approvals.json` (lock, private
  temporary file, rename): package base, version, package directory, content hash (DESIGN §6.1), the full report
  (rules, file, line, matched text, severity), source hosts (new ones marked), maintainer, time. One per package
  base; a newer gate run replaces it. Records older than 7 days are dropped.
- **Protocol.** A new protocol version after the newest one live when E1 starts (F4 took v3; F6 and F8 work is in
  flight on branches, so the number is fixed in the plan): area `aur` lists pending reviews; actions
  `aur.approve { pkgbase, content_hash, typed? }` and `aur.reject { pkgbase, content_hash }`. Calisto recomputes the
  hash from the package directory; a mismatch refuses with `changed` (`"El paquete cambió, vuelve a revisarlo"`).
  A report with a serious warning needs `typed == pkgbase`, the same human signal the terminal asks for; mild only
  needs the action. The approval written is the same record the terminal writes (`approvals.json`, rules accepted,
  hosts, `network_in_build` stays terminal-only through `allow-network`). Every approval and rejection goes to the
  journal with its origin (`ventana`), and the existing undo covers approve (it removes the approval).
- **Threat model note**: the socket accepts the user's own processes, as every Calisto action does; a process
  running as the user could approve, but it could also run paru with the stock makepkg. The typed name stops
  accidental approval, not malware. Added to `THREAT_MODEL.md`.
- **CLI**: `calisto aur pending` lists them; `calisto aur approve <pkgbase>` approves from a terminal with the
  current prompts (so the terminal path still works without paru running).
- **Where the review is shown**: D5 of the preview (Barita's AUR page with "Pendientes de revisar" and the review
  sheet, or a sheet inside Malaquita); both call the same actions through `calisto-client`.

## 6. Installation

- `malaquita` installs like every app (`scripts/deploy-production.sh` to `~/.local`), with `paru-sudo` in
  `~/.local/libexec/malaquita/`.
- Calisto E1 installs as Calisto does today (`scripts/install.sh`, `systemctl --user restart calisto-session`).
- `malaquita-helper` and the polkit policy are a local pacman package: the author runs
  `cd malaquita/packaging && makepkg -si` (pacman asks for the password). The package installs
  `/usr/lib/malaquita/malaquita-helper` and `/usr/share/polkit-1/actions/org.celestina.malaquita.policy`.
  Without it, Malaquita shows everything and every privileged button explains the missing step with the command.
- After a libalpm soname change the author rebuilds the package (`makepkg -sif`); until then §5.1's fallback applies.
- The window checks at start that the helper is root-owned and not group/other-writable; if not, it refuses to call
  it and says why.

## 7. Errors and states

Every list has loading, empty and error states (preview). No polkit agent: `no-agent` with the shell's agent named.
Network down: repos/Flatpak installs fail with the mirror message; search and Instalados keep working (local DBs).
DB lock: `locked` with `"otra operación de pacman está en marcha"`.

## 8. Testing

- `malaquita-core`: parsers against recorded output from the author's machine (the preview's `data/`): AppStream,
  `pacman.log`, flatpak lists, paru output; cleanup sizing on a temp tree; ranking.
- `malaquita-helper`: request validation (every refused shape), path checks for `install_files` (symlink, outside the
  build dir, wrong suffix, TOCTOU copy), protected set, question round trip with a fake transaction trait; libalpm
  calls behind a trait so tests never touch `/var/lib/pacman`.
- Bridge: shim argv grammar against the logged paru calls from chunk 1; peer ancestry check; the session helper
  refuses everything outside its grammar and `remove-deps` of packages it did not install.
- Calisto E1: pending record write/replace/expire, approve/reject with hash mismatch, typed name rule, journal and
  undo, fixtures for the new protocol version.
- Window: layout and navigation tests with a scripted source, as Hematita does.
- No live install/remove in tests. Live checks are the author's validation rows.

## 9. Left to the builder

Ranking weights, cache file format, the featured list's contents, exact copy (Spanish, per ADR 0007), how progress
bytes map to the bar, worker thread layout.

## 10. Validation (author)

Install and remove a repo app, a Flatpak app and an AUR package approved in the window (first review and a serious
warning with the typed name), with one password for the AUR operation; "Actualizar todo" with a
reboot notice; a refused AUR build stops on "Revisar y seguir"; cleanup frees what it said; the shell's update opens
Malaquita. Then the author removes Shelly.
