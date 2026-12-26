# CEL-I-072 · NetworkManager's secrets asked by the shell — design

- **Date:** 2026-12-25
- **Request:** the author, 2026-12-25: when NetworkManager asks for a secret (a changed or mistyped
  Wi-Fi password, a VPN, 802.1X, a modem PIN), the suite asks, not `nm-applet`'s GTK dialog; then
  `nm-applet` leaves the session (its tray icon repeats the shell's connectivity).
- **Approved preview:** variant A with decisions 2–4 as recommended, approved by the author on
  2026-12-25: `/home/toni/CODIGO/previews/2026-12-25-nm-secretos/index.html` (self-contained; sources
  in `src/` beside it, rebuilt with `python3 src/build.py`). The `nm-applet` capture is pending from
  the author; the slot in §1 of the preview shows where it goes. It changes nothing in this design.
- **Id:** `CEL-I-072`, provisional until landing: if another unit lands the number first, the
  landing renumbers this file, the plan and the ADR.
- **Size:** large, security path (secrets; touches the prompt family of polkit, the keyring and the
  portal's Access card).
- **Sources:** NetworkManager `1.58.1` (installed): `/usr/share/dbus-1/interfaces/org.freedesktop.NetworkManager.SecretAgent.xml`,
  the live `AgentManager` introspection; `/usr/lib/NetworkManager/VPN/nm-openvpn-service.name`;
  ADR 0029 (`celestina/docs/decisions/0029-connectivity-secrets-travel-beside-the-action.md`);
  `celestina/src/connectivity/{network.rs,secret_join.rs}`; keyring plan
  `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`; portal Access design
  `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md` (CEL-I-071).

## 1. Goal

The shell is the session's NetworkManager secret agent. Every secret NM asks for with interaction
allowed is asked on the polkit card's family (dimmed outputs, centred Haze card, exclusive keyboard
with proof), in Spanish written by the shell. The secret moves from the field into the one D-Bus
reply and is wiped. Once the author validates, `nm-applet` is hidden from autostart.

Non-goals: storing secrets of the shell's own (decision 2); creating or editing profiles (stays in
`cuprita` / `nm-connection-editor`); WPS push-button guidance; a VPN plugin without external-UI
mode. Anti-goals: a card any process can raise; a secret in a log, a `Debug`, an argument, an
environment variable or a file; a card while the session is locked.

## 2. Verified facts

| # | Fact | Source |
|---|---|---|
| F1 | NM 1.58.1. `AgentManager` has `Register(s)`, `RegisterWithCapabilities(s, u)`, `Unregister()`. | `pacman -Q networkmanager`; live introspection 2026-12-25 |
| F2 | `SecretAgent`: `GetSecrets(a{sa{sv}} connection, o connection_path, s setting_name, as hints, u flags) → a{sa{sv}}`, `CancelGetSecrets(o, s)`, `SaveSecrets(a{sa{sv}}, o)`, `DeleteSecrets(a{sa{sv}}, o)`. NM calls the agent at `/org/freedesktop/NetworkManager/SecretAgent` on the system bus. | interface XML |
| F3 | `GetSecrets` flags: `ALLOW_INTERACTION` 0x1, `REQUEST_NEW` 0x2 (the stored secret is wrong), `USER_REQUESTED` 0x4, `WPS_PBC_ACTIVE` 0x8, `ONLY_SYSTEM` 0x80000000, `NO_ERRORS` 0x40000000. Capability `VPN_HINTS` 0x1. | interface XML, `NMSecretAgentGetSecretsFlags` |
| F4 | `nm-applet` 1.36.0 runs from `/etc/xdg/autostart/nm-applet.desktop` (`app-nm\x2dapplet@autostart.service`) and is the only agent registered. | `systemctl --user status`, 2026-12-25 |
| F5 | The shell registers no agent (ADR 0029 decision 1). A saved passphrase row whose secret fails reads `WrongSecret`; the sheet then joins with the new password as a new profile and removes the old one (`rejoin`, decision 8), losing the old profile's edited settings. | `network.rs` lines 15, 264–279, 378 |
| F6 | The author's machine: one Wi-Fi profile, `wpa-psk`, `psk-flags 0` (system-owned); no VPN profile; no modem and no ModemManager; the OpenVPN plugin is installed with `supports-external-ui-mode=true`, `supports-hints=true`, `auth-dialog=/usr/lib/nm-openvpn-auth-dialog`. | `nmcli`, `mmcli -L`, the `.name` file |
| F7 | For a system-owned secret, NM keeps a secret returned by an agent that has the `settings.modify` permission in the same profile: the profile is updated, not replaced. | NM agent manager behaviour; to be confirmed by the chunk-2 test against the fake and by VAL row 2 |

