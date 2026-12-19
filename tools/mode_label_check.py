#!/usr/bin/env python3
"""Prove the screen's drawn mode label from two menu frames.

The mode label at `origin + (8, 20)` is drawn text, and `ctl screen` exposes no
drawn text, so the value is proved from the exported frames instead:

1. the carried GUI texture's slot-interior colour (0x45327f) is located in each
   frame; its 9-column x 4-row grid gives the GUI scale and the menu origin
   (the panel is 176 x 166 GUI pixels, drawn at `event.origin`);
2. the label region is `origin + (8, 20)`, 60 x 8 GUI pixels (wide enough for
   AUTOMATIC's nine glyphs, tall enough for the seven glyph rows, and clear of
   the title above at y+6 and of the progress digits at x+120);
3. frame A and frame B are two shots of the *same open menu* taken in different
   modes (`automatic_disenchanting` true then false, reloaded live): the pixels
   inside the region must differ between the frames -- the drawn string
   followed the mode -- and the AUTOMATIC frame must have strictly more text
   pixels than the MANUAL one (nine glyphs against six).

Prints machine-readable lines for the e2e's SELFTEST inversion:

    frame: WxH scale=S origin=(X,Y)
    label-region=(x0,y0)-(x1,y1)
    label-pixels: automatic=N manual=M
    mode-label-diff=WxH@x,y automatic-text=N manual-text=M

Exit 0 when the drawn label region changed and the automatic frame carries more
text, 1 otherwise, 2 on a decode/usage error.
"""
import struct
import sys
import zlib

SLOT = bytes((0x45, 0x32, 0x7F))     # the texture's inventory-slot interior
TEXT = bytes((0x40, 0x40, 0x40))     # our text argb 0xFF404040
PANEL = (176, 166)                   # the menu's GUI size in GUI pixels
SLOT_LEFT, SLOT_TOP = 8, 84          # the slot grid's first interior texel
SLOT_RIGHT = 167                    # last column's interior right texel
LABEL_AT = (8, 20)                   # mode label position, GUI pixels
LABEL_SIZE = (60, 8)                 # nine glyphs of 6 px; seven glyph rows + 1


