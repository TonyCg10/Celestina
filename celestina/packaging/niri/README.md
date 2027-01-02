<!--
Copied from the halted tree (AGENTS.md "Halted projects", salvage CEL-QT-RESCUE).
Source: celestina-qt/packaging/niri/README.md
Commit: c7fb0b5d
Adapted: the build script now lives in this directory.
-->

# The compositor patch Celestina's dense glass wants

Celestina's material carries two blur strengths in one card: the colourless
veil keeps the session's ordinary slight sample, and the dark content sections
summarize the colours behind them at a much stronger one. A compositor grants
one blur strength per surface, so the shell asks for the second one by keeping
invisible companion surfaces under the dark sections — and those companions
need a strength of their own.

`per-layer-blur-strength.patch` adds `passes` and `offset` to niri's
`background-effect` rule, beside the `noise` and `saturation` overrides the
same rule already carries. It completes an existing pattern rather than
introducing a mechanism: about fifty lines across two files, no shader and no
render-pipeline change, because niri already blurs per surface.

This patch is Celestina's own and stays here. It is not a contribution
waiting to be proposed anywhere: it exists so this shell's material can look
the way its author asked for, on this author's machine, and it is versioned
with the shell rather than with the compositor.

## Why the shell does not simply stack more companions

Stacking works and needs no patch — several companions compose several samples
— but blur radius grows with the square root of the sample count, so matching
`passes 4, offset 6` from a `passes 2, offset 2` profile needs roughly
twenty-five stacked surfaces. Measured, not estimated: three companions left
the wallpaper's houses and paths plainly legible through the cards.

## Building it

    celestina/packaging/niri/build-patched-niri.sh

It clones niri, applies this patch, builds, and installs the result to
`~/.local/lib/celestina/niri`. Nothing outside that directory is touched: the
distribution's own `/usr/bin/niri` stays exactly as it was, and the login
session keeps using it until someone deliberately changes that.

`dev-session.sh` picks the patched binary up automatically when it is there,
and falls back to the session's niri when it is not.

## Running the live session on it

This is the author's decision, not the script's, because it replaces the
compositor of a daily driver. The systemd user unit is what chooses the
binary, through the session fallback in
[`contrib/session`](../../contrib/session/), which starts it and falls back to
`/usr/bin/niri` when it fails at start (see the shell's
[README](../../README.md#if-the-forked-niri-does-not-start)):

    sh celestina/contrib/session/install.sh

It only prints the commands, the way back among them.

The patched binary is a fork: `pacman -Syu` will keep updating `/usr/bin/niri`
and will never update this one. Re-run the build script after a niri release,
or drop the override and go back to stock at any time — the shell degrades to
one blur strength and nothing else changes.

## Keeping it working

The only maintenance this asks for is a rebuild when niri changes version:
the build script follows the installed niri's own tag, so re-running it after
an update produces a patched binary of that same version. If upstream ever
moves the code the patch touches, the script says so instead of building
something wrong, and the patch here is the thing to rebase — fifty lines
against a rule that has been stable.

## The liquid glass material (LIQ-1)

The liquid glass material needs the Melibea fork's `background-effect` options
`brightness`, `refraction`, `refraction-band`, `refraction-thin`, `knee`,
`knee-start`, `knee-ceiling` and `plate-*` (fork unit U12). A niri without them
refuses the included file.

Switching, in this order, on the author's word:

1. Install the fork's niri built from U12 or later and log in again.
2. Add one line at the end of `~/.config/niri/config.kdl`, so its rules come
   after the older suite rules: `include "celestina-material.kdl" optional=true`.
   With `optional=true` niri only warns while the file is missing.
3. Open Cuprita's `Material` section once: it writes
   `~/.config/niri/celestina-material.kdl` when it first reads the settings,
   rewrites it on every change, and niri reloads it.
4. Remove the older rules the file replaces: the `^celestina-dense-glass$`
   layer rule (`passes 4`, `offset 6`) and the `background-effect` of the
   `^org\.celestina\.` window rule. The global `blur` block may stay.

### The menus' halo and the screen's corners (CEL-D-056)

The file also holds the halo of the shell's menus (`falloff-from "shapes"`,
`falloff-blur`, `falloff-shadow`) and, while the person has curved corners, a
`screen-corners` block. Both need the fork's branch `halo` or later. Install that
niri and log in before installing this Cuprita: an older one refuses its whole
configuration.
Restart the shell with it: an older shell drops the wallpaper brightness when it
saves a wallpaper. To go back to an older niri, remove the `include` line first.
The session's previous copy (`niri.prev`, CEL-I-076) becomes the new niri after
ten minutes of use: install this Cuprita after them, or a failed start falls back
to a niri that refuses the file. The same holds for an older copy pinned as the
backup in Cuprita's `Arranque`. Opening Cuprita's `Material` writes the halo.

`celestina-material.example.kdl` is the file Cuprita writes for the default
values. Do not copy it by hand: Cuprita overwrites it.
