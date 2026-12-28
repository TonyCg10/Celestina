# Magnetita fast copy — design

Date: 2026-12-28. Approved by the author in conversation: continuous stream only (the Wi-Fi Direct lane was dropped after its gate).

## Intent

Large files copied through the phone mount (Siderita) or sent with share are slow. Make them fast over the suite's own pairing. No LocalSend, no Quick Share.

## Measured (PC on Wi-Fi 5 GHz 80 MHz, S25 Ultra, same access point)

| Path | MB/s |
|---|---|
| Raw TCP through the router, one flow (adb) | 5 – 8.8 |
| Raw TCP, four flows | 12.5 – 13.4 |
| Magnetita mount read | 2.5 – 5.8 |
| Raw TCP over Wi-Fi Direct, one flow | 11.5 – 26.8 |
| Phone disk read (likely cached) | 1600 |

- PC Wi-Fi power save: no effect.
- `magnetitad` CPU: 0.1 s per 40 MiB. Phone app CPU: 3.1 s per 40 MiB (about 13 MB/s per core ceiling).
- First 5 MiB right after the direct link came up took 12 s; cause not known.

## Goals

- Read and write of a large file on the mount use one raw stream, not one request per MiB.
- Phone app CPU at most 40 ms per MiB.
- Pass mark through the router, 200 MiB read and write: 5 MB/s or more.

## Non-goals

Wi-Fi Direct; several connections for one file; congestion control or MTU changes; SAF tree sharing mode (stays on ranged reads); Quick Share, LocalSend; share (it already sends one stream).

## Approaches

| | Change | Expected | Picked |
|---|---|---|---|
| A. Read-ahead of ranges | PC only | to 5–6 MB/s | no |
| B. One stream per file | protocol, PC, phone | to one flow's ceiling | yes |
| C. B + several connections | link | to 12–13 MB/s | no |
| D. B + Wi-Fi Direct lane | B plus link bring-up | 12–20 MB/s | no (gate failed) |

## Wire

- `storage` version 2 adds: 13 `open_read {0 request, 1 path, 2 offset, 3 transfer}`, 14 `open_write {0 request, 1 path, 2 offset, 3 transfer}`. Errors and the write's completion answer with 9 `done`.
- Read: the phone opens a bulk stream `transfer` and writes the file from `offset` to its end. The desktop stops the stream to cancel.
- Write: the desktop opens the stream and finishes it; the phone writes from `offset`, syncs, sends `done`.
- Storage transfer ids start at `0x8000_0000` (share counts from 1; the mirror uses `0xFFFF_000x`).

## Wi-Fi Direct gate, failed (2026-12-28)

- The phone app creates a group with no screen or dialog; the PC joins it by name and passphrase with no dialog, as root.
- The link never held: NetworkManager drops a P2P group it did not request (69 ms) and, when it did request it, fails after 6 s with the peer missing. No data moved.
- With one accept tap on the phone, NetworkManager's own negotiation held and measured 11.5 – 26.8 MB/s. The author did not pick it.
