# Host hygiene and external application containment

## Purpose

This operator policy governs explicit, read-only audits of the machine that
hosts the Celestina ecosystem. It separates observed system state from later
proposals to keep, remove, contain, or replace software.

Celestina is one possible destination for a replacement, not the scope of this
policy. A finding does not enter a Celestina roadmap automatically. This file
is not mandatory context for ordinary product work and grants no authority to
install, remove, reconfigure, enable, or disable anything.

## Priority order

Evaluate findings in this order:

1. Prevent unnecessary foreign dependency and library closures from becoming
   part of the native host.
2. Prevent external applications, services, portals, and agents from claiming
   desktop responsibilities that belong to Niri and Celestina.
3. Consider disk usage only after host ownership and containment are sound.

A large GNOME or KDE runtime contained inside Flatpak is preferable to a much
smaller native package that expands the host platform or competes for desktop
authority. Visual uniformity is not an audit objective.

## Host boundary

The native host may contain:

- the CachyOS/Arch base and hardware support required by the machine;
- Niri and the explicitly selected Wayland/session foundation;
- Celestina, its Qt/Rust stack, and its registered applications;
- explicitly selected system services with a demonstrated consumer;
- lean native applications whose complete closure fits this boundary; and
- named retained exceptions whose cost and owner are understood.

Flatpak and equivalent sandboxed distributions are external territory. Their
private runtimes may contain other desktop stacks without making those stacks
part of the native host. Audit their permissions and exported integration, but
do not treat their contained library size as native dependency noise.

## Classification

| Class | Meaning |
|---|---|
| Host foundation | Required operating-system, hardware, or session substrate |
| Celestina platform | First-party ecosystem component or its owned runtime |
| Chosen service | External service deliberately retained for a named consumer |
| Lean native application | Native application with a proportional, compatible closure |
| Contained external application | Sandboxed application whose foreign stack stays private |
| Foreign desktop closure | Native GNOME/KDE or other desktop stack pulled by limited needs |
| Competing desktop authority | Service, portal, agent, or handler overlapping an owned role |
| Retained exception | Known cost accepted because its value currently wins |
| Unowned residue | Package, service, or configuration with no demonstrated consumer |

A project name, toolkit, or package group is not evidence by itself. Classify
an item only after identifying why it is installed, its reverse consumers, its
runtime behavior, and the responsibility it claims.

## Read-only audit protocol

Record the date, installed revisions, and command results before proposing any
change. Empty output is an observation, not an error to hide. Do not use
`sudo`, mutate package reasons, refresh databases, or update packages during an
audit.

### 1. Native packages and dependency ownership

```sh
pacman -Qqe
pacman -Qqd
pacman -Qdtq
pacman -Qqm
pacman -Qi PACKAGE
pactree PACKAGE
pactree -r PACKAGE
```

Use explicit packages as the starting intent, dependency-installed packages as
supporting state, and orphan reports only as leads. For every suspected foreign
closure, trace the retained application or service that requires it.

### 2. Running and enabled authority

```sh
systemctl list-unit-files --state=enabled
systemctl --user list-unit-files --state=enabled
systemctl list-units --type=service --state=running
systemctl --user list-units --type=service --state=running
busctl --user list
```

Identify the owner and consumer of enabled services, session agents, D-Bus
names, notification hosts, keyrings, settings daemons, and background helpers.
Installed but inert libraries and active desktop authority are different
findings.

### 3. Desktop integration

Inspect `/etc/xdg/autostart`, `~/.config/autostart`, the effective
`xdg-desktop-portal` user units and configuration, exported desktop entries,
and relevant defaults reported by `xdg-mime query default MIME_TYPE`.

Flag competing portal backends, automatic startup, or unsolicited default
handlers separately from the application that introduced them. A candidate
handler is not a changed default.

### 4. Flatpak containment

```sh
flatpak list --user --app --columns=application,name,runtime,installation
flatpak list --system --app --columns=application,name,runtime,installation
flatpak list --user --runtime --columns=ref,installation,size
flatpak list --system --runtime --columns=ref,installation,size
flatpak info --show-permissions APP_ID
```

Review filesystem, device, socket, D-Bus, background, and portal access. Note
exported launchers, MIME candidates, and services. Accept a large private
runtime when containment is correct; disk size remains informational.

### 5. Residual configuration

Treat package state, configuration, caches, and user data as separate owners.
An absent package does not prove its former configuration is safe to delete,
and an unfamiliar directory does not prove residue. Record provenance and
value before proposing any cleanup.

## Proposal outcomes

Every finding ends in exactly one proposed outcome:

- keep it as host foundation, Celestina platform, or a chosen service;
- retain it as a named exception;
- remove it after proving that no retained consumer exists;
- replace a native application with its contained Flatpak distribution;
- select a leaner native alternative with a verified closure;
- propose a Celestina capability only for a demonstrated basic or daily need;
- defer the decision until named evidence is available.

Prefer the smallest reversible change. A proposal must state impact, affected
consumers, expected authority removed or contained, and rollback. Replacing an
application must preserve the user's data and required workflows.

## Safety and authorization

An audit never runs package removal, Flatpak uninstall, service disablement,
default-handler changes, or configuration deletion. Those are separate actions
requiring explicit authorization after the author reviews the proposal.

Execute accepted changes one coherent slice at a time, re-audit the affected
closure afterward, and distinguish an unsuccessful removal from evidence that
the original classification was wrong.

## Finding record

Use this shape for each observed item:

```text
Component:
Observed role:
Installed because:
Native dependency closure:
Session authority:
Flatpak containment:
Current consumers:
Classification:
Proposal:
Risk:
Rollback:
Missing evidence:
Decision: pending
```

When the author requests a durable audit, store the dated observations under
`docs/evidence/`. Keep volatile results out of this policy and do not turn
unaccepted proposals into project status or roadmap work.

## Host audit record — 2026-08-04

The author explicitly requested that this first durable snapshot remain in this
file rather than under `docs/evidence/`. It is an observation and proposal
record only. No package, service, Flatpak, handler, portal, configuration, or
live process was changed. Host-bus and journal access used read-only sandbox
approval, not `sudo`.