## 3. Approaches

Preview §2. **A, the system card (chosen):** polkit's family, the shape that already means "the
system asks". B, the Network page opening itself as Bluetooth pairing does: fits Wi-Fi only; a VPN,
802.1X or a PIN is no row of that list, and another open sheet cancels the request. C, a compact
sheet under the Island: looks like a notification with a field, which an app can imitate.

## 4. Design

### 4.1 Registration and who may call

- The worker owns no well-known name. On the system bus it serves the object path
  `/org/freedesktop/NetworkManager/SecretAgent` and calls
  `RegisterWithCapabilities("org.celestina.shell.secrets", 0x1)` (`VPN_HINTS`).
- A call is obeyed only when its sender is the current unique owner of
  `org.freedesktop.NetworkManager` (tracked with `NameOwnerChanged`, as the portal design tracks
  xdp). Any other sender gets `org.freedesktop.NetworkManager.SecretAgent.PermissionDenied` and no
  card. A new owner (NM restarted) ends every request of the old owner without a reply (the old
  connection is gone) and registers again. A refused registration is tried again after 2 s, then
  twice as long each time up to 60 s, never under a held call; a new owner is asked at once.
- Errors use NM's names: `UserCanceled`, `NoSecrets`, `PermissionDenied`, `InvalidConnection`,
  `AgentCanceled`, all under `org.freedesktop.NetworkManager.SecretAgent.`.

### 4.2 Request model (pure, `celestina_shell::nm_secrets`)

- From `connection` the model reads only: `connection.id`, `connection.type`, `connection.uuid`;
  for Wi-Fi `802-11-wireless.ssid` (shown only if `connection.id` is empty) and
  `802-11-wireless-security.{key-mgmt,wep-tx-keyidx,auth-alg}`; for 802.1X `802-1x.{eap,identity,
  phase2-auth}`; for VPN `vpn.service-type` and `vpn.data["username"]`; for GSM nothing beyond the id.
  Every other key is ignored and never kept. Secret values arriving in `connection` are dropped
  unread.
- Bounds: `connection` ≤ 64 settings, ≤ 256 keys each, string values ≤ 4 KiB, `hints` ≤ 32 of ≤ 1 KiB;
  over any bound → `InvalidConnection`, no card.
- `Kind` from `setting_name`:

  | setting_name | Kind | Fields (secret keys in the reply) |
  |---|---|---|
  | `802-11-wireless-security`, key-mgmt `wpa-psk`/`sae` | `WifiPersonal` | `psk` (8–63 bytes, or 64 hex) |
  | same, key-mgmt `none` (WEP) | `WifiWep` | `wep-key{wep-tx-keyidx}` |
  | `802-1x`, eap `peap`/`ttls`/`pwd`/`fast`/`leap` | `Enterprise` | `password` |
  | `802-1x`, eap `tls` | `EnterpriseTls` | `private-key-password` |
  | `vpn` | `Vpn` | the external UI's secret fields (§4.5) |
  | `gsm`, hints contain `pin` or empty | `SimPin` | `pin` (4–8 ASCII digits) |
  | `pppoe`, `gsm` password, `cdma`, `bluetooth`, other | `Other` | `password` |

  `WifiPersonal` with key-mgmt `owe`, `wpa-eap`, or an unknown key-mgmt under the Wi-Fi setting
  falls to `Other` only when NM's hints name `psk` or `password`; else `NoSecrets`.
