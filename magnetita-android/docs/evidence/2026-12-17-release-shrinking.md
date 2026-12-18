# Evidence: release APK shrinking with R8

- **Date:** 2026-12-17
- **Scope:** light unit; `AND-6-E`: `app/build.gradle.kts`, `app/src/main/keepRules/native-core.keep`
- **Model:** Sonnet 5.5, medium; review Opus, high
- **Environment:** AGP 9.3.2; session worktree without `keystore.properties` (debug-signed)
- **Artifact:** the landing builds `app-release.apk`
- **Session checks runs:** not applicable (`session-checks.py` has no fast checks for `magnetita-android`)

## Procedure

```sh
cd magnetita-android && CARGO_BUILD_JOBS=3 ./gradlew --no-daemon --max-workers=3 testDebugUnitTest lintRelease assembleRelease
(cd ../celestina-rs && CARGO_BUILD_JOBS=3 cargo test -q --locked -p magnetita-mobile -p magnetita-peer)
cd .. && bash scripts/check-architecture-contract.sh
```

## Result

- **Exit:** Gradle 0 (R8 printed no missing-class warning); cargo 0; 22 code lines, no sensitive path
- **APK:** 67 023 994 -> 16 644 607 bytes; dex 54.17 -> 4.43 MB; resources 1.18 -> 0.53 MB; native libraries and ML Kit model unchanged
- **Static proof:** `configuration.txt` carries the rules, `-dontobfuscate` and
  `-keepattributes RuntimeVisibleAnnotations`; `dexdump` shows `RustBuffer`'s `@FieldOrder`
- **Review:** 1 round (`/code-review` high), no correctness bug; 5 nits, all fixed
  (`-dontobfuscate` instead of archiving `mapping.txt`, evidence and plan text)

## Limits

- Nothing ran on a device or emulator: there is no instrumented test, so JNA loading, the UniFFI
  calls, CameraX and the QR scan under R8 are unproven until `VAL-AND-3`.

## Follow-up

None.

## Landing

- **Base revision:** `140277cb0dbb1264db60d0bb0d9d72eeb7e1bc0f`
- **Tier:** small (maintenance, 22 lines, zone magnetita-android/app)
- **Check:** `production_artifact.py check magnetita-android --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** magnetita-android build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:86d6dbf0c4d376f3de912a70a71ba231876dc531e29ea3071c04564501fbde5a, verification_fingerprint sha256:4e903408e3133b8ab8a1e985de414746d0a95e71307c0937a2b5ffcd390a568c
