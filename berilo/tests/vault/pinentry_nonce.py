#!/usr/bin/env python3
"""Test pinentry for the vault harness's nonce case: like berilo-pinentry it
asks the running Berilo's channel whether its nonce may prompt, and cancels
on a no. Each answer is appended to $HOME/asks ("yes" or "no"). The first
prompt after $HOME/wrong-first exists gets a wrong password (the file is
removed), later ones the password in $HOME/pin. Test data only."""

import os
import socket
import sys

home = os.environ.get("HOME", "/nonexistent")
nonce = os.environ.get("PINENTRY_USER_DATA", "")


def allowed():
    run = os.environ.get("XDG_RUNTIME_DIR")
    if not nonce or not run:
        return False
    try:
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(2)
            s.connect(os.path.join(run, "berilo", "instancia"))
            s.sendall(("pin " + nonce + "\n").encode())
            reply = s.makefile().readline()
    except OSError:
        return False
    return reply.startswith("si ")


def note(answer):
    with open(os.path.join(home, "asks"), "a") as f:
        f.write(answer + "\n")


print("OK", flush=True)
for line in sys.stdin:
    cmd = line.split(" ", 1)[0].strip()
    if cmd == "GETPIN":
        if not allowed():
            note("no")
            print("ERR 83886179 cancelled", flush=True)
            continue
        note("yes")
        wrong = os.path.join(home, "wrong-first")
        if os.path.exists(wrong):
            os.remove(wrong)
            pin = "not-the-password"
        else:
            with open(os.path.join(home, "pin")) as f:
                pin = f.read().strip()
        print("D " + pin.replace("%", "%25"), flush=True)
        print("OK", flush=True)
    elif cmd == "BYE":
        print("OK", flush=True)
        break
    else:
        print("OK", flush=True)
