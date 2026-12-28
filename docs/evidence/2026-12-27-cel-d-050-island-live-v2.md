# CEL-D-050 — Live Island v2

- **Date:** 2026-12-27
- **Scope:** `CEL-D-050`, [plan](../superpowers/plans/2026-12-27-island-live-v2.md);
  previews and plan approved by the author on 2026-12-27. The notification
  history scroll and the calendar's icon buttons were added by the author on
  the same day, approved without a preview.
- **Environment:** `celestina/rust-toolchain.toml`, cargo with 3 jobs.
- **Artifact:** debug test builds from the session worktree; the production
  artifact is the landing's.
- **Models:** session Sonnet 5.6. C1, C4, C13, C14 and niri N1: Opus subagents,
  medium effort. Every other chunk and fix: Sonnet subagents, medium (the plan
  copy low), and a few small fixes by the session.

## Procedure

1. One commit per chunk, `cargo check -p` and filtered tests in each. C5 to C8
   were written on a side branch from C2 and cherry-picked.
2. `scripts/session-checks.py` for `celestina`, `siderita`, `berilo` and
   `malaquita`; clippy and tests of `celestina-core`, `celestina-settings`,
   `celestina-shell` and `magnetitad`; the crate size and architecture guards.
   The run counter is one for the four projects. Runs 1 to 4 failed on two
   clippy errors and one in `live_notice`, and on files edited while they ran.
   Runs 5 to 8 passed but Berilo's: its security harness refused a denied
   download that reported events, which a review fix had introduced. Run 9
   passed for Berilo after the fix.
3. Final review, one round, two reviewers: Sonnet over the Opus chunks, Opus
   over the Sonnet chunks. No separate `/simplify` pass ran; the reviewers were
   asked for duplication and dead code and reported none worth fixing.

## Result

| Found by review | Outcome |
|---|---|
| A refused own drag left the Island refusing drops | fixed |
| A full stack evicted a running activity; a critical value got no banner | fixed |
| A look at a dead mount disabled the tray | emptying resets it |
| Berilo: a cancelled or closed download left its notice | fixed |
| zsh hook: status over 255, `exec`, `+word` outside cargo | fixed |
| A late older command start replaced the running one | fixed |
| `live_notice` and `magnetitad`: lost first post, stale ids after a shell restart | fixed |
| A drop on the bar is accepted and discarded | open, nothing is lost |

The niri fork unit is `U16` (the plan says `U15`, already taken), branch
`melibea/u16-isla-soltar`: its `cargo test` (678), clippy and fmt pass. It is
not merged or installed.

## Limits

- No smoke, nested compositor or screenshot ran: nothing of this unit has been
  seen on screen.
- Not run against a real phone, a live Calisto, a real pacman transaction or
  the `U16` compositor. The D-Bus layers of `live_notice` have no bus test.
- The dynamic bar capsules sit inside the end zone's glass; the preview draws
  only the carried capsule.
- In the notification sheet opened from the bar, the header scrolls with the
  list; the Island page keeps it.
- `sudo -i` still shows as a long command named `sudo`.
- The zsh hook needs this line in the author's `.zshrc`, then a new terminal:

```zsh
[[ -r ~/.local/share/celestina/shell/celestina-live.zsh ]] && source ~/.local/share/celestina/shell/celestina-live.zsh
```

## Landing

