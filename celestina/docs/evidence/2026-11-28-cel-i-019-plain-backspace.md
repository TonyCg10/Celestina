# Evidence: the plain Backspace repeat in the launcher (CEL-I-019)

- **Date:** 2026-11-29
- **Scope:** `celestina:` unit `CEL-I-019`: `celestina/src/launcher/{mod,view}.rs`, the launcher's frame call in `celestina/src/app.rs`, the ledger row and `VAL-CEL-I-014`, `VAL-CEL-I-018` and `VAL-CEL-I-019`
- **Environment:** worktree `celestina-CEL-I-019`, from `origin/main` `d6ebe670`; Rust 1.97.1 (clippy also on 1.100.0); a private Cargo target on disk; niri 26.04, the shell's patched build, nested on the nest's own bus
- **Artifact:** the release build of the code at `ab467242` in the private target (sha256 of `celestina` begins `e6b12b1044e6`); the landing builds and verifies the production one
- **Preview:** the bar and workspaces preview, version 1, approved by the author on 2026-11-28, private artifact, source `cel-d/preview-approved/src25.html` in the sessions' notes; the behaviour's reference is the author's recording of the same day.

## Change

- A held Backspace in the launcher deletes one character on the press and one on each key repeat: Backspace goes to the query field as any other key does.
- The sweep of `CEL-I-014` is gone: its state, its 600 ms and 450 ms timings, its wash in the view and its tests. `Launcher::frame` and `Launcher::advance` no longer take the application index.
- The clear button, Ctrl+Backspace and Ctrl+Delete stay. Nothing changes in `celestina/crates/`.

## Procedure

```sh
cd celestina
cargo fmt --all -- --check                                                # exit 0
cargo clippy --workspace --all-targets --locked -- -D warnings            # exit 0
cargo +1.100.0 clippy --workspace --all-targets --locked -- -D warnings   # exit 0
cargo test --workspace --locked --no-fail-fast   # exit 0; 3202 passed, 0 failed, 2 ignored
cargo test -p celestina --locked --lib launcher::   # exit 0; 140 passed
rg -n -i 'sweep|HOLD_DELAY|Hold::|composing' src/launcher src/app.rs      # no match
cargo build --release --locked --bin celestina
cargo build --release --locked -p celestina-lock -p celestina-lock-verify
timeout -k 60 2700 sh scripts/smoke.sh --binary <private target>/release/celestina --only launcher   # exit 0
cd ..
bash scripts/check-architecture-contract.sh       # exit 0
bash scripts/check-documentation-contract.sh      # exit 0
python3 scripts/check-language-contract.py        # exit 0
```

- **Test counts.** The sum of the 48 `test result` lines.
- **Red first.** `repeated_backspace_deletes_one_grapheme_each_repeat` failed before the removal (the text stayed `abc` at the first repeat). The other five new tests were written with the removal and were not seen failing. The assertion that a repeat on the empty field asks for no frame was added afterwards and passes on the finished code.
- **Isolation.** The smoke and the nest ran under `env -i` with `CELESTINA_DDC=0`, `CELESTINA_BACKLIGHT=0`, fake `wpctl` and `pactl` first on `PATH`, and a system bus that does not exist.
- **The nest.** The guarded kit of the earlier launcher units, under the nest lock: `dev-session.sh --own-bus --monitor none --once --probe`, every duty off, the nest's niri set to `repeat-delay 290` and `repeat-rate 47` in a copy of the profile, the release build with the runtime's debug lines, an output of 628 by 672 logical pixels at scale 1.5. `wtype -P BackSpace` held the key and `wtype -p BackSpace` released it; `grim` took the shots; frame times come from the `frame drawn` lines of the launcher's surface. Five runs, each on a newly opened launcher:

| Run | Query typed (40 characters) | Hold | Shots during the hold |
|---|---|---|---|
| A | a sentence | 2.41 s, past the end | at 0.2, 0.5, 0.8, 1.8 and 2.4 s |
| B | the same sentence | 0.60 s | none |
| C | `a ` twenty times, which keeps rows on screen | 0.60 s | none |
| D | as C | 1.61 s, past the end | at 1.6 s |
| E | the sentence | 0.60 s | none |

