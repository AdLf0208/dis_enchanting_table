#!/usr/bin/env python3
"""Prove the screen's drawn cost text from two menu frames.

The cost under the book slot is drawn text, and `ctl screen` exposes no drawn
text, so the value is proved from the exported frame instead:

1. the carried GUI texture's slot-interior colour (0x45327f) is located in the
   frame; its 9-column x 4-row grid gives the GUI scale and the menu origin
   (the panel is 176 x 166 GUI pixels, drawn at `event.origin`);
2. the cost-text region is `origin + (8, 68)`, 72 x 4 GUI pixels (the top rows
   of the glyphs; the vanilla inventory label below is left out);
3. frame A and frame B are two shots of the *same open menu* taken with
   different configured costs (`experience_cost` 25 then 30, reloaded live):
   the pixels inside the region must differ between the frames -- the drawn
   string followed the config -- while everything else may only differ
   outside it (progress counters, the world).

Prints machine-readable lines for the e2e's SELFTEST inversion:

    frame: WxH scale=S origin=(X,Y)
    cost-region=(x0,y0)-(x1,y1)
    cost-pixels: frame-a=N frame-b=M
    drawn-cost-diff=WxH@x,y cost-a=<a> cost-b=<b>

Exit 0 when the drawn cost region changed between the frames, 1 otherwise,
2 on a decode/usage error.
"""
import struct
import sys
import zlib

SLOT = bytes((0x45, 0x32, 0x7F))     # the texture's inventory-slot interior
TEXT = bytes((0x40, 0x40, 0x40))     # our text argb 0xFF404040
PANEL = (176, 166)                   # the menu's GUI size in GUI pixels
SLOT_LEFT, SLOT_TOP = 8, 84          # the slot grid's first interior texel
SLOT_RIGHT = 167                    # last column's interior right texel
COST_AT = (8, 68)                    # cost text position, GUI pixels
COST_SIZE = (72, 7)                  # the glyph rows; the inventory label below is constant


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
    x0, y0 = ox + COST_AT[0] * scale, oy + COST_AT[1] * scale
    return x0, y0, x0 + COST_SIZE[0] * scale, y0 + COST_SIZE[1] * scale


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


def check(path_a, path_b, cost_a, cost_b):
    wa, ha, rows_a = decode(path_a)
    wb, hb, rows_b = decode(path_b)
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
    print(f"cost-region=({box[0]},{box[1]})-({box[2]},{box[3]})")
    print(f"cost-pixels: frame-a={pixels_a} frame-b={pixels_b}")
    if diff is None:
        print(f"drawn-cost-diff=none cost-a={cost_a} cost-b={cost_b}")
        print("FAIL: the cost text did not change when the configured cost did")
        return 1
    x0, y0, x1, y1 = diff
    print(f"drawn-cost-diff={x1 - x0 + 1}x{y1 - y0 + 1}@{x0},{y0} cost-a={cost_a} cost-b={cost_b}")
    if (y1 - y0 + 1) > 9 * scale:
        print(f"FAIL: the changed pixels span {y1 - y0 + 1} rows, more than one text line")
        return 1
    return 0


def self_test():
    """A synthetic pair: the same panel and slot grid, one changed digit."""
    scale = 2
    w, h = 640, 480
    ox, oy = (w - PANEL[0] * scale) // 2, (h - PANEL[1] * scale) // 2

    def frame(text_rows):
        rows = [bytearray(b"\x10\x10\x10" * w) for _ in range(h)]
        for gy in range(4):  # the 9-column slot grid
            for gx in range(9):
                for y in range(16 * scale):
                    for x in range(16 * scale):
                        px = ox + (SLOT_LEFT + gx * 18) * scale + x
                        py = oy + (SLOT_TOP + gy * 18) * scale + y
                        rows[py][px * 3:px * 3 + 3] = SLOT
        for gy, glyph in enumerate(text_rows):  # two 6x7 "digits"
            for gx, on in enumerate(glyph):
                if on:
                    for y in range(scale):
                        for x in range(scale):
                            px = ox + (COST_AT[0] + gx) * scale + x
                            py = oy + (COST_AT[1] + gy) * scale + y
                            rows[py][px * 3:px * 3 + 3] = TEXT
        return bytes(r for row in rows for r in row), w, h

    def write(path, text_rows):
        raw, width, height = frame(text_rows)
        stride = width * 3
        scan = b"".join(b"\x00" + raw[y * stride:(y + 1) * stride] for y in range(height))

        def chunk(kind, body):
            return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

        png = (b"\x89PNG\r\n\x1a\n"
               + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
               + chunk(b"IDAT", zlib.compress(scan))
               + chunk(b"IEND", b""))
        open(path, "wb").write(png)

    digit_a = [[1, 1, 0], [0, 1, 1], [1, 1, 0], [0, 0, 1], [1, 1, 0], [0, 0, 1], [1, 1, 0]]
    same = [[0, 1, 1], [1, 0, 1], [1, 0, 1], [1, 0, 1], [1, 0, 1], [1, 0, 1], [0, 1, 1]]
    import os
    base = "/tmp/opencode"
    os.makedirs(base, exist_ok=True)
    path_a, path_b, path_c = (os.path.join(base, f"cost-self-{n}.png") for n in "abc")
    write(path_a, digit_a)
    write(path_b, same)
    if check(path_a, path_b, "25", "30") != 0:
        raise SystemExit("self-test: a changed text region was not detected")
    write(path_c, digit_a)
    if check(path_a, path_c, "25", "25") != 1:
        raise SystemExit("self-test: an unchanged text region was not refused")
    for path in (path_a, path_b, path_c):
        os.remove(path)
    print("self-test PASS: a changed text region passes, an unchanged one fails")


def main():
    args = sys.argv[1:]
    if args == ["--self-test"]:
        self_test()
        return
    if len(args) != 4:
        raise SystemExit("usage: cost_text_check.py FRAME_A FRAME_B COST_A COST_B | --self-test")
    raise SystemExit(check(args[0], args[1], args[2], args[3]))


if __name__ == "__main__":
    main()