- Without `ALLOW_INTERACTION` → `NoSecrets` at once (the shell stores nothing). `REQUEST_NEW` sets
  the card's first error (§4.4). `WPS_PBC_ACTIVE`, `USER_REQUESTED`, `ONLY_SYSTEM` change nothing
  shown. `NO_ERRORS` suppresses the notices of §4.7, not the card.
- Shown text (`connection.id`, SSID, identity, username, the VPN quote) goes through
  `display_text::sanitise_display` with polkit's limits (64 graphemes / 256 bytes for names, 512 /
  2 KiB for the quote), wrapped, never cut. An SSID that is not UTF-8 shows as `"Red sin nombre"`
  (`NET_UNNAMED`).
- Facts per kind (label caption 11 `TextLo`, value 12 `TextHi`):
  - Wi-Fi: `"Red"` → name; `"Seguridad"` → `"WPA2 Personal"` (`wpa-psk`), `"WPA3 Personal"` (`sae`),
    `"WEP"`.
  - Enterprise: `"Red"`, `"Seguridad"` → `"WPA2 Empresa (PEAP)"` (eap upper-cased: PEAP, TTLS, TLS,
    PWD, FAST, LEAP), `"Identidad"` → `802-1x.identity` (absent if empty).
  - VPN: `"VPN"` → name; `"Tipo"` → fixed map by `vpn.service-type` suffix (`openvpn` → `"OpenVPN"`,
    `openconnect` → `"OpenConnect"`, `vpnc` → `"Cisco (vpnc)"`, `l2tp` → `"L2TP"`, `pptp` → `"PPTP"`,
    `strongswan` → `"IPsec (strongSwan)"`), else the service type in Geist Mono; `"Usuario"` →
    `vpn.data["username"]` (absent if empty).
  - SIM: `"Módem"` is not in the connection; the card shows `"Conexión"` → name only.
  - Other: `"Conexión"` → name, `"Tipo"` → `connection.type` in Geist Mono.
- Identity and username are facts, never fields: NM keeps only secret keys from an agent's reply.
  Changing them stays in `cuprita` (`"Ajustes avanzados…"`).

### 4.3 The card (preview A)

- Surfaces as the keyring card: namespace `celestina-nm-secret`, layer Overlay, one `Fill` surface
  per output with `Role::Scrim`, the card on the focused output, `Exclusive` keyboard there, the
  others take none. Always modal.
- Card: `polkit::view::CARD_W` 440, Haze `radius_lg` 20, padding `spacing.lg` 16, gap `spacing.md`
  12. Header centred: glyph 28 tinted `Accent` (`wifi` Wi-Fi, `key` Enterprise, `lock` VPN, `hash`
  SIM, `shield` Other), title `type_scale.title` semibold.
- Facts as §4.2. VPN quote (a hint `x-vpn-message:<text>`): label `"Lo que dice el servidor"` + the
  quote (12, `TextLo`, 2 px left rule `HairlineControlStrong`, 10 px inset), as the portal card.
- Fields: `controls::secret_text_field_of_enabled`, one per secret field, label caption 11 above
  (`"Contraseña"`, `"Clave WEP"`, `"Contraseña de la clave privada"`, `"PIN"` with placeholder
  `"PIN de la SIM"`, VPN labels from the external UI after sanitising, 64 graphemes). Error line
  under the first field (`Danger`). One `celestina_ui::Secret` per field, as polkit's.
