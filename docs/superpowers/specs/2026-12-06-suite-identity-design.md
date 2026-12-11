# Suite identity: tokens, typeface and wallpaper tint (design)

> **Repository copy of 2026-12-06**, added by `CEL-TRACKS-DOCS-33` (see
> [ADR 0014](../../decisions/0014-suite-identity.md)). The original was written in the author's
> workspace. Every path under `/home/toni/CODIGO/`, and every relative path to a `previews/`
> folder (relative to that directory), points into the author's workspace, outside the repository:
> it is not tracked, may move, and is not a link. First-person remarks are the drafting agent's.
> Spanish phrases of the original are paraphrased in English or kept as literals in code spans.

- **Date:** 2026-12-06
- **Status:** approved by the author on 2026-12-06, together with its plan and with the units hosted
  in the repository's existing ledgers.
- **Builds on:** [the direction design](2026-11-26-suite-identity-direction-design.md) (the approved look; its
  §5.8 and §9 ask for this unit). Every value not restated here comes from that document.
- **Plan:** [the plan](../plans/2026-12-06-suite-identity.md).
- **Approved previews:** `previews/2026-12-06-identidad-decisiones/` (page `index.html`, launch entry
  `identidad-decisiones`, port 8799), its nested-niri captures `niri-*/` and `niri-comparacion.png`,
  and the contrast run `contrast_tint.py`. Paths are relative to `/home/toni/CODIGO`; the captured comparison is kept as
  [evidence](../../evidence/2026-12-06-suite-identity-previews.md).

## 1. Intent

Turn the approved direction into the suite's real contract, for the shell and every application at
once, and add the author's idea of 2026-11-25: the interface takes a little colour from the
wallpaper. The author wants one visual grammar across the suite, the author's own and not Material You.

## 2. Goals, non-goals, anti-goals

**Goals**

- `tokens.toml` and `DESIGN.md` carry the direction: four levels, hairline by level, the text tones,
  grey content hover.
- Geist replaces Inter for the interface. Geist Mono is the declared mono face, for code only.
- The shell reads one colour per output from its wallpaper and publishes it; the shell and the
  applications tint their neutral state fills with it.
- A settings scheme Cuprita can expose later.

**Non-goals**

- The new controls of the direction's §5.5 (slider, icon toggles, capsule buttons, field) and the
  glyph motion. They live in `celestina-ui`, which the Rust application base (session B) is about to
  split. They get a second plan once that split has its ADR.
- Cuprita's screens. This work defines the stored keys and their API only.
- A light scheme, a per-application tint, any change to shell behaviour.

**Anti-goals**

- The wallpaper colour replacing the accent or any role with meaning (the author rejects a Material You look).
- A tinted fill that lowers a text pair under the contrast floor.
- A second place that knows the tint formula.

## 3. Constraints

- Tokens are data: `celestina-style/tokens.toml` generates `CelestinaDesignTokens.qml` and
  `celestina-rs/crates/celestina-tokens/src/generated.rs`. Nothing edits the outputs by hand.
- Tokens are compiled constants in every consumer. There is no runtime theme today. The only value
  channel the applications already follow is `~/.config/celestina/appearance.toml`, owned by
  `celestina-settings` (`follow`, `watch`).
- The shell decodes each output's wallpaper on a worker thread (`celestina/src/providers/wallpaper.rs`,
  `WallpaperEvent::Decoded`) and derives nothing from it but the lock thumbnail.
- `DESIGN.md` §9 seals the accent, the typeface, the icon set and the single dark scheme. A change
  needs a decision record.
- The contrast floors of `DESIGN.md` §7 hold: 4.5:1 for text, 3:1 for meaningful shapes.
- The repository's own rules (`AGENTS.md`, the style module's `AGENTS.md`): preview before any
  visible change, ledger row before editing, landing only on the author's word.
- Geist is not on disk. Fetching it is a download the author must allow.

## 4. Decisions

The author's, on the preview of 2026-12-06:

1. **The wallpaper colour tints neutral state fills only.** Hover and press of bar pieces, controls
   and rows. The accent `#3e91ff` stays the only interactive colour; sealed decision 1 is untouched.
   The glass of floating surfaces and windows is not tinted.
2. **Source A: one tone per output**, from the mean of that output's whole wallpaper.
3. **Geist for the interface, Geist Mono for code only.** Bar figures use Geist with tabular
   figures, not the mono face. This reopens sealed decision 2.
4. **The tone reaches the applications through a state file** (§5.2), not D-Bus.
5. **The settings scheme of §5.4.**
6. **Seven units, the new controls in a second plan** (§6).

