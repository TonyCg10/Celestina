# Evidence: IDN-5 — the wallpaper tone, extracted and published

- **Date:** 2026-12-09
- **Scope:** `IDN-5` (suite identity plan), `suite:`: `celestina-style/tokens.toml` `[tint]` and its
  generated outputs, `celestina-tokens` (`tint`), `celestina-settings` (`palette`, `look`, `watch`,
  `appearance`), the shell's wallpaper worker and surfaces, and the `wallpaper_tint` field in the
  `Appearance` literals of Calcita, Selenita and Cuprita
- **Environment:** worktree `suite-IDN-5`, branch `unit/suite/IDN-5`, first built on `unit/suite/IDN-2`
  (`509ca2cb`), rebuilt on `main` at `1704b641` after `IDN-2` and `IDN-4` landed
- **Artifact:** the shell's dev-profile binary built in the worktree, for the nest only

Nothing visible changes in this unit. The shell turns the mean colour of each decoded wallpaper into
one tone (`celestina_tokens::tint::wallpaper_tone`, design §5.1) and publishes the tones by output to
`$XDG_STATE_HOME/celestina/palette.toml` (design §5.2). An output's entry goes when its thumbnail
goes (fallback, failure, another client holding its background, the wallpaper duty off, the output
removed). A palette with no entry removes the file, and a clean exit sends an empty one.
`celestina-settings` owns the file (`palette::load`, `palette::save`, `Palette::with_default`) and
offers `follow_look`, which follows `appearance.toml` and the palette together and gives no tone when
`wallpaper_tint = false` (design §5.4).

## Procedure

The commands in the table ran in the worktree, and the nest runs are described after it.

## Result

| Check | Command | Exit | Result |
|---|---|---|---|
| Token outputs | `python3 celestina-style/scripts/gen-tokens.py --check` | 0 | outputs match `tokens.toml` |
| Tone and tokens | `cargo test -j 3 -p celestina-tokens` (from `celestina-rs/`) | 0 | 11 passed, the three tone vectors among them |
| Settings | `cargo test -j 3 -p celestina-settings` (from `celestina-rs/`) | 0 | 55 passed (lib 29, appearance 11, look 7, palette 3, watch 5) |
| Settings lint | `cargo clippy -j 3 -p celestina-settings --all-targets -- -D warnings` | 0 | clean |
| Shell, wallpaper | `cargo test -j 3 -p celestina wallpaper` (from `celestina/`) | 0 | 113 passed |
| Shell, all | `cargo test -j 3 -p celestina --locked --no-fail-fast` (on `1704b641`) | 0 | 3889 passed; an earlier run on the same tree had one failure that did not repeat and was not identified |
| Nest switch | `sh -n celestina/scripts/dev-session.sh` | 0 | parses |
| Shell lint | `cargo clippy -j 3 --workspace --all-targets --locked -- -D warnings` | 0 | clean |
| Format | `cargo fmt --all -- --check` (from `celestina/`, on `1704b641`) | 0 | clean |
| Consumers | `cargo check -j 3 --tests` in Calcita, Selenita, Cuprita | 0 | build with the new field |
| Architecture | `bash scripts/check-architecture-contract.sh` | 0 | radius, glass-canvas, activation and architecture contracts OK |

### Nested niri

Each run used `celestina/scripts/dev-session.sh --own-bus --monitor none --once` with
`XDG_STATE_HOME` and `XDG_CONFIG_HOME` in a scratch directory, `DBUS_SYSTEM_BUS_ADDRESS` pointing at
nothing, a `shell.json` with only the wallpaper duty on, a folder of two flat 64 × 36 pictures (red
`(180, 60, 40)` and blue `(40, 70, 170)`), `wallpaper.outputs.winit = "b-blue.png"`, and the shell
started with `--exit-after 15`. A probe inside the nest waited for the file, printed it, ran
`celestina wallpaper next`, waited three seconds and printed it again. Nest, shell and probe exited
0; no panic in the shell's log.

The run below is the one after the review's fixes. `dev-session.sh` now pins `CELESTINA_PALETTE=0`,
so the run set `CELESTINA_PALETTE=1` against the scratch state home. Before it started, the scratch
state directory held a stale file (mode 0755 directory, one output `STALE-9` at `#000000`), as a
crash would leave it.

After the start:

```toml
schema_version = 1
default = "#869dea"

[outputs]
"winit" = "#869dea"
```

After `celestina wallpaper next` (exit 0):

```toml
schema_version = 1
default = "#ea9486"

[outputs]
"winit" = "#ea9486"
```

The start replaced the stale file: `STALE-9` is gone. After the shell's clean exit, the scratch
`celestina/` state directory was empty, so the shell had removed the file, and the directory's mode
was 0700. `~/.local/state/celestina/palette.toml` did not exist before or after the run.

