#!/usr/bin/env python3
"""Test pinentry for the vault harness's own-password cases: each GETPIN takes
the first line left in $HOME/answers ("-", or none left, cancels; "!" is the
button for the master password) and appends
"<prompt>|<error>" to $HOME/prompts. Test data only."""

import os
import sys

home = os.environ.get("HOME", "/nonexistent")
answers = os.path.join(home, "answers")
said = {"SETPROMPT": "", "SETERROR": ""}


def take():
    with open(answers) as f:
        lines = f.read().splitlines()
    with open(answers, "w") as f:
        f.writelines(line + "\n" for line in lines[1:])
    return lines[0] if lines else "-"


print("OK", flush=True)
for line in sys.stdin:
    cmd, _, arg = line.rstrip("\n").partition(" ")
    if cmd == "GETPIN":
        with open(os.path.join(home, "prompts"), "a") as f:
            f.write(said["SETPROMPT"] + "|" + said["SETERROR"] + "\n")
        pin = take()
        if pin == "-":
            print("ERR 83886179 cancelled", flush=True)
        elif pin == "!":
            print("ERR 83886194 Not confirmed", flush=True)
        else:
            print("D " + pin.replace("%", "%25"), flush=True)
            print("OK", flush=True)
    elif cmd == "BYE":
        print("OK", flush=True)
        break
    else:
        if cmd in said:
            said[cmd] = arg
        print("OK", flush=True)
