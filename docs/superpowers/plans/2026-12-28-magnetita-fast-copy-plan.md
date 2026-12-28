# Magnetita Fast Copy Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax.

**Goal:** large files move fast on the phone mount.

**Architecture:** storage gains stream opens so a file travels on one bulk stream of the existing connection.

**Tech Stack:** Rust (`magnetita-proto`, `magnetita-link`, `magnetita-mobile`, `magnetitad`, `fuser` 0.18, `quinn`), Kotlin (`magnetita-android`).

**Spec:** `docs/superpowers/specs/2026-12-28-magnetita-fast-copy-design.md`

## Delivery

One: `MAG-FAST-1` (suite unit, one landing, kind `maintenance`). Worktree `CELESTINA.worktrees/suite-MAG-FAST-1`, branch `unit/suite/MAG-FAST-1`. Ledger row in `docs/plans/active/2026-11-25-cel-tracks-docs.md`, as `MAG-RUST-*`.

| Chunk | Content | Model | Effort | Why |
|---|---|---|---|---|
| T1 | Wire messages | Sonnet 5.5 | medium | mechanical |
| T2 | Phone streams | Sonnet 5.5 | medium | bounded |
| T3 | Mount uses streams | session itself (Opus 5.5) | medium | blocking FUSE thread, cancel, write-behind |
| T.R | Final review | Sonnet 5.5 | high | differs from the implementer of T3 |

Heuristic estimate.

## Global Constraints

- All Rust plus the existing Kotlin app; no new system dependency.
- Wire changes are additive; an old phone or daemon keeps working through ranged reads.
- `magnetita-proto` bounds every field; network input is hostile.
- A session's loop never waits on the phone or on a desktop adapter.
- No `unsafe`; `unwrap`, `expect`, `panic` only in tests.
- No smoke, no nest. Cargo jobs 3.
- Crate cap: `python3 scripts/check-crate-size.py` passes after each chunk; a new module is a new file (`storage.rs` is 1317 lines).
- Chunk checks: `cargo check -p <crate>` and `cargo test -p <crate> <filter>`; Android chunks `./gradlew testDebugUnitTest lintRelease`.
- Delivery checks, once: `cargo fmt`, `python3 scripts/session-checks.py magnetita`, `cargo test` and `cargo clippy --all-targets -- -D warnings` for the four touched `celestina-rs` crates.
- Commits: `suite-maintenance: <imperative>`.

## Review Focus

- Phone screen off or app in background mid-copy: the copy ends whole or fails with an error, never a short file reported as complete (T3).
- File changed or truncated on the phone during a read stream: error, not end of file (T3).
- Cancel in Siderita: the phone stops reading within 2 s (T2, T3).
- Phone storage full during a write: `close` returns an error (T2, T3).

---

### Task 1: Wire

**Files:** `celestina-rs/crates/magnetita-proto/src/{storage,hello,lib}.rs`, `magnetita/docs/protocol.md`.

**Produces:**
- `storage::OpenRead { request: u32, path: String, offset: u64, transfer: u32 }` KIND 13; `storage::OpenWrite` same fields, KIND 14; `storage::STREAM_TRANSFER_BASE: u32 = 0x8000_0000`; storage offered at version 2.

- [ ] Tests: `open_read_round_trips`, `open_read_rejects_a_climbing_path`, `open_read_rejects_a_transfer_below_the_base`, `a_peer_at_storage_1_negotiates_1`.
- [ ] Fail, implement, pass (`cargo test -p magnetita-proto`), commit.

### Task 2: Phone streams

**Files:** create `magnetita-mobile/src/stream.rs`; modify `mobile.rs`, `signal.rs`, `phone.rs`, `bin` peer, `LinkService.kt`, `storage/PhoneStorage.kt`.

**Consumes:** T1. **Produces:** `PhoneSession::serve_open_read(root: &Path, m: OpenRead)` and `serve_open_write(root: &Path, m: OpenWrite)`, both spawn and return at once; UniFFI `serve_stream(root: String, request: StorageRequest)`.

- Rust opens the file itself (whole-phone mode). Kotlin in tree mode answers `done` with error `unsupported`.
- Read buffer 256 KiB; a stopped stream ends the task. Write: `sync_all` before `done`; an I/O error sends `done(false, reason)`.
- At most 4 stream tasks per session.

- [ ] Tests (loopback with `magnetita-peer`): `a_read_stream_carries_the_file_from_the_offset`, `a_stopped_read_stream_ends_the_task` (within 2 s), `a_write_stream_is_synced_then_done`, `a_write_that_fails_answers_done_with_the_reason`.
- [ ] Implement, pass, `./gradlew testDebugUnitTest lintRelease`, commit.

### Task 3: Mount uses streams

**Files:** create `magnetitad/src/link_wire/storage_stream.rs`; modify `storage.rs`.

**Produces:** `ReadStream::{open(client, path, offset), next(len) -> Result<Vec<u8>, String>}`, `WriteStream::{open(client, path, offset), push(&[u8]), finish()}`; `StorageClient::supports_streams() -> bool`.

- A read handle opens a stream after two sequential reads; any non-contiguous offset drops it and uses ranged reads.
- A stream that ends before the size from `stat` answers `EIO`, never a short reply.
- Writes: sequential from the handle's offset go to the stream and answer at once; `flush`, `fsync`, `release` finish it and report `done` (`EIO` on failure). A non-sequential write finishes the stream and uses ranged writes. A later write after `flush` opens a new stream.
- Every wait is bounded by `REQUEST_TIMEOUT` without progress.

- [ ] Tests: `sequential_reads_come_from_one_stream`, `a_seek_drops_the_stream`, `a_stream_cut_early_is_an_error_not_the_end`, `a_failed_write_surfaces_at_flush`, `a_peer_at_storage_1_uses_ranges`.
- [ ] Implement, pass (`cargo test -p magnetitad storage`), commit.
- [ ] Measure on the real phone after a local daemon run only if the author asks; otherwise at validation.

### Delivery close

- [ ] `/simplify`, delivery checks, evidence `docs/evidence/<date>-mag-fast-1.md`, ledger row.
- [ ] Final review (`/code-review`, high); at most 2 rounds.
- [ ] `VALIDATION.md` rows for the author: 200 MiB read and write with the pass mark of the spec; screen off; cancel.
- [ ] Release APK built; the author installs it. Landing command to the author (`land-unit.py unit/suite/MAG-FAST-1 --kind maintenance --summary "Speed up large copies with the phone"`).
