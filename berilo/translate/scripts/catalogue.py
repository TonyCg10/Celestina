#!/usr/bin/env python3
"""Writes the model catalogue Berilo ships: names, sizes and SHA-256 of Firefox's translation models.

Reads the list of records from Firefox remote settings (`translations-models`),
never a model. Takes, for each pair of languages, the newest release that
desktop Firefox offers, and refuses a record that does not look like one.

Usage: catalogue.py [--input SAVED.json] [--date YYYY-MM-DD]

The result is `third-party/models/catalogue.tsv`; read its diff before
committing it.
"""

from __future__ import annotations

import argparse
import datetime
import json
import re
import sys
import urllib.request
from pathlib import Path

SOURCE = (
    "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/"
    "translations-models/changeset?_expected=0"
)
OUTPUT = Path(__file__).resolve().parents[1] / "third-party/models/catalogue.tsv"
PREFIX = "main-workspace/translations-models/"
MOST_BYTES = 8 * 1024 * 1024
# The newest major version the vendored engine reads (Firefox's own limit).
MAJOR_MOST = 2
# Records for every desktop release; the other filters name Android or a test channel.
FILTERS = {"", "env.appinfo.OS != 'Android' || env.channel != 'release'"}
KINDS = ("model", "lex", "vocab", "srcvocab", "trgvocab")
WHOLE = ({"model", "lex", "vocab"}, {"model", "lex", "srcvocab", "trgvocab"})
SHAPES = {
    "fromLang": r"[a-z]{2,3}(-[A-Z][a-z]{3})?",
    "toLang": r"[a-z]{2,3}(-[A-Z][a-z]{3})?",
    "name": r"[A-Za-z0-9._-]{1,80}",
}
# Largest file taken; Berilo's own reader has the same bound.
FILE_MOST = 128 * 1024 * 1024


def read(path: Path | None) -> dict:
    if path:
        raw = path.read_bytes()
    else:
        request = urllib.request.Request(SOURCE, headers={"User-Agent": "catalogue"})
        with urllib.request.urlopen(request, timeout=60) as answer:
            raw = answer.read(MOST_BYTES + 1)
    if len(raw) > MOST_BYTES:
        sys.exit("the list is larger than expected")
    return json.loads(raw)


def checked(record: dict) -> tuple[str, int, str, str]:
    """The name, size, SHA-256 and place of a record's file."""
    for field, shape in SHAPES.items():
        if not re.fullmatch(shape, record[field]):
            sys.exit(f"record {record['id']}: unexpected {field}")
    file = record["attachment"]
    place = file["location"].removeprefix(PREFIX)
    good = (
        re.fullmatch(r"[0-9a-f]{64}", file["hash"])
        and re.fullmatch(r"[A-Za-z0-9-]+\.(bin|spm)", place)
        and isinstance(file["size"], int)
        and 0 < file["size"] <= FILE_MOST
    )
    if not good:
        sys.exit(f"record {record['id']}: unexpected file")
    return record["name"], file["size"], file["hash"], place


def newest(records: list[dict]) -> dict[tuple[str, str], tuple[str, dict[str, dict]]]:
    """For each pair of languages its newest whole release."""
    releases: dict[tuple[str, str, tuple[int, int]], dict[str, dict]] = {}
    for record in records:
        version = re.fullmatch(r"(\d+)\.(\d+)", record["version"])
        if not version or (record.get("filter_expression") or "") not in FILTERS:
            continue
        number = (int(version[1]), int(version[2]))
        if number[0] > MAJOR_MOST or record["fileType"] not in KINDS:
            continue
        files = releases.setdefault((record["fromLang"], record["toLang"], number), {})
        if record["fileType"] in files:
            sys.exit(f"record {record['id']}: a second file of its kind")
        files[record["fileType"]] = record
    chosen = {}
    for (source, target, number), files in sorted(releases.items()):
        if set(files) in WHOLE:
            chosen[source, target] = (f"{number[0]}.{number[1]}", files)
    return chosen


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path)
    parser.add_argument("--date", default=datetime.date.today().isoformat())
    args = parser.parse_args()
    listing = read(args.input)
    changed = datetime.datetime.fromtimestamp(listing["timestamp"] / 1000, datetime.UTC)
    lines = [
        "# Firefox's translation models: what Berilo may download. No model is here.",
        f"# Source: {SOURCE}",
        f"# Read {args.date}; the list last changed {changed:%Y-%m-%d} ({listing['timestamp']}).",
        "# The models are distributed by Mozilla under the MPL-2.0 (LICENSE beside this file).",
        "# Written by berilo/translate/scripts/catalogue.py; do not edit.",
        "# from\tto\tversion\tkind\tname\tsize\tsha256\tplace",
    ]
    pairs = newest(listing["changes"])
    for (source, target), (version, files) in pairs.items():
        for kind in KINDS:
            if kind in files:
                parts = (source, target, version, kind, *checked(files[kind]))
                lines.append("\t".join(map(str, parts)))
    OUTPUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(pairs)} pairs, {OUTPUT.stat().st_size} bytes")


if __name__ == "__main__":
    main()
