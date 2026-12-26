# Pirita: isolating the programs it starts (PIR-2)

## Why

PIR-1 starts every Windows program as the author's user with no isolation. Wine is not a sandbox:
an `.exe` reaches the whole home through the `z:` drive (`z: -> /` in every imported prefix) and can
run Linux code. Bottles ran in Flatpak, whose sandbox showed a program only Bottles' data and the
folders the author allowed. Uninstalling Bottles (VAL-PIR-8) must not lower that bar. Found by the
author on 2026-12-24.

## References

- Preview, approved by the author on 2026-12-24 (variant 9A):
  `/home/toni/CODIGO/previews/2026-12-24-pirita-aislamiento/index.html`. Not chosen: 9B (inside
  Avanzado). States 10A (off), 10B (folders dialog), 10C (bottle) as drawn. No screenshots under
  `docs/evidence/`: the headless capture draws no backdrop blur.
- PIR-1 design: [`2026-12-20-pirita-design.md`](2026-12-20-pirita-design.md).

## Facts (host, 2026-12-24)

| Fact | Value |
|---|---|
| `bwrap` | `/usr/bin/bwrap`, 0.13.1 |
| `xdg-dbus-proxy` | `/usr/bin/xdg-dbus-proxy` |
| Bottles' Flatpak access | `filesystems=/mnt/wd4t/JUEGOS;/mnt/samsungT7/JUEGOS;/run/udev:ro;!~/Games/umu;/mnt/samsung990/JUEGOS` in `~/.local/share/flatpak/overrides/com.usebottles.bottles`; also network, `devices=all`, X11, and `org.freedesktop.Flatpak=talk` (which lets a process leave the sandbox) |
| Imported drives | `z: -> /`, `d: -> /mnt/samsungT7`, `g: -> /mnt/wd4t` |
| Display | `WAYLAND_DISPLAY=wayland-1`, `DISPLAY=:0` (`/tmp/.X11-unix/X0`) |
| Devices | `/dev/dri/*`, `/dev/ntsync`, `/dev/input/event*`, `/dev/hidraw*` |

## Goals

- Every Wine process Pirita starts runs inside `bwrap`: the game and its launchers, installers,
  prefix creation, registry import, winetricks, `wineserver -k`.
- Inside, a program sees: a read-only system (`/usr`, `/etc`, `/sys`, `/run/udev`), the runner
  read-only, its prefix read-write, its own executable's folder read-write, and the folders the
  person chose (read-write or read-only). Nothing else of the home.
- Three settings, inherited like the others: `"Aislar el programa"` (default on), `"Red"` (default on),
  `"Carpetas que ve"` (the bottle's list plus the program's own). Shown as the approved block
  `"AISLAMIENTO"` between Lanzamiento and Rendimiento on the program and bottle pages.
- Import fills a bottle's folders from Bottles' Flatpak `filesystems=` (absolute paths that exist;
  `!`, `xdg-*` and `~` entries skipped; `:ro` kept as read-only).
- Existing PIR-1 manifests: on first load, a bottle with no isolation keys gets isolation on and its
  folders from Bottles' override if readable, else the folders of its programs' executables; the
  rewrite is atomic like every save.
- Turning isolation off for a program is possible (a program that cannot run isolated) and is
  loud: amber row and the fixed warning of state 10A.

## Non-goals

- No protection against kernel, GPU-driver or Wine exploits.
- No per-program device choice: the GPU, `/dev/ntsync`, input and hidraw devices are always given.
- No change to Melibea, niri, the shell or other apps. No Flatpak packaging of Pirita.
- No isolation of host tools Pirita itself runs (`curl`, `tar`, `wine --version` on a runner Pirita
  verified).

## Anti-goals

- A game that worked under Bottles fails silently when isolated: a launch that fails to start the
  sandbox says so in the window and in the watcher's log; nothing falls back to an unisolated run.
- Two sandboxes of one bottle start two `wineservers` on the same prefix.
- The pause, play time, Guide and `"Cerrar el juego"` stop working.

## Approaches

| Approach | Trade-off | Choice |
|---|---|---|
| `bwrap` per launch, built by Pirita | Fine-grained, already installed, no daemon; Pirita owns the argument list | **Chosen** |
| Run Pirita itself as a Flatpak | Reproduces Bottles, but the suite is not packaged that way and the whole app would be confined | No |
| Only remove `z:` and the whole-disk drives | Cheap, but Wine programs still call Linux directly | No (`z:` stays, harmless inside the sandbox) |
| Landlock from the watcher | No mount namespace: `/proc`, sockets and devices stay open | No |

## Design

### The sandbox

`pirita-core::sandbox` is pure: `fn wrap(spec: &SandboxSpec, inner: &[OsString]) -> Vec<OsString>`
gives the `bwrap` argument list. `pirita/src/io` runs it. Arguments, in order:

