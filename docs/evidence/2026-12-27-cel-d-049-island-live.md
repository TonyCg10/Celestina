# Evidence: CEL-D-049, the live Island v1

- **Date:** 2026-12-27
- **Scope:** `CEL-D-049`, [plan](../superpowers/plans/2026-12-27-island-live-v1.md);
  previews approved by the author on 2026-12-27, kept outside the repository.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktree; no production
  artifact.
- **Models:** session Sonnet 5.6. T1, T2, T5, T6, T7: Sonnet subagents. T3,
  T4, T8: Opus subagents. The compositor chunk (M1): the session.

## Procedure

One commit per chunk, `cargo check -p` and filtered tests in each.


| Chunk | Result |
|---|---|
| M1 | `falloff-from "edges"` in the niri fork, commit `0d11cf25` on `melibea/isla-falloff-edges`; its `cargo test`, clippy and fmt pass. Not installed. |
| T1, T2 | Pure domain (`live.rs`) and the `island` section of `shell.json`. |
| T3, T4 | The Island grows with activities; notices and the level display go under the time. |
| T5, T6 | Music, recording, incoming file and eject; the `"En vivo"` page. |
| T7 | Call, microphone, screen share, notifications with progress. |
| T8 | Minimized windows kept in the Island; the left shelf and the drop zone removed. |

## Result


- `python3 scripts/session-checks.py celestina`: run 4, pass (fmt, clippy,
  tests), after the review's fixes. Run 1 stopped on two clippy lints and on
  `celestina/src/app/` being claimed by no smoke phase, both fixed; run 2
  passed; run 3 failed on
  `gnome_keyring_daemon_creates_and_unlocks_through_the_shell`, a test against
  the real `gnome-keyring-daemon` in code the unit does not touch (alone it
  passes, three of three).
- `python3 scripts/session-checks.py cuprita`: run 5 of the worktree, pass.
- `celestina-rs`: clippy and all tests of `cuprita-core`, `celestina-shell` and
  `celestina-settings` pass. One of them, the list of keys the shell writes, was
  wrong since the `island` section came and is fixed here.
- `bash scripts/check-architecture-contract.sh`: pass.

## Simplify

Read in the session: the activity sources, the wiring in `app.rs` and
`app/kept.rs`, and part of `island/live/mod.rs`. No change.

## Review

One round, two reviewers: Sonnet high over the Opus chunks (3 findings), Opus
high over the Sonnet chunks (7 findings). All ten fixed, each with a test.

| Finding | Fix |
|---|---|
| Activities with progress never came, moved on or left | a notification event reads the live activities again |
| A share of a cast kind niri-ipc 26.4.0 lacks was never shown | the cast events are read by hand (`niri_casts.rs`); only PipeWire can be stopped |
| A failed `wpctl status` read as nobody recording | the last captures stay and the read is tried again |
| The microphone's mute was flipped, on eight applications at most | it is set, on every one |
| A capture with a paused link lit the dot | only an `[active]` link counts, read once more 500 ms after an event |
| A stream named with ` < ` or ` > ` read as a port | the column decides |
| Music could be sent to a bar without the `media` piece | offered only when the layout has it |
| A card stayed open behind a page, and the pointer hid a ringing call | a page lets go of it; a ringing call comes first |
| The stack on a second monitor only closed the thumbnails of the first | they move to it |
| `island` settings did not reach the thumbnails | they are applied at once |

## Limits

- The event that follows a link going active was not observed on a real
  session; the second read covers a late link.
- No smoke and no nest: nothing was seen on screen (painting, blur and fade,
  the flight to the stack, two real monitors, lock with thumbnails open, the
  keyboard route by Tab).
- No real `pactl`, `wpctl`, phone call or `StopCast` was run.
- `scripts/smoke/phone.sh` and `scripts/dev-session.sh` changed and were only
  syntax-checked.

## Deviations from the plan and the preview

- Buttons are the suite's 32 px and music uses the suite's waves, not the
  preview's smaller buttons and equalizer bars.
