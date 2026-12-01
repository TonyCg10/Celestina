# ADR 0016: The weather is the only network use and its location is manual

- **Date:** 2026-10-17
- **Status:** proposed

## Context

CEL-2-K adds three glance pieces ([design](../../../docs/superpowers/specs/2026-10-17-cel-2-k-glance-design.md)):
a system monitor, the weather and a calendar. The weather is the first thing in
the shell that would leave the machine, and a place name or a coordinate pair
is personal data. The author chose, in brainstorming on 2026-10-17, a manual
location, Open-Meteo through `curl` and no automatic geolocation. The shell
already parses `/proc` and hwmon text nowhere, while `hematita-core` owns those
parsers. The halted shell kept its own copy.

## Decision

1. **Network.** The shell touches the network only for the weather, and only
   when `weather.location` in `shell.json` is present and valid (a latitude in
   -90..=90, a longitude in -180..=180, a label of at most 64 characters).
   Without it no worker fetches, no `curl` starts, and the reading is withdrawn.
   Removing the key stops requests at the next follow of the file.
2. **Location.** It is written by the author and by nothing else: no IP lookup,
   no GeoClue, no timezone guess, no reading of Noctalia's files or key. One
   request carries only the coordinates rounded to two decimals and the fields
   `temperature_2m`, `weather_code` and `is_day`; no label, identifier, key or
   cookie. `curl` runs with `--disable --proto =https --max-filesize --fail
   --silent --max-time`; the reply is bounded to 16 KiB; a reading older than 15
   minutes is absent; a failure waits five minutes. Tests and the smoke never
   reach the network: the fetch is behind a trait, and the smoke puts a fake
   `curl` first on `PATH`.
3. **Structure.** Glance is three pieces, `sysmon`, `weather` and `clock`, and
   two Island pages, Sistema and Reloj, with no duty switch: a piece is on when
   the author places it in a `bar` zone, and its worker runs only then.
4. **Shared parsers.** The system monitor consumes `hematita-core::{cpu, memory,
   sensors}` rather than keeping a second copy; the dependency is registered in
   the manifest, `docs/projects.toml` and the architecture standard, and covers
   those modules only.

## Consequences

- Without a location the shell is as quiet on the network as before.
- A user wanting weather writes coordinates by hand; there is no picker.
- `curl` inherits proxy environment variables and sends its default user agent.
- A change to the parsers in `hematita-core` reaches Celestina, so the
  production inputs of `celestina` include that crate.
- Any other network use needs a new record that supersedes this one.

## Revisit when

A packet capture of a shell started with no location shows a request to the
weather host or any other; or a second feature needs the network; or the author
asks for a location picker or an agenda source.

## Amendment (2026-11-25): the capsule reads the weather

CEL-D-004, the capsule sheets design §4.5 (approved by the author). Decision 3
is kept as written above for the `sysmon` piece and for the history of the
rule; for the weather it reads as follows. The weather worker runs whenever
`shell.json` holds a valid location, because the Island capsule shows the
weather with or without a `weather` or `clock` piece placed. The `sysmon` rule
is unchanged: its worker runs only while the `sysmon` piece is placed. With no
location there is still no worker, no `curl` and no network, as Decision 1 and
the first Consequence say. A user who wants no weather request removes the
location.

## Amendment (2026-12-01): the request asks for three more days

CEL-I-022 (the author chose variant B of the weather preview on 2026-12-01).
Decision 2 named the fields of the one request; they are now `temperature_2m`,
`weather_code` and `is_day` for the current reading, plus
`daily=weather_code,temperature_2m_max,temperature_2m_min`, `forecast_days=4`
and `timezone=auto` for the three days after today. The request still carries
the rounded coordinates and nothing about the person or the machine:
`timezone=auto` asks the service to cut the days at the place's own midnight,
which it derives from those coordinates. It is still one request per reading,
to the same host, under the same bounds, pauses and `curl` options. A forecast
with a missing or impossible day is absent and never costs the current reading.
The worker now publishes the place as soon as it has one, with or without a
reading, so the Reloj page can tell "no place" from "no fresh reading" (a worker that
could not start still reads as no place); this changes what the shell shows
and nothing it sends.

## Amendment (2026-12-01, second): the place is picked on the Island

CEL-I-023 (the author asked on 2026-12-01 to set the weather's place from the
shell instead of from `shell.json`; preview approved the same day). This meets
the first "Revisit when" condition, a location picker, and changes Decisions 1
and 2 and the "no picker" consequence as follows.

- **A second request, for a name.** The Clock page's place field sends one
  request to `geocoding-api.open-meteo.com` (the weather's provider) with the
  name the person typed, and nothing else: the name percent-encoded, a count
  of five, the answer's language and the format. It goes out only when the
  person presses Enter on the field, never while typing and never at start. The
  reply is bounded to 64 KiB (a place carries its postcodes) and checked; one
  search is out at a time, and of a burst only the last is asked. Same `curl`
  options, same hard limit, no `.curlrc`. Tests and the smoke still never reach
  the network.
- **The place is still the author's choice.** The picker lists up to five
  places with their region and country and keeps the one the author picks; the
  shell still never works out where the person is (no IP lookup, no GeoClue, no
  time zone guess). Nothing is sent to find a place the author did not type.
- **The shell writes `shell.json`.** Picking or removing a place writes the
  `weather` key with the settings writer that the other Island controls use
  (the rest of the file is kept); hand edits keep working.
- **Logs.** What was typed and what was found are not logged: the debug forms
  of the search worker's handle and answers carry only counts.
- Consequence: a user can set the place without knowing its coordinates.
  Typing is the only thing that reaches the geocoding host, and only on Enter.
