# celestina-style — local contract

This file inherits the root [`AGENTS.md`](../AGENTS.md) in full. It only adds
constraints for `celestina-style/`; it cannot relax the root or grant authority.

## Required context

- [README.md](README.md), [STATUS.md](STATUS.md), [ROADMAP.md](ROADMAP.md),
  [VALIDATION.md](VALIDATION.md), and [DESIGN.md](DESIGN.md)
- [Architecture](../docs/standards/architecture.md)
- [Verification](../docs/standards/verification.md)
- [Production artifacts](../docs/contracts/production-artifacts.md)

## Local boundary

- The package is data: tokens, fonts and icons that Rust crates and deploy
  scripts read. It holds no code a consumer links and knows no application
  controllers, paths, D-Bus, Niri, or workflows.
- `tokens.toml` is the only source of visual primitives and derived roles (a
  derived role is written as its resolved colour; `test-gen-tokens.py` ties it
  to its recipe). `scripts/gen-tokens.py` generates the Rust `celestina-tokens`
  crate from it, and nothing edits that output by hand.
  New roles are semantic, define surface/ink pairs where relevant, and never
  force consumers to derive color, opacity, anatomy, or motion.
- Search and verify every consumer (`include_bytes!`, deploy scripts) before
  changing a token, font or icon name or default.
- Every control built on these tokens covers keyboard, focus, accessible roles
  and actions, enabled/hover/pressed/selected states, and reduced motion.

## Local verification

- `celestina-style/scripts/build-production.sh`
- `celestina-style/scripts/verify-production.sh`
- `celestina-style/scripts/status-production.sh`
- Every affected deployable consumer's registered `complete-production.sh`

Blur, compositor, real focus, and AT-SPI belong in `VALIDATION.md`. This
package is nondeployable and has no `deploy-production.sh`.