def decode(path):
    """A PNG as (width, height, rows of RGB bytes). 8-bit, non-interlaced."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{path}: not a PNG")
    pos, idat, w, h, depth, ct = 8, b"", 0, 0, 0, 0
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            w, h, depth, ct = struct.unpack(">IIBB", chunk[:10])
        elif kind == b"IDAT":
            idat += chunk
        pos += 12 + length
    if depth != 8 or ct not in (0, 2, 4, 6):
        raise SystemExit(f"{path}: unsupported PNG (depth {depth}, colour type {ct})")
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[ct]
    raw = zlib.decompress(idat)
    stride = w * channels
    rows, prev, i = [], bytearray(stride), 0
    for _ in range(h):
        flt = raw[i]
        i += 1
        line = bytearray(raw[i:i + stride])
        i += stride
        for x in range(stride):
            a = line[x - channels] if x >= channels else 0
            b = prev[x]
            c = prev[x - channels] if x >= channels else 0
            if flt == 1:
                line[x] = (line[x] + a) & 0xFF
            elif flt == 2:
                line[x] = (line[x] + b) & 0xFF
            elif flt == 3:
                line[x] = (line[x] + ((a + b) >> 1)) & 0xFF
            elif flt == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else (b if pb <= pc else c))) & 0xFF
        if channels == 3:
            rows.append(bytes(line))
        else:  # keep the first three channels of every pixel
            rows.append(bytes(b for x in range(w) for b in line[x * channels:x * channels + 3]))
        prev = line
    return w, h, rows


def runs(positions):
    """Contiguous runs of sorted ints as (start, end) pairs."""
    out = []
    for p in positions:
        if out and p == out[-1][1] + 1:
            out[-1] = (out[-1][0], p)
        else:
            out.append((p, p))
    return out


def locate(w, h, rows):
    """(scale, origin_x, origin_y) from the carried texture's slot grid."""
    xs, ys = set(), set()
    for y, row in enumerate(rows):
        start = 0
        while (x := row.find(SLOT, start * 3)) != -1:
            xs.add(x // 3)
            ys.add(y)
            start = x // 3 + 1
    if not xs:
        raise SystemExit("the carried GUI texture is not in the frame (no 45327f pixels)")
    columns = runs(sorted(xs))
    widths = {b - a + 1 for a, b in columns}
    if len(widths) != 1:
        raise SystemExit(f"slot columns have mixed widths {sorted(widths)}")
    scale = widths.pop() // 16
    if scale < 1 or (max(xs) - min(xs) + 1) != (SLOT_RIGHT - SLOT_LEFT + 1) * scale:
        raise SystemExit(f"slot grid does not span 9 columns at scale {scale}")
    origin_x, origin_y = min(xs) - SLOT_LEFT * scale, min(ys) - SLOT_TOP * scale
    want_x, want_y = (w - PANEL[0] * scale) / 2, (h - PANEL[1] * scale) / 2
    if abs(origin_x - want_x) > scale + 1 or abs(origin_y - want_y) > scale + 1:
        raise SystemExit(
            f"menu not centred: origin ({origin_x},{origin_y}) vs ({want_x},{want_y}) at scale {scale}")
    return scale, origin_x, origin_y


def region(scale, ox, oy):
    x0, y0 = ox + LABEL_AT[0] * scale, oy + LABEL_AT[1] * scale
    return x0, y0, x0 + LABEL_SIZE[0] * scale, y0 + LABEL_SIZE[1] * scale


def crop(rows, box):
    x0, y0, x1, y1 = box
    return [rows[y][x0 * 3:x1 * 3] for y in range(y0, y1)]


def count(rows, box, colour):
    x0, y0, x1, y1 = box
    return sum(rows[y][x * 3:x * 3 + 3] == colour for y in range(y0, y1) for x in range(x0, x1))


def diff_bbox(crop_a, crop_b):
    xs, ys = [], []
    for y, (line_a, line_b) in enumerate(zip(crop_a, crop_b)):
        for x in range(len(line_a) // 3):
            if line_a[x * 3:x * 3 + 3] != line_b[x * 3:x * 3 + 3]:
                xs.append(x)
                ys.append(y)
    if not xs:
        return None
    return min(xs), min(ys), max(xs), max(ys)


def check(path_auto, path_manual):
    wa, ha, rows_a = decode(path_auto)
    wb, hb, rows_b = decode(path_manual)
    if (wa, ha) != (wb, hb):
        raise SystemExit(f"frames differ in size: {wa}x{ha} vs {wb}x{hb}")
    scale, ox, oy = locate(wa, ha, rows_a)
    scale_b, ox_b, oy_b = locate(wb, hb, rows_b)
    if (scale_b, ox_b, oy_b) != (scale, ox, oy):
        raise SystemExit(f"menu moved between frames: {(scale, ox, oy)} vs {(scale_b, ox_b, oy_b)}")
    box = region(scale, ox, oy)
    crop_a, crop_b = crop(rows_a, box), crop(rows_b, box)
    pixels_a, pixels_b = count(rows_a, box, TEXT), count(rows_b, box, TEXT)
    diff = diff_bbox(crop_a, crop_b)
    print(f"frame: {wa}x{ha} scale={scale} origin=({ox},{oy})")
    print(f"label-region=({box[0]},{box[1]})-({box[2]},{box[3]})")
    print(f"label-pixels: automatic={pixels_a} manual={pixels_b}")
    if diff is None:
        print(f"mode-label-diff=none automatic-text={pixels_a} manual-text={pixels_b}")
        print("FAIL: the mode label did not change when the mode did")
        return 1
    x0, y0, x1, y1 = diff
    print(f"mode-label-diff={x1 - x0 + 1}x{y1 - y0 + 1}@{x0},{y0} "
          f"automatic-text={pixels_a} manual-text={pixels_b}")
    if pixels_a <= pixels_b:
        print(f"FAIL: the automatic frame has {pixels_a} text pixels, not more than "
              f"the manual frame's {pixels_b}")
        return 1
    return 0


def self_test():
    """A synthetic pair: the same panel and slot grid, six glyphs against nine."""
    scale = 2
    w, h = 640, 480
    ox, oy = (w - PANEL[0] * scale) // 2, (h - PANEL[1] * scale) // 2

    def frame(glyphs):
        rows = [bytearray(b"\x10\x10\x10" * w) for _ in range(h)]
        for gy in range(4):  # the 9-column slot grid
            for gx in range(9):
                for y in range(16 * scale):
                    for x in range(16 * scale):
                        px = ox + (SLOT_LEFT + gx * 18) * scale + x
                        py = oy + (SLOT_TOP + gy * 18) * scale + y
                        rows[py][px * 3:px * 3 + 3] = SLOT
        for gx, on in enumerate(glyphs):  # a filled 5x7 glyph per column
            if not on:
                continue
            for gy in range(7):
                for x in range(5 * scale):
                    for y in range(scale):
                        px = ox + (LABEL_AT[0] + gx * 6) * scale + x
                        py = oy + (LABEL_AT[1] + gy) * scale + y
                        rows[py][px * 3:px * 3 + 3] = TEXT
        return bytes(r for row in rows for r in row), w, h

    def write(path, glyphs):
        raw, width, height = frame(glyphs)
        stride = width * 3
        scan = b"".join(b"\x00" + raw[y * stride:(y + 1) * stride] for y in range(height))

        def chunk(kind, body):
            return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

        png = (b"\x89PNG\r\n\x1a\n"
               + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
               + chunk(b"IDAT", zlib.compress(scan))
               + chunk(b"IEND", b""))
        open(path, "wb").write(png)

    manual = [1, 1, 1, 1, 1, 1]
    automatic = [1, 1, 1, 1, 1, 1, 1, 1, 1]
    import os
    base = "/tmp/opencode"
    os.makedirs(base, exist_ok=True)
    path_a, path_b, path_c = (os.path.join(base, f"label-self-{n}.png") for n in "abc")
    write(path_a, automatic)
    write(path_b, manual)
    if check(path_a, path_b) != 0:
        raise SystemExit("self-test: a changed label region was not detected")
    write(path_c, manual)
    if check(path_b, path_c) != 1:
        raise SystemExit("self-test: an unchanged label region was not refused")
    for path in (path_a, path_b, path_c):
        os.remove(path)
    print("self-test PASS: a changed label passes, an unchanged one fails")


def main():
    args = sys.argv[1:]
    if args == ["--self-test"]:
        self_test()
        return
    if len(args) != 2:
        raise SystemExit("usage: mode_label_check.py FRAME_AUTOMATIC FRAME_MANUAL | --self-test")
    raise SystemExit(check(args[0], args[1]))


if __name__ == "__main__":
    main()
