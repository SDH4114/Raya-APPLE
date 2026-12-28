#!/usr/bin/env python3
"""Draws Raya's mark, the same disc as `orb` in crates/app/src/window.rs, into crates/app/icons: python3 scripts/icons.py (macOS)."""

import math
import struct
import subprocess
import tempfile
import zlib
from pathlib import Path

OUT = Path(__file__).parent.parent / "crates/app/icons"


BLUE, WHITE = (31, 99, 255), (255, 255, 255)


def mark(size: int, is_tile: bool) -> bytes:
    """RGBA rows, each with PNG's filter byte in front. macOS wants its icons on a tile."""
    half = size / 2
    rows = bytearray()

    def inside(distance: float, radius: float) -> float:
        return max(0.0, min(1.0, (radius - distance) * half + 0.5))

    for y in range(size):
        rows.append(0)
        for x in range(size):
            dx, dy = (x + 0.5) / half - 1, (y + 0.5) / half - 1
            scale = 0.5 if is_tile else 0.98
            disc = inside(math.hypot(dx, dy), scale)
            dot = inside(math.hypot(dx + 0.31 * scale, dy + 0.31 * scale), 0.31 * scale)
            if is_tile:
                shape, light = inside((abs(dx) ** 5 + abs(dy) ** 5) ** 0.2, 0.805), disc * (1 - dot)
            else:
                shape, light = disc, dot
            rows += bytes(round(b + (w - b) * light) for b, w in zip(BLUE, WHITE, strict=True))
            rows.append(round(shape * 255))
    return bytes(rows)


def png(size: int, is_tile: bool = False) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(mark(size, is_tile), 9)) + chunk(b"IEND", b"")


def main() -> None:
    OUT.mkdir(exist_ok=True)
    (OUT / "raya.png").write_bytes(png(256))
    # Windows: PNG pictures in an ICO, which it reads since Vista.
    pictures = [(size, png(size)) for size in (16, 32, 48, 256)]
    at = 6 + 16 * len(pictures)
    directory = b""
    for size, data in pictures:
        directory += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    (OUT / "raya.ico").write_bytes(struct.pack("<HHH", 0, 1, len(pictures)) + directory + b"".join(d for _, d in pictures))
    with tempfile.TemporaryDirectory(suffix=".iconset") as folder:
        for size in (16, 32, 128, 256, 512):
            Path(folder, f"icon_{size}x{size}.png").write_bytes(png(size, is_tile=True))
            Path(folder, f"icon_{size}x{size}@2x.png").write_bytes(png(size * 2, is_tile=True))
        subprocess.run(["iconutil", "-c", "icns", "-o", str(OUT / "raya.icns"), folder], check=True)


main()
