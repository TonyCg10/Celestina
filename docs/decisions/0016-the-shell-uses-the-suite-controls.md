# ADR 0016: The shell uses the suite's controls

- **Date:** 2026-12-11
- **Status:** accepted

## Context

[ADR 0015](0015-app-windows-on-the-shell-toolkit.md) kept the shell's own buttons,
switches and sliders and gave the applications theirs in `celestina-app`, with one
later unit to unify them, and stated that nothing in the shell depends on
`celestina-app`. The identity direction's §5.5 then defined the suite's controls
(capsule button, icon toggle, check capsule, capsule slider, field) and glyph
motion, and units A2 and A3 of the app-base plan built them in `celestina-app`
only. The shell still draws the old controls.

The author approved on 2026-12-11 the
[preview](../superpowers/specs/2026-12-11-shell-controls-preview/index.html) of the
shell on the new controls (variant V2) and the
[plan](../superpowers/plans/2026-12-11-shell-controls-plan.md). The controls read a
view context that only the window host builds, so the shell needs a seam to build
one over its own trees.

## Decision

1. **The shell may depend on `celestina-app`**, and only on `celestina_app::controls`,
   `celestina_app::ControlSurface` and the types they take. It does not use `App`, the
   window host, `menu`, `modal` or `Notice`. This replaces the sentence "Nothing in the
   shell depends on `celestina-app`" of ADR 0015 point 3.
2. **The shell uses the suite's buttons, switches, sliders and fields** where the plan
   lists them. This replaces the line "The shell keeps its own buttons, switches and
   menus" of ADR 0015, for buttons, switches, sliders and fields. Menus stay.
3. **The controls stay in `celestina-app` for now.** Moving them to `celestina-ui` or
   to the toolkit's own project is the `MOVE` unit of ADR 0015 point 4; until then
   the shell's dependency is the one this record allows.

Amended 2026-12-26 (COH-1): the shell may also use `celestina_app_pieces`, the
shared pieces built on those controls.

## Consequences

- The shell binary links the window host's code, which it does not use.
- A change to a control in `celestina-app` verifies the shell too.
- `docs/standards/architecture.md` and the root `AGENTS.md` drop "the shell does not
  depend on it" and name the allowed surface.
- `MOVE` ends this dependency: the shell and the applications then consume the same
  registered project.

## Alternatives rejected

- **Move the controls to `celestina-ui` now.** The Cuprita units edit
  `celestina-app/src/controls/` in parallel; a move now would conflict with them.
- **A second copy of the controls in the shell.** Two looks of one control drift apart.

## Revisit when

`MOVE` is planned, or the shell needs a part of `celestina-app` outside the surface
named above.
