# Berilo: the vault menu (BER-19) — design

Date 2026-12-28. Preview: <https://claude.ai/artifact/VxZHjFjxSJoW6SPudq4VHj>, approved by the author
2026-12-28. Extends the [threat model](2026-12-20-berilo-threat-model.md) §7, which now carries the
amendments below; where the build differs from this file, "As built" says so.

## Intent

Manage the Bitwarden vault from Berilo's top bar, as close to the Bitwarden extension as the suite's
`rbw` allows, without opening the web vault.

Non-goals: Send, passkey management, attachments, organisation and folder administration, permanent
delete, import/export, editing SSH keys.

## Approaches

| | Trade-off | Verdict |
|---|---|---|
| Patch the suite's `rbw` | Largest patch to audit and carry; crypto and tokens stay in `rbw` | **Chosen** |
| Official web vault in a tab | No code; not a Berilo manager; master password typed in a page | Rejected |
| Berilo talks to the Bitwarden API | Crypto in the browser; breaks D1 | Rejected |
| Official `bw` CLI | Node | Rejected |

## The menu

Hangs under the key button, right edge aligned to it, 440 px wide, at most 800 px high and never past
the window. Replaces the current panel. Bottom tabs: `"Bóveda"`, `"Generador"`, `"Papelera"`.

| Screen | Content |
|---|---|
| List | `"Nuevo"`, sync, lock; search; `"Carpeta"` and `"Tipo"` filters; `"Sugerencias para <host>"` with `"Rellenar"`; `"Favoritos"`; `"Todos los elementos"`. Row: icon, name, user, copy, open |
| Detail | Sections `"Credenciales de acceso"`, `"Opciones de autocompletado"`, `"Notas"`, custom fields, `"Historial"`; star; trash; `"Editar"`; `"Rellenar"` |
| Edit/create | Types Cuenta, Nota, Tarjeta, Identidad; all their fields, URIs, custom fields, folder (existing or new), favourite; generator inline |
| Generator | `rbw generate`: length 8–128, `"Símbolos"`, `"Solo números"`, `"Sin confusos"`, or a phrase of 3–12 words |
| Trash | Search, `"Restaurar"`. No permanent delete (Bitwarden empties after 30 days) |
| Locked, off | As today |

Change from the preview: the generator has no separate A-Z/a-z/0-9 switches; `rbw` has none.

States: loading; no results; offline = read and copy only (create, edit, trash, restore disabled with the
reason); save error keeps the form and offers retry; `"¿Guardar los cambios?"` on leaving or closing a
changed form; a lock drops the form and says so; confirmation before trash, focus on `"Cancelar"`.

## Suite `rbw`: item commands (patch 0003)

`rbw suite` prints `berilo-2`. Without it Berilo keeps today's behaviour and shows
`"Actualiza la bóveda para gestionarla"`.

| Command | Does |
|---|---|
| `item list` | All entries, trashed ones flagged: id, type, name, user, uris, folder, favourite, deleted date |
| `item meta <uuid>` | Which fields exist, custom field names and kinds, revision date, history count. No secret |
| `item get <uuid> <field>` | One field. The agent's reprompt applies, as for `get` |
| `item history <uuid> <n>` | One old password |
| `item save` | JSON on stdin: `{id?, type, revision?, changes}`. Create or edit |
| `item trash <uuid>`, `item restore <uuid>` | `PUT /ciphers/{id}/delete`, `.../restore` |
| `item folders` | Names |

Rules:
- Stock commands never see trashed entries. `DELETE /ciphers` is never called by `item`.
- Edit is read-modify-write of the server's JSON (`GET /ciphers/{id}`): only the keys in `changes` are
  replaced; `favorite`, `reprompt`, `key`, `fields`, passkeys and attachments survive. Stock `rbw edit`
  drops them (read in the source, not run) and Berilo never calls it.
- A per-item `key` encrypts the changed values; a new item carries none.
- `revision` older than the server's: refuse, `"El elemento cambió en otro sitio"`. Nothing is written.
- History and password revision date move only when the password changes.
- Secrets travel on standard input and output only. argv carries ids and field names.
- Organisation items: saved with their organisation key; a server refusal is shown, the form kept.

