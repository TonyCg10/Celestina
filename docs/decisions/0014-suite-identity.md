# ADR 0014: Suite identity: Geist, level tokens and a wallpaper tone for neutral fills

> Amended on 2026-12-10 for the tone of a nearly grey wallpaper, which fades to neutral grey: see
> [the amendment](#amendment-2026-12-10-a-nearly-grey-wallpaper-gives-a-neutral-tone-idn-8).

- **Date:** 2026-12-06
- **Status:** accepted

## Context

The author approved a new visual direction for the shell and every application on 2026-11-26
([direction design](../superpowers/specs/2026-11-26-suite-identity-direction-design.md)): four surface
levels, a hairline per level, a lighter translucent material and a grey hover on content. On
2026-12-05 the author asked to fold in an older idea: the interface takes a little colour from the
wallpaper. On 2026-12-06 the author approved a preview that settled how far that colour goes, and
approved the design and plan that follow from it
([design](../superpowers/specs/2026-12-06-suite-identity-design.md),
[plan](../superpowers/plans/2026-12-06-suite-identity.md)).

`celestina-style/DESIGN.md` §9 seals four decisions: the accent, the typeface, the icon set and a
single dark scheme. The direction keeps three and reopens the typeface, and a sealed decision needs a
decision record to change. The repository holds none of the 2026-12-06 decisions yet, and the work
spans several ledgers. This record states the decisions once and says where each unit lives.

## Decision

1. **The accent does not change.** `#3e91ff` stays the only interactive colour and sealed decision 1
   is confirmed. The wallpaper tone tints neutral state fills only: hover and press of bar pieces,
   controls and rows. It never tints glass, text, the accent or any role that carries meaning.
2. **Geist replaces Inter, and sealed decision 2 is reopened.** Geist is the interface face. Geist Mono
   is the declared mono face and is used for code only. Figures in the bar use Geist with tabular
   figures, not the mono face. Both ship inside `celestina-style` under the OFL licence, and Inter is
   removed. If the variable file lacks tabular figures, the unit that ships it stops and asks the author.
3. **One tone per output.** The tone is computed from the mean colour of that output's wallpaper as
   shown: hue kept, saturation raised and clamped, lightness fixed. A grey wallpaper gives a muted
   tone close to today's white wash, and since 2026-12-10 a nearly grey one fades to neutral grey
   (see the amendment). The numbers are tokens in a new `[tint]` table of `tokens.toml`.
   The formula lives once, in Rust in `celestina-tokens`. Clients receive a finished tone and apply an alpha to it.
4. **The tone reaches applications through a state file.** The shell publishes
   `$XDG_STATE_HOME/celestina/palette.toml`, owned and parsed by `celestina-settings`. Readers treat a
   missing, oversized or malformed file as no tone, and every fill then falls back to the white wash.
   The shell tints each surface with its own output's tone; applications use the file's default. The
   file is derived state and does not go in `appearance.toml`.
5. **The author can switch the tint off.** A new `wallpaper_tint` key of `appearance.toml` defaults to
   on. No screen exposes it yet.
6. **The new controls wait for a second plan.** The slider, icon toggles, capsule buttons and field of
   the direction live in `celestina-ui`, which the Rust application base is about to split. They are
   planned after that split has its own decision record. This work adds tokens, material, type and
   tint only.
7. **The token base follows the direction as settled in nested niri:** window `#101115` at 0.90,
   floating `#1c1e25` at 0.80, secondary text `#9ba3af` on windows and cards and `#bfc5ce` on
   floating surfaces, no grain, a card of white at 6.7 %. The contrast guard learns to composite a
   translucent surface over what lies under it. Amended by `IDN-2` on 2026-12-06: the plan's gate
   measured `#9ba3af` under 4.5:1 on a hovered row and on a field's fill, and the author chose
   `#bfc5ce` as the only secondary tone, on windows and cards too.
8. **Unit hosting.** The units are labels of the plan, not repository ids (`IDN-1` to `IDN-7`). The
   repository allows one active plan per checkpoint and one landing commit per unit under one
   registered prefix, so each unit takes a row in the ledger its files belong to, and a unit that
   spans two ledgers lands as a stacked pair, as `STYLE-SHELF-1` and `CEL-D-030` did. The row's
   intended change names its `IDN-n`. The author chose this over a new suite checkpoint with its own
   plan.

| Unit | Delivers | Ledger that hosts its row |
|---|---|---|
| `IDN-1` | This record and the copies of the design and plan | `TRK-1`, row `CEL-TRACKS-DOCS-33` |
| `IDN-2` | Token base, `DESIGN.md`, contrast guard, Qt style components | the style plan `celestina-style/docs/plans/active/2026-11-25-shell-track-icons.md`, with a stacked shell row if the Rust consumers cannot ride it |
| `IDN-3` | Geist and Geist Mono shipped and loaded everywhere | the style plan, with a stacked shell row |
| `IDN-4` | The shell painted with levels and hairlines | the shell's tracks plan `celestina/docs/plans/active/2026-11-25-cel-tracks.md`, a `CEL-D` row |
| `IDN-5` | Wallpaper tone extracted and published; `wallpaper_tint` | a style row for `[tint]`, stacked under a `CEL-I` row of the shell's tracks plan |
| `IDN-6` | The shell's state fills tinted per output | a `CEL-D` row of the tracks plan |
| `IDN-7` | The Qt applications' hover fills tinted | a style row, then one row per application ledger |

## Consequences

- Until `IDN-3` lands, `DESIGN.md` §9 still names Inter; that unit amends §9 and cites this record.
  Until `IDN-2` lands, the tokens are today's.
- Eight Qt applications and the shell share one tint formula and one file format, so a change to the
  tone is one change.
- The accent and the glass keep their contrast measurements. A tinted fill moved text contrast by less
  than 0.2 against its white equivalent in the contrast run of 2026-12-06 over the author's 87 wallpapers.
- The greeter's installed font changes name with `IDN-3`, so the author re-runs
  `contrib/greetd/install.sh` with `sudo` before the next greeter update.
- A shell that exits cleanly removes the palette file. After a crash the last file stays until the next
  start rewrites it; the author accepted that.
- From `IDN-5` on, every nested niri run sets a scratch `XDG_STATE_HOME`. Without it the run writes the
  author's real palette file.
- `IDN-4` and `IDN-6` edit `celestina-ui`, which the application base work is about to split: whoever
  lands second rebases.
- Four items stay open, each with an owner: secondary text on a hovered row and the ghost row hover
  floor (`IDN-2`); shadows, the window corner and level 1 on level 0 (`IDN-4`); and the strong blur,
  which sits in the author's niri configuration outside the repository.

## Alternatives

- **What the tone touches.** Nothing; neutral fills (chosen); neutral fills plus glass, which costs
  secondary-text contrast already near its floor; the accent as well, which reopens sealed decision 1
  and the rule against a Material You look.
- **Where the tone comes from.** One tone per output (chosen); the colour behind each element, which
  only the shell can know; the most vivid colour, which can pick one barely present.
- **How it reaches applications.** A state file followed like `appearance.toml` (chosen); a D-Bus
  property of the shell, a new client in every application; each application decoding the wallpaper,
  which duplicates work.
- **Typeface.** Inter; Geist (chosen); Geist with bar figures in Geist Mono, which widens the clock
  and percentages and reads as another family.

## Revisit when

The Geist file lacks tabular figures, a tinted fill drops a text pair under its contrast floor on a
real wallpaper, or an application needs a tone other than the file's default.

## Amendment 2026-12-10: a nearly grey wallpaper gives a neutral tone (IDN-8)

Decision 3 kept the hue of the wallpaper's mean and raised its saturation to at least 0.25. For a
nearly grey mean the hue is noise, and the floor made it show: a mean of 128, 128, 128 gave a pinkish
tone. HSL saturation also inflates that noise on dark means, so the measure that decides whether a
mean has a hue is its sRGB chroma (`max - min` of the channels, 0..1), not its HSL saturation.

On 2026-12-10 the author was shown a board with three variants on real nearly grey wallpapers: the
tone as it was; no tone below a chroma cut of 0.03; and a continuous fade to grey up to chroma 0.06.
The author chose the continuous fade.

**The decision.** The tone's saturation is scaled by `min(chroma / chromaFull, 1)`, with the new
`[tint]` token `chromaFull = 0.06`. A grey, black or white wallpaper gives the neutral grey `#b8b8b8`.
Above chroma 0.06 nothing changes. Everything else in decision 3 stands.

**Why this variant.** It leaves no step between two similar wallpapers, which a cut would. Of the
author's 87 wallpapers, 27 have a mean below chroma 0.06 and 17 below 0.03. The author's current
wallpaper (chroma 0.122) and the whitest one (0.071) keep their tone unchanged.

Design §5.1 states the rule and the token. Evidence:
[IDN-8](../evidence/2026-12-10-idn-8-grey-tone.md).