An earlier run without `wallpaper.outputs` showed nothing at start (the shell logged `nothing to
show`) and wrote no file until `wallpaper next` chose a picture, as the design asks: an output with
no picture has no entry.

## Limits

- The nest had one output. Unit tests in `surface.rs` cover two outputs, an output removed, another
  client holding the background and the duty switched off while a tone is published; no nest showed
  them.
- A crash leaves the last file until the next start rewrites it (the plan accepts this). A decode
  that outlasts the worker's two-second join at exit also leaves it. Nobody tried either case.
- When `$XDG_STATE_HOME/celestina` is a symbolic link, `palette::save` fails on every call
  (`ensure_private_dir` refuses it, as it does for the clipboard store) and the shell logs it once.
- `follow_look` is tested with files in a scratch directory; no application uses it yet (IDN-6 and
  IDN-7).
- The red and green hue branches of `wallpaper_tone` have no pinned vector; the nest's red picture
  ran through one of them.
- Nobody ran the registered production entries; the landing runs them.
- The implementer wrote the `appearance` tests for `wallpaper_tint` after the code and never saw
  them fail first.

## Landing

- **Base revision:** `1704b6413df0399db62c35a9ff3332be9ee878ec`
- **Tier:** critical (sensitive path celestina/scripts/dev-session.sh)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check celestina-style --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; tests or rules changed; run verify-production.sh again; `production_artifact.py check siderita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check magnetita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check grafita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check fluorita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check hematita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check cuprita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check calcita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier critical, full smoke, manifest source_fingerprint sha256:4e70eab89e86d01a837a903a8ef6d982e4cec9875daa1fe59e699aeb92bea6a4, verification_fingerprint sha256:7c2c2a39ca42ddba292cef2dbabe639c3af6781f5baa7e3efec08d8470a4544a; celestina-style build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:4526f3e6b4c244fec7698de4dd27cb0c1422280078ee96f1355258bc0f1bb793, verification_fingerprint sha256:3a21b59e32864878fa47ce28f6125965ae2197abff836cd630c732b96db18f5d; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:3d4dab1f88fafb0e87c9a513ad2642676b6098aaddaa0435f64804142a5dcdfd, verification_fingerprint sha256:d20beb920162b4467ebe9ba12d652e7801ec6136142bd03841c1ae1ef9e40dad; siderita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:4f5cfdd4bae0172a15154943d480f11a8b0b916e269f0cbcf2834e84ea4db9dd, verification_fingerprint sha256:c1d585f30ba30426a9028d21a827b216e2b1467f619e0d4a420cc219b97dfaeb; magnetita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:5606c284eedcd7624e2d90a321cab8202a0728296a3b66c40cc8c3a68cae208b, verification_fingerprint sha256:4a10ebc4e3e39bb807bc470aa4a14acddd6890e8d812a8f653ab074eba1483d0; grafita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:d61c74cef888c5b3f1f4207f1338230a52e4370c14c75fe1c77f5d4f79594083, verification_fingerprint sha256:b182f931f6d28542b7a65ad7493bd738835b831fbbc65c332c861cb452be360d; fluorita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:8ff3c323d6946be6afeea41875bfb7a28b5b8b12f8e4e8dd3d52b8e72297396a, verification_fingerprint sha256:cd92213d15eaa6aa95e308592f65db3af9ce9e5a11a0b3503dcfb7c5580c2f4f; hematita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:c0ef00b5a5462ac635b7e988d87400b0a93be2fecf4d8acd02b66194ab7e10c7, verification_fingerprint sha256:6ffa46b1b425e768b5b41b4176fa96cc48c472c0b20d36a6fe30542e97ba811d; cuprita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:a91e6879781f5f08873daf448780c6e2c8eab395384a43e90e26f103e85ebb64, verification_fingerprint sha256:05d39e303ef8a57a4a51b4a9551cb77b2f5c4188eff2a1913935a493f3ce8092; calcita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:d2528a040eed94ee272a07353ac63f76a7d1943279385e99f3370d648cf84635, verification_fingerprint sha256:748680e8c60c4922bd417bdd959470a0651fb9ecb469fbaa07bbf57e56482fbd; selenita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:127a8346cd7a707ec3f196590c11579a45d01fbbd1b2875feb5e6b8333444f8e, verification_fingerprint sha256:39a71f0ea980e630634f989353d369c71c9fcaa39141a5181f65b8c3b3a843f4
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh; siderita: deploy-production.sh, status-production.sh; magnetita: deploy-production.sh, status-production.sh; grafita: deploy-production.sh, status-production.sh; fluorita: deploy-production.sh, status-production.sh; hematita: deploy-production.sh, status-production.sh; cuprita: deploy-production.sh, status-production.sh; calcita: deploy-production.sh, status-production.sh; selenita: deploy-production.sh, status-production.sh
