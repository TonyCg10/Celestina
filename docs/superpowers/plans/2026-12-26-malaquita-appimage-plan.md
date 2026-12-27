# MAL-2: AppImage in Malaquita (plan)

One delivery, one landing. One commit per chunk, TDD, `cargo check -p` and filtered tests per chunk.
[Design](../specs/2026-12-26-malaquita-appimage-design.md). Approved by the author on 2026-12-26.

## Constraints

- Malaquita does not read the AppImage, launch curl or gpg, decide keys or run it.
- No permission is checked by default.
- Spanish copy in `product-copy` files; the rest English. No smoke, no nest. Tests use fakes, never Calisto's
  real socket. Shared components and tokens only. AppImage code of the window in `malaquita/src/appimage/`.

## Chunks

| Chunk | What | Model, effort |
|---|---|---|
| MAL-2.1 | `calisto-client`: `inspect`, `check`, fake jobs | Sonnet, medium |
| MAL-2.2 | `malaquita-core::appimage` | Sonnet, medium |
| MAL-2.3 | source, panel step, `--install`, desktop entry, sheet, button | Sonnet, medium |
| MAL-2.4 | Installed and card | Sonnet, medium |
| MAL-2.5 | Updates, `Actualizar todo`, review | Sonnet, medium |
| MAL-2.R | final review | Opus, high |

Review focus: the sheet installs the inspected bytes (`sha256` travels, `changed_since` is said); no grant sent
unchecked or inherited from another sheet; a second `--install` replaces the sheet without cancelling the job, and
a late `inspect` answer is dropped by generation; Calisto dying mid-job ends the step in error; closing the window
does not promise to cancel Calisto's job.

## MAL-2.1

`Source` gains, with default bodies: `appimage_inspect(path) -> Result<Result<Inspected, Reason>, CallError>` and
`appimage_check(name: Option<&str>) -> Result<Vec<CheckResult>, CallError>`; a relative path is
`CallError::Invalid`, not sent. Fake: `set_inspected`, `set_checked`; `act` takes `appimage_install`,
`appimage_update`, `appimage_cancel` (accepted, item with `job`); `advance_job` walks the phases, `fail_job` leaves
`last_failure`, `review_job` leaves `review`. Tests: inspect answered and refused, relative path, protocol < 9,
install to the end, `busy`, cancel, failure and dismiss.

## MAL-2.2

`SheetAction { Install, Update, Downgrade, AlreadyInstalled }` from `exists.relation`; `Choices` (all false by
default); `install_action` (none when already installed, `replace = exists.is_some()`); `update_actions` (items
with an update, no review and no job); `ItemState` with priority job, review, scan detected, last failure, ready.

## MAL-2.3

`Env.calisto: Arc<dyn Source>` (real client on the `appimages` area, a fake under `MALAQUITA_FAKE`);
`Step::Appimage(Action)`: `act`, then poll `appimages()` every 500 ms until the job ends; `last_failure` and
`review` fail the step; cancel sends `appimage_cancel`; a link down for more than 10 s is an error.
`--install <path>`, handed on as `/malaquita-install/<escaped canonical path>`; a missing path travels and the
sheet says so. Sheet states: reading, refusal by reason, Calisto stopped or old with retry, switched off, `busy`.
Button in Installed through `celestina_app_kit::portal::Chooser`. Deploy installs the second desktop entry.

## MAL-2.4

AppImage rows mixed in Installed with chip and filter. Card: version, previous, signature, update, grants in words
and `Cambiar en Barita`, rollback only with `previous`, removal with a confirmation (file to the trash, profile
folder stays), scan `detected`, `last_failure` with dismiss. Rollback and removal are `Step::Appimage`.

## MAL-2.5

Group `AppImage` in Updates, counted in the side list; `appimage_check(None)` on opening and on `Comprobar`, with
`error` per row. `Actualizar todo` puts AppImage updates after repositories, AUR and Flatpak; `no_update` is said.
A row in review says Calisto needs the person, with `Revisar`; a failing AppImage step does not stop the ones
after it.

## Close

Battery for `malaquita` and `barita` (it uses `calisto-client`), `/simplify`, evidence, VAL-MAL-9 and later rows,
final review, then the landing command in the queue of the coordinating session.