B and C were also shot at the release and 0.5 s and 1.0 s after it, E 0.6 s after it.

## Result

- **Smoke:** `smoke: OK (only: launcher)`; the launcher was configured at the whole output, opened and closed.
- **No wash** in any shot read.
- **Steady pace** (run A, [held-to-the-end.png](./2026-11-28-cel-i-019-plain-backspace/held-to-the-end.png): typed, then 0.2, 0.5 and 0.8 s): 39, 29 and 15 characters left, so 1, 11 and 25 deleted. That is the press alone, then one per repeat from 290 ms at 47 a second.
- **Cost per repeat:** the first repeat's frame came 292 to 294 ms after the press mark. Then, while no transition ran, each repeat drew one frame; the mean gap was 21.41, 21.35, 21.58, 21.61 and 21.36 ms in A to E (the nominal gap is 21.28 ms), the longest 22.88 ms. The runs with rows on screen (C, D) averaged about 0.2 ms more than B and E.
- **Release stops at once:** B and E drew 16 frames for the press and 15 repeats in 0.60 s and left 24 characters, 16 deleted. No run drew a launcher frame after its release mark. In B the shots at the release, 0.5 s and 1.0 s after it are identical pixel for pixel, and E's shot equals them ([released-midway.png](./2026-11-28-cel-i-019-plain-backspace/released-midway.png): typed, then the three shots of B). The three shots of C are identical too ([rows-released-midway.png](./2026-11-28-cel-i-019-plain-backspace/rows-released-midway.png)).
- **The empty field** keeps the launcher open ([emptied-still-held.png](./2026-11-28-cel-i-019-plain-backspace/emptied-still-held.png), run A at 2.4 s with the key still held). The shots of A at 1.8 and 2.4 s and after the release, and both of D, are identical to the shot of the newly opened launcher. The last transition ended 1.31 s after the press and no frame followed while the key stayed held (until 2.41 s in A and 1.61 s in D).
- The shell's log shows the launcher closed only by the probe's five commands and no panic. Its only error lines are BlueZ and NetworkManager failing to reach the system bus the nest withholds.

## Review

One independent round on a different model (high reasoning) over the diff
against `origin/main`: no Critical finding. Fixed here: the note of
`VAL-CEL-I-014` and one unwrapped line of `VAL-CEL-I-018`. The ledger row gets
its design and plan links once those documents are on `main`. A cleanup pass in
the controlling session changed nothing.

## Limits

- One nested output of a size the host chose, and `wtype`'s virtual keyboard with the delay and rate set in the nest. The author's keyboard, compositor settings and monitors, and the comparison with another application's text box, are `VAL-CEL-I-019`.
- In the nest, animation frames are drawn back to back, not at a display's refresh. While a transition ran (run A from 1.02 s, taken from the timing to be the list changing as the query shrank; run D from 1.12 s, when the field emptied) frames do not count repeats, so the gaps above stop there. The cost of a transition on a real output was not measured.
- Another session was compiling on the host around the nest run.
- The full shots of runs C and D list the host's applications and are not committed; the committed crops show the field or the empty launcher.
- Ctrl+Backspace, the clear button, the `Mod+K` selector and a composition were not tried in the nest; unit tests cover them.
- The smoke ran its `launcher` phase only, which opens and closes the launcher.

## Follow-up

- [VAL-CEL-I-019](../../VALIDATION.md).

Found by the review and older than this unit: a Backspace during an input
composition closes the composition and also deletes the letter before it.

## Landing

- **Base revision:** `8b87ccc06b1920d885f030b0e9a50f903e8bfe49`
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, smoke phases launcher only; the last landing of the series runs the full smoke, manifest source_fingerprint sha256:97625c8c054e5ced326debda17d36f08c11a6895c073e1493eee64329f47fef4, verification_fingerprint sha256:f469fae527d3d0d88cab1521c14374b34f491379883a72ea33f308ea3ea094c6
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
