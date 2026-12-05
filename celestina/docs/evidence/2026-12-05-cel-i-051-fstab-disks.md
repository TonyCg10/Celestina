# Evidence: CEL-I-051 — the fstab disks in the storage piece

- **Date:** 2026-12-05
- **Scope:** light unit; `CEL-I-051`: `celestina-rs/crates/celestina-shell/src/storage.rs` (`counted`, `mountable_on_plug`), the worker test in `celestina/src/storage/worker.rs`
- **Environment:** worktree `celestina-CEL-I-051` on `0a592f05`; toolchain pinned by `celestina/rust-toolchain.toml`; the session's dev profile
- **Artifact:** not applicable in the session: the landing builds and verifies
- **Approved preview:** variant A of `previews/2026-12-05-discos-fstab/index.html` (outside the repository), approved by the author on 2026-12-05

The author's two USB disks (a Samsung T7 and a WD 4T) are in `/etc/fstab`, so the storage piece never showed them: `counted` refused any block with an `fstab` or `crypttab` entry. Now such a block counts, so it is listed with its space and may be ejected; `mountable_on_plug` refuses it, so the shell still never mounts one. The system mounts it at boot and when it is plugged in again.

Ejecting a disk the system mounted goes through udisks' `Unmount`, which polkit allows only after the person's password; the shell's own polkit card asks for it.

## Procedure

```sh
RUST_TEST_THREADS=3 cargo test -p celestina-shell storage
RUST_TEST_THREADS=3 cargo test -p celestina --lib storage
python3 scripts/session-checks.py celestina
```

## Result

- **Exit:** all 0; `the_authors_usb_disks_count_but_the_shell_never_mounts_them` and `configured_blocks_are_listed_but_never_mounted` replace the tests that pinned the old exclusion
- **Review:** one round, the diff read in session (light unit)

## Limits

- Not looked at on screen, and the password card on eject is not exercised by a test; the author's check is `VAL-CEL-I-051`.
- A USB drive with a `crypttab` entry now shows as encrypted in the sheet; the shell still does not unlock it.

## Landing

- **Base revision:** `0a592f05ab55b2c35804c52ffa4f3103fdd88c67`
- **Tier:** medium (milestone, 50 lines, 2 zones: celestina-rs/crates/celestina-shell, celestina/src/storage)
- **Check:** `production_artifact.py check celestina --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh; `production_artifact.py check celestina-rs --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** celestina build: build-production.sh exit 0, verify-production.sh exit 0, tier medium, full smoke, manifest source_fingerprint sha256:0cacd4132d1d116e356b4fb26f20270ea33af9006172d5a4f0de619cc06c5fe2, verification_fingerprint sha256:7deed5414b5120b8a09283803e933fe552d58a18d6f83e890884f64b2590522b; celestina-rs build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:59a3cf814169055a4f8d22a19f23fcb342861234c0681d29a4a2984623afa97a, verification_fingerprint sha256:eb3f2f747f64555072a5174e636de83c702ddabadcc60d88994a74bcf3227a80
- **Deploy:** after the push: celestina: deploy-production.sh, status-production.sh
