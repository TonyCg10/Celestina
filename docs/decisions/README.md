# Suite decisions

Accepted decisions explain durable architecture and workflow. They do not grant
authority or replace operational rules.

| ADR | Status | Decision |
|---|---|---|
| [0001](0001-vendor-neutral-agent-contract.md) | accepted | One vendor-neutral root agent contract |
| [0002](0002-independent-delivery-lanes.md) | accepted | Separate implementation and author-validation lanes |
| [0003](0003-reusable-production-artifacts.md) | accepted | Build once, verify, deploy, and compare the same bytes |
| [0004](0004-monorepo-change-ledger.md) | accepted | Durable exact change ledger for one monorepo history |
| [0005](0005-bounded-qt-bridge-crates.md) | accepted | Keep Qt bridge exceptions narrow and explicit |
| [0006](0006-source-first-library-navigation.md) | accepted | Navigate the standalone media library by configured source |
| [0007](0007-spanish-product-copy.md) | accepted | Product copy is Spanish; development truth stays English |
| [0008](0008-byte-exact-paths-across-the-qt-seam.md) | accepted | A path crossing the Qt seam is percent-encoded; display text is separate |
| [0009](0009-editing-without-an-encoder.md) | accepted | Fluorita edits the media it indexes, and adds no encoder |
| [0010](0010-one-shot-privilege-through-polkit.md) | accepted | Hematita acts with privilege one call at a time, through polkit, and never holds it |
| [0011](0011-seal-at-landing.md) | accepted | A unit is sealed, bumped and built at landing, on the commit that will be its parent |
| [0012](0012-suite-conventions.md) | accepted | One activation interface, one appearance file, explicit send and `text/uri-list` drops across the suite |
| [0013](0013-development-speed.md) | accepted | Bound the session build cache, tier the agent preflight and lighten small units |
| [0014](0014-suite-identity.md) | accepted | Geist replaces Inter, level tokens, and a wallpaper tone that tints neutral fills only |
| [0015](0015-app-windows-on-the-shell-toolkit.md) | accepted | The shell's toolkit also carries the suite's app windows, by consumer; its destination is a project of its own |
| [0016](0016-the-shell-uses-the-suite-controls.md) | accepted | The shell uses the suite's controls from `celestina-app` through one seam, until the toolkit moves |
| [0017](0017-one-workspace-and-compile-rules.md) | accepted | One root workspace for the shell and the Rust applications, compile rules for sessions, an application template with a size cap |

An accepted decision is superseded by another ADR, never rewritten to hide its
historical verdict. Every ADR retains at least Context, Decision, Consequences,
and Revisit conditions. Link to discussions and plans instead of duplicating
their detail.

Project-local decisions stay in their owner's `docs/decisions/`; this index does
not duplicate them. Each local index links every record exactly once and keeps
its lifecycle current.