## 5. Design

### 5.1 The tone

From the mean sRGB colour of the wallpaper as shown on the output:

- hue kept;
- saturation multiplied by 1.3, then clamped to 0.25..0.70 (HSL);
- lightness fixed at 0.72;
- saturation then scaled by a weight, the mean's sRGB chroma (`max - min` of the channels, 0..1)
  over `chromaFull`, at most 1. Below `chromaFull` the tone fades linearly to grey, because the
  hue of a nearly grey mean is noise. Above it nothing changes.

A grey, black or white wallpaper therefore gives the neutral grey `#b8b8b8`. (Changed 2026-12-10, unit `IDN-8`; the first version kept the hue of a grey
wallpaper and gave a muted warm tone. See the amendment of
[ADR 0014](../../decisions/0014-suite-identity.md).) The numbers are tokens, a new `[tint]` table:

| Key | Value | Replaces the white wash of |
|---|---|---|
| `lightness` | 0.72 | |
| `saturationGain` | 1.3 | |
| `saturationMin`, `saturationMax` | 0.25, 0.70 | |
| `chromaFull` | 0.06 | |
| `pieceHover`, `piecePressed` | 0.16, 0.30 | bar piece under the pointer 10 %, pressed or open 22 % |
| `controlHover` | 0.28 | control under the pointer 19 % |
| `rowHover`, `rowPressed` | 0.08, 0.15 | row under the pointer 6.7 %, pressed 10 % |

A pressed control is not tinted: it drops to white at 6 %, below rest, as the direction says. In
the present Qt applications a pressed row is not tinted either, because their buttons share that
fill with rows; it stays grey until each application is ported. With
no tone (no palette file, tint switched off, no wallpaper) every fill is the white wash of the
direction.

The formula is written once, in Rust, in `celestina-tokens`. Clients receive the finished tone and
only apply an alpha. This is my simplification of what I told the author (that the formula would live in both Rust and
QML): the Qt applications read the file through their Rust adapters, so QML never needs the formula.

