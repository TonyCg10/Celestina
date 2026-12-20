# Rust engineering standard

## Required expertise

Agents work as experts in Rust. A valid change accounts for ownership,
lifetimes, pinning, thread affinity, FFI, build integration, error paths, and
every consumer. Inspect primary documentation when an API or version is
uncertain.

## Rust

- Modules own one named, testable responsibility.
- Expose narrow typed values. Do not leak generic maps or internal IDs when a
  stable type exists.
- `unsafe` requires prior approval, isolation, a documented invariant, and a
  safe boundary.
- Production paths do not use `unwrap`, `expect`, or `panic!` except for a
  locally demonstrated invariant. Never add `#[allow]` to hide debt.
- Errors preserve context and source. Background work is bounded, cancellable,
  and joined deterministically.
- Every domain behavior arrives with tests.

## Signals, threads and D-Bus

- A model mutation keeps its views consistent: update the data, then notify.
- Signals describe confirmed state transitions. Requested state is not exposed
  as confirmed before its producer acknowledges it.
- Cross-thread delivery uses channels or an explicit safe seam.
- Async results carry generation/revision/identity and stale results are
  discarded.
- Bursty sources are bounded or coalesced and shutdown prevents late callbacks.
- Blocking D-Bus, filesystem, process, and network work never runs on the UI
  thread.
- D-Bus failures degrade best-effort functionality instead of freezing or
  crashing the application.

## Accessibility and motion

- Colours, typography, radii, control anatomy, opacity and motion come from
  the `celestina-style` tokens; do not hard-code them.
- Every action works by keyboard and assistive technology, not only pointer.
- Custom controls expose role, name, state, and action.
- Visible focus follows the keyboard; dialogs contain focus, disable lower
  actions, and restore focus on close.
- Lists, tabs, selection, progress, errors, and toggles expose semantic state.
- New or changed motion honors reduced motion; spatial or scale motion becomes
  instant or disabled.
- Contrast reaches 4.5:1 for normal text and 3:1 for large text in every state.

## Dependencies

Every dependency has a local justification. Heavy runtimes, frameworks, or
duplicate async executors require author approval and measured need.
