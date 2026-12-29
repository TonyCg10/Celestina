#!/usr/bin/env python3
"""Test pinentry for the vault tests: answers GETPIN with the password in
$HOME/pin (or cancels without one). Test data only."""

import os
import sys

pin = None
path = os.path.join(os.environ.get("HOME", "/nonexistent"), "pin")
if path and os.path.exists(path):
    with open(path) as f:
        pin = f.read().strip()
print("OK", flush=True)
for line in sys.stdin:
    cmd = line.split(" ", 1)[0].strip()
    if cmd == "GETPIN":
        if pin is None:
            print("ERR 83886179 cancelled", flush=True)
        else:
            print("D " + pin.replace("%", "%25"), flush=True)
            print("OK", flush=True)
    elif cmd == "BYE":
        print("OK", flush=True)
        break
    else:
        print("OK", flush=True)
