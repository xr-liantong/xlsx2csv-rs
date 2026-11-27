#!/usr/bin/env python3
"""Dump `U+XXXX<TAB>hexbytes` for every BMP code point CPython can encode.

The Rust twin is `examples/codec_dump.rs`; diffing the two files shows every
code point where the port and CPython disagree for a given codec name.

    python3 tools/codec_dump.py gbk > /tmp/py_gbk.txt
    cargo run --release --example codec_dump -- gbk > /tmp/rs_gbk.txt
    diff /tmp/py_gbk.txt /tmp/rs_gbk.txt
"""

import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: codec_dump.py <codec>", file=sys.stderr)
        return 2
    name = sys.argv[1]
    try:
        "".encode(name)
    except LookupError:
        print(f"unknown encoding: {name}", file=sys.stderr)
        return 2
    out = sys.stdout
    for cp in range(0x11000):
        ch = chr(cp)
        try:
            data = ch.encode(name)
        except (UnicodeEncodeError, LookupError):
            continue
        out.write(f"U+{cp:04X}\t{data.hex()}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
