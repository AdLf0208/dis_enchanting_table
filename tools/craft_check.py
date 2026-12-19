#!/usr/bin/env python3
"""Craft this port's carried shaped recipe in a real crafting table.

Called by tools/e2e.sh with the open game's control socket, the ctl binary and
the crafting table's block position. Uses the harness's crafting grid
(`ctl screen`: slots 100-108 row-major, result 200), gives the ingredients, and
asserts:

1. the carried `data/disenchanting_table/recipe/disenchanting_table.json`
   (`" L " / "D#D" / "###"` = 1 lapis, 2 diamonds, 4 obsidian) crafts exactly
   1 `disenchanting_table:disenchanting_table`, the crafted stack reaches the
   inventory, and every ingredient is consumed (inventory counts 0, grid empty);
2. the missing-lapis counterfactual (the same grid without the lapis) crafts
   nothing.

The table is replaced before each case, so a failed/untaken result cannot leak
into the next grid. Prints machine-readable `recipe-*=` lines for the e2e's
SELFTEST inversion and exits 1 with the observed values on the first mismatch.
"""
import json
import subprocess
import sys

TABLE = "disenchanting_table:disenchanting_table"
# The recipe's pattern, row-major over the grid: each item -> its cells.
CELLS = {
    "minecraft:lapis_lazuli": [101],          # " L " row 0, centre
    "minecraft:diamond": [103, 105],          # "D#D" row 1, sides
    "minecraft:obsidian": [104, 106, 107, 108],  # "#" centre + "###" row 2
}


def main():
    sock, ctl, x, y, z = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5]

    def run(*args):
        out = subprocess.run([ctl, "--socket", sock, *args], text=True, capture_output=True)
        try:
            return json.loads(out.stdout)
        except json.JSONDecodeError:
            raise SystemExit(f"ctl {' '.join(args)}: {out.stdout}{out.stderr}")

    def wait(ticks=4):
        run("wait", str(ticks))

    def slots():
        screen = run("screen")
        if "slots" not in screen:
            raise SystemExit(f"no menu is open: {screen}")
        return screen["slots"]

    def find(item):
        for slot in slots():
            if slot.get("item") == item:
                return slot["slot"]
        raise SystemExit(f"missing ingredient {item} in the inventory")

    def result():
        """The result slot's stack, or None: an empty slot has `item: null`."""
        stack = [s for s in slots() if s["slot"] == 200]
        if not stack or not stack[0].get("item"):
            return None
        return stack[0]

    def setup(items):
        try:
            run("close")
        except SystemExit:
            pass
        wait(5)
        # Replace the table so its block entity, and therefore the crafting
        # grid, is fresh for this case.
        run("setblock", x, y, z, "minecraft:air")
        run("setblock", x, y, z, "minecraft:crafting_table")
        wait(2)
        # A server teleport moves the player even while a screen closes.
        print("debug tp:", run("command", f"tp @s {float(x) - 0.5} {y} {float(z) + 0.5}"))
        wait(3)
        run("command", "clear @s")
        for item, count in items:
            run("give", item, str(count))
        wait(3)
        print("debug interact:", run("interact", x, y, z))
        wait(5)

    def place(item, cells):
        src = find(item)
        run("click-slot", str(src))
        wait(1)
        for cell in cells:
            run("click-slot", str(cell), "right")
            wait(1)
        run("click-slot", str(src))
        wait(2)

    failures = []

    # 1. The carried recipe crafts the table and consumes every ingredient.
    setup([(item, len(cells)) for item, cells in CELLS.items()])
    for item, cells in CELLS.items():
        place(item, cells)
    got = result()
    print("recipe ->", json.dumps(got))
    recipe_output = (got or {}).get("item") or "none"
    print(f"recipe-output={recipe_output}")
    if not got or got.get("item") != TABLE or got.get("count") != 1:
        failures.append(f"recipe: expected 1 {TABLE}, got {got}")
    else:
        run("click-slot", "200")
        wait(3)
        dst = next(
            s["slot"] for s in slots() if s["slot"] < 36 and not s.get("item")
        )
        run("click-slot", str(dst))
        wait(3)
        inv = run("inventory")["counts"]
        made = inv.get(TABLE, 0)
        left = {item: inv.get(item, 0) for item in CELLS}
        print(f"inventory after the craft: {TABLE}={made} leftovers={json.dumps(left)}")
        if made != 1:
            failures.append(f"the crafted table reached the inventory as {made}, not 1")
        for item, count in left.items():
            if count != 0:
                failures.append(f"{item} left {count} after the craft, expected 0 (consumed)")
        grid = [s.get("item") for s in slots() if 100 <= s["slot"] <= 108]
        print(f"grid after the craft: {grid}")
        if any(grid):
            failures.append(f"the crafting grid still holds {grid} after the take")

    # 2. Counterfactual: the same grid without the lapis crafts nothing.
    setup([("minecraft:diamond", 2), ("minecraft:obsidian", 4)])
    place("minecraft:diamond", CELLS["minecraft:diamond"])
    place("minecraft:obsidian", CELLS["minecraft:obsidian"])
    control = result()
    print("missing-lapis control ->", json.dumps(control))
    recipe_control = (control or {}).get("item") or "none"
    print(f"recipe-control={recipe_control}")
    if control is not None:
        failures.append(f"the missing-lapis control crafted {control['item']} x{control['count']}")

    run("close")
    wait(3)
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}", file=sys.stderr)
        raise SystemExit(1)
    print(
        "recipe PASS: the shaped 1-lapis/2-diamond/4-obsidian recipe crafts 1 table, "
        "the stack reaches the inventory, every ingredient is consumed, and the "
        "missing-lapis grid crafts nothing"
    )


if __name__ == "__main__":
    main()