Measured on 2026-12-06 (`contrast_tint.py`, the author's 87 wallpapers, both blur profiles): a
tinted fill moves text contrast by less than 0.2 against its white equivalent, and primary text
passes everywhere. Seen in nested niri on two wallpapers, on controls at rest carrying the hover and
press alphas, because a nested capture has no pointer; bar pieces and rows were not seen tinted in
the real stack.

### 5.2 The palette file

The shell writes `$XDG_STATE_HOME/celestina/palette.toml` (`~/.local/state/…` when unset). It is
derived state, not configuration, so it does not go in `appearance.toml`.

```toml
schema_version = 1
default = "#c9baa6"

[outputs]
"DP-1" = "#c9baa6"
"DP-2" = "#c9baa6"
```

- One entry per output that shows a wallpaper. An output with no picture has no entry.
- `default` is the most common tone, ties broken by output name. Absent when there is no entry.
- Written whole, to a temporary file and renamed, whenever an output's tone changes or an output
  goes away. Never written from the render thread.
- Readers treat a missing, oversized (over 64 KiB) or malformed file as "no tone".
- The shell removes the file when no output has a tone left and on a clean exit, so a stopped shell
  leaves no tone behind. After a crash the last file stays until the next start rewrites it.
- `celestina-settings` also offers `follow_look`, which joins the appearance file and the palette
  and hands a client one value: the tone to use, or none when `wallpaper_tint` is off.
- `celestina-settings` owns the format: `palette::load`, `palette::save`, `palette::follow`.
- The shell tints each surface with its own output's tone. Applications use `default`; per-screen
  tones in applications are left out until an output really differs (my call).

### 5.3 Typeface

Geist Variable and Geist Mono Variable (both OFL) ship inside the style module beside their licence;
Inter is removed. Weights 400 and 600, the size ladder unchanged. The shell loads Geist only; the
mono face is declared for QML (`CelestinaTheme.monoFamily`) and for the future Rust editor.

Two things were never checked and gate the unit: that the variable file carries tabular figures
(`tnum`), and how cosmic-text rasterises it in the shell. If `tnum` is missing the unit stops and
asks the author.

### 5.4 Settings scheme for Cuprita

| Setting | Stored in | Key | Values | State |
|---|---|---|---|---|
| Wallpaper folder | `shell.json` | `wallpaper.folder` | absolute path | exists, no screen |
| Wallpaper per output | `shell.json` | `wallpaper.outputs.<name>` | file name | exists, no screen |
| Wallpaper fit | `shell.json` | `wallpaper.mode` | `fill`, `fit`, `stretch`, `center` | exists, no screen |
| Wallpaper colour in the interface | `appearance.toml` | `wallpaper_tint` | `true` (default), `false` | new |
| Text size | `appearance.toml` | `text_scale` | `compact`, `normal`, `large`, `larger` | exists |
| Reduce motion | `appearance.toml` | `reduced_motion` | `true`, `false` | exists |

Not exposed: the accent, the typeface, the icon set, the blur strength (the last is the author's
niri configuration). One strength of tint only; a "soft/strong" choice is not built.

### 5.5 The token base

As the direction's §5.1, §5.2 and §6 list it, with the values its §10 settled in nested niri: window
`#101115` at 0.90, floating `#1c1e25` at 0.80, secondary text `#9ba3af` on windows and cards and
`#bfc5ce` on floating surfaces, the faint tone merged into the secondary one, no grain. The
card is white at 6.7 %, the value the nest pass used. `glassHighlight` stays for now: its only use is
the tint of the contextual veil, not a lit edge, and it goes with the controls plan. The contrast guard learns to composite a translucent surface over what is under
it instead of reading it as white.

## 6. Units

| Unit | Delivers | Size |
|---|---|---|
| IDN-1 | The decision record and these documents inside the repository | small |
| IDN-2 | Token base, `DESIGN.md`, the contrast guard, the Qt style components on the new tokens | large |
| IDN-3 | Geist and Geist Mono shipped and loaded everywhere | small |
| IDN-4 | The shell painted with the levels and hairlines; the open checks of the direction's §7 | large |
| IDN-5 | Wallpaper tone extracted and published; the `wallpaper_tint` key | large |
| IDN-6 | The shell's state fills tinted per output, at paint time | large |
| IDN-7 | The Qt applications' hover fills tinted (eight applications) | medium |

Order: IDN-1, IDN-2, then IDN-3 and IDN-5 side by side, then IDN-4, IDN-6, IDN-7.

`IDN-n` are labels of this plan. The repository allows one active plan per checkpoint and one
landing commit per unit under one prefix, so each unit takes a row in the ledger its files belong to
(the style plan, the shell's tracks plan, the suite's documents plan) and lands as a stacked pair
where it spans two, as `STYLE-SHELF-1` and `CEL-D-030` did. The author approved this hosting on
2026-12-06 over a new suite checkpoint with its own plan.

## 7. Approaches considered

**What the wallpaper colour touches.** Shown side by side: nothing; neutral fills (chosen); neutral
fills and the glass, which costs secondary-text contrast that is already at 4.9:1; the accent too,
which reopens sealed decision 1 and the roadmap's rule against a Material You look.

**Where the tone comes from.** A, one tone per output (chosen); B, the colour behind each element,
which only the shell can know; C, the most vivid colour, which can pick a colour barely present.

**How the tone reaches applications.** A state file followed like `appearance.toml` (chosen: the
pattern exists, and a missing file degrades to white); a D-Bus property of the shell (a new client
in every application); each application decoding the wallpaper (duplicated work, rejected).

**Typeface.** Inter (today); Geist (chosen); Geist with bar figures in Geist Mono (the clock and
percentages widen and read as another family).

## 8. Open, with an owner

1. **Secondary text on a row under the pointer.** With `#9ba3af` on a card on a window, a hovered
   row estimates 3.95:1 to 4.06:1 and a pressed one lower, with the white wash as much as with the
   tint. The author chose two secondary tones on 2026-11-26, before this was measured. IDN-2 measures
   it in nested niri first; if it fails there, the author picks, on a board, between one secondary
   tone (`#bfc5ce` everywhere, my recommendation) and a lighter tone only inside a hovered row.
2. **Shadows, window corner, level 1 on level 0** (direction §7.5, §7.6, §7.8): IDN-4, with captures
   for the author.
3. **The row hover at 5 %** measures 1.16:1 against the guard's 1.2:1 floor for a ghost hover. IDN-2
   uses 6 % if the composited guard still says so, and records it.
4. **The strong blur** (`passes 4`, `offset 6`) is the author's niri configuration. Nothing here
   applies it.
5. **Coordination with session B.** IDN-4 and IDN-6 edit `celestina-ui/src/highlight.rs`. Whoever
   lands second rebases; neither moves the file without telling the other.

## 9. Left to the builder

- Names of the new semantic roles in `CelestinaTheme.qml` and in `celestina-paint`'s `Role`, beyond
  the ones the plan pins.
- How each stack draws the 1 px inner hairline.
- The sampling stride of the mean, within the plan's bound.