### Snapshot and audit limits

- **Captured:** 2026-08-04 19:26-19:36 EDT.
- **Host:** CachyOS/Arch, Linux `7.1.6-1-cachyos`, x86-64.
- **Native package state:** 1,510 installed packages; 284 explicitly installed;
  1,226 dependency-installed; 2 dependency orphans; 9 foreign/AUR packages.
- **Flatpak state:** no user-installed applications; 13 system applications;
  17 GB under `/var/lib/flatpak`; 46 GB of per-application data under
  `~/.var/app`.
- **Queries:** local `pacman` state and reverse trees; enabled/running system and
  user units; session D-Bus names; user processes; portal and autostart files;
  effective MIME defaults; Flatpak applications, runtimes, permissions and
  overrides; targeted residual configuration.
- **Not done:** no package database refresh, removal simulation, service
  restart, portal probe that could alter the session, handler invocation,
  permission override, configuration write, or destructive residue test.

The 13 Flatpak data directories all belong to currently installed
applications. Their largest observed owners were Bottles (20 GB), Steam
(7.3 GB), Twintail (6.0 GB), Android Studio (4.4 GB), VSCodium (3.3 GB), and
Modrinth (3.2 GB). These sizes are informational; ownership and containment
remain the decision criteria.

### Findings

#### Native dependency orphans

Component: `litehtml0.9` 0.9-2.1 and `lua51-lgi` 0.9.2-14

Observed role: Dependency-installed libraries with no package reverse consumer.

Installed because: Their former consumers are no longer installed.

Native dependency closure: 928 KiB and 664 KiB respectively, plus dependencies
that have other consumers.

Session authority: None observed.

Flatpak containment: Not applicable.

Current consumers: `pacman -Qdtq` and both reverse trees report none; targeted
searches found no reference under user configuration or user-local executables.

Classification: Unowned residue.

Proposal: Remove them after the author confirms that no unpackaged script or
manually built program loads either library.

Risk: An untracked manual consumer would stop loading.

Rollback: Reinstall the packages from a current repository or package cache.

Missing evidence: Author confirmation about manually installed consumers.

Decision: pending

#### Dormant alternative network stacks

Component: `iwd` 3.12-1.1 and `netctl` 1.29-2

Observed role: Alternative wireless and network-profile managers installed
explicitly beside NetworkManager.

Installed because: Historical explicit selection; no current package requires
either one.

Native dependency closure: Small and isolated; NetworkManager instead requires
`wpa_supplicant`, whose service is active.

Session authority: Both units are disabled and inactive. No `/etc/iwd`
configuration and no non-example `/etc/netctl` profile was found.

Flatpak containment: Not applicable.

Current consumers: None demonstrated by packages, enabled units, or inspected
configuration.

Classification: Unowned residue.

Proposal: Remove both after confirming that they are not retained as deliberate
recovery tools.

Risk: A manual recovery procedure could rely on their commands.

Rollback: Reinstall the packages; no active configuration was observed to
restore.

Missing evidence: Author decision on offline network-recovery tooling.

Decision: pending

#### Dormant mobile-broadband manager

Component: `modemmanager` 1.24.2-1.1

Observed role: Optional NetworkManager mobile-broadband backend.

Installed because: Explicit installation; no package requires the daemon.

Native dependency closure: About 5 MiB for the package plus MBIM/QMI and mobile
provider libraries.

Session authority: Its unit is disabled and inactive.

Flatpak containment: Not applicable.

Current consumers: No live consumer was observed, but hardware and travel use
were not tested.

Classification: Retained exception.

Proposal: Defer until the author confirms whether cellular modems or tethering
workflows are still required.

Risk: Removing it could silently remove future mobile-broadband support.

Rollback: Reinstall it before reconnecting such hardware.

Missing evidence: Intended cellular-hardware workflow.

Decision: pending

#### GNOME portal and Nautilus closure

Component: `xdg-desktop-portal-gnome` 50.0-1.1 and its Nautilus/GNOME closure

Observed role: A GNOME portal backend starts alongside the selected GTK, wlr,
and Celestina backends. Its journal repeatedly reports Niri monitor
configuration warnings.

Installed because: It provides `xdg-desktop-portal-impl` to `niri` and pulls
`nautilus`, `gnome-desktop-4`, GTK 4, libadwaita, and the GTK portal. The user
Niri portal configuration selects wlr for Screenshot/ScreenCast, Celestina for
FileChooser, and GTK as the default.

Native dependency closure: Nautilus is 13.7 MiB directly and brings GVFS,
LocalSearch, GNOME desktop libraries, and related adapters. Removing this portal
would not remove GTK 4 or libadwaita by itself: explicit Baobab, File Roller,
Mission Center, Zenity, Pavucontrol, Shelly, and other retained consumers also
use that stack. Baobab, File Roller and Mission Center are gone as of
2026-10-08; Zenity remains, and Pavucontrol remains until the author retires
it after Cuprita 1.0 (see "Transitional shell authorities").

Session authority: `org.freedesktop.impl.portal.desktop.gnome` is active. The
audit did not mutate the portal to expose an authoritative per-interface routing
trace.

Flatpak containment: This is native host authority, not a private Flatpak
runtime.

Current consumers: Potential fallback for portal interfaces not implemented by
GTK, wlr, or Celestina. Exact live interface use was not proven.

Classification: Foreign desktop closure.

Proposal: Remove the GNOME backend and its newly unneeded closure only after a
controlled read/write/ScreenCast/RemoteDesktop portal matrix proves that no
retained application needs a GNOME-only interface and the package transaction
still leaves a valid Niri portal provider.

Risk: Premature removal can break screen sharing, remote desktop, global
shortcuts, background requests, or another less visible portal interface.

Rollback: Reinstall the exact backend closure and restart the user portal only
in an explicitly authorized maintenance window.

Missing evidence: Effective per-interface routing and real application portal
tests.

