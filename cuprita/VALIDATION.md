# Author validation — Cuprita

This queue contains no implementation work and never blocks `ROADMAP.md`.

## VAL-C — Join and forget a Wi-Fi network

- **Status:** obsolete
- **Related implementation:** CUP-1-C
- **Requires:** the deployed Cuprita on the real session
- **Procedure:** open Cuprita on Red; join a protected Wi-Fi network that has
  no saved profile with a wrong password first, then with the right one
  (polkit may prompt); disconnect and reconnect it; forget it with
  «Olvidar»; switch Wi-Fi off and on
- **Pass condition:** the wrong password shows a notice, the row reads «Error
  al conectar» and nothing is saved; the right one is typed once and the row
  reads «Conectado»; after forgetting, the row loses «Olvidar»; the Wi-Fi rows
  leave with the switch and return with it
- **Result:** retired on 2026-12-12: the Qt build this row checked was removed, and the Rust build checked by `VAL-CR-C` to `VAL-CR-H` is the installed Cuprita
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-D — Pair and unpair a Bluetooth device

- **Status:** obsolete
- **Related implementation:** CUP-1-D
- **Requires:** the deployed Cuprita and a device to pair
- **Procedure:** open Cuprita on Bluetooth with Blueman's applet closed;
  press «Buscar», pair the headphones or the phone with its «+» (confirm the
  passkey with «Coincide» or type the PIN in Cuprita's dialog), connect it,
  then choose «Olvidar» in its menu
- **Pass condition:** the pairing dialog is Cuprita's, the device pairs and
  reads «Conectado», and after «Olvidar» it leaves the list (or returns as
  «No emparejado» while searching)
- **Result:** retired on 2026-12-12: the Qt build this row checked was removed, and the Rust build checked by `VAL-CR-C` to `VAL-CR-H` is the installed Cuprita
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-E — Switch audio output and mute an application

- **Status:** obsolete
- **Related implementation:** CUP-1-E
- **Requires:** the deployed Cuprita on the real session
- **Procedure:** open Cuprita on Audio; choose the HDMI output in the
  «Salida» selector and then the first output again; while two applications
  play, mute one with its row's button and unmute it; in a sound card's
  «Perfil» card choose another profile and then the first one
- **Pass condition:** sound follows the selected output, only the muted
  application goes silent, and the card plays again on its first profile
- **Result:** retired on 2026-12-12: the Qt build this row checked was removed, and the Rust build checked by `VAL-CR-C` to `VAL-CR-H` is the installed Cuprita
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-F — Change the appearance and watch every window follow

- **Status:** obsolete
- **Related implementation:** CUP-1-I (`CONV-1-C`), `CONV-1-F`
- **Requires:** the deployed Cuprita and at least two other suite windows
  open on the real session, without `CELESTINA_REDUCED_MOTION` set
- **Procedure:** open Cuprita on Apariencia (Ctrl+4); with the keyboard,
  Tab to the text-size choice and walk it with Right to large, then
  larger, then Left back to normal; Tab to the reduced-motion switch and
  switch it with Space, then switch it back; start Cuprita once more
  with `CELESTINA_REDUCED_MOTION=1`, look at the switch and change the
  text size
- **Pass condition:** every open suite window, Cuprita included, redraws its
  text at each size within about a second and stops animating while reduced
  motion is on; `~/.config/celestina/appearance.toml` holds the last
  choice; with the variable set the switch is on, disabled and reads
  «Forzado por el entorno», and the size change leaves the file's
  `reduced_motion` as it was (`CONV-1-F`)
- **Result:** retired on 2026-12-12: the Qt build this row checked was removed, and the Rust build checked by `VAL-CR-C` to `VAL-CR-H` is the installed Cuprita
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## The Rust build of Cuprita (rows VAL-CR-C to VAL-CR-H)

These rows validated the Rust build of Cuprita (plan `CUP-4`) before it replaced
the Qt build. `VAL-CR-C` to `VAL-CR-F` are `VAL-C` to `VAL-F` rewritten for it;
`VAL-CR-G` and `VAL-CR-H` were new. The author ran them in his real session
and said on 2026-12-12 that everything works; the steps in each row stay as
they were written for that run. Since `CUP-4-SQ` the build is the installed
`cuprita` and its app id is `org.celestina.Cuprita`: read `cuprita-rust` in the
steps as `cuprita`, `org.celestina.CupritaRust` as `org.celestina.Cuprita`, and
`cuprita/rust/src/copy.rs` as `cuprita/src/copy.rs`. To run a row again, use
the installed binary, or `cargo build --release` in `cuprita/`, whose binary is
`target/release/cuprita` (under `$CARGO_TARGET_DIR/release/` when that variable
is set).

The rule of the run was that one failed row blocks the switch for the whole
application, and a step that could not run was written in `Result` as «not run:
why».

The language standard keeps accented Spanish out of this file, so the window's
words appear here without accents and without the enye: where a word has one,
the window shows it (the exact strings are in `cuprita/src/copy.rs`).

Setup as written for the run:

1. Run the build from a terminal of the session and keep that terminal
   visible: the window says what it cannot do on stderr. `--log-sections`
   prints one line each time the section changes. Never set `CUPRITA_FAKE=1`
   for these rows: that selects scripted backends, which only rehearse.
2. The window opens on «Red». The sections, in the order of the side list and
   of Ctrl+1 to Ctrl+4: «Red», «Bluetooth», «Audio», «Apariencia».
3. Close every Cuprita window before a launch that sets options or variables
   (`--log-sections`, `CELESTINA_REDUCED_MOTION`, `XDG_CONFIG_HOME`). A second
   launch hands over to the open window, exits with status 0 and loses those
   options.
4. The rows read and write the real session. They never need `shell.json` or
   `appearance.toml` edited by hand, except the damaged-file check of
   `VAL-CR-F`, which uses a temporary directory and leaves both real files
   alone.

## VAL-CR-C — Join and forget a Wi-Fi network in the Rust build

- **Status:** passed
- **Related implementation:** CUP-4-R4
- **Requires:** the setup above; a Wi-Fi adapter with NetworkManager; a
  protected network in range that has no saved profile, and its password
  (polkit may prompt in its own window); not covered: hidden, enterprise and
  WEP networks, which need other access points
- **Procedure:** the numbered steps below, in order. After each step the
  line that starts with «Expect» is what the window must show.
  1. Press Ctrl+1. Expect the title «Red»; cards «Conexion», «Wi-Fi» (a
     «Wi-Fi» row and a «Modo avion» row) and «Redes»; a «VPN» card only if
     NetworkManager holds VPN profiles; the top bar reads `Conectado a <name>`
     when a link is up. Each Wi-Fi row names the network and says «Protegida»
     or «Abierta» under it.
  2. In «Redes» press the link button at the end of the protected, unsaved
     network's row. Expect a dialog titled `Contrasena de «<name>»` with a
     field «Contrasena», a «Cancelar» button and a «Conectar» button that is
     dimmed.
  3. Type `clave` (5 bytes). Expect dots, never the letters; a hint line that
     starts `Entre 8 y 63 bytes` appears; «Conectar» stays dimmed; Enter does
     nothing and the dialog stays open.
  4. Clear the field and type `clave` followed by the letter with a tilde that
     Spanish keyboards have (the enye): 6 characters, 7 bytes, because that
     letter counts 2. Expect the same hint and «Conectar» still dimmed. Add
     `s`: 8 bytes. Expect the hint gone and «Conectar» active.
  5. Press Escape. Expect the dialog gone and the row unchanged. Open the
     dialog again: the field is empty.
  6. Type a wrong password of at least 8 bytes and press Enter. Expect the
     dialog to close, the row to say «Conectando…» with a spinner (wait: a
     wrong password can take tens of seconds to fail), then an
     error notice and the row to read `Error al conectar · Protegida` and not
     show a trash button. Run `nmcli connection show`: no profile with that
     network's name was created.
  7. Press the link button of that row again. Expect the password dialog
     again (a wrong secret asks again). Type the right password once and press
     Enter. Expect the network to move to the «Conexion» card with a
     «Desconectar» button and the top bar to read `Conectado a <name>`.
  8. Press «Desconectar». Expect the network back in «Redes» with «Protegida» under
     its name, now with a trash button (it is saved). Press its link
     button: it connects with no dialog.
  9. Press «Desconectar» again, then the trash button of that row. Expect the
     trash button gone and `nmcli connection show` without that profile. Press
     the link button: the password dialog returns; press Escape.
  10. Press the Wi-Fi switch of the «Wi-Fi» row off. Expect every Wi-Fi row to
      leave «Redes» (wired rows stay). Switch it on: the rows return. Do the
      same with «Modo avion»: while it is on the Wi-Fi switch is dimmed, the
      Wi-Fi rows are gone and the top bar reads «Modo avion». Switch it off.
      Both switches can cut your own network link and a Bluetooth headset: do
      this step last, and expect the link to return when you switch back.
  11. With VPN profiles saved: press each VPN switch on and off. Expect it
      to follow, and the profile to connect or drop. Without VPN profiles the
      card is absent: write «not run» for this step.
- **Pass condition:** every «Expect» line held; the password never shows as
  text on screen; a wrong password leaves no profile; the right one is asked
  for once; «Conectar» follows the 8 to 63 byte rule, where the enye counts 2
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-CR-D — Pair and unpair a Bluetooth device in the Rust build

- **Status:** passed
- **Related implementation:** CUP-4-R3
- **Requires:** the setup above; a Bluetooth adapter with BlueZ; Blueman's
  applet closed, so only Cuprita's agent answers; a device to pair, and for
  the other two dialog kinds a device that asks for each (a phone or
  headphones show a code to compare; an old keyboard asks for a PIN;
  a device that shows no code makes you type one shown by Cuprita). A kind with
  no device at hand is «not run»
- **Procedure:** the numbered steps below, in order. After each step the line
  that starts with «Expect» is what the window must show.
  1. Press Ctrl+2. Expect the title «Bluetooth»; a «Bluetooth» card with the
     adapter switch and a row `Dispositivos cercanos` with the button
     «Buscar»; a «Dispositivos» card listing the paired devices, each with its
     name, `Conectado` or `Emparejado`, a battery `NN %` when the device
     reports one, a link button and, for a paired device, the down-arrow button at the end
     of the row (it has no text; it opens the device's menu).
  2. Switch the adapter off. Expect the top bar to read «Apagado». Switch it on.
  3. Press «Buscar». Expect the row to read `Buscando dispositivos…`, the
     button to read «Detener busqueda», and nearby devices to appear in
     «Dispositivos» as `No emparejado` with a plus button. Put the device in
     pairing mode.
  4. Press the plus button of the device. Expect its row to read
     `Emparejando…` with a spinner and Cuprita's dialog `Emparejar con
     «<device>»` (not Blueman's). By kind:
     a. A code to compare: the line `Comprueba que el dispositivo muestra este
        codigo.`, a six-digit code and the buttons «No coincide» and
        «Coincide». With the code equal on the device press «Coincide».
     b. A PIN: the line `Escribe el codigo que pide el dispositivo.`, a field
        «Codigo» and the buttons «Cancelar» and «Aceptar», the last dimmed
        until something is typed. Type the PIN and press «Aceptar» or Enter.
     c. A code shown by Cuprita: the line `Escribe este codigo en el
        dispositivo.`, the code and only «Cancelar». Type that code on the
        device.
     After a success expect the dialog gone and the row to read `Emparejado`
     or `Conectado`.
  5. Pair once more, and this time press «No coincide» (or «Cancelar»).
     Expect the dialog gone, the pairing refused and the row back to
     `No emparejado`.
  6. On a paired device press its link button. Expect `Conectado`, with the
     button now an unlink glyph; press it again for `Emparejado`. With an
     audio device, `Conectado` makes it appear under «Salida» in «Audio».
  7. Press the down-arrow button of the paired device. Expect a menu with
     «Desconectar» (or «Conectar») and «Olvidar». Choose «Olvidar». Expect the
     notice `«<device>» olvidado` and the device gone from the list (or back as
     `No emparejado` while searching).
  8. Press «Buscar», then press Ctrl+3 and Ctrl+2. Expect the row to read
     `Dispositivos cercanos` with «Buscar» again: leaving the section stopped
     the search.
  9. Optional, with a phone that can start the pairing itself: start it from
     the phone while Cuprita shows «Audio». Expect Cuprita's dialog over
     whichever section is shown, and the dialog to answer once.
- **Pass condition:** every «Expect» line held for the kinds you could run;
  the dialog is always Cuprita's own; a refused or cancelled pairing leaves no
  paired entry; «Olvidar» removes the device
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-CR-E — Switch audio output and mute an application in the Rust build

- **Status:** passed
- **Related implementation:** CUP-4-R2
- **Requires:** the setup above; PipeWire with `wpctl`; a second output (HDMI
  or a headset); two applications playing sound at once; a sound card with
  more than one profile for the last step. Lower the volume before step 3
- **Procedure:** the numbered steps below, in order. After each step the line
  that starts with «Expect» is what the window must show.
  1. Press Ctrl+3. Expect the title «Audio»; cards «Salida» (a select showing
     the default output, a slider with a speaker glyph, a percentage `NN %`
     and a thin mark at 100 % on a track that reaches 150 %), «Entrada» (the
     same with a microphone glyph), «Aplicaciones» (one row per application
     that plays, or `Ninguna aplicacion suena`) and «Perfil» (one row
     `Perfil de la tarjeta` per sound card). `wpctl status` marks the default
     output with `*`: it is the one the select shows.
  2. Open the «Salida» select, choose the HDMI (or headset) output, then
     choose the first output again. Expect the select to show each name, sound
     to follow the choice, and `wpctl status` to move its `*`.
  3. Drag the «Salida» slider, then press the speaker glyph. Expect the
     percentage to follow the drag and `wpctl get-volume @DEFAULT_AUDIO_SINK@`
     to agree (`0.50` is 50 %); the glyph's press silences the output, greys
     the fill and keeps the number. Press it again to unmute.
  4. While two applications play, press the speaker glyph of one in
     «Aplicaciones». Expect only that application to go silent and its fill to
     go grey; press it again to unmute. Drag one application's slider: only
     that application changes.
  5. In «Entrada» drag the slider and press the microphone glyph. Expect
     `wpctl get-volume @DEFAULT_AUDIO_SOURCE@` to agree and the microphone to
     stop while muted. Unmute.
  6. In «Perfil», open `Perfil de la tarjeta` of a card with several profiles,
     choose another profile and then the first. Expect the card to play again
     on its first profile.
  7. Leave the window open. Note `wpctl get-volume @DEFAULT_AUDIO_SINK@`,
     run `wpctl set-volume @DEFAULT_AUDIO_SINK@ 30%` in a terminal, then set
     the noted value again. Expect the slider and the percentage to
     follow within a couple of seconds without reopening the section.
- **Pass condition:** every «Expect» line held; sound follows the selected
  output, only the muted application goes silent, and the window follows a
  change made outside it
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-CR-F — Appearance and wallpaper in the Rust build, and the shell following

- **Status:** passed
- **Related implementation:** CUP-4-R5 (with CUP-4-SET and CUP-4-IMG)
- **Requires:** the setup above; the deployed shell running, with other suite
  windows open; for the steps marked «shell», the shell's wallpaper duty on
  (`duties.wallpaper` is `"on"` in `~/.config/celestina/shell.json`, and
  Noctalia's wallpaper off, as `VAL-CEL2-WALLPAPER` sets up) — without it write
  «not run» for those steps; a folder of at least three images and a second
  output for the per-output steps; `CELESTINA_REDUCED_MOTION` unset except
  where a step sets it. Before step 2 note the contents of
  `~/.config/celestina/appearance.toml` and the output of the `python3`
  command of step 2; steps 2 to 8 change the real files, and the last step
  of the row puts both back
- **Procedure:** the numbered steps below, in order. After each step the line
  that starts with «Expect» is what the window must show.
  1. Press Ctrl+4. Expect the title «Apariencia»; the card `Fondo de pantalla`
     with a board of your outputs (the names `niri msg outputs` lists, left to
     right), a grid of thumbnails, a row «Ajuste» with `Rellenar`, `Ajustar`,
     `Estirar`, `Centrar` and a row «Carpeta»; the card «Color» with `Color del
     fondo en la interfaz` and a line under it, about tinting buttons and
     rows when the pointer passes (it starts `Tine botones`); the card `Texto y movimiento` with `Tamano del texto` (`Compacto`,
     `Normal`, `Grande`, `Muy grande`) and `Reducir el movimiento`.
  2. First run the read-only command below and keep its output (it prints the
     stored wallpaper choices). The «Carpeta» field comes filled with the
     stored folder: click it, press Ctrl+A to select all, type the absolute
     path of the folder of images over it and press Enter. Expect the grid to show loading tiles, then thumbnails.
     Expect `wallpaper.folder` in `shell.json` to hold the path (read it
     without editing: `python3 -c "import json,os; print(json.load(open(os.path.expanduser('~/.config/celestina/shell.json')))['wallpaper'])"`).
  3. Try bad folders in the field, each followed by Enter. Expect:
     - the text `relativa/x`: the notice `La ruta debe empezar por /`;
     - an empty field (Ctrl+A, then Delete): the notice that starts
       `Escribe la ruta`;
     - a path that does not exist: the notice `No se puede leer la carpeta`.
     After each of these three refusals `shell.json` keeps the last good
     folder. Then:
     - an empty directory: the grid says `La carpeta no tiene imagenes`. This
       one is saved: `shell.json` now holds the empty directory.
     Type the good folder again, then check the last case:
     - a file named `broken.png` that holds only text, put in a copy of the
       good folder (or delete it afterwards): one unreadable tile, and the
       other tiles still load. A file without an image extension does not
       appear at all.
  4. Click the second output on the board, then a thumbnail. Expect that
     output's board tile to show the picture, with an accent ring while
     selected; shell: only that output's wallpaper changes, within about a
     second, with no restart. Click the first output and another thumbnail:
     each output keeps its own picture. `wallpaper.outputs` in `shell.json`
     maps each output name to a file name.
  5. Press `Rellenar`, `Ajustar`, `Estirar` and `Centrar`. Expect the pressed
     option to show as chosen and, shell: both outputs
     redraw with that mode (`fill`, `fit`, `stretch`, `center` in `shell.json`).
     Leave `Rellenar`.
  6. Press the «Color» switch off. Expect every open suite window to lose the
     wallpaper tint on buttons and rows within about a second, and
     `wallpaper_tint = false` in `appearance.toml`. Switch it on again.
  7. Note which size is chosen. Tab to `Tamano del texto` and walk it with
     Right to `Muy grande`, then with Left back to the noted size. Expect every open suite window, Cuprita
     included, to redraw its text at each size within about a second, and
     `text_scale` in `appearance.toml` to hold the last choice.
  8. Press `Reducir el movimiento` on, then off. Expect every window to stop
     animating while it is on, and `reduced_motion` in `appearance.toml` to
     follow.
  9. Close the Rust window, then run `CELESTINA_REDUCED_MOTION=1 cuprita-rust`
     and press Ctrl+4. Expect the switch on, dimmed, and the line `Forzado por
     el entorno` under its label; pressing it does nothing. Press `Grande` and
     then `Normal`: `reduced_motion` in `appearance.toml` keeps the value it
     had before (`grep reduced_motion ~/.config/celestina/appearance.toml`
     before and after). Close the window.
  10. Damaged files, in a temporary directory only. Close every
      `cuprita-rust` window first: a second launch hands over to the running
      one and exits, so the next commands would otherwise open the real
      settings. `niri msg windows` must not list `org.celestina.CupritaRust`.
      ```sh
      T=$(mktemp -d); mkdir "$T/celestina"
      printf 'text_scale = "huge"\n' > "$T/celestina/appearance.toml"
      cp "$T/celestina/appearance.toml" "$T/appearance.orig"
      XDG_CONFIG_HOME="$T" cuprita-rust
      ```
      Press Ctrl+4. Expect the page to show the defaults (`Normal` chosen).
      Press `Grande`. Expect the notice `El archivo de apariencia esta danado,
      asi que no se toca`, and `cmp "$T/celestina/appearance.toml"
      "$T/appearance.orig"` to print nothing (the file is byte for byte as it
      was). Close the window, then:
      ```sh
      : "${T:?run the first block first}"
      printf '{' > "$T/celestina/shell.json"
      XDG_CONFIG_HOME="$T" cuprita-rust
      ```
      Press Ctrl+4. Expect the wallpaper card to say `La configuracion del
      shell no se puede leer, asi que no se toca` with a «Reintentar» button,
      and `$T/celestina/shell.json` to still hold `{` only. Close the window
      and run `rm -r "$T"`. The real files were never opened for writing.
  11. Put the real files back: set the wallpaper choices from the output you
      kept in step 2 (folder, picture per output, fit) and the choices in
      `appearance.toml` from the note you made. Run the step 2 command again
      and compare.
- **Pass condition:** every «Expect» line held; the shell redraws the
  wallpaper per output and per mode and follows the tint, text size and
  reduced motion without a restart; a damaged `appearance.toml` or `shell.json`
  is never rewritten and the window says so; with the variable set, the switch
  is on, dimmed, and a size change leaves `reduced_motion` as it was
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-CR-G — Single instance in the Rust build

- **Status:** passed
- **Related implementation:** CUP-4-R1
- **Requires:** the setup above; the Qt `cuprita` installed. Known and
  expected: a second launch does not bring the open window to the front. The
  hand-off carries no activation token yet, so niri only marks a window that
  never held the keyboard as urgent. That is a recorded follow-up for the
  launcher, not a failure of this row
- **Procedure:** the numbered steps below, in order. After each step the line
  that starts with «Expect» is what you must see.
  1. Close every `cuprita-rust` window. Run `cuprita-rust` in terminal A.
     Expect one window. `niri msg windows | grep -c org.celestina.CupritaRust`
     prints `1`.
  2. Run the installed `cuprita` (the Qt build) from the launcher. Expect it
     to open its own window beside the Rust one: two windows, two App IDs
     (`org.celestina.Cuprita` and `org.celestina.CupritaRust`).
  3. Click another window so the Rust window is in the background. In terminal
     B run `cuprita-rust; echo $?`. Expect the command to return and
     print `0`; no third window; the grep of step 1 still prints `1`. Expect
     the open window not to come to the front (the known limit above); niri
     may mark it urgent.
  4. Close the Rust window with the compositor's close action. Expect
     terminal A's process to end. Run `cuprita-rust` again: a new window opens
     (the name was released).
- **Pass condition:** the second launch exits with status 0 and opens no
  window, the Qt and Rust builds do not take each other's launch, and after
  closing the window a new launch opens one
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-CR-H — Keyboard and focus in the Rust build

- **Status:** passed
- **Related implementation:** CUP-4-R1 to CUP-4-R5
- **Requires:** the setup above, started as `cuprita-rust --log-sections`; a
  device in the list for steps 7 and 8 (a paired one for the menu); an
  unsaved Wi-Fi network for step 9, or a Bluetooth device that can be paired
- **Procedure:** the numbered steps below, in order. After each step the line
  that starts with «Expect» is what the window must show.
  1. Launch with `cuprita-rust --log-sections` (see the setup). The window
     opens on «Red». Press Ctrl+2, Ctrl+3, Ctrl+4, then Ctrl+1. Expect
     «Bluetooth», «Audio», «Apariencia», «Red» in that order, and the terminal
     lines `cuprita-rust: section bluetooth`, `section audio`,
     `section appearance`, `section network`. Pressing the current section's
     shortcut again prints nothing. Then press Ctrl+4, click the «Carpeta»
     field so the caret is in it, and press Ctrl+2. Expect «Bluetooth» again.
  2. Press Tab repeatedly on «Audio». Expect a visible focus ring on one
     control at a time (the side list items first), in reading order; Shift+Tab
     walks back. The page scrolls so the focused row is in view. Shrink the
     window to its smallest, 560 by 420: with it focused run
     `niri msg action set-window-width 560` and
     `niri msg action set-window-height 420` (if niri refuses, drag its edge).
     Tab to the last row: its ring is
     whole, not cut at the window's edge. Then give the window its width
     and height back (`niri msg action set-window-width 880` and
     `set-window-height 640`; if niri refuses, drag the edge) before step 3.
  3. Tab to a side list item and press Enter, then Space on another. Expect
     each to open its section.
  4. On «Bluetooth» Tab to «Buscar» and press Enter, then Space. Expect the
     search to start and to stop.
  5. On «Audio» Tab to the «Entrada» slider (the microphone: no loud sound; with no
     microphone it is dimmed and takes no focus: write «not run»).
     Note its value first (`wpctl get-volume @DEFAULT_AUDIO_SOURCE@`). Expect
     Right and Up to add 1 %, Left and Down to take 1 %, Page Up and Page Down
     to move 15 %, Home to go to 0 % and End to 150 % (the percentage follows
     each key). Put the noted value back. Tab to the microphone glyph at the
     slider's left end and press Space: it mutes; Space again unmutes.
  6. On «Apariencia» Tab to `Tamano del texto`. Expect Right to move the focus
     to the next size and choose it at once, Left the same the other way, and
     both to stop at the ends. Enter or Space on a size chooses it. Put the size
     back.
  7. On «Audio» focus the «Salida» select and press Enter. Expect a menu of the
     outputs; Down and Up move through it, Enter or Space chooses, Escape
     closes it with no change. With the menu open, Ctrl+1 does nothing: no key
     reaches the window under an open menu.
  8. On «Bluetooth» Tab to a paired device's row (or its down-arrow
     button) and press Menu, then Escape, then Shift+F10. Expect each to open
     the device's menu under its down-arrow button, with Up, Down, Enter and
     Escape as in step 7. On a nearby unpaired device the menu has one item,
     «Emparejar». With the focus on the adapter switch, Menu and Shift+F10 do
     nothing. Enter or Space on a device row presses its link button.
  9. Open a dialog (the Wi-Fi password dialog of an unsaved network, or the
     Bluetooth pairing dialog). Expect the focus to start inside it: in the
     Wi-Fi dialog on the field, in a code-to-compare dialog on «Coincide». Tab and
     Shift+Tab never reach the page behind it. In the Wi-Fi dialog the field is
     the only Tab stop, a known limit of the toolkit: Enter connects when
     «Conectar» is active and Escape cancels. In the Bluetooth dialog Tab walks
     its buttons. Menu and Shift+F10 do nothing while it is open. After Escape
     the dialog is gone, nothing was joined or paired, and the next Tab shows a
     focus ring on the page.
- **Pass condition:** every «Expect» line held; every action of the four
  sections can be reached and activated without the pointer, except the
  Wi-Fi dialog's two buttons (known limit); the focus never leaves an open
  dialog or menu; focus rings are always whole
- **Result:** passed by the author in his real session on 2026-12-12; steps he could not run are not separately recorded
- **Evidence:** [CUP-4-SQ evidence](../docs/evidence/2026-12-12-cup-4-sq.md)

## VAL-LIQ-2 — The Material section applies live and resets

- **Status:** pending
- **Related implementation:** LIQ-1
- **Requires:** as the suite's VAL-LIQ-1
- **Procedure:** open Cuprita on «Material»; move each card's sliders, switch
  the contrast curve off and on, pick each accent swatch; press each card's
  «Restablecer», then «Restablecer todo».
- **Pass condition:** every change shows on the shell and on the open suite
  windows within about a second; the plate brightness stops at 0.57 and the
  contrast ceiling at 0.42; each reset brings
  back only its card's defaults, and «Restablecer todo» all of them.
- **Result:** not run
- **Evidence:** [LIQ-1](../docs/evidence/2026-12-20-liq-1.md)

## VAL-CUP-FIT-1 — Cuprita fits the new window sizes

- **Status:** pending
- **Related implementation:** `FIT-1`
- **Requires:** none
- **Procedure:** open Settings; resize the window from 900 to 2560 px wide; open every page and the Material page
- **Pass condition:** pages start at the title's line; below 1180 px of content one column of at most 760, from it two columns; the group reset buttons sit at the end of their cards; capsule buttons are 36 high; section labels sit at the row text; type follows the window ladder (body 14, title 20) and nothing is cut at text scale larger
- **Result:** not run by hand
- **Evidence:** a screenshot of anything that looks cramped, cut or off, with the window size

## VAL-CUP-FIT-2 — Cuprita keeps its plate still, clears the corner and fills the wallpaper row

- **Status:** pending
- **Related implementation:** `FIT-2`
- **Requires:** none
- **Procedure:** open Cuprita on Appearance and drag the window edge wider and narrower; then set the window radius to 48 in Appearance and look at the top bar and the page corners; then open the wallpapers at two window sizes
- **Pass condition:** the segmented control's plate stays on its segment while the window resizes and slides only when a segment is chosen; at radius 48 no bar end or card is cut by the corner; the wallpaper grid spans the whole content width with larger thumbnails in the wider window
- **Result:** not run by hand
- **Evidence:** a screenshot of what is off, with the window size

## VAL-CEL-I-077 — Cuprita manages the niri fallback copies

- **Status:** pending
- **Related implementation:** `CEL-I-077`
- **Requires:** the landed unit, and the supervisor installed again with step 1
  of `celestina/contrib/session/install.sh`
- **Procedure:** open Cuprita on Arranque (Ctrl+6) at normal and wide size;
  compare it with the approved preview; choose an old copy as backup, log out
  and in, wait more than 10 minutes and look again; release the pin with its button;
  delete one old copy
- **Pass condition:** the page shows the real copies and state; the chosen
  backup is still there after the 10 minutes; released, it follows the current
  copy again; the deleted copy is gone and nothing else changed
- **Result:** not run by hand
- **Evidence:** what the author saw, and what differed
