# Pirita: environments and runners as configurable as Bottles

Unit `PIR-7`. One delivery, one landing, `maintenance`.

## Why

The author: runners cannot be deleted or updated, and Pirita configures less than Bottles.
Today a bottle page edits only the runner, Wayland and isolation; variables and DLL overrides
are read-only; no bottle can be created, renamed, duplicated or deleted; no prefix tool opens.

## Approaches

- **A, one page** (chosen by the author on 2026-12-27): the bottle page shows every setting in
  the program page's cards, under its programs. Reuses `program::rows`; nothing hidden.
- **B, tabs** `Programas | Ajustes | Herramientas`: shorter page, settings one click away.

Preview shown in session and approved on 2026-12-27: variant A, and the runners rows below.
Dialogs were not previewed: show them to the author before building their chunk.

## Behaviour

1. **Bottle page.** Cards: programs, `AVANZADO`, `AISLAMIENTO`, `DEPENDENCIAS`, `HERRAMIENTAS`;
   then `LANZAMIENTO`, `RENDIMIENTO`. Every program-page setting is editable on the bottle,
   plus FSR sharpness and `"MangoHud al empezar"`.
2. **Variables and DLL overrides**, bottle and program: a dialog lists the entries, each with a
   remove button, and one field `NOMBRE=valor` with `"Añadir"`. A program sees only its own.
3. **Runners.**
   - A Bottles copy updates like a downloaded one: its release tag is the second word of its
     `version` file.
   - Deleting a runner in use asks which installed runner its programs move to, copies the
     affected prefixes first (as updating does), switches, then deletes.
   - Steam and system runners stay read-only; a Steam one offers `"Copiar a Pirita"`.
   - Two installed runners never share an id: the later one gets the suffix ` (Steam)`.
   - A row with no action says why.
4. **Environments.** Side list `"Nuevo entorno"` (name, runner). Bottle menu: `"Renombrar"`
   (name only; folder stays), `"Duplicar"` (reflink prefix, new program ids), `"Borrar"`
   (confirmation names the programs and the size; refused while one of them runs).
   Program menu: `"Quitar de Pirita"` (the game's files stay).
5. **Tools.** `winecfg`, `regedit`, `uninstaller`, inside the bottle's sandbox, one at a time.
6. **`"Traer de Bottles"`.** Copies newer files of `drive_c/users/{steamuser,Public}` from the
   Bottles bottle that shares program ids with the environment (asked when none or several).
   Backs up the environment's `users` first under `copias/`; never deletes; never follows a
   symlink; keeps a file newer in Pirita and reports how many; refused while a game runs or
   while Wine runs on the Bottles side. The registry is not touched.

## Not in scope

Deleting ProtonPlus's runners; syncing automatically; registry merge; Steam games.

## Constraints

- `pirita` is at 17,227 of its 20,000-line cap: file and process logic goes to `pirita-core`
  and `pirita-io`.
- Product copy only in `pirita/src/copy.rs`. Lists show every entry.
- No blocking IO on the UI thread; every action works by keyboard.