Decision: resolved on 2026-10-08 — the GNOME backend and the Nautilus closure
are no longer installed; routing is unchanged (gtk default, wlr for capture,
Celestina for FileChooser).

Outcome: the removal happened before this record, so the matrix above was not
run as a precondition. `nautilus`, `xdg-desktop-portal-gnome`, `file-roller`,
`baobab` and `mission-center` are absent from `pacman -Q`. The installed
backends are gtk, wlr, gnome-keyring and kwallet, and
`~/.config/xdg-desktop-portal/*.conf` still routes FileChooser to Celestina,
ScreenCast and Screenshot to wlr, and everything else to gtk.

#### File-manager D-Bus activation

Component: `org.freedesktop.FileManager1`

Observed role: `inode/directory` correctly defaults to
`org.celestina.Siderita.desktop`, and Siderita implements `FileManager1`, but
the session had no current owner. The only activatable service file points to
`/usr/bin/nautilus --gapplication-service`.

Installed because: Nautilus installs both `org.freedesktop.FileManager1` and
`org.gnome.Nautilus` D-Bus activation files.

Native dependency closure: Same Nautilus closure described above.

Session authority: A foreign application calling “show in file manager” can
activate Nautilus even though Siderita owns the directory MIME default. The
running Siderita portal process does not claim this separate name.

Flatpak containment: Several Flatpaks are allowed to talk to
`org.freedesktop.FileManager1`, so the activation crosses the sandbox boundary.

Current consumers: Applications that reveal downloaded, generated, or selected
files through the freedesktop interface.

Classification: Competing desktop authority.

Proposal: Propose a bounded Siderita/Celestina capability that installs a real
user D-Bus activation path for the already implemented interface before
Nautilus is removed. This finding does not enter a roadmap automatically.

Risk: A broken replacement would make “show in folder” calls fail or open the
wrong location.

Rollback: Restore the Nautilus activation file/package and the former handler
state.

Missing evidence: Packaging design, cold activation test, multi-call behavior,
and live rollback validation.

Decision: resolved on 2026-10-08 by SID-H1-R (Siderita 1.11, landed as
`siderita-milestone: Add D-Bus activation for the file manager interface`).
Siderita installs `~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service`
(`Exec=~/.local/bin/siderita --file-manager`). The process starts hidden and
shows the requested folder; a `--portal` process no longer serves the name; a
request naming no local folder makes the hidden process quit. Cold activation
was tested live with two `ShowFolders` calls served by one process. Evidence:
`siderita/docs/evidence/2026-10-08-filemanager1-activation.md`.

#### Piri Niri extension

Component: `piri-bin` 0.1.8-1

Observed role: Niri starts `piri daemon`; two key bindings call the local
`piri-window` wrapper; `piri.toml` configures plugins and scratchpad behavior.

Installed because: It is an explicit, currently configured scratchpad
extension.

Native dependency closure: A 6 MiB binary over the already retained Niri
compositor.

Session authority: The daemon is active. One defunct `notify-send` child had
remained under it for the lifetime of the session at audit time.

Flatpak containment: Not applicable.

Current consumers: The live Niri configuration and Mod+N/Mod+M workflow.

Classification: Retained exception.

Proposal: Retain it as a named exception until the scratchpad workflow is
explicitly abandoned or a compositor-level replacement can satisfy the same
hidden-window contract. Investigate the unreaped notification child separately
before treating the daemon as healthy.

Risk: Removing it now breaks configured shortcuts without providing the
required behavior.

Rollback: Reinstall/re-enable Piri and restore the existing Niri bindings.

Missing evidence: Author decision on the current scratchpad workflow and a
replacement with genuine hiding semantics.

Decision: pending

#### Transitional shell authorities

Component: Noctalia 5.0.0 development package, Blueman, and NetworkManager Applet

Observed role: Noctalia owns `org.freedesktop.Notifications` and
`org.kde.StatusNotifierWatcher`; Blueman and `nm-applet` run from autostart and
provide current Bluetooth/network control surfaces.

Installed because: Noctalia remains the explicit rollback and current owner for
shell responsibilities not yet handed to Celestina. Celestina's network and
Bluetooth write surface is planned but not implemented.

Native dependency closure: Noctalia is a 23.9 MiB native shell; Blueman and
`nm-applet` reuse the retained GTK/NetworkManager/BlueZ stack.

Session authority: All three are active and deliberately visible on the live
session. Celestina shell was not active and did not compete for their names.

Flatpak containment: Not applicable.

Current consumers: The current Niri session, notification history, tray,
network management, Bluetooth management, lock/suspend, night light, and other
not-yet-handed-over shell workflows.

Classification: Retained exception.

Proposal: Keep them until the registered Celestina replacement phases and
author validation explicitly hand over each responsibility.

Risk: Early removal loses live session functions and the known rollback.

Rollback: Current packages and Niri startup lines are already the rollback.

Missing evidence: The corresponding Celestina live validation and explicit
handover decisions.

Decision: superseded on 2026-11-24 for Noctalia's role: the author switched
the niri session over to the Celestina shell (CEL-2-M, celestina 1.14.0),
which now owns `org.freedesktop.Notifications`, the tray watcher and the
session duties, and niri no longer starts Noctalia. The author removed
`noctalia-git` and `noctalia-greeter-git` on 2026-12-20, with their user data
and `/etc/greetd/config.toml.noctalia`: the rollback of the cutover design's
§6 (`docs/superpowers/specs/2026-10-23-celestina-cel-2-m-cutover-design.md`)
now needs both packages reinstalled first, and the greeter's fallback is
`agreety`. The pre-cutover `config.kdl` copy stays. Superseded on 2026-10-08 for Blueman
and `nm-applet`, and for Pavucontrol: Cuprita 1.0 (`cuprita/`, registered in
AUD-1-P and closed in CUP-1-F) holds the network, Bluetooth and audio control
surfaces — Wi-Fi join with password, forget, airplane and saved VPNs over
NetworkManager; power, discovery, pairing with its own agent, connect and
forget over BlueZ; default output and input, volume and mute per device and per
application, card profiles over WirePlumber's `wpctl`. The roles each applet
held and what stays outside Cuprita's scope are tabled in
`cuprita/docs/evidence/2026-10-08-exit.md` (the exit evidence). Removing the
three packages and their autostart lines is the author's action, after the
live checks VAL-C, VAL-D and VAL-E in `cuprita/VALIDATION.md`; this audit
grants no authority to remove them.