## Own password (patch 0004)

A second way to unlock, like Bitwarden's PIN, but a password of at least 8 characters.

- Set from Ajustes with the vault open; the master password is asked again. Both are typed in
  `berilo-pinentry`; Berilo never sees them.
- The agent stores `own.json` (0600): account, Argon2id parameters (64 MiB, 3, 4), salt, the user and
  organisation keys as a MAC'd cipherstring, attempts, a hash of `protected_key`.
- Five wrong tries delete it (the count is written before the try). It is also deleted on disconnect,
  purge, and when a sync changes `protected_key` (master password or key rotated).
- `"Pedir la maestra al abrir Berilo"` (default off): the blob lives only in the agent's memory and
  `lock` keeps it; `stop-agent` loses it. One already on disk is deleted.
- Items with master password reprompt still ask the master password.
- **Accepted risk:** whoever copies `own.json` can guess without limit; the five tries only stop the
  dialog. Argon2id and the 8-character floor set the cost.

## Site icons

`https://icons.bitwarden.net/<host>/icon.png`, or `<server>/icons/<host>/icon.png` for an own server.
Setting `"Mostrar los iconos de los sitios"`, default on.

- Only for item URIs that are `https` or scheme-less, a DNS name under a public suffix: no IP, localhost,
  `.local`, `.lan`, `.internal`, `.home.arpa`, `.onion`.
- Fetched by the engine with no cookies, no credentials, no redirects off the icon host, 64 KiB cap,
  decoded within the favicon bounds. Memory only, never on disk. Only for rows on screen.
- Otherwise the type glyph.
- **Accepted risk:** the icon service learns the vault's domains. Amends 7.5's "item URIs never fetched".

## Amendments to the threat model

| Rule today | New rule |
|---|---|
| The panel never shows a password (7.5) | `"Mostrar"` shows one field, hidden again after 30 s, on menu close and on lock; refused while the screen is shared |
| No command beyond the table (7.1) | Adds the `item` commands, `generate`, `suite`, `unlock --own`, `own set|remove|status` |
| Item list: logins only | Every type, plus trash |
| Nothing from the vault is fetched (7.5) | Site icons, above |
| Only the master password unlocks (7.3) | Own password, above |

Unchanged: locks of 7.4, fill rules of 7.5 (first-fill line included), copy rules, no page or bridge
message reaches the vault, no vault string in a log. Typed secrets use a locked, zeroized field like the
pinentry's, not the toolkit's text field.

## Left to the implementer

Row metrics and spacing within the preview and tokens; module split; sort order (name, as `list`).

## Unverified

- Real Bitwarden keeping passkeys and attachments across the read-modify-write (Vaultwarden is tested;
  the author checks one scratch item on the real account).
- That the icon service URL and behaviour are as the official clients use them.
- That `celestina-app` has a multi-line field for notes; if not, the plan adds one.

## As built

- `"Rellenar código"` stays, on the detail's one-time code row (the preview has none).
- The one-time code is read when the item opens and hidden when its period ends; it is not read again by
  itself. A form cannot remove one.
- Rows show the type glyph or the site icon; the detail header has no icon.
- Length is a text field, not a slider. Folder is a text field with a drop-down. Password history rows are
  listed open. Trash keeps the bottom tabs.
- Masked fields only append and delete at the end, 510 bytes at most.
- `"Tomar de la página"` writes the frame's origin as the item's address; it reads nothing from the page.
- The unlock dialog's `"Usar la contraseña maestra"` is a pinentry button; the guessing warning is in the
  creation dialog.
- The own password's row in Ajustes shows only with a connected account and an `rbw` that manages the
  vault. Creating or changing it needs the vault open; a locked vault disables that button.
- Turning on `"Pedir la maestra al abrir Berilo"`, or starting with it on, deletes an own password kept on
  disk; Ajustes says it has to be created again. Turning it off moves nothing.
- Notes in a form turn to dots while the screen is shared; the edit is kept.
- `"Tomar de la página"` keeps the addresses there: it fills an empty one or adds one.