- **Base revision:** `c31d1ccf052b8cdd4432b55dcae87580dd00cf65`
- **Tier:** critical (sensitive path celestina/scripts/deploy-production.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; artifact digest or set does not match the recorded build; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check barita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check malaquita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check pirita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check turmalina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check berilo --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, no smoke, crates celestina: --workspace, 334 s, manifest source_fingerprint sha256:4e5130a3c9c4f465ac5acc068de8d96cf6ea79f1afaffb4a68d8dd476067a475, verification_fingerprint sha256:90c595372a3a24b7020c4f2fd746d2d9996f7992dadb19197c4e9d85dfd67a0e; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, crates celestina-rs: --workspace, 276 s, manifest source_fingerprint sha256:aae535a63536faa74d650ee677aae5dd46696b7d4776861aa1c23aac85994d57, verification_fingerprint sha256:372441928ce6af02f80a134b42f7f4fca15946b3b185805660270ef5dee52dcb; siderita build: build-production.sh exit 0, verify-production.sh exit 0, 95 s, manifest source_fingerprint sha256:a8d9b0b1ac17f85e53bcf2f6bb909d01788cc00bbc007a7b60d2f7f3e3c91ff3, verification_fingerprint sha256:891c7b0b679463658cf28c7d9e2da5c03bbdd4ec8c4ac4cc7ae33edd85e0ede6; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, 132 s, manifest source_fingerprint sha256:ee711032e36b93638e7637b9ae82675561e54d26111ee512a0af7195561fe11b, verification_fingerprint sha256:a845d8c66f4a9c6c8ecfdf3a6cff1c5f178216fcb98289b8b0117356f6bcba88; magnetita-android build: build-production.sh exit 0, verify-production.sh exit 0, 48 s, manifest source_fingerprint sha256:70288836ebf18f292937a2d64db1d0f9509e8d88277dfe13e99c9133ece25006, verification_fingerprint sha256:d16529776daa3f1db0ba146c63b5ed42890a19b5d486c5de08c9928aaa4ec7c4; grafita build: build-production.sh exit 0, verify-production.sh exit 0, 48 s, manifest source_fingerprint sha256:8b1244d6f6dd1c137fb7ec1184c375ee9836169a61d13ba18fd38a8c51e88b93, verification_fingerprint sha256:11a0e7d5a2e8b5f7e3161de92366cefcea58c5e8cdee83173ab3f8a33ccd4097; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, 81 s, manifest source_fingerprint sha256:f7f547bc292de31988e65825ee678ad19e39d22000a1a6005e6b695dfbc85a45, verification_fingerprint sha256:10fd38439383164574892c6f20f57e8115c19b3caf23a75a0077eebbaf3389fd; hematita build: build-production.sh exit 0, verify-production.sh exit 0, 52 s, manifest source_fingerprint sha256:8af47c944c2ca5f353613d6b7a95e53f0edd8b9061bc71fbda7552b5b47a3157, verification_fingerprint sha256:985b5bed0f3a7c101004b4c78d41159d2ea716986db0ef96701e1bfcb4e6a212; barita build: build-production.sh exit 0, verify-production.sh exit 0, 66 s, manifest source_fingerprint sha256:7c2c6cf3497a82b49d750a245360765a3c84ceefd9fd23bd40ef715168535030, verification_fingerprint sha256:88f2b3977d16446dbe1ffbf82941100f1575eea415fc57adf33500f3c9076c46; malaquita build: build-production.sh exit 0, verify-production.sh exit 0, 72 s, manifest source_fingerprint sha256:fd216adffb3b218626d658c7adb02064cf82d9bf0a6abce9dd1ebb9a60ea4faa, verification_fingerprint sha256:f2eb12300bc59ffc61685e88fe6e074ef065e7a65940663e7bbd7ce7380dfc0c; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, 45 s, manifest source_fingerprint sha256:583af000ae0e5dd1c4be136ca0a3d5f3827a833c3180fae63e1bef11374bfc32, verification_fingerprint sha256:faac146aa9b88cefdc2734d0aa5da0d04e04ba91126cab8c77f391b0a72ce9ec; calcita build: build-production.sh exit 0, verify-production.sh exit 0, 61 s, manifest source_fingerprint sha256:bd0ec8bc58d8a15c57d7f4c9db3977755bd5a99f1921ee3b088dd980c3e2f9ea, verification_fingerprint sha256:13aef3308238e00c84e048ed135d00030b47ecec991d79127382c0c3d91f313d; pirita build: build-production.sh exit 0, verify-production.sh exit 0, 74 s, manifest source_fingerprint sha256:ab87c2dd8f0cb2651e60acb3e34eee9a1c10a9060d9bd5645b28c45bfb3d7741, verification_fingerprint sha256:d85f58fd657cd94a156ff95f5c54f92f66a8d17a5cb0a7838a261181966529ee; turmalina build: build-production.sh exit 0, verify-production.sh exit 0, 44 s, manifest source_fingerprint sha256:a804838b1b139bb87ccd5ddd306f010b7a31a3d7c015d20b499901185b769892, verification_fingerprint sha256:58420bc59af3b085110385f786aa3f2e0916b2e8db73ecf86e99fe427384056d; berilo build: build-production.sh exit 0, verify-production.sh exit 0, 412 s, manifest source_fingerprint sha256:5cfcec153afdcbc81e23b17c19ef9bf482824f37a1cf48b0778be0f03d84ef34, verification_fingerprint sha256:a528bc32605504873bfe4941665f4bdabbe094d0a48100b890311f230d81d717; selenita build: build-production.sh exit 0, verify-production.sh exit 0, 34 s, manifest source_fingerprint sha256:48a80ad055304ba1beeb65dbd2b70cc6cca69b2391e0d74690d0245f0dcdca2e, verification_fingerprint sha256:fd32a15f844ead23174ec646a715863ccc3d2dd72647272070854897afbf4fab
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; barita: deploy-production.sh, status-production.sh; malaquita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; pirita: deploy-production.sh, status-production.sh; turmalina: deploy-production.sh, status-production.sh; berilo: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