#### Chosen native integration services

Component: GNOME Keyring, GVFS, NetworkManager, BlueZ, WirePlumber,
power-profiles-daemon, UPower, UDisks2, Magnetita, input-remapper, and
CoolerControl

Observed role: Secrets, remote/device filesystems, networking, Bluetooth,
media, power, storage, phone integration, input mapping, and cooling support.

Installed because: Each has an observed first-party or explicit host consumer.
GNOME Keyring owns `org.freedesktop.secrets` and is required by QGIS/Seahorse;
the explicit GVFS AFC/MTP/SMB packages own the active GVFS path; Celestina and
Magnetita consume several of the remaining system services, while
input-remapper and CoolerControl are explicit hardware services.

Native dependency closure: Mixed GTK, system, Qt, Rust, and hardware adapters;
no second active KDE secrets daemon or full KDE desktop service stack was
observed.

Session authority: Active, but aligned with named host or Celestina roles.

Flatpak containment: Sandboxed applications selectively talk to several of
these host services through declared bus permissions.

Current consumers: Live session and hardware/application workflows.

Classification: Chosen service.

Proposal: Keep them. Revisit one service only when its named consumer is
removed or replaced.

Risk: Removing by toolkit association would break real workflows.

Rollback: Not applicable because no change is proposed.

Missing evidence: None for the keep decision; CoolerControl's exact UI consumer
was not enumerated but its explicitly enabled daemon is treated as deliberate.

Decision: pending

#### Waydroid container at idle

Component: `waydroid-container.service`

Observed role: Enabled system container service for the explicitly installed
Waydroid application.

Installed because: Chosen Android compatibility environment.

Native dependency closure: LXC, binder, networking, GTK, Python, and Android
image/data state.

Session authority: The container service was active at about 25 MiB RSS/28 MiB
peak while `waydroid status` reported `Session: STOPPED`.

Flatpak containment: Not applicable; this is a privileged native container
boundary.

Current consumers: No Android user session at audit time.

Classification: Chosen service.

Proposal: Defer the boot-policy decision until the author states whether
zero-step Waydroid startup is worth an always-running idle container. If not,
evaluate on-demand startup in a separate authorized slice.

Risk: Disabling the boot service may add a manual prerequisite or break the
current launcher workflow.

Rollback: Re-enable and start the existing unit.

Missing evidence: Expected Waydroid launch workflow and startup-latency test.

Decision: pending

#### Flatpak runtime containment

Component: 13 system Flatpak applications and their runtimes

Observed role: External browsers, communication, development, translation, and
gaming applications.

Installed because: Every base runtime branch observed (Freedesktop 25.08,
GNOME 49/50, and KDE 6.10/6.11) has at least one installed application
consumer. Wine and Vulkan extensions correspond to the installed gaming stack.

Native dependency closure: Flatpak itself and host integration only; the large
foreign desktop runtimes remain private under `/var/lib/flatpak`.

Session authority: Exported launchers and selected D-Bus permissions exist, but
the runtimes do not become native GNOME/KDE platform dependencies.

Flatpak containment: Correct at the distribution boundary. Per-application
exceptions are recorded separately below.

Current consumers: All 13 installed applications; Slack and Bottles were live
at audit time.

Classification: Contained external application.

Proposal: Keep the runtime model. Do not replace contained stacks with smaller
native closures merely to reduce disk usage.

Risk: Removing a runtime branch breaks its named applications.

Rollback: Not applicable because no change is proposed.

Missing evidence: Extension-level unused-runtime analysis was not performed.

Decision: pending

#### Broad Flatpak permission exceptions

Component: VSCodium and the broad game/browser/communication sandboxes

Observed role: VSCodium has effective `host` filesystem access even though a
user override also grants the narrower `/home/toni/CODIGO` path. Twintail,
Bottles, Steam, Modrinth, Floorp, ZapZap, and Slack have various combinations
of `devices=all`, development features, direct mounts, X11, application-data
paths, or launcher/icon writes.

Installed because: Development, gaming, browser, messaging, camera, and media
workflows can require wider access than a simple viewer.

Native dependency closure: Contained runtimes.

Session authority: Several applications may talk to notifications, tray,
secrets, power, storage, or file-manager interfaces.

Flatpak containment: Distribution containment is present, but these grants
materially widen host access. VSCodium's `host` access is the clearest candidate
for reduction because the explicit project path is already declared.

Current consumers: Active development and gaming workflows; Bottles was
running Victoria 3 and Slack was active during the audit.

Classification: Retained exception.

Proposal: Defer each permission reduction until a per-application test matrix
names required projects, removable media, cameras/controllers, downloads,
launchers, secrets, and inter-application paths. Test VSCodium first with
`host` removed and only named source/credential paths granted.

Risk: Blind tightening can break builds, extensions, game libraries,
controllers, calls, downloads, or cross-launcher integration.

Rollback: Restore the captured effective permissions for the affected app.

Missing evidence: Workflow-by-workflow permission tests.

Decision: pending

#### Flatpak override residue

Component: Override files for LMMS, Postman, Lutris, DBeaver, and Brave

Observed role: User Flatpak permission records for application IDs that are not
currently installed.

Installed because: Retained configuration from earlier installations.

Native dependency closure: None.

Session authority: None while those applications remain absent.

Flatpak containment: The files would affect future reinstallations of the same
IDs.

Current consumers: None installed.

Classification: Unowned residue.

Proposal: Remove the stale overrides after confirming that their preserved
restrictions are not wanted for an imminent reinstall.

Risk: A future reinstall would return to its manifest defaults rather than the
author's earlier restrictions.

Rollback: Recreate the small captured override entries.