- SIM field accepts ASCII digits only (other keys dropped), at most 8.
- Buttons right-aligned, gap `spacing.sm`: `"Cancelar"` (`ButtonKind::Cancel`), main
  (`ButtonKind::Main`) `"Conectar"`, for SIM `"Desbloquear"`. Main disabled until every field has
  content (and the PSK is ≥ 8 bytes is not checked on the card: NM judges).
- Phases: Preparing (`"Preparando…"`, fields and buttons disabled, until the keyboard proof);
  Asking; Waiting (`"Conectando…"` / `"Desbloqueando…"` with `loader-circle` spinning, fields
  disabled and empty, `"Cancelar"` live, main disabled).
- Keyboard: initial focus on the first empty field; Tab cycles fields → `"Cancelar"` → main;
  Enter in a field submits when the main button is enabled; Enter on a button activates it; Esc
  cancels; a click outside does nothing. Keys pressed before the card appeared are dropped. No
  focus guard on the main button is needed beyond polkit's: a secret card grants nothing by itself.

### 4.4 The secret's path and the waiting card

- Submit moves each `Secret` out of its field into a `SecretReply` (no `Clone`, `Debug`,
  `Display`, `Serialize`; its module makes no `tracing` call; a source guard reads it as
  `connectivity_secret_guard.rs` reads `secret_join.rs`). The worker writes each secret with
  `Secret::write_line_to` into a `Zeroizing<Vec<u8>>`, cuts the newline, builds the reply's
  `a{sa{sv}}` and sends it; every buffer drops at the end of the call. The `zbus` copy stays outside
  the shell's control (ADR 0029 Consequences).
- Reply shape: `{setting_name: {key: <s>}}`; VPN: `{"vpn": {"secrets": <a{ss}>}}` with the external
  UI's keys.
- After the reply the card stays in Waiting for up to 30 s, keyed by `(connection_path,
  setting_name)`:
  - a new `GetSecrets` for the same key with `REQUEST_NEW` reuses the card: Asking, fields empty,
    error `"Contraseña incorrecta. Escríbela de nuevo."` (`STEP_WRONG_SECRET`; SIM `"PIN incorrecto.
    Escríbelo de nuevo."`);
  - the network worker reports that profile activated, or any other failure, or 30 s pass → the card
    closes (other failures show on the Network sheet as today).
- `REQUEST_NEW` on a card that was not waiting: error `"La contraseña guardada no funcionó.
  Escríbela de nuevo."` (SIM: `"El PIN guardado no funcionó. Escríbelo de nuevo."`).

### 4.5 VPN external UI