- The minimize anchor travels only with `celestina bubbles minimize`; dragging a
  window to minimize it is gone.
- Kept windows count as an activity, so the Island opens on `"En vivo"` while any
  window is kept.
- A notification with progress offers no button of its own, only hide.
- Hiding a call or a progress activity is saved per kind.
- Rows of `"En vivo"` that do not fit are counted, not scrolled.
- The unit's prefix is `suite:`: the settings schema lives in
  `celestina-settings`.

## Landing

- **Base revision:** `c210c66fb2a839382dd8b0316d10d3a8d569d2f9`
- **Tier:** critical (sensitive path celestina/scripts/dev-session.kdl)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, no smoke, crates celestina: --workspace, 277 s, manifest source_fingerprint sha256:8d124f49cdec9fe01e5ac254c5a794ce92ad689d2278015cf98a4a3e7d557640, verification_fingerprint sha256:81206254c10bbdc010ee629c87e02381f382d758a2494cf2785c11948f3c121b; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, 0 s, manifest source_fingerprint sha256:b7f811d605e9c10fcafa6ff0c780425096f903bac4b84303bc078a6c05e49a0c, verification_fingerprint sha256:181c5ffdda3cadd6e855747e5e917c98e29d2ebdaa93c8e3780197433e35ffdb; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: -p celestina-settings -p celestina-shell -p cuprita-core, 42 s, manifest source_fingerprint sha256:093fa3959230095fa83d7f2b5b5336094c402830fafd61e3d05a6bc059f2e46a, verification_fingerprint sha256:7b1426cc87d27e46dd2dcf1b1795d35e3d18a3bc3a79282406e00349bc7558af; siderita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 32 s, manifest source_fingerprint sha256:48f6a74614522fc14f3d3795186b5bc850a6e77f8fb62d2599ce242e21e5d09e, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 50 s, manifest source_fingerprint sha256:67f7566a9321343f95c582ddb9674a92ac12373a287a9f78ec01b8b737bb48c2, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; grafita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 17 s, manifest source_fingerprint sha256:47d8e000772704849f4c8b676b98488177ea6dd0fe7f0828e4825d2845eb49aa, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 44 s, manifest source_fingerprint sha256:9e6ff27e145c0f32f0e598cfa09fbc6b240942ba618d8d072ec84dcb0d15f607, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 21 s, manifest source_fingerprint sha256:316dc216bda34969d60d7c830fc455a3a63df49d0c35751a8a649af6c48ef578, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 28 s, manifest source_fingerprint sha256:c6b344b4c9340b50290be315708e7577b657ba3e4abcb14ae23f0f49f69409a8, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 24 s, manifest source_fingerprint sha256:87a3c842c4185fd592e0b1cc4ca1b7a04b3adc49165a229554c858de2bf3dca3, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 34 s, manifest source_fingerprint sha256:cbf0ee2d44754d4dfdd8adab3b40d352dbe15308df5b4e8412628b26d927374d, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 21 s, manifest source_fingerprint sha256:d4b420ce2c21d6f1ab7baf142144a09f891b5a3cd83e94e6790dddab1bde0885, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 27 s, manifest source_fingerprint sha256:961faf2ab328412b17321731273a44d2de8e4843954ead8b0a7d147701e8e60b, verification_fingerprint sha256:d85f58fd657cd94a156ff95f5c54f92f66a8d17a5cb0a7838a261181966529ee; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 13 s, manifest source_fingerprint sha256:45143836c8d777dfd5e25ac8451d7a5e477408def63ee4c560f63832261aa650, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 55 s, manifest source_fingerprint sha256:56fafa3cd6ab5a249a24cd40b057223d6aa56a6d168114c2d276eb31bd88dfe2, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, told it only depends on the change, 14 s, manifest source_fingerprint sha256:e67b8289621a10f4142f8a319f0a65b7202e7f26dad82a936ffad43658f788f4, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
