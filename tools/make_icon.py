"""Builds app.ico from app-icon.png: one frame per size Windows asks for.

Windows picks a frame by size and DPI, so one 1024 px image scaled down would
be soft at 16 px. Each frame is resized in premultiplied alpha (Pillow's RGBa),
so the transparent margin around the tile leaves no light fringe on its edge.
Needs Pillow: pip install pillow
"""

import struct
from io import BytesIO
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "app-icon.png"
OUT = ROOT / "app.ico"
SIZES = (16, 20, 24, 32, 40, 48, 64, 256)


def frames(src):
    """The source at each size, resized in premultiplied alpha."""
    pre = src.convert("RGBa")
    return {s: pre.resize((s, s), Image.Resampling.LANCZOS).convert("RGBA") for s in SIZES}


def dib(im):
    """A 32-bit BGRA bitmap plus its (empty) AND mask, as an ICO frame."""
    w, h = im.size
    header = struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, w * h * 4, 0, 0, 0, 0)
    px = im.load()
    rows = []
    for y in range(h - 1, -1, -1):  # bottom-up
        row = bytearray()
        for x in range(w):
            r, g, b, a = px[x, y]
            row += bytes((b, g, r, a))
        rows.append(bytes(row))
    mask = b"\x00" * (((w + 31) // 32) * 4 * h)
    return header + b"".join(rows) + mask


def png(im):
    buf = BytesIO()
    im.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def build(images):
    blobs = [png(images[s]) if s >= 256 else dib(images[s]) for s in SIZES]
    offset = 6 + 16 * len(SIZES)
    entries = b""
    for s, blob in zip(SIZES, blobs):
        # 0 stands for 256 in a directory entry's width and height.
        entries += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    return struct.pack("<HHH", 0, 1, len(SIZES)) + entries + b"".join(blobs)


def main():
    src = Image.open(SRC).convert("RGBA")
    OUT.write_bytes(build(frames(src)))
    print(f"wrote {OUT.name}: {', '.join(f'{s}x{s}' for s in SIZES)}")


if __name__ == "__main__":
    main()