- The auth-dialog path comes only from a `.name` file in `/usr/lib/NetworkManager/VPN/` whose
  `[VPN Connection] service` equals `vpn.service-type` and whose `[GNOME] supports-external-ui-mode`
  is `true`; the file, the binary and every ancestor directory are root-owned and not group- or
  world-writable (the portal design's trust rule). Otherwise → `NoSecrets` and the notice of §4.7.
- The worker runs `<auth-dialog> -u <uuid> -n <name> -s <service> --external-ui-mode -i` (`-r` with
  `REQUEST_NEW`, one `-t <hint>` per hint), with an empty environment except `LANG`, `LC_ALL`,
  `PATH=/usr/bin`, stdin piped: `DATA_KEY=<k>\nDATA_VAL=<v>\n\n` per `vpn.data` entry, then
  `DONE\n\n`. No secret is written to it. Stdout is read up to 64 KiB within 5 s; the process is
  killed after that. The output is a key file: group `[VPN Plugin UI]` (`Description`, `Title`
  ignored: the shell writes its own) and one group per secret key with `Label`, `IsSecret`,
  `ShouldAsk`, `Value`. Fields shown: `IsSecret=true` and `ShouldAsk=true`, at most 4. None → the
  request is answered with the non-asked values (`Value`) and no card.
- The external-UI protocol is fixed from GNOME Shell's `networkAgent.js` (`VPNRequestHandler`) and
  libnma's `nm-vpn-plugin-utils`; chunk 2 confirms it against the installed
  `/usr/lib/nm-openvpn-auth-dialog` with a profile-less run (`-u` of a made-up UUID) before relying
  on it, and records the observed output in its test fixture.

### 4.6 Save, delete, cancel

- `SaveSecrets` and `DeleteSecrets`: normal empty reply; nothing stored or deleted (decision 2:
  secrets with `flags=1` are asked every time).
- `CancelGetSecrets(path, setting)`: the matching card closes without a notice and its pending call
  gets `AgentCanceled`; a queued request is dropped the same way. Unknown key: normal reply.

### 4.7 Queue, lock and notices

- polkit's `Queue`: one card, up to 4 waiting, 6 per minute, a 60 s pause after 3 cards closed
  unanswered (Esc counts, `CancelGetSecrets` does not). Over the queue → `NoSecrets`.
- `App::prompt_claims_keyboard` covers polkit, keyring, access and this card; while another prompt
  claims, the request waits in the queue.
- Lock: a card up when the session locks closes, its fields are wiped, NM gets `UserCanceled`. A
  request while locked → `NoSecrets`, no card. After unlock, one notice per connection.
- A card that cannot be shown (no keyboard within 500 ms, no output) → `UserCanceled` and a notice.
- A card older than NM's own wait answers `UserCanceled` and closes 10 s before NM gives up; chunk 2
  reads the timeout from NM 1.58.1's source (`nm-agent-manager.c` / `nm-secret-agent.c`) and pins it
  as a constant with the source line in a comment.
- Notices (raised under `"Celestina"`, no action):

  | When | Summary | Body |
  |---|---|---|
  | locked at the card / while locked | `"«{name}» no se conectó"` | `"Se canceló la contraseña al bloquear la sesión. Conéctate de nuevo desde Red."` |
  | not shown | `"No se pudo mostrar una petición de contraseña"` | `"«{name}» no se conectó."` |
  | pause | `"Peticiones de contraseña en pausa"` | `"Se cerraron varias sin responder. Vuelven a mostrarse dentro de un minuto."` |
  | VPN without external UI | `"«{name}» necesita otro programa"` | `"Este tipo de VPN no se puede preguntar desde Celestina. Conéctala con nmcli --ask."` |

### 4.8 Network sheet (decision 3) and ADR

- While the agent is registered, a saved passphrase row whose join failed with `WrongSecret` no
  longer offers the sheet's password step: the row joins plainly and NM asks the agent, which
  updates the same profile (F7). The shell stops calling `rejoin`; it stays in `cuprita-core` for
  Cuprita and as the shell's path when the duty is off or registration failed.
- An unsaved network's first password stays the sheet's step (ADR 0029 decisions 3–4); if it is
  wrong, NM asks the agent and the card appears over the sheet.
- New ADR `celestina/docs/decisions/0033-networkmanager-secrets-are-asked-by-the-shells-agent.md`
  (number provisional: CEL-I-071 takes 0032), amending ADR 0029 decisions 1 and 8 and its first Alternative.

### 4.9 Duty, install and rollback

- Duty `nm_secrets` in `shell.json` `duties`, off when absent, as `keyring`. Off: no registration,
  the sheet behaves as today.
- After VAL, the author hides `nm-applet` with `~/.config/autostart/nm-applet.desktop`
  (`[Desktop Entry]` + `Hidden=true`). Rollback: delete that file and turn the duty off. The unit
  installs nothing outside the shell's binary.

## 5. Left to the builder

- Exact wording of field-accessible states: reuse polkit's (`"vacío"`, `"con contenido"`).
- Whether the waiting card's 30 s comes from the network worker's lane or a timer of its own, as
  long as §4.4's three endings hold.
- Which VPN `-t` hints NM 1.58.1 sends for OpenVPN challenge-response, from the chunk-2 check.
