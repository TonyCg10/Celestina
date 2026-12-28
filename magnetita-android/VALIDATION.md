# Magnetita Android author validation

This manual lane requires the real phone. It does not contain implementation
and does not block [ROADMAP.md](ROADMAP.md). The first pairing on the S25U
is `VAL-MAG-11` in Magnetita's [VALIDATION.md](../magnetita/VALIDATION.md);
entries specific to the application are added here as its screens land.

## VAL-AND-1 — Pairing consent and the desktop's input gates on the phone

- **Status:** pending
- **Related implementation:** `AND-6-D`
- **Requires:** the release build with `AND-6-D` on the S25U, the deployed
  daemon, the desktop's pairing QR, "Control de pantalla" allowed, a folder
  shared in the "Archivos" row and the phone's mount on the desktop
- **Procedure:** open a `magnetita://pair` link naming the desktop from
  another app (for example `adb shell am start -d '<link>'` or a note);
  press Home while the consent shows and reopen the app; open it again and
  leave the consent unanswered for two minutes; open it again and, while it
  shows, open a second link naming another id; dismiss the message; open
  the first link again and confirm; scan the desktop's QR and cancel, then scan and confirm; open a
  link naming `8.8.8.8:1760` and one naming the phone's own Wi-Fi address;
  with no mirror running, press keys and Back/Home/Recents on the
  desktop's mirror controls; run `rmdir` on a non-empty folder of the
  mount, then on an empty one
- **Pass condition:** the link opens the consent screen with the desktop's
  id, fingerprint and address and pairs only on "Emparejar"; Home drops the
  offer; after two minutes the consent turns into the expiry message; the
  second link turns the consent into the message that both links were
  discarded, which stays until dismissed; the scan shows the same screen; the public and own addresses show
  their refusals; keys and global actions do nothing without a stream; the
  non-empty folder and its files remain on the phone (the desktop reports
  an error, `ENOTEMPTY` once `MAG-D1-D` lands) and the empty one is removed
- **Result:** not run
- **Evidence:** pending; the automated half is
  [the pairing consent record](docs/evidence/2026-09-26-pairing-consent.md)

## VAL-AND-2 — Negotiated capabilities and the core's rules on the phone

- **Status:** pending
- **Related implementation:** `AUD-1-E` (suite plan)
- **Requires:** the release APK and the deployed `magnetitad` of the same
  `AUD-1-E` landing on the S25U and the desktop; a phone with the SMS
  grant and a few conversations; a file of a few hundred MB on the phone
- **Procedure:** pair or reconnect and read the daemon's journal line
  `negotiated capabilities`; ring the phone, send the clipboard both ways,
  send a notification action, open the Messages page on the desktop and
  leave it open for a minute while a song plays, then receive an SMS;
  share the large file from the phone to the desktop and, while it
  uploads, ring the phone and browse the phone's mount; copy a text of
  more than 256 KB on the phone and send it with the tile; send the phone
  a file larger than the free storage
- **Pass condition:** the journal lists all thirteen capabilities; every
  daily action works as before; the Messages page fills once when opened,
  shows the new SMS without a refresh and keeps its scroll, and the phone
  does not rescan its SMS while the page stays open; the ring and the
  mount answer during the upload; the long text shows the refusal message
  and nothing reaches the desktop; the oversized file is declined and the
  desktop reports it
- **Result:** not run
- **Evidence:** pending; the automated half is
  [the negotiated capabilities record](../docs/evidence/2026-09-26-negotiated-capabilities.md)

## VAL-AND-3 — The shrunk release APK on the phone

- **Status:** passed
- **Related implementation:** `AND-6-E`
- **Requires:** the release APK of the `AND-6-E` landing installed on the
  S25U and the deployed `magnetitad`
- **Procedure:** open the app; pair by scanning Magnetita's pairing QR; start
  the mirror from the desktop and stop it; open the Messages page and receive
  an SMS; open the calls section and receive a call; send the clipboard both
  ways and browse the phone's mount
- **Pass condition:** every action works as before the landing and the app
  never closes on a call into the Rust core
- **Result:** the author reported it working on the S25U on 2026-12-17
- **Evidence:** [the author's validation record](../magnetita/docs/evidence/2026-12-17-rust-validated.md)
  [the release shrinking record](docs/evidence/2026-12-17-release-shrinking.md)

## VAL-AND-4 — The playing one of two phone players

- **Status:** pending
- **Related implementation:** `AND-6-F`
- **Requires:** the release APK of the `AND-6-F` landing on the S25U, the
  deployed `magnetitad` and two media apps on the phone
- **Procedure:** play in the first app and pause it; play in the second and
  look at the desktop's now-playing card; pause and resume from the card;
  pause the second on the phone; play the first again
- **Pass condition:** the card shows the second while it plays and its
  buttons drive it; pausing it leaves it on the card; playing the first
  moves the card to the first
- **Result:** not run
- **Evidence:** pending; the automated half is
  [the player choice record](docs/evidence/2026-12-27-and-6-f.md)

## VAL-AND-5 — The redesigned application on the phone

- **Status:** pending
- **Related implementation:** `AND-6-B`
- **Requires:** the release APK of the `AND-6-B` landing installed on the
  S25U, the deployed `magnetitad`, a script registered on the desktop and
  something playing there
- **Procedure:** open each of the four tabs; scroll Principal to collapse the
  header; send one file and the clipboard; pause the desktop's player and
  skip; move the pointer, scroll, hold the left click while moving, type with
  the keyboard up; run a script; grant and revoke one permission; switch the
  shared files between the whole phone and one folder; open the technical
  data, forget the desktop and pair again by QR; turn the desktop's daemon
  off and look at Principal and Scripts; repeat the home and Ajustes at the
  largest font size
- **Pass condition:** every screen matches the approved preview; each action
  reaches the desktop; with no link the tiles and run buttons are disabled
  and nothing reads "Conectado"; long names wrap or end in an ellipsis and
  no control shrinks; the pill covers no content
- **Result:** not run
- **Evidence:** pending; the automated half is
  [the redesign record](docs/evidence/2026-12-28-and-6-b.md)

## VAL-AND-6 — MilaHub's look on the phone

- **Status:** pending
- **Related implementation:** `AND-6-C`
- **Requires:** the release APK of the `AND-6-C` landing installed on the
  S25U, the deployed `magnetita-daemon`, a script registered on the desktop and
  something playing there
- **Procedure:** open each of the four tabs; scroll each to collapse the
  header and scroll back; in Ajustes tap the round button under the title;
  send one file and the clipboard and read the notice; open the files sheet
  in Ajustes and watch the page behind it; pause the desktop's player with a
  long song name; run a script; repeat Principal and Ajustes at the largest
  font size; turn the desktop off and look at Principal and Scripts
- **Pass condition:** every tab matches the approved preview with Magnetita's
  blue; the tab bar is frosted glass with the page passing under it; the
  notice is glass and a second one replaces the first; a sheet blurs and
  shrinks the page and the tab bar and the page is sharp again once it
  closes; long names end in an ellipsis and push no button; at the largest
  font the figure and tab labels read and the pills grow; the last card
  clears the tab bar; with no link the pills and scripts are disabled
- **Result:** not run
- **Evidence:** pending; the automated half is
  [the look record](docs/evidence/2026-12-28-and-6-c.md)
