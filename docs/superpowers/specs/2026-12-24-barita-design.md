# Barita design (E2 of F3)

Approved by the author on 2026-12-24 (preview, ten recommendations, icon variant A). Source of truth for the
wider F3 design (Calisto side, sections 1-6, and the shell scopes, section 8):
`/home/toni/CODIGO/docs/planes/2026-12-24-barita-f3-design.md`. Approved preview:
`/home/toni/CODIGO/docs/planes/2026-12-24-barita-preview-artefactos/index.html`, summary
`/home/toni/CODIGO/docs/planes/2026-12-24-barita-preview-resumen.md`. The preview is the reference for the
implementation and the final review.

## 7. E2: Barita (Celestina)

### 7.1 `calisto-client` (`celestina-rs/crates/calisto-client`)

- Own serde types for v2 with v1 fallback; no dependency on a Calisto crate. `proto/fixtures/v1` and `v2` copied at
  the Calisto commit the crate targets, named in its `README.md`; its tests read them.
- Socket: `$CALISTO_SOCKET` or `$XDG_RUNTIME_DIR/calisto.sock`, trusted only when it is a socket owned by the user
  with mode 0600 and no link, read with a bounded line reader. `melibea-client::socket` already owns that check and
  reader; the plan either reuses it or moves it to a shared owner. No second copy.
- One subscription thread for the areas a window shows, with reconnection and backoff; `act` and `undo` as one
  blocking call each, run on a worker. A fake source built from the fixtures and from the preview's data, for tests
  and `BARITA_FAKE=1`.
- States it reports: absent (no socket), stopped (socket refuses), disabled (`mode`), older service (answers v1
  only: read-only), newer service (`incompatible_version` without a version in common), and per area
  `ready`, `starting`, `unavailable`.

### 7.2 The application (`barita/`)

- A registered project in `docs/projects.toml` (id and prefix `barita`), built on the shell's target like the other
  Rust applications: `AGENTS.md`, `README.md`, `STATUS.md`, `ROADMAP.md`, `VALIDATION.md`, the five production
  scripts, `org.celestina.Barita.desktop`, the single-instance hand-off.
- Structure by section, as Hematita: `app`, `copy`, `source`, `summary`, `vulnerabilities`, `sensors`,
  `permissions` (list, editor, leftover, screencast, dialogs), `reviews`, `listeners`, `services`, `drift`.
- Behaviour is the preview's. What the preview could not say:
  - A grant goes as `dry_run` first; `warnings` with `broad` opens the confirmation, with the difference of
    `before` and `after`; otherwise the action is sent at once. Reset and removal always confirm.
  - The notice's `Deshacer` sends `undo` with the result's `undo_id`. `Marcar todo como visto` and `Olvidar todos`
    are one `act` with several actions, so one undo.
  - `changed_since`, `failed` and `refused` open the failure dialog of the preview with Calisto's reason code
    mapped to Spanish copy.
  - Under 720 px of width Permisos shows one page per application (preview decision 2).
  - `Abrir en Hematita` starts Hematita through its activation; on its Servicios page when Hematita's arguments
    allow it, plain otherwise.
  - Times show in the session's time zone.
- A state the preview did not show: a Calisto that only speaks v1. The pages work; in Permisos the controls are
  disabled and a line says the installed Calisto cannot change permissions yet. The author sees this copy in the
  plan before it is built.
- Application icons come from the icon theme as in Hematita; an uninstalled application gets the generic one.

### 7.3 What the toolkit lacks

| Piece | Where | Why |
|---|---|---|
| A notice with one action button | `celestina-app-kit` `notice` and the host | `Deshacer`. Keyboard reachable, same timing, restores focus |
| A table with column titles | to be decided in the plan | Hematita's `processes/table.rs` is local. Barita is the second consumer (three tables). The plan compares both and extracts the real intersection into `celestina-app`, or records why they differ |

Everything else the preview uses exists: side list and rail, top bar, card and row, check capsule, icon switch,
segmented control, field, capsule and icon buttons, virtual list, scroll area, modal, mono text.

### 7.4 The application icon

`celestina-style/icons/apps/org.celestina.Barita.svg` is visible and has no approved look. Two or three variants go
to the author as a preview before the plan is approved; the landing needs the file.

### 7.5 Validation rows (author, real session)

`VAL-BAR-1` each page against `calisto <area>`; `VAL-BAR-2` change, undo and reset a permission, with Flatseal
reading and writing in between; `VAL-BAR-3` remove a leftover and undo; `VAL-BAR-4` Calisto stopped, then started,
with the window open; `VAL-BAR-5` keyboard only; `VAL-BAR-6` 640×420 and scale 1.5.

