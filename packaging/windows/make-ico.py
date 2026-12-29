#!/usr/bin/env python3
"""Puts PNGs into one .ico, as they are: make-ico.py out.ico 16.png 32.png ..."""
import struct
import sys

out, *files = sys.argv[1:]
pngs = [open(f, "rb").read() for f in files]
at = 6 + 16 * len(pngs)
head = struct.pack("<HHH", 0, 1, len(pngs))
for png in pngs:
    width, height = struct.unpack(">II", png[16:24])
    # A side of 256 is written as 0.
    head += struct.pack("<BBBBHHII", width % 256, height % 256, 0, 0, 1, 32, len(png), at)
    at += len(png)
with open(out, "wb") as f:
    f.write(head + b"".join(pngs))
