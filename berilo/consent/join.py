#!/usr/bin/env python3
"""Join Consent-O-Matic's rule files, byte for byte, into `third-party/consent-o-matic/rules.js`.

    join.py CHECKOUT

CHECKOUT is a clean checkout of the pinned commit (PROVENANCE.txt). Writes
`rules.js` and `SHA256SUMS`; the package's tests check both. Each rule file
sits between two marker lines with its exact bytes, so a file's SHA-256 is
still the upstream one and an update shows as a readable diff. The join is
code with the repository's language marker because the rules match page text
in many languages. Reads the files as data and runs nothing of the checkout.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import sys

TARGET = Path(__file__).resolve().parent / "third-party" / "consent-o-matic"
ENGINE = ("Action", "CMP", "Consent", "ConsentEngine", "Detector", "Matcher", "Tools")
HEAD = (
    "// Consent-O-Matic's rules at the pinned commit, each file's bytes unchanged between its markers; "
    "written by berilo/consent/join.py (MIT, see LICENSE).\n"
    "// language-contract: allow-non-english\n"
    "[\n"
)
OPEN = "// >>> {}\n"
CLOSE = "\n,// <<<\n"


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    checkout = Path(sys.argv[1])
    sums: dict[str, str] = {}
    joined = [HEAD]
    for path in sorted((checkout / "rules").glob("*.json"), key=lambda p: p.name):
        raw = path.read_bytes()
        text = raw.decode("utf-8")
        json.loads(text)
        if "// >>> " in text or "// <<<" in text:
            print(f"{path.name}: holds a marker", file=sys.stderr)
            return 1
        name = f"rules/{path.name}"
        sums[name] = hashlib.sha256(raw).hexdigest()
        joined += [OPEN.format(name), text, CLOSE]
    joined.append("]\n")
    (TARGET / "rules.js").write_bytes("".join(joined).encode("utf-8"))
    for name in ["LICENSE", "rules-list.json", *(f"Extension/{part}.js" for part in ENGINE)]:
        raw = (checkout / name).read_bytes()
        sums[name] = hashlib.sha256(raw).hexdigest()
        (TARGET / name).parent.mkdir(parents=True, exist_ok=True)
        (TARGET / name).write_bytes(raw)
    lines = (f"{digest}  {name}\n" for name, digest in sorted(sums.items()))
    (TARGET / "SHA256SUMS").write_text("".join(lines), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
