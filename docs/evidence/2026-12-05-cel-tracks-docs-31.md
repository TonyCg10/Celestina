# Evidence: CEL-TRACKS-DOCS-31 — the keyring's paths are sensitive

- **Date:** 2026-12-05
- **Scope:** `CEL-TRACKS-DOCS-31`, suite: `scripts/landing-tiers.toml`, `docs/standards/verification.md`
- **Environment:** worktree `suite-CEL-TRACKS-DOCS-31` on `293939a0`
- **Artifact:** not applicable: configuration and documentation only

`CEL-I-047` added the shell's keyring prompter, which shows a card that reads the person's keyring passwords, as the polkit card does. Its landing was critical only because it touched `celestina-ui/src/secret.rs`; the keyring's own code was not on the list of sensitive paths, so a later change to it alone would land at an ordinary tier. The four keyring paths (the shell's `keyring` module and provider, and `celestina-shell`'s `keyring.rs` and `keyring/`) join polkit, PAM and secrets in both lists, which must agree.

## Procedure

The suite has no session checks of its own; the commit hooks ran the documentation and contract guards, and the landing runs the rest.

## Result

- **Exit:** the commit hooks passed

## Limits

- No shell code changes; the next keyring unit is the first to land at the critical tier because of this.

## Landing

- **Base revision:** `5da0d6aeeb59fc4a9651e0a1571ae25eee76e32e`
- **Tier:** critical (sensitive path docs/standards/verification.md)
- **Check:** not applicable: the suite unit changes no registered production or verification input
- **Build:** none; no registered production input changed