- `--unshare-user-try --unshare-pid --unshare-uts --unshare-cgroup-try`, `--unshare-ipc` only for a
  program without `DISPLAY` and without gamescope, which gets no X socket either (PIR-5: X's MIT-SHM
  needs the host's IPC namespace), `--unshare-net`
  when `"Red"` is off; `--new-session`; `--die-with-parent` is not used (the watcher may end first).
- `--ro-bind /usr /usr`, the `/bin /lib /lib64 /sbin` symlinks as the host has them, `--ro-bind /etc
  /etc`, `--ro-bind /sys /sys`, `--ro-bind-try /run/udev /run/udev`, `--proc /proc`, `--dev /dev`,
  `--dev-bind-try` for `/dev/dri`, `/dev/ntsync`, every `/dev/input/event*` and `/dev/hidraw*` present
  at launch, `--tmpfs /tmp`, `--tmpfs $HOME`, `--tmpfs $XDG_RUNTIME_DIR` (mode 0700).
- Display and sound: `--ro-bind` of `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY`,
  `$XDG_RUNTIME_DIR/pipewire-0`, `$XDG_RUNTIME_DIR/pulse/native`, `/tmp/.X11-unix/X<n>` for
  `DISPLAY`, each only when it exists.
- The runner `--ro-bind`; Pirita's `components/` `--ro-bind`; the prefix `--bind`; the executable's
  folder `--bind`; each chosen folder `--bind` or `--ro-bind`; `~/.config/MangoHud` `--ro-bind-try`.
  Every path is canonicalised before binding; a folder that does not exist is skipped with a
  warning.
- Wine's server directory: `--bind $XDG_RUNTIME_DIR/pirita/wine /tmp/.wine-<uid>` in every sandbox,
  so sandboxes of one prefix share one `wineserver`, and `wineserver -k` runs in a sandbox with the
  same binds.
- `--clearenv` then `--setenv` for each variable of the launch plan (`PIRITA_RUN` included);
  `HOME` stays the real path (it is a tmpfs inside); `DBUS_SESSION_BUS_ADDRESS` is unset unless the
  proxy runs.
- D-Bus: with gamemode on, the watcher starts `xdg-dbus-proxy $DBUS_SESSION_BUS_ADDRESS
  $XDG_RUNTIME_DIR/pirita/bus-<token> --filter --talk=com.feralinteractive.GameMode` before the
  game, binds the socket at `$XDG_RUNTIME_DIR/bus` inside and points `DBUS_SESSION_BUS_ADDRESS` at
  it; the proxy ends with the session. Without gamemode there is no bus inside.
- Order of wrappers: `gamescope … --` outside, then `bwrap …`, then `gamemoderun mangohud wine …`
  inside.

Folder rules (`pirita-core::sandbox::check_folder`): absolute; not `/`, not `$HOME`, not a parent
of `$HOME`, not under `~/.ssh`, `~/.gnupg`, `~/.local/share/keyrings` or Pirita's own data. A
refused folder is named in the dialog with its reason.

### What keeps working, and why

- Liveness and play time: the watcher scans the host `/proc`; sandboxed processes keep host pids,
  the same uid and the `PIRITA_RUN` variable.
- Pause: Melibea finds games by their environment and freezes their cgroup; `bwrap` changes
  neither (`--unshare-cgroup-try` only hides the path inside).
- `z:` and the drive letters stay in the prefix; inside the sandbox `/` is the sandbox's root, so
  `z:` sees only what is bound, as under Flatpak.

### Model

`BaseSettings` gains `isolate: bool` (default `true`), `network: bool` (default `true`),
`folders: Vec<Folder { path: PathBuf, writable: bool }>`. `ProgramSettings` gains
`isolate: Setting<bool>`, `network: Setting<bool>` and `folders: Vec<Folder>` (its own, added to
the bottle's; a path in both takes the program's mode). `schema` stays 1; the new keys default
through serde, and the first-load migration above writes them.

### Screens

As preview 9A and 10A–10C. Copy (Spanish, `copy.rs`): `"AISLAMIENTO"`, `"Aislar el programa"`
(`"Aislar los programas"` on a bottle), `"Red"`, `"Carpetas que ve"` (`"Carpetas que ven"`), `"Cambiar"`,
`"Apagado: ve y puede cambiar toda tu carpeta personal"`, `"{name} se lanza sin aislamiento"`, `"Puede
leer y cambiar todo lo que tú puedes: tu carpeta personal, tus claves, tus otros programas. Apágalo
solo para un programa del que te fíes y que no funcione aislado."`, `"Volver a aislarlo"`, `"Carpetas
que ve {name}"`, `"DE LA BOTELLA {bottle}"`, `"SOLO DE ESTE PROGRAMA"`, `"Lectura y escritura"`, `"Solo
lectura"`, `"Añadir carpeta"`, `"Quitar carpeta"`, `"El prefijo y el runner siempre están. De tu carpeta
personal solo ve lo que añadas aquí."`, `"Guardar"`, `"Cancelar"`, and one sentence per refused folder
reason. The bottle's folders sub-line ends `"· traídas de los permisos de Bottles"` after an import.

## Constraints

- Pure parts in `pirita-core` (`sandbox`, settings, migration rule); IO in `pirita/src/io/sandbox.rs`.
- No new crate dependency. `bwrap` missing: the tools check lists it, and an isolated launch refuses
  with a message; never an unisolated fallback.
- One landing (PIR-2), `--kind maintenance` or `milestone` as the version guard allows.

## Left to the builder

- Exact message strings for each refused-folder reason.
- Whether `/etc` needs narrowing (for example `/etc/passwd` only) if a game misbehaves; start with
  the whole `/etc` read-only.
