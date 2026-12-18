# Magnetita in Rust validated by the author

- **Date:** 2026-12-17
- **Scope:** `VAL-MAG-RUST-1` to `VAL-MAG-RUST-18` in [`VALIDATION.md`](../../VALIDATION.md); `VAL-AND-3` in [`magnetita-android/VALIDATION.md`](../../../magnetita-android/VALIDATION.md)
- **Artifact:** `main` at 37a0c318 (MAG-RUST-1 to MAG-RUST-6, AND-6-E): the installed `magnetita` and `magnetitad`, and the release APK built on 2026-12-17 at 21:03
- **Environment:** the author's session on CachyOS with niri, and a Galaxy S25 Ultra on the same Wi-Fi

## Procedure

The author used the deployed window, daemon and APK on the phone and reported the result: `"Todo funciona"`.

## Result

Every row in scope passed. The session also saw these in the daemon's journal on 2026-12-17:

- QR pairing from the app: `[mirror] paired by QR` at 20:12:58.
- The adb mirror after MAG-RUST-5: access units reach the window's FIFO (`link: 180 units in`) at 21:11.
- The screen-off option: confirmed by the author after MAG-RUST-6 landed.

## Limits

- Everything apart from the three journal lines above rests on the author's report.
- No session ran these rows on the phone.
- The rows' own step lists were not walked one by one and recorded.
