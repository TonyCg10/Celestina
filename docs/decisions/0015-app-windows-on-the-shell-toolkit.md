# ADR 0015: The shell's toolkit also carries the suite's app windows

- **Date:** 2026-12-06
- **Status:** accepted

## Context

The shell's design fixed the scope of its toolkit to the shell: the design's
§9 answers the risk "the UI toolkit grows without end" with "its scope is
fixed by §5.4; anything a later delivery needs that is not a node kind, an
animation or a field is a product concern, not a toolkit one", and the
shell's [ADR 0001](../../celestina/docs/decisions/0001-pure-rust-shell-on-wayland.md)
repeats it. The toolkit has no `xdg_toplevel`, no clipboard write, no drag
and drop, no long lists and no multi-line editor, and none of that was an
omission.

The apps study of 2026-10-16 found the eight Qt applications viable in Rust
on the same stack and recommended widening this toolkit over adopting a
second one, with GPUI as the fallback. Two of its three spikes answered yes
(PDF with hayro; the editor with `cosmic_text::Editor` and an own
highlighter). The third, libmpv in the toolkit's GL context together with
drag and drop, needs a window to exist and runs beside the first units. The
author set the order on 2026-12-06: the app base in parallel with the suite
identity, then Cuprita, then the rest of the suite.

The study, both spike reports and the design are named in
[the design](../superpowers/specs/2026-12-06-app-base-design.md); the plan is
[the app-base plan](../superpowers/plans/2026-12-06-app-base-plan.md).

## Decision

1. **Scope.** The toolkit (`celestina-wayland`, `celestina-paint`,
   `celestina-ui`) may carry what an application window needs, and nothing
   else. The closed list is: the window role, popups on windows, activation,
   clipboard, drag and drop, virtual lists, a multi-line editor, async
   images, a video picture, `xdg-foreign`, and accessibility. Anything
   outside the list is a product concern or needs a new decision. This
   supersedes the scope clause of the shell's ADR 0001 and of the shell
   design's §9; every other ruling of both stands.
2. **By consumer.** A capability of the list is built in the unit that
   delivers its first consumer's need, never ahead of it. The first phase is
   what Cuprita needs: the window role, popups on windows, activation,
   clipboard write, copy and cut in the one-line field, and a new crate,
   `celestina-app`, with the window host, scroll, the controls ported from
   `celestina-style`, the context menu and the modal layer.
3. **Where it lives now.** The three crates stay in `celestina/crates/` under
   the shell project and are widened in place; `celestina-app` is their
   sibling. Nothing in the shell depends on `celestina-app`. There is one
   copy of each crate.
4. **Where it must end.** The toolkit is not the shell's: its destination is
   a registered project of its own that the shell and the applications
   consume. Staying in place is the route that lets the app base and the
   suite identity proceed in parallel, not the final ownership. The move is a
   unit of the app-base plan, due when two or three applications run on the
   base and no session is editing `celestina-paint`.
5. **Strangler.** An application's Qt build stays installed and is the one
   its desktop entry starts until its Rust build passes that application's
   validation rows. `celestina-style`'s QML lives while one Qt application
   remains.
6. **Kept from the shell.** One process, one loop and worker threads (shell
   ADR 0009); femtovg behind `Painter` (shell ADR 0004); cosmic-text as the
   only text stack (shell ADR 0005); tokens as data (shell ADR 0006); niri
   only, with no client-side decorations.
7. **`unsafe`.** The first phase adds none. The video picture (unit `VIDEO`)
   adds three `unsafe` blocks, all in
   `celestina/crates/celestina-wayland/src/egl.rs` and nowhere else: creating
   and resizing one framebuffer object backed by an RGBA8 texture, rebinding
   framebuffer 0 and the viewport after libmpv has drawn, and deleting those
   two GL names. Each runs only inside a frame, with the shared GLES 3
   context current, and documents that invariant at the block. libmpv itself
   is reached through the safe render API of the `libmpv2` crate
   (`create_render_context`, `render`, `report_swap`, `set_update_callback`);
   the GL symbol loader and the `wl_display` pointer cross to it as plain
   data. No other toolkit module, no product crate and no application gains
   `unsafe`. Drag and drop (unit `DND`) adds none. Measured in
   `docs/informes-spikes/informe-spike-video-dnd-2026-12-05.md`.
8. **Style.** The base reads tokens and never defines one. A missing token is
   requested from the suite identity's owner.

## Consequences

- A change to the toolkit for an application is a shell-prefixed commit and
  verifies the shell again, until the move of point 4.
- The shell keeps its own buttons, switches and menus; the applications get
  theirs from `celestina-app`. One later unit unifies them.
- A Rust application has no AT-SPI tree until the accessibility unit. Every
  action stays reachable from the keyboard from the first unit. The root
  contract's accessibility rule is met for Qt applications and is knowingly
  short for a Rust application until then; each application's validation
  file says so.
- `docs/standards/architecture.md` and the table the root `AGENTS.md` copies
  from it gain the destinations a Rust application uses (toolkit crates,
  `celestina-app`, the application's `src/` views).
- The kind of each base unit is the author's at its landing; `maintenance`
  fits while nothing the shell does changes.
- GPUI remains the fallback the study named, with the same domain crates.

## Revisit when

A capability outside the closed list is asked for a second time; the editor
or the virtual list cannot meet the editor spike's or the study's numbers
inside this toolkit; the video spike finds no way to show libmpv's picture
without spreading `unsafe`; or Cuprita in Rust fails its validation rows for
a reason that is the toolkit's.
