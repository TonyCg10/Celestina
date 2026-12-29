# PERF-1 — idle cost of the suite (plan)

Request (author, 2026-12-28): fix everything the consumption audit found. Audit: `/home/toni/CODIGO/docs/estudios/2026-12-28-auditoria-consumo-suite.md`. Hematita's preview, variant B (30 frames a second), approved by the author on 2026-12-28: `/home/toni/CODIGO/docs/planes/2026-12-28-hematita-ritmo-artefactos/ritmo-grafica.html`.

One delivery, one landing, unit PERF-1, ledger `docs/plans/active/2026-11-25-cel-tracks-docs.md`. Calisto's part of the audit is in its own repository.

## Chunks

| Chunk | What | Model |
|---|---|---|
| 1.1 | Fluorita: a process opened with `--edit` ends when its last trim or editor closes | Opus 5.6 (session) |
| 1.2 | Pirita: the pad reader sleeps while neither the window nor the console would answer it | Opus 5.6 (session) |
| 1.3 | `celestina_settings::QuietWatch`: a file watch with no idle wakeups, for the applications' settings and four shell workers | Opus 5.6 (session) |
| 1.4 | Shell workers sleep until a command or a deadline: an eventfd for the idle, night light and clipboard workers, a bell for audio, 500 ms slices where only the shutdown flag is at stake | Sonnet 5.6 (subagent) |
| 1.5 | `Glide::paced`: a slow endless glide draws every 25 ms, not every refresh; Hematita's curves use it | Opus 5.6 (session) |
| R | Final review, `/code-review` | Sonnet 5.6 |

## Decisions

- Not touched: polkit, keyring, access, NetworkManager agent and lock workers (sensitive); the folder watches of Siderita and Fluorita, which need rename events.
- Malaquita's 60 MB after reading the pacman databases stay: giving them back needs `unsafe` `malloc_trim`, which the author has not approved.
- No smoke, no nest beyond the measuring one.
