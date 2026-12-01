#!/usr/bin/env python3
# A virtual pointer for the `keymap` smoke phase (CEL-D-033): the raw Wayland
# wire protocol, stdlib only, run as `python3 -I`.
#
# usage: vptr.py STEP... ; steps: move X Y | click BUTTON | sleep SECONDS
#
# `EXT=WxH` is the output's logical size, the extent of the absolute motion.
# BUTTON is `back` or `forward`, which niri's `MouseBack` and `MouseForward`
# binds name. A click happens where the pointer is.
#
# It moves a pointer and presses its buttons, so it refuses to run outside a
# nest (status 97): the display, the niri socket and the session bus must all
# differ from the host's, which the caller records in `CEL_NEST_HOST_WAYLAND`,
# `CEL_NEST_HOST_NIRI`, `CEL_NEST_HOST_BUS` and `CEL_NEST_HOST_RUNTIME`, and
# the niri that owns `NIRI_SOCKET` must be one `dev-session.sh` started.
#
# Trimmed from the nest kit of CEL-D-031.

import os
import socket
import struct
import sys
import time

REFUSED = 97
BUTTONS = {"forward": 0x114, "back": 0x116}
MANAGER = "zwlr_virtual_pointer_manager_v1"


def refuse(why):
    print(f"vptr: not inside a nest ({why}); refusing", file=sys.stderr)
    sys.exit(REFUSED)


def absolute(display):
    if display.startswith("/"):
        return display
    runtime = os.environ.get("CEL_NEST_HOST_RUNTIME") or os.environ.get("XDG_RUNTIME_DIR", "")
    return os.path.join(runtime, display)


def guard():
    host = os.environ.get("CEL_NEST_HOST_WAYLAND", "")
    display = os.environ.get("WAYLAND_DISPLAY", "")
    niri = os.environ.get("NIRI_SOCKET", "")
    if not host:
        refuse("no host display recorded")
    if not display or absolute(display) == absolute(host):
        refuse("the host's WAYLAND_DISPLAY, or none")
    if niri in ("", os.environ.get("CEL_NEST_HOST_NIRI", "")):
        refuse("the host's NIRI_SOCKET, or none")
    if os.environ.get("DBUS_SESSION_BUS_ADDRESS", "") == os.environ.get("CEL_NEST_HOST_BUS", ""):
        refuse("the host's session bus")
    # niri names its socket `niri.<display>.<pid>.sock`.
    pid = niri.removesuffix(".sock").rsplit(".", 1)[-1]
    try:
        with open(f"/proc/{int(pid)}/cmdline", "rb") as cmdline:
            started_by_us = b"celestina-dev-session" in cmdline.read()
    except (OSError, ValueError):
        started_by_us = False
    if not started_by_us:
        refuse("NIRI_SOCKET is not a dev-session niri")


class Wayland:
    def __init__(self):
        path = os.environ["WAYLAND_DISPLAY"]
        if not path.startswith("/"):
            path = os.path.join(os.environ["XDG_RUNTIME_DIR"], path)
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(10)
        self.sock.connect(path)
        self.next_id = 2
        self.buffer = b""

    def new_id(self):
        self.next_id += 1
        return self.next_id - 1

    def send(self, target, opcode, payload=b""):
        header = struct.pack("<II", target, ((8 + len(payload)) << 16) | opcode)
        self.sock.sendall(header + payload)

    def fill(self, size):
        while len(self.buffer) < size:
            chunk = self.sock.recv(4096)
            if not chunk:
                sys.exit("vptr: the compositor closed the connection")
            self.buffer += chunk

    def read(self):
        self.fill(8)
        target, word = struct.unpack("<II", self.buffer[:8])
        size = word >> 16
        self.fill(size)
        body = self.buffer[8:size]
        self.buffer = self.buffer[size:]
        return target, word & 0xFFFF, body

    def sync(self):
        callback = self.new_id()
        self.send(1, 0, struct.pack("<I", callback))
        while self.read()[0] != callback:
            pass


def wire_string(text):
    data = text.encode() + b"\0"
    return struct.pack("<I", len(data)) + data + b"\0" * (-len(data) % 4)


def milliseconds():
    return int(time.monotonic() * 1000) & 0xFFFFFFFF


def virtual_pointer(wayland):
    """A new virtual pointer, or an exit when the compositor offers none."""
    registry = wayland.new_id()
    wayland.send(1, 1, struct.pack("<I", registry))
    callback = wayland.new_id()
    wayland.send(1, 0, struct.pack("<I", callback))
    found = None
    while True:
        target, opcode, body = wayland.read()
        if target == callback:
            break
        if target == registry and opcode == 0:
            name, length = struct.unpack("<II", body[:8])
            interface = body[8 : 8 + length - 1].decode()
            version = struct.unpack("<I", body[-4:])[0]
            if interface == MANAGER:
                found = (name, version)
    if found is None:
        sys.exit(f"vptr: the compositor offers no {MANAGER}")
    manager = wayland.new_id()
    bind = struct.pack("<I", found[0]) + wire_string(MANAGER)
    wayland.send(registry, 0, bind + struct.pack("<II", min(found[1], 2), manager))
    pointer = wayland.new_id()
    wayland.send(manager, 0, struct.pack("<II", 0, pointer))
    wayland.sync()
    return pointer


def main(steps):
    guard()
    width, height = (int(side) for side in os.environ.get("EXT", "1x1").split("x"))
    wayland = Wayland()
    pointer = virtual_pointer(wayland)

    def frame():
        wayland.send(pointer, 4)
        wayland.sync()

    index = 0
    while index < len(steps):
        step = steps[index]
        if step == "move":
            x, y = int(steps[index + 1]), int(steps[index + 2])
            motion = struct.pack("<IIIII", milliseconds(), x, y, width, height)
            wayland.send(pointer, 1, motion)
            frame()
            index += 3
        elif step == "click":
            button = BUTTONS[steps[index + 1]]
            for state in (1, 0):
                wayland.send(pointer, 2, struct.pack("<III", milliseconds(), button, state))
                frame()
                time.sleep(0.06)
            index += 2
        elif step == "sleep":
            time.sleep(float(steps[index + 1]))
            index += 2
        else:
            sys.exit(f"vptr: unknown step {step}")


if __name__ == "__main__":
    main(sys.argv[1:])
