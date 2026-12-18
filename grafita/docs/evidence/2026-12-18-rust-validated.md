# Grafita in Rust validated by the author

- **Date:** 2026-12-18
- **Scope:** `VAL-GRA-RUST-1` to `VAL-GRA-RUST-5` in [`VALIDATION.md`](../../VALIDATION.md)
- **Artifact:** `grafita-rust` built from `main` at `4ed69682` (GRA-RUST-1, GRA-RUST-3, GRA-RUST-4), installed beside the Qt `grafita`
- **Environment:** the author's session on CachyOS with niri

## Procedure

The author used `grafita-rust` on the real session and said: `"ya lo apruebo haz el resto para cerrar"`.

## Result

Every row in scope passed.

## Limits

- It rests on the author's report; no session ran these rows.
- The rows' own step lists were not walked one by one and recorded.
- The Qt rows (`VAL-GRA-OPEN`, `-DROP`, `-FEEDBACK`, `VAL-G7`, `VAL-G8`, `VAL-GRA-SYNTAX`, `VAL-G9`, `VAL-GRA-SAVEAS`) are marked obsolete by `GRA-RUST-2`, which removes the Qt window; they were not run.
