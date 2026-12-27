# Malaquita: AppImage (design)

Approved by the author on 2026-12-26, preview included (`CODIGO/docs/planes/2026-12-26-malaquita-appimage-preview/`,
D1 B, D2 A). The preview fixes content and flow; density, radii and components are COH-1's.
Contract: `CALISTO/docs/superpowers/specs/2026-12-26-calisto-f5b-appimage-design.md` §6-9.

## Intent

Install, update, roll back and remove AppImages from Malaquita. Calisto does all the file work; Malaquita is the
door. Without it an AppImage is installed only from a terminal.

## Goals and limits

- In: install sheet (double click or button), Installed, card, Updates, review stops, errors.
- Out: AppImage catalog or search; reading files, `curl` or `gpg` from Malaquita; deciding keys or editing
  permissions (Barita); the leftovers inventory (a separate unit, on hold).
- Never: run the AppImage; check a permission by default.
- Calisto is reached through `calisto-client` (protocol 9). Calling `calisto appimage` was rejected: text parsing,
  no progress, against §9.

## Parts

1. `calisto-client`: `inspect(path)` and `check(name)`; the fake answers them and runs jobs.
2. `malaquita-core`: translates the `appimages` area and `Inspected` to sheet, rows and card. No toolkit, tested.
3. Entry: `--install <path>` (canonical path, handed to the running window). A second desktop entry,
   `org.celestina.Malaquita.AppImage.desktop`, `NoDisplay=true`, carries the MIME types and `%f`: `%f` in the main
   entry would leave `--install` without a value on a plain start.
4. `Instalar un AppImage…` in Installed opens the portal's file chooser.
5. Sheet (a screen): name, version, sizes, signature, update origin, Electron, unchecked permissions with their
   reason. Install sends `appimage_install {path, sha256, replace, grants}`. `exists.relation`: `newer` updates,
   `older` installs with a warning, `same` offers nothing.
6. Installed: origin and filter `AppImage`; card with version, previous, signature, update, permissions («Cambiar
   en Barita»), `Volver a la anterior` (only with `previous`; allowed while the app runs, with a note) and `Quitar`
   with a confirmation.
7. Updates: group `AppImage`; `check {null}` on opening and on `Comprobar`; `Actualizar todo` adds one
   `appimage_update` per app with `available`, after repositories, AUR and Flatpak.
8. Jobs: install, update and rollback use the panel Malaquita has (one at a time), with the job's phases and
   `Cancelar` (`appimage_cancel`). `last_failure` shows on the row; closing it sends `appimage_dismiss`.
9. Review: `review` on an app or `review_needed` stops with a note that Calisto needs the person, whose review button opens
   `barita --page permisos --app calisto:<profile>`. The rest of the queue goes on.

## States

| Situation | Shown |
|---|---|
| Calisto stopped or protocol < 9 | notice and `Reintentar`; repositories, AUR and Flatpak unchanged |
| Calisto's switch on | no AppImage rows (`calisto-client` does not subscribe then); a notice says Calisto is off |
| `inspect` or install refused | one sentence per reason; nothing installed |
| `busy` | Calisto has another AppImage in hand; retry |
| Path that no longer exists | error on the sheet |

## Proof

`malaquita-core`: every reason and version relation. Window with `MALAQUITA_FAKE=1` and the client's fake: sheet,
unchecked permissions, grants sent, filter, rollback with the app running, `Actualizar todo`, review stop. No
smoke. On screen: the author's validation with the samples of `CODIGO/spikes/calisto-f5b/muestras`.
