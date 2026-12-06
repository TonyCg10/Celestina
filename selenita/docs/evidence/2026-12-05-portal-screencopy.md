# Evidence: SEL-6-A — monitor recordings through wlr-screencopy

- **Date:** 2026-12-05
- **Scope:** `SEL-6-A`, selenita, the portal's packaging patches
- **Environment:** worktree `selenita-SEL-6-A`; upstream xdg-desktop-portal-wlr at `c0255d7b047b7263629ab5a314661045ff7f65e3`
- **Artifact:** `/home/toni/.local/libexec/xdg-desktop-portal-wlr`, built by `selenita/scripts/build-portal.sh` with patches 0001 and 0002 and installed on 2026-12-05

The author reported on 2026-12-05 that a recording stopped with `"la grabación se interrumpió"`. The niri he runs now offers `ext-image-copy-capture`, and the portal chose it over `zwlr_screencopy_manager_v1` whenever it was offered. On that path the backend creates a frame before the previous one is destroyed, and niri ends the client for the protocol error. Patch 0002 sends a monitor through wlr-screencopy whenever the compositor offers it. Windows still use `ext-image-copy-capture`, the only protocol that can capture one.

## Procedure

`build-portal.sh` cloned upstream at the pinned commit, applied 0001 and 0002 (`git apply --check` and then `git apply`), built the portal and installed it in `~/.local/libexec`.

## Result

- **Exit:** the build printed `applied 0001-screencast-stamp-frameless-buffers.patch`, `applied 0002-screencast-prefer-wlr-screencopy-for-monitors.patch` and `installed /home/toni/.local/libexec/xdg-desktop-portal-wlr`

## Limits

- No recording was made after the fix. The author's live test is `VAL-SEL-SCREENCOPY`.

## Landing

- **Base revision:** `2f9a34e7edef67248ac53971d2149033d8d0b7c5`
- **Tier:** small (bug, 57 lines, zone selenita/packaging)
- **Check:** `production_artifact.py check selenita --require-verified` exit 1: production-artifact: production inputs changed; run build-production.sh
- **Build:** selenita build: build-production.sh exit 0, verify-production.sh exit 0, manifest source_fingerprint sha256:905b3a0fd5ca81142329d61dc59fd52063af9ae7c111a9b4deb72368fe570d4c, verification_fingerprint sha256:4f006062e458f7638cce03f46c631518cffe8e7c61ff70d8d0e0bf7a0e3aed01
- **Deploy:** after the push: selenita: deploy-production.sh, status-production.sh
