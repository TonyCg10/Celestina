# Author validation — Berilo

This queue contains no implementation work and never blocks `ROADMAP.md`.
Every row needs the installed `berilo` (`complete-production.sh`), the suite's
`rbw` under `/usr/lib/berilo/` and `berilo-pinentry` under `/usr/bin/`, and
the real session. Nobody but the author runs Berilo against the session.

## Active queue

### VAL-BER-1-1 — First run and import

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** Zen and Floorp profiles present, Berilo never started
- **Procedure:** start Berilo; on the import card choose «Importar»; close and
  start it again.
- **Pass condition:** Zen's pinned tabs, spaces and bookmarks are in Trabajo,
  Floorp's in Personal; nothing from history, passwords or cookies; the second
  start restores the same tabs and spaces.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-2 — Work sites

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1; camera and microphone
- **Procedure:** in Trabajo, sign in and use GitHub, Figma, Linear and Canva;
  join a Meet call with camera, then share a window and stop the share from
  the address bar.
- **Pass condition:** every site renders and works as in Zen; the permission
  sheets name the right site; Meet shows the shared window to the other side
  and the share mark leaves the tab when it stops.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-3 — Personal sites

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1
- **Procedure:** in Personal, play YouTube Music in its space, sign in to the
  bank and the clinic, browse and buy nothing on Amazon.
- **Pass condition:** music plays and keeps playing with the space in the
  background; the bank and the clinic sign in; Amazon renders; Trabajo stays
  signed out of all of them.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-4 — Vault fill and lock

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1; the Bitwarden account set up in the settings page (vault section)
- **Procedure:** on a login page press the key in the address bar, unlock in
  the suite's dialog, fill an account; copy a password; lock the session with
  the shell and come back.
- **Pass condition:** only the site's accounts are listed; the fill lands in
  the form; the copy is gone from the clipboard after 30 s; after the session
  lock the key shows the vault locked.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-5 — Downloads, blocker, clipboard, sleep and compact mode

- **Status:** pending
- **Related implementation:** BER-1
- **Requires:** VAL-BER-1-1
- **Procedure:** download a PDF and an archive; open a shortened link with
  ads; paste a screenshot into a Linear issue; leave a space alone past the
  sleep time; switch to compact mode and back.
- **Pass condition:** downloads land in Descargas and the PDF opens in
  Calcita; the shield counts and the page is clean; the image pastes; the
  sleeping tabs wake on click with their scroll; compact mode hides the
  sidebar and shows it on the edge.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

### VAL-BER-1-6 — DevTools

- **Status:** deferred
- **Related implementation:** BER-1
- **Requires:** the author's decision on DevTools (CEF's off-screen DevTools
  never paints)
- **Procedure:** open DevTools on a page; inspect an element; read the
  console.
- **Pass condition:** DevTools opens beside the page and works.
- **Result:** not run
- **Evidence:** [BER-1](../docs/evidence/2026-12-20-ber-1.md)

## Closed results

None yet.
