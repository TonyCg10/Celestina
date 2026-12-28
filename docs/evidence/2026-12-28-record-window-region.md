# Evidence: SEL-7-A — record one window or a dragged area

- **Date:** 2026-12-28
- **Scope:** `SEL-7-A`: `selenita-core`, `selenita-engine`, `selenita/src`, the shell's capture menu
- **Environment:** worktree `suite-SEL-7-A`
- **Artifact:** not applicable
- **Session checks runs:** 5 (battery, then Selenita after the review fixes, the webcam fix and the hang fix)
- **Models:** session on Sonnet 5.6; plan on the same session; final review on Opus, high, one round

## Procedure

```sh
cargo test --manifest-path celestina-rs/Cargo.toml -p selenita-core -p selenita-engine
cargo test --manifest-path selenita/Cargo.toml
cargo test --manifest-path celestina/Cargo.toml screenshot
```

## Result

- **Exit:** all 0; core and engine 173 tests, Selenita 76, capture menu 11.
- **Live, by the author, debug build:** window recording works and showed a
  dark frame; after cutting the transparent margin the file measured
  1472×968 instead of 1502×1008 with a 1 px dark edge; with the alpha
  threshold raised the author reported window and area working.

## Decisions

- A window is cast by niri (`org.gnome.Mutter.ScreenCast` `RecordWindow`), not
  by the portal, whose window path cuts the stream here (SEL-6).
- One frame of the cast gives the file its size and the margin to cut,
  measured against the window's own opacity, so a translucent terminal keeps
  its background. Rounded corners stay dark: MP4 has no
  alpha.
- Menu label «Grabar otra pantalla» replaced the previewed «Grabar: elegir
  pantalla», which did not fit the row.

## Review

Eight findings. Fixed: a closed window lost the recording (the child now
outlives the node), a translucent window was cropped to its text, margins were
read at the wrong size, no minimum after the cut, a window closed during a
pause, a still window shortened the file, a region could crop another output.
The fixes were checked by tests and clippy, without a second review round.
Left open: closing Selenita while the window picker or slurp waits takes up to
60 s, and niri keeps its picker after that deadline.

## Live finding after the review

Closing a kitty just after picking it (13:08) left PipeWire trying to link the
capture to `/dev/video0` (journal: `spa.v4l2 ... wanted YUYV 464x1008`): a
stream whose node goes away falls back to the default video source. No file
was saved. Fixed by `node.dont-fallback`, `node.dont-reconnect` and
`node.dont-move` on the window's stream and on the margin probe, read in
WirePlumber's linking scripts, and by not starting for a window already
closed.

Closing the recorded window without stopping hung and saved nothing: with
`keepalive-time` on `pipewiresrc` (added for a still window), a vanished node
never reaches end of stream and the child was killed at 10 s. Reproduced on a
private PipeWire with a test pattern as the window. The window's picture now
goes over a black live bed in a `compositor`; on the same rig the description
the code generates finishes in 0.1 s with the source gone (3.0 s file) or
stopped (7.0 s file).

## Limits

- No smoke. The installed build and the menu are unseen: `VAL-SEL-WINDOW`,
  `VAL-SEL-REGION`.
- The margin cut assumes it does not change while recording (a window
  maximized mid-recording loses that much of each side).
- After the review fixes, closing the window, a translucent window and a
  still window have not been run live.

## Follow-up

- Keys `N` and `A` in the author's `config.kdl`, after landing, with the
  author's yes.

## Landing

- **Base revision:** `9ab9686e70a345aa3841c1be681d5a66387d2825`
- **Tier:** medium (maintenance, 1463 lines, 5 zones: celestina-rs/crates/selenita-core, celestina-rs/crates/selenita-engine, celestina/src/copy, celestina/src/screenshot, selenita/src)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: artifact is not verified yet; run verify-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina verify: verify-production.sh exit 0, tier medium, no smoke, crates celestina: -p celestina -p celestina-lock-verify -p celestina-wayland, 89 s, manifest source_fingerprint sha256:f60d41e7b9f7da9f16ce0f125120674a963afc794fc9ac885bead2461c71a0a1, verification_fingerprint sha256:90c595372a3a24b7020c4f2fd746d2d9996f7992dadb19197c4e9d85dfd67a0e; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p selenita-core -p selenita-engine, 24 s, manifest source_fingerprint sha256:12dbb93c72631e2ffab7c49c09e2c040dbb77e9b18393cda68e225e90117643c, verification_fingerprint sha256:682761c2ff62ac7a1624eb67e6d78649f20e9478e52e4c362845bb41475505f2; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 33 s, manifest source_fingerprint sha256:8f2ebf85adac10a92bffca2b51956272fc401eabff9f4d0050e5b09e090a2e96, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 41 s, manifest source_fingerprint sha256:8ec463b2006c99bcd3ac166271390834b4bb3b93a2963703d31a91e0b2ec36b5, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, 24 s, manifest source_fingerprint sha256:9edfb2171a036193b9ab4b489e25460fddeadb24160a97d0e5c2595a667f12f9, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