Missing evidence: Reinstallation intent for the five application IDs.

Decision: pending

#### Image MIME handler

Component: `image/png`, `image/jpeg`, and related image defaults

Observed role: `xdg-mime` resolves PNG and JPEG to `gmic_qt.desktop`, whose
command is the G'MIC processing UI installed as a Krita plugin dependency.

Installed because: The G'MIC package exports image MIME associations; no
explicit image default exists in the inspected user `mimeapps.list`.

Native dependency closure: G'MIC and the retained Krita plugin stack.

Session authority: It is the effective default handler despite not being a
general-purpose image viewer.

Flatpak containment: Not applicable to the current handler.

Current consumers: Any application opening an image through the MIME default.

Classification: Competing desktop authority.

Proposal: Defer the handler change until the author names the intended
single-image workflow; then set one explicit default in a separate authorized
slice.

Risk: Choosing GIMP, Krita, a browser, or a future Celestina surface without a
workflow decision can replace one wrong default with another.

Rollback: Restore the previous MIME entry or remove the new explicit default.

Missing evidence: Author's preferred image-opening application and one live
open test.

Decision: accepted by the author on 2026-10-08: Fluorita. `~/.config/mimeapps.list`
`[Default Applications]` pins `image/png`, `image/jpeg`, `image/gif`,
`image/webp`, `image/bmp`, `image/tiff`, `image/avif`, `image/jxl` and
`image/heif` to `org.celestina.Fluorita.desktop`, and
`xdg-mime query default image/png` reports Fluorita. G'MIC 4.0.5 stays
installed as the Krita plugin and is no longer the effective default.

#### Text MIME handler

Component: `text/plain`, `text/x-csrc`, `text/x-python3`, `text/css`,
`application/json`, and the other text types Grafita declares

Observed role: These types were pinned to `dev.zed.Zed.desktop`, Zed's own
"Added Associations", so Grafita owned Markdown but not plain text.

Installed because: Zed registered its associations in `mimeapps.list` itself;
no deliberate single text workflow had been chosen.

Native dependency closure: Not applicable to the choice of handler.

Session authority: Zed was the effective default for plain text, C, Python,
CSS and JSON files opened through the MIME default.

Flatpak containment: Not applicable.

Current consumers: Any application opening a text file through the MIME
default.

Classification: Competing desktop authority.

Proposal: Pin every type Grafita's desktop entry declares, plus
`text/x-python3` and `text/css`, to `org.celestina.Grafita.desktop`.

Risk: Source files open in the editor of a Celestina application rather than
the IDE; Zed is still launched explicitly.

Rollback: Restore the previous `mimeapps.list` (a backup was kept outside the
repository) or remove the new pins.

Missing evidence: None beyond the author's choice.

Decision: accepted by the author on 2026-10-08: Grafita for all text. Zed stays
installed as the author's IDE.

The same session removed a dead association: `application/zip` was pinned to
`org.gnome.FileRoller.desktop`, a desktop entry that no longer exists, and the
entry was deleted from both `mimeapps.list` sections. No handler is assigned;
Siderita compresses and extracts as file operations and deliberately has no
archive VFS. Decision: accepted by the author on 2026-10-08.

### Proposed decision order

1. Decide the two dependency orphans and the dormant `iwd`/`netctl` pair.
2. Decide the intended image handler; this is an observed wrong authority, not
   a disk-space preference. (resolved 2026-10-08: Fluorita)
3. Design and verify Siderita cold D-Bus activation before changing Nautilus or
   the GNOME portal closure. (resolved 2026-10-08 by SID-H1-R)
4. Run the portal interface matrix, then decide whether the GNOME backend is a
   retained exception or removable closure. (resolved 2026-10-08: removed)
5. Decide whether Waydroid needs an always-running container.
6. Test Flatpak permission reductions one application at a time, beginning with
   VSCodium.
7. Remove stale Flatpak overrides only after the reinstall-intent check.
8. Keep Piri, applets, and named services until their explicit workflow or
   handover conditions change. Noctalia left on 2026-12-20.

Items 2, 3 and 4 are resolved; every other item remains `pending`. This audit
grants no authority to execute any of the remaining proposals.

## Host change record — 2026-09-08, Android toolchain for Magnetita

The author installed these on 2026-09-08 so the `MAG-P0` spikes of the
own-protocol program could run the shared Rust core on the phone; see
[the spike plan](magnetita/docs/plans/archive/2026-09-07-own-protocol-spikes.md).
They are chosen tools, recorded here so a later audit does not read them as
orphans.

Component: `rustup` 1.29.1 (replaces the distribution `rust` package) with
the `stable` toolchain, the `aarch64-linux-android` target on both `stable`
and the pinned `1.97.1` toolchain that `celestina-rs/rust-toolchain.toml`
selects inside the repository (the target was added to `1.97.1` on
2026-09-09 so `cargo ndk` works from inside the workspace)

Observed role: The only way to cross-compile the `magnetita-mobile` core for
the phone; the repository's own builds keep using the pinned toolchain.

Installed because: Requested by the `MAG-P0-A` spike; `pacman` removed the
conflicting `rust` package on install.

Native dependency closure: Toolchains under `~/.rustup`; `cargo` home is
`~/.local/share/cargo`.

Session authority: None; developer tooling only.

Flatpak containment: Not applicable.

Current consumers: `celestina-rs` builds, the future `magnetita-android`
project.

Classification: Chosen tool.

Decision: accepted by the author on 2026-09-08.

Component: `cargo-ndk` 4.1.2 in `~/.local/share/cargo/bin`

Observed role: Drives `cargo` with the NDK's clang for Android targets and
copies the resulting `.so` into an Android project's `jniLibs`.

Installed because: Requested by the `MAG-P0-A` spike. `uniffi-bindgen` is
not a host tool: each crate carries its own binary.

Native dependency closure: None beyond `cargo`.

Session authority: None.

Flatpak containment: Not applicable.

Current consumers: The future `magnetita-android` build scripts.

Classification: Chosen tool.

Decision: accepted by the author on 2026-09-08.

