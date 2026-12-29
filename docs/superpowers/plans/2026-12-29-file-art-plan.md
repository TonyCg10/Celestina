# File art (PIR-18): every file shows its own picture

One delivery, unit `PIR-18`, prefix `suite:`. Siderita and Pirita.

## Decisions

- Preview: variant B of `/home/toni/CODIGO/previews/2026-12-29-iconos-de-archivo/index.html`,
  approved by the author on 2026-12-29: programs show their icon, documents their first page or cover
  with a type tag; grid and list.
- The icon of a program comes from the file itself. SteamGridDB is only for covers and backgrounds.
- A file with no picture inside keeps today's glyph. No network, and no file is ever executed (an
  AppImage is read, never run with `--appimage-extract`). No external program either, but PDF and SVG
  are drawn in a child of the app's own binary (`celestina_fileart::worker`), with limits on address
  space, CPU and time: their renderers can recurse, loop or allocate without bound on a hostile file,
  and a stack overflow or a hang cannot be caught inside the process.

## What each type shows

| Type | Source | Tag |
|---|---|---|
| `exe`, `dll` | largest icon of the PE resource section | none |
| `ico` | largest image | none |
| `desktop` | its `Icon=`: absolute path, else `hicolor` (user then system, largest), else `pixmaps` | none |
| ELF, `sh` | `Icon=` of the installed `.desktop` whose `Exec=` names this file | none |
| `AppImage` | `.DirIcon` of its squashfs (follow one link inside the image) | none |
| `lnk` | the target's icon, only for a link inside a Wine prefix (`drive_c` maps to the prefix) | none |
| `apk` | largest `res/mipmap*` or `res/drawable*` `ic_launcher*.png` or `.webp` | none |
| `pdf` | page 0 through `calcita-render` | `PDF` |
| `odt` `ods` `odp` | `Thumbnails/thumbnail.png` | extension |
| `docx` `xlsx` `pptx` | `docProps/thumbnail.png` or `.jpeg` | extension |
| `epub` | cover named by the OPF (`properties="cover-image"`, else `meta name="cover"`) | `EPUB` |
| `cbz` | first image by name | `CBZ` |

Not covered: `msi`, encrypted PDF, adaptive-only APK icons, `lnk` outside a prefix.

## Interface

New crate `celestina-rs/crates/celestina-fileart` (pure, no UI):

```rust
/// Square RGBA8, the picture centred on transparency, never scaled up.
pub struct Art { pub rgba: Vec<u8>, pub side: u32 }
pub fn handles(path: &Path) -> bool;              // by name only
pub fn tag(path: &Path) -> Option<&'static str>;  // documents only
pub fn art(path: &Path, side: u32) -> Result<Option<Art>, ArtError>;
```

The files are hostile input: read by seeking (never the whole program), cap every member, table and
recursion depth, open with `O_NONBLOCK` and refuse non-regular files, `catch_unwind` around the PDF
renderer. A PDF over 64 MiB gets no picture. The PE resource walk is written here (no PE crate).
Dependencies: `image` (`png`, `jpeg`, `webp`, `ico`), `zip` (as `siderita-archive`), `calcita-render`,
and `backhand` for squashfs (read its docs first; if it cannot read common AppImages without a C
toolchain, AppImage keeps its glyph and the evidence says so).

## Chunks

| # | Chunk | Model, effort |
|---|---|---|
| 18.1 | Crate, register it in `docs/projects.toml` (inputs of `siderita` and `pirita`), PE, ICO, `desktop`, ELF and `sh`, `lnk` | Sonnet 5.6, high |
| 18.2 | ZIP documents, APK, PDF, AppImage | Sonnet 5.6, medium |
| 18.3 | Siderita: grid, list, chooser, tag | Sonnet 5.6, medium |
| 18.4 | Pirita: the program's own icon | Sonnet 5.6, medium |
| 18.R | Final review | Opus 5.6, high (hostile files) |

The model table is an estimate. The session itself: Sonnet 5.6.

### 18.1 and 18.2

Tests build their fixtures in code (a minimal PE with one icon group, small ZIPs, a `.desktop` in a
scratch data dir): largest icon wins; truncated and lying headers return `Ok(None)` or an error, never
a panic; `handles` and `tag` per row of the table. Reuse `pirita-io`'s bounded `.lnk` reader by moving
it into this crate and calling it from there; do not keep two.

### 18.3

- `siderita/parts/src/thumbnails.rs`: in `Thumbs::ensure`, `celestina_fileart::handles(source)` takes
  the `ensure_with` path through `art(source, LARGE_THUMBNAIL_PIXELS)`; `Ok(None)` is a decode failure,
  so the glyph stays and it is not retried. Images keep their decoder.
- Wants: `siderita/src/window/mod.rs` (~line 870) and `siderita/src/picker/window.rs` also ask for
  `handles` files, in the grid and in the list view.
- `siderita/src/window/views.rs`: the row tile (~line 307) draws the picture when ready, as the cell
  does (~line 660). A tagged file draws its tag bottom right of the grid cell only: 9 px bold, accent
  plate, radius 5, from tokens.
- Tests: wants include a `.exe` and a `.pdf`; a cell with a ready document picture holds the tag text;
  `check_fit` of the folder view with one.

### 18.4

`pirita/console/src/covers.rs` (~line 250): with no cover, the icon source is `program.exe` through
`art`, else `program.icon` as today. Test: a program with a fixture exe and no cover asks the icon
loader for the exe.

## Close

`cargo check -p` and filtered tests per chunk. Once, at the end: `cargo fmt`,
`python3 scripts/session-checks.py siderita` and `pirita`, `/simplify`, review, evidence, ledger row,
`VALIDATION.md` rows in both projects (seen on screen is the author's), then ask before landing. No
smoke.