Component: Android Studio 2026.1.3 as the Flatpak
`com.google.AndroidStudio`, with its SDK at
`~/.var/app/com.google.AndroidStudio/data/Android/Sdk` (platforms 35 and
36.1, build-tools 34 to 37, platform-tools) and NDK 30.0.16248370 added
through its SDK manager

Observed role: The Android SDK, NDK and Gradle host for the phone side of
Magnetita; `cargo-ndk` runs outside the sandbox and reads the same SDK
directory, so the repository's scripts point `ANDROID_HOME` and
`ANDROID_NDK_HOME` there.

Installed because: The author already used it for other Android projects;
the NDK was added for `MAG-P0`.

Native dependency closure: Flatpak runtime; the SDK lives in the app's data
directory, outside the host package manager.

Session authority: None while closed.

Flatpak containment: Standard Android Studio Flatpak permissions; the SDK
directory is readable from the host, which is what the build relies on.

Current consumers: The scratch spike project during `MAG-P0`, deleted on
2026-09-09; the future `magnetita-android` project.

Classification: Chosen application.

Decision: accepted by the author on 2026-09-08.

## Virtual input device for Magnetita (2026-09-09)

`magnetitad` creates one `uinput` device ("Magnetita phone") for the
phone's trackpad and keyboard. It needs write access to `/dev/uinput`,
which this host grants through the `uaccess` udev rule Solaar installed
(`/dev/uinput` tagged `uaccess`, so the seat's user gets an ACL). Without
that rule, add one: `KERNEL=="uinput", TAG+="uaccess"` in
`/etc/udev/rules.d/`. The daemon logs `input: /dev/uinput unavailable`
once and drops input when the grant is missing.

## Host change record — 2026-10-08, desktop handlers and the file-manager activation

The author changed these on 2026-10-08 while closing the pending decisions
above. The `mimeapps.list` changes are hand edits of the author's
configuration; the D-Bus activation file is installed by Siderita's deploy, so
it is a repo-owned file, not a hand change. A backup of the previous
`mimeapps.list` was kept outside the repository.

Component: `~/.config/mimeapps.list`, image types

Observed role: `[Default Applications]` pins `image/png`, `image/jpeg`,
`image/gif`, `image/webp`, `image/bmp`, `image/tiff`, `image/avif`,
`image/jxl` and `image/heif` to `org.celestina.Fluorita.desktop`.

Installed because: The image MIME handler decision above.

Native dependency closure: None; G'MIC 4.0.5 stays as the Krita plugin.

Session authority: Fluorita is the effective image handler.

Flatpak containment: Not applicable.

Current consumers: Any application opening an image through the MIME default.

Classification: Celestina platform.

Decision: accepted by the author on 2026-10-08.

Component: `~/.config/mimeapps.list`, text types

Observed role: Every type Grafita's desktop entry declares, plus
`text/x-python3` and `text/css`, is pinned to `org.celestina.Grafita.desktop`,
replacing the `dev.zed.Zed.desktop` pins of `text/plain`, `text/x-csrc`,
`text/x-python3`, `text/css` and `application/json`.

Installed because: The text MIME handler decision above.

Native dependency closure: None; Zed stays installed as the author's IDE.

Session authority: Grafita is the effective text handler.

Flatpak containment: Not applicable.

Current consumers: Any application opening a text file through the MIME
default.

Classification: Celestina platform.

Decision: accepted by the author on 2026-10-08.

Component: `~/.config/mimeapps.list`, `application/zip`

Observed role: The dead association with `org.gnome.FileRoller.desktop` was
removed from both sections. No handler is assigned.

Installed because: File Roller was uninstalled; its desktop entry no longer
exists.

Native dependency closure: None.

Session authority: None.

Flatpak containment: Not applicable.

Current consumers: None; Siderita handles archives as file operations.

Classification: Unowned residue, removed.

Decision: accepted by the author on 2026-10-08.

Component: `~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service`

Observed role: Activates `~/.local/bin/siderita --file-manager` for the
`org.freedesktop.FileManager1` name; the process starts hidden and shows the
requested folder.

Installed because: Siderita 1.11 (SID-H1-R) installs it from its deploy; it is
owned by the repository, not a hand change.

Native dependency closure: None.

Session authority: Siderita owns the file-manager name on activation; a
`--portal` process no longer serves it.

Flatpak containment: Flatpaks allowed to talk to the name now reach Siderita.

Current consumers: Applications that reveal files through the freedesktop
interface.

Classification: Celestina platform.

Decision: accepted by the author on 2026-10-08. Evidence:
`siderita/docs/evidence/2026-10-08-filemanager1-activation.md`.

## Host change record — 2026-10-09, the PDF role and the capture role

EXT-1 (reading and capture) ends with two desktop roles that used to sit
outside the suite now having a first-party owner. This record states what the
suite provides and which actions stay with the author; it was written by the
program's exit unit (`EXT-1-C`) and changes nothing on the host.

Component: `application/pdf`

Observed role: the design of 2026-10-09 recorded `xdg-mime query default
application/pdf` answering the LibreWolf browser; a PDF opened from Siderita
or a launcher left the suite for the browser.

Installed because: no deliberate PDF handler had been chosen; the browser
declares the type and was the only candidate.

Native dependency closure: Calcita 1.0.0 reads PDFs with QtPdf, which Qt
6.12 already ships (`qt6-webengine` provides the `QtQuick.Pdf` module); no new
package.

Session authority: Calcita's desktop entry declares `MimeType=application/pdf;`
(CAL-1-C), so it is a candidate handler, not yet the default. Siderita's
«Abrir en» offers Calcita for PDFs regardless of the default (EXT-1-C).

Flatpak containment: not applicable to the choice of handler; the browser
keeps declaring the type as a candidate, which is not a changed default.

Current consumers: any application opening a PDF through the MIME default.

Classification: Competing desktop authority, until the default is pinned.

Proposal: pin `application/pdf=org.celestina.Calcita.desktop` under
`[Default Applications]` in `~/.config/mimeapps.list`, a step of
`VAL-CAL-DARK` in `calcita/VALIDATION.md` on the real session.

Risk: a malformed PDF the browser rendered may be refused by QtPdf; the
browser is still reachable through «Abrir con…».

Rollback: remove the pin, or restore the previous `mimeapps.list` backup.

Missing evidence: `VAL-CAL-OPEN` and `VAL-CAL-DARK`.

Decision: pending — the pin is the author's hand edit of
`~/.config/mimeapps.list`; once it is made, the browser no longer holds the
PDF role, and the author records the date here.

Component: screen capture and recording (Selenita 1.0.0, with `grim`,
`slurp`, niri's screenshot actions and the ScreenCast portal)

Observed role: Selenita holds the capture role: a screenshot of the screen,
the focused window or a region, with a delay, to the clipboard and the
pictures folder, with a history; and a recording of a monitor to MP4 through
the ScreenCast portal (`wlr` under niri) and GStreamer.

Installed because: capturing and recording the screen were the two daily
tasks that still went to the terminal (`grim`, `slurp`, a GStreamer
pipeline by hand).

Native dependency closure: `grim` and `slurp` stay installed as Selenita's
tools (it orchestrates them through the `SELENITA_TOOLS_DIR` seam rather than
re-implementing the Wayland screencopy protocol); `slurp` draws in the theme's
accent. The recording runs `gst-launch-1.0 -e` as a child, so no GStreamer
library is linked into the window.

Session authority: Selenita serves `org.celestina.Selenita` and its own
`org.celestina.Selenita1` (`Capture`, `ToggleRecording`, `StopRecording`) so
the niri key bindings in `selenita/README.md` reach the running window. niri's
own screenshot UI (`niri msg action screenshot` and the default `Print`
binding) remains available and untouched; it is not a competing authority,
because it is the compositor's and Selenita uses `screenshot-window` itself.

Flatpak containment: not applicable.

Current consumers: the author's `Print` family of key bindings once they point
at `selenita --screenshot …` and `--record`; Siderita and Fluorita for the
results («Abrir en Fluorita», show in Siderita).

Classification: Celestina platform (Selenita); chosen tools (`grim`, `slurp`).

Proposal: keep `grim` and `slurp`; bind the keys as `selenita/README.md`
shows. Recording needs `gst-plugins-good` for `mp4mux`, which is **absent on
the host** (`gst-inspect-1.0 --exists mp4mux` exits 1, measured read-only by
the SEL-1-B spike); until it is installed the recording card says so and the
button is disabled. `gst-plugins-ugly` (`x264enc`), `gst-libav`
(`avenc_aac`) and `gst-plugin-va` (`vah264enc`) are already present.

Risk: none for screenshots; a recording without `mp4mux` never starts, by
design.

Rollback: unbind the keys; the compositor's screenshot UI is unchanged.

Missing evidence: `VAL-SEL-SHOT` and `VAL-SEL-REC` in `selenita/VALIDATION.md`
on the real session; `VAL-SEL-REC` needs the package above.

Decision: pending — installing `gst-plugins-good` and binding the keys are the
author's actions; this record grants no authority to install anything.

Addendum 2026-10-10 (SEL-1-F): `gst-plugins-good` is installed and the keys
are bound in the author's niri `tools` mode. The ScreenCast backend is now
the suite's own build of xdg-desktop-portal-wlr, made by
`selenita/scripts/build-portal.sh` from upstream `c0255d7b` and the patches
in `selenita/packaging/xdg-desktop-portal-wlr/` (a frameless buffer
stamped with time 0 stalled every GStreamer consumer; see
`selenita/docs/evidence/2026-10-10-capture-portal.md`). It installs to
`~/.local/libexec` and runs through the same systemd user drop-in as
before; the distribution's `/usr/lib/xdg-desktop-portal-wlr` stays
installed. The September recipe of the removed Qt shell
(`build-patched-xdpw.sh`) was superseded by it and left the tree with that
shell (CEL-QT-REMOVE). `xdg-desktop-portal-gnome`, which would capture through niri's own
`org.gnome.Mutter.ScreenCast`, stays out by the author's choice: the suite
carries no foreign capture stack.

## Host change record — 2026-10-10, the preview role and the edit role

PRV-1 (capture preview) ends with a capture shown in a corner of the screen
after it is taken and a floating editor one click away. This record states
what the suite provides and what changed on the host; it was written by the
program's exit unit (`PRV-1-E`), which installs nothing. The one host change,
two niri window rules, was approved by the author and made in the author's
configuration on 2026-10-10 before this record.

Component: the corner preview (Selenita 1.1.0, its «Vista previa» window)
and two niri window rules in `~/.config/niri/config.kdl`

Observed role: after every capture saved to a file and every finished
recording, Selenita shows a frameless window titled «Vista previa» with the
picture or the recording's first frame for five seconds; it can be dragged
into any program that takes files (a `text/uri-list` copy) and a click hands
the file to Fluorita (`org.celestina.Fluorita1.Edit`, or `fluorita --edit`).

Installed because: a capture is most often taken to be sent or touched up at
once, and a video cannot travel through the clipboard; the drag is how it
reaches a chat.

Native dependency closure: none new. niri cannot let a client place its own
window, and layer-shell-qt was ruled out as a new dependency; the window is
placed by two window rules in the author's configuration instead. The
recording's first frame comes from a short `gst-launch-1.0` child through
Selenita's existing tool seam (`qtdemux` and `pngenc` from
`gst-plugins-good`, installed since the SEL-1-F addendum above, and an
H.264 decoder from `gst-libav` or `gst-plugin-va`, both already present).

Session authority: the rules match only Celestina's own windows. The first
(`app-id` `^org\.celestina\.Selenita$`, `title` `^Vista previa$`) opens the
preview floating, without focus (`open-focused false`), 24 px from the
bottom-right corner of the output; the second (`app-id`
`^org\.celestina\.Fluorita$`, `title` `^Editar — `) opens Fluorita's edit
windows floating. Selenita's and Fluorita's main windows and every other
application are untouched. Selenita gains `Adopt` on its own
`org.celestina.Selenita1` and Fluorita serves its own
`org.celestina.Fluorita1` with `Edit` ([ADR
0012](docs/decisions/0012-suite-conventions.md#follow-ups)).

Flatpak containment: not applicable.

Current consumers: Selenita's preview and Fluorita's floating editor; the
author's `Print` family of key bindings, which now end in the preview.

Classification: Celestina platform (Selenita, Fluorita); session
configuration (the two window rules).

Proposal: keep the rules. The diff and its validation are in
`docs/evidence/2026-10-10-capture-preview-exit.md`; the running niri build
reports the configuration valid with them.

Risk: none beyond Celestina's windows. A title other than these two (another
language for the product copy) would match no rule and open the window tiled
and focused, as any new window.

Rollback: remove the two `window-rule` blocks; without them the preview
opens tiled and focused, as any new window, and the editor tiled.

Missing evidence: `VAL-SEL-PREVIEW` in `selenita/VALIDATION.md` and
`VAL-FLU-EDIT-WINDOW` in `fluorita/VALIDATION.md` on the real session.

Decision: accepted by the author on 2026-10-10; the two rules are in the
configuration.

Component: video trimming (Fluorita 1.7.0, through `/usr/bin/ffmpeg`)

Observed role: Fluorita's floating editor trims a video's duration
frame-accurately: it runs `/usr/bin/ffmpeg` as a child process (VA-API H.264
when a render node and `h264_vaapi` exist, else x264 at CRF 21, retried once
with x264 after a VA-API failure; AAC audio) into a hidden file beside the
original, published only after the child exits 0.

Installed because: a recording is often cut before it is sent; the H.264
keyframe every second of Selenita's recordings makes a lossless cut a second
coarse, so the trim re-encodes ([ADR
0009](docs/decisions/0009-editing-without-an-encoder.md), amended on
2026-10-10 for this one operation).

Native dependency closure: none new. `/usr/bin/ffmpeg` belongs to the
`ffmpeg` package (`pacman -Qo /usr/bin/ffmpeg`: ffmpeg 2:9.0.2-2.1), which
`mpv`, the package that provides the libmpv Fluorita links, already depends
on; Fluorita links no FFmpeg library of its own and runs the program only as
a child.

Session authority: none; a child process of the editor, killed on a cancel,
a close or an orderly exit.

Flatpak containment: not applicable.

Current consumers: Fluorita's edit window for videos.

Classification: Celestina platform (Fluorita); an existing package used as a
tool.

Proposal: nothing to install or remove.

Risk: a Fluorita that crashes during a trim leaves the child to run to its
end and its hidden file beside the original (`fluorita/STATUS.md`); the
original is never touched.

Rollback: not applicable; the package is required by `mpv` regardless.

Missing evidence: `VAL-FLU-TRIM` in `fluorita/VALIDATION.md` on real
recordings.

Decision: nothing to install; recorded on 2026-10-10.

Addendum 2026-10-10 (PRV-2): the first rule never matched. Qt on Wayland
appends the application's display name to a window title, so the preview's
title is «Vista previa — Selenita» and `^Vista previa$` left it tiled and
focused. The rule in the author's configuration now reads `title` `^Vista
previa` (corrected by the coordinator on 2026-10-10 at the author's
request; the running niri reports the configuration valid). Selenita's
recordings folder is renamed `Grabaciones` in the same program.

Addendum 2026-10-11 (SEL-4): Selenita's recording controls change two
host settings, both applied by the coordinator at the author's request on
2026-10-11 with backups in the session scratchpad. The ScreenCast
backend's output chooser (`~/.config/xdg-desktop-portal-wlr/config`,
`chooser_cmd`) is now `/home/toni/.local/bin/selenita --pick-output`:
it answers at once with the focused monitor when Selenita has just asked
for one (`selenita --record-focused`, the `V` binding, a one-shot request
in `$XDG_RUNTIME_DIR/selenita/pick-output` that lives at most 30 s), and
otherwise runs the previous chooser, `celestina --pick-output`, unchanged,
so every other screencast (a browser sharing a screen) still asks.
Rollback: set `chooser_cmd` back to
`/home/toni/.local/bin/celestina --pick-output` and restart
`xdg-desktop-portal-wlr.service`. The niri configuration gains a third
window rule (`app-id` `^org\.celestina\.Selenita$`, `title` `^Grabando`,
floating at the top centre without focus) for the recording bar, and
`V { spawn "selenita" "--record-focused"; }` in the author's `tools` mode;
the running niri reports the configuration valid. Selenita's own
`org.celestina.Selenita1` gains `RecordFocused`. The recording's pause
joins segments with `ffmpeg -f concat -c copy`, the `ffmpeg` already
present through libmpv: nothing new is installed.

Addendum 2026-12-15 (SEL-RUST-3): the Rust build becomes the installed
`selenita` under the same `org.celestina.Selenita`, and two of the three
window rules above are obsolete. Its corner preview is a layer surface the
application places itself, not a window titled `"Vista previa"`, and its
recording controls are the shell's recording capsule, which reads `State`
and `Elapsed` on `org.celestina.Selenita1`; no window titled `"Grabando"`
exists any more, and the shell no longer looks for one. The author removes
the two Selenita `window-rule` blocks (`title` `^Vista previa` and
`^Grabando`) from `~/.config/niri/config.kdl`; left in place they match
nothing and do no harm. Fluorita's rule (`^Editar — `), the key bindings,
the `V` binding and the portal's `chooser_cmd` (`selenita --pick-output`,
which the Rust build answers the same way) stay. Nothing is installed or
removed on the host by this unit.

Addendum 2026-12-26 (COH-1): `selenita --pick-output` without a fresh request
no longer runs `celestina --pick-output`; it asks in Selenita's own window.
`SELENITA_FALLBACK_CHOOSER` is no longer read, so a drop-in of the portal
backend that sets it (`selenita-fallback.conf`) does nothing and can be
removed. This unit changes no host setting.
