#!/usr/bin/env bash
# In-game check for the Dis-Enchanting Table slice 1: the table block, for the
# flat SDK package (`disenchanting_table.hmod`, mod API 0.2).
#
# The package carries the block, its item and the data AND the Rust that runs
# it, so the game must be built against it by the launcher:
#
#   horizon-launcher native-build . --instance <instance> --trust-native-code
#
# and `GAME` must name that build's client. There is no `--dev-mod` leg: the
# package is compiled in, and a content half loaded beside it would be a second
# copy of the same block.
#
# One offscreen creative launch, then in the Overworld on a platform:
#   1. the table places and its block entity reads three empty slots;
#   2. a sharpness-3 diamond sword and a book go into the menu's slots (open
#      the menu, click each slot), and the readout says a click is ready;
#   3. a survival player with 135 points right-clicks: the sword keeps its item
#      with no enchantments, the book slot empties, an enchanted book with
#      sharpness 3 appears in the output slot, and the player has 110 points —
#      exactly the 25-point cost, charged once;
#   4. the output book is taken through the menu;
#   5. controls: an unenchanted item, an enchanted item with no book, and an
#      enchanted item with no experience each dis-enchant nothing and lose
#      nothing; a vanilla enchanting table is untouched;
#   6. the server config: rewriting the written
#      `disenchanting_table-server.toml` to `experience_cost = 30` reloads
#      live (readout `cost=30`) and the next dis-enchant charges exactly 30;
#   7. automatic mode: with `automatic_disenchanting = true` reloaded, a
#      loaded table dis-enchants by itself (zero clicks after the slots are
#      filled) for the nearest player in range, charging exactly the
#      configured cost; with automatic off, or the player out of range,
#      nothing is produced;
#   8. the remaining knobs, each reloaded live: `uses_points = false` with
#      `experience_cost = 2` charges 2 levels (level 9 -> 7, book produced),
#      the points control charges points instead, `requires_experience =
#      false` disenchant at 0 xp for free, and `resets_repair_cost` keeps
#      (false) or clears (true) the stripped sword's repair cost;
#   9. SELFTEST=1 asserts a 2-point charge under the levels config: that
#      must fail (exit 1), naming the observed level drop.
#  10. the hopper path: the container's canPlaceItem applies the same slot
#      rules in automatic mode (a plain stick and an empty enchanted book are
#      refused by both slots, a book lands in the book slot, an enchanted sword
#      in the input slot), so a hopper can no longer fill a slot with anything.
#  11. the carried GUI texture: the menu frame's pixel census counts the
#      texture's inventory-slot interior colour (>= 1000; the plain panel has
#      none), and SELFTEST=1 inverts the census (expects < 1000) so it fails
#      while the texture draws.
#  12. the hopper take gate: with a book in the output slot and a hopper under
#      the table, manual mode leaves the book after 40 ticks; automatic mode
#      (reloaded) lets the hopper take it within 100 ticks (the readout's
#      output empties and the hopper's Items hold it), and SELFTEST=1 expects
#      the manual take so it fails while manual refuses.
#  12b. the hopper push gate: a hopper above the table pushing a valid book is
#      refused in manual mode (the readout's book slot stays empty and the
#      hopper's Items still hold it) and lands in automatic mode (book slot =
#      minecraft:book); the same hopper pushing the same book into a chest
#      lands in manual mode (the gate is the table only). SELFTEST=1 expects
#      the manual push to land, so it fails while the gate refuses it.
#  13. the carried recipe (parity rule): tools/craft_check.py crafts the shaped
#      " L " / "D#D" / "###" recipe (1 lapis, 2 diamonds, 4 obsidian) in a real
#      crafting table, asserts the output id/count, that the stack reaches the
#      inventory and that every ingredient was consumed, and that the same grid
#      without the lapis crafts nothing. SELFTEST=1 expects no output.
#  14. the carried loot table (parity rule): a stone pickaxe breaking the table
#      drops the table itself; a wooden pickaxe drops nothing (the block is in
#      #minecraft:needs_stone_tool). SELFTEST=1 expects the wooden drop.
#  15. the drawn cost text: the same open menu under cost 25 then under cost 30
#      (reloaded live) - tools/cost_text_check.py derives the text region from
#      the carried texture's slot grid and requires the frame pixels there to
#      change (the drawn digits followed the config); SELFTEST=1 expects no
#      change and must fail.
#  16. the drawn mode label: the same open menu under automatic-on then under
#      automatic-off (reloaded live) - tools/mode_label_check.py derives the
#      label region from the same slot grid and requires it to change with the
#      AUTOMATIC frame carrying more text than the MANUAL one (the drawn label
#      followed the mode: the menu declares the two data slots the screen
#      reads); SELFTEST=1 expects no change and must fail.
#  17. the enchanted-book input family (parity rule): a book with two stored
#      enchantments (sharpness 3, unbreaking 2) plus a plain book in the extra
#      slot splits on a click - the input book keeps exactly one of the pair,
#      the output book carries the other, the extra book is spent and exactly
#      25 points are charged - and the same under automatic mode with no click.
#      SELFTEST=1 expects the input book to be consumed whole and must fail
#      naming both lists.
#
# Control leg (CONTROL=1, the default): the same registration checks on a
# launcher build WITHOUT this package — the block id must be unknown, the item
# must not arrive and `/disenchanting_table` must answer no table line, so the
# main run's table can only come from this package. Set CONTROL_GAME to that
# build's client; with CONTROL_GAME unset the leg is skipped with a note
# (CONTROL=0 does the same).
#
# SELFTEST=1 runs the same scenario but asserts the impossible (the hopper's
# plain stick in the input slot, the manual screen under automatic-on, the
# manual hopper take and the manual hopper push): that must fail (exit 1),
# proving the assertions are not vacuous.
#
# NOT RUN at 0.2.0: `horizon-launcher` is not installed in this environment, so
# no game carrying an SDK package can be built here. The 0.1.0 runs are kept as
# historical evidence for the behaviour (notes.md §Migration to the SDK format).
set -euo pipefail
trap 'echo "FAILED at line $LINENO: $BASH_COMMAND" >&2' ERR

CLONE=${CLONE:-$PWD}
PORT=${PORT:-$CLONE}
CTL=${CTL:-$CLONE/ports/_shared/bin/horizon-7ec3f5b/horizon-ctl}   # pin-matched shared ctl
GAME=${GAME:-}                       # a launcher build carrying this package
CONTROL_GAME=${CONTROL_GAME:-}       # a launcher build without it, for the control leg
RES=${RES:-${HORIZON_RES:-/home/adlf/Desktop/horizon/.local/horizon-client/26.3}}
SOCK=${SOCK:-/tmp/opencode/disenchanting_table-e2e.sock}
SELFTEST=${SELFTEST:-0}
CONTROL=${CONTROL:-1}
KEEP=${KEEP:-0}

TABLE=disenchanting_table:disenchanting_table
SWORD=minecraft:diamond_sword
BOOK=minecraft:book
WORLD=DisenchantingTableE2E
CONTROL_WORLD=DisenchantingTableControl

command -v jq >/dev/null || { echo "missing jq (every assertion parses a ctl reply)" >&2; exit 1; }
[ -x "$CTL" ] || { echo "missing horizon-ctl: $CTL" >&2; exit 1; }
[ -n "$GAME" ] || {
    echo "set GAME to a launcher build carrying ports/disenchanting_table:" >&2
    echo "  horizon-launcher native-build $PORT --instance <i> --trust-native-code" >&2
    exit 1
}
[ -x "$GAME" ] || { echo "missing horizon-client: $GAME" >&2; exit 1; }
[ -d "$RES/assets" ] || { echo "missing prepared resources: $RES" >&2; exit 1; }

SCRATCH=$(mktemp -d "${E2E_TMP:-/tmp/opencode}"/disenchanting_table-home.XXXXXX)
export HORIZON_HOME=$SCRATCH/game
export HORIZON_LAUNCHER_HOME=$SCRATCH/launcher
export XDG_DATA_HOME=$SCRATCH/data
export XDG_CONFIG_HOME=$SCRATCH/config
export HORIZON_NO_AUDIO=1
GAME_DIR=$SCRATCH/game
mkdir -p "$(dirname "$SOCK")"
rm -f "$SOCK"
cd "$SCRATCH"

ctl() { "$CTL" --socket "$SOCK" "$@"; }
fail() { echo "FAIL: $*" >&2; exit 1; }
say() { echo "== $* =="; }
count_item() { ctl inventory | jq -r --arg i "$1" '.counts[$i] // 0'; }
# The recent chat as one line: a refused command answers with the command and its
# <--[HERE] marker, then the reason.
reply() { ctl messages 6 | jq -r '.chat[]' | tr '\n' '|'; }

info() { # x y z -> the table's readout line
    ctl chat "/disenchanting_table info $1 $2 $3" >/dev/null
    ctl wait 2 >/dev/null
    ctl messages 6 | jq -r '.chat[]' \
        | grep -m1 -E "^disenchanting_table:[a-z0-9_]+: input=" || true
}
field() { # key [line]
    local line=${2:-$LINE}
    echo "$line" | sed -n "s/.* $1=\([^ ]*\).*/\1/p"
}

# Count the pixels of one exact RGB colour in a PNG (stdlib only: zlib), for
# the carried-GUI-texture census. The frame is an RGBA8 screenshot, so skip
# nothing: every texel is compared by its first three bytes.
count_colour() { # png rrggbb
    python3 - "$1" "$2" <<'PYEOF'
import struct, sys, zlib
path, want = sys.argv[1], bytes.fromhex(sys.argv[2])
data = open(path, 'rb').read()
pos, idat, w, h, depth, ct = 8, b'', 0, 0, 0, 0
while pos < len(data):
    length = struct.unpack('>I', data[pos:pos + 4])[0]
    kind = data[pos + 4:pos + 8]
    chunk = data[pos + 8:pos + 8 + length]
    if kind == b'IHDR':
        w, h, depth, ct = struct.unpack('>IIBB', chunk[:10])
    elif kind == b'IDAT':
        idat += chunk
    pos += 12 + length
assert depth == 8, f'bit depth {depth}'
channels = {0: 1, 2: 3, 4: 2, 6: 4}[ct]
raw = zlib.decompress(idat)
stride = w * channels
prev = bytearray(stride)
count, i = 0, 0
for _ in range(h):
    flt = raw[i]; i += 1
    line = bytearray(raw[i:i + stride]); i += stride
    for x in range(stride):
        a = line[x - channels] if x >= channels else 0
        b = prev[x]
        c = prev[x - channels] if x >= channels else 0
        if flt == 1: line[x] = (line[x] + a) & 0xff
        elif flt == 2: line[x] = (line[x] + b) & 0xff
        elif flt == 3: line[x] = (line[x] + ((a + b) >> 1)) & 0xff
        elif flt == 4:
            pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
            line[x] = (line[x] + (a if pa <= pb and pa <= pc else (b if pb <= pc else c))) & 0xff
    count += sum(1 for x in range(w) if bytes(line[x * channels:x * channels + 3]) == want)
    prev = line
print(count)
PYEOF
}

stand_near() { # x y z
    ctl tp "$1.5" "$(($2 + 1))" "$(($3 + 3)).5" >/dev/null
    ctl look 180 20 >/dev/null
    ctl wait 4 >/dev/null
}

place_table() { # x y z block
    stand_near "$1" "$2" "$3"
    ctl setblock "$1" "$(( $2 - 1 ))" "$3" minecraft:stone >/dev/null
    ctl command "setblock $1 $2 $3 $4" >/dev/null
    ctl wait 4 >/dev/null
    [ "$(ctl block "$1" "$2" "$3" | jq -r '.block // "unknown"')" = "$4" ] \
        || fail "the placed block at $1 $2 $3 is not $4"
}

open_menu() { # x y z
    stand_near "$1" "$2" "$3"
    ctl interact "$1" "$2" "$3" >/dev/null || fail "the click did not open the table menu"
    ctl wait-for screen container --timeout 10 >/dev/null \
        || fail "the table did not open a menu (screen=$(ctl state | jq -r '.screen // ""'))"
    local slots
    slots=$(ctl screen | jq '[.slots[] | select(.slot >= 300)] | length' 2>/dev/null || echo 0)
    [ "$slots" = 3 ] || fail "the table menu shows $slots slots, expected 3"
}

put_in_slot() { # menu-slot item
    local src
    src=$(ctl screen | jq -r --arg i "$2" \
        '[.slots[] | select(.slot < 36 and .item == $i) | .slot] | map(.) | .[0] // ""' 2>/dev/null || true)
    if [ -z "$src" ]; then
        echo "screen with no $2:" >&2
        ctl screen >&2
        fail "$2 is not in the inventory"
    fi
    ctl click-slot "$src" >/dev/null || fail "cannot pick up $2 from slot $src"
    ctl wait 2 >/dev/null
    ctl click-slot "$1" >/dev/null || fail "cannot place $2 into table slot $1"
    ctl wait 2 >/dev/null
}

clear_hand() { ctl command "clear @s" >/dev/null 2>&1 || true; ctl wait 2 >/dev/null; }

# Set (or append) one key in the written server config; the game reloads it
# live on its once-a-second mtime watch, so callers wait before asserting.
cfg_set() { # key value
    if grep -q "^$1 = " "$CFG"; then
        sed -i "s/^$1 = .*/$1 = $2/" "$CFG"
    else
        echo "$1 = $2" >> "$CFG"
    fi
    grep -q "^$1 = $2\$" "$CFG" || fail "could not set $1 = $2 in $CFG: $(cat "$CFG")"
}

reset_xp135() {
    ctl command "xp add @s -1000 points" >/dev/null
    ctl wait 4 >/dev/null
    ctl command "xp add @s 135 points" >/dev/null
    ctl wait 4 >/dev/null
}

# Take the (stripped) sword out of a table's input slot into a free
# inventory slot, the reverse of put_in_slot.
take_input_sword() { # x y z
    open_menu "$1" "$2" "$3"
    ctl click-slot 300 >/dev/null || fail "cannot pick up the stripped sword"
    ctl wait 2 >/dev/null
    local dst
    dst=$(ctl screen | jq -r '[.slots[] | select(.slot < 36 and (.item // "minecraft:air") == "minecraft:air") | .slot] | .[0] // ""' 2>/dev/null || true)
    [ -n "$dst" ] || fail "no free inventory slot for the stripped sword"
    ctl click-slot "$dst" >/dev/null || fail "cannot place the stripped sword into slot $dst"
    ctl wait 2 >/dev/null
    ctl close >/dev/null 2>&1 || true
    ctl wait 4 >/dev/null
}

give_and_hold() { # item [enchant]
    ctl command "item replace entity @s hotbar.0 with $1 1" >/dev/null \
        || fail "cannot give $1"
    ctl select 1 >/dev/null || fail "cannot select the $1 hotbar slot"
    ctl wait 2 >/dev/null
    if [ -n "${2:-}" ]; then
        # The vanilla command, on the server: `ctl enchant` is a client-side
        # station control that only enchants the window's own copy.
        ctl command "enchant @s $2 ${3:-3}" >/dev/null || fail "cannot enchant $2"
        ctl wait 3 >/dev/null
    fi
}

put_inputs() { # x y z input-item [enchant]
    clear_hand
    give_and_hold "$4" "${5:-}" "${6:-3}"
    open_menu "$1" "$2" "$3"
    put_in_slot 300 "$4"
    ctl close >/dev/null 2>&1 || true
    ctl wait 3 >/dev/null
    clear_hand
    ctl command "item replace entity @s hotbar.0 with $BOOK 1" >/dev/null || fail "cannot give a book"
    ctl wait 2 >/dev/null
    open_menu "$1" "$2" "$3"
    put_in_slot 301 $BOOK
    ctl close >/dev/null 2>&1 || true
    ctl wait 4 >/dev/null
}

# Every run ends with its status line, so the artefact proves the verdict.
finish() {
    local status=$?
    ctl quit >/dev/null 2>&1 || true
    sleep 1
    if [ "$KEEP" = 1 ]; then
        echo "kept scratch: $SCRATCH" >&2
    else
        rm -rf "$SCRATCH" 2>/dev/null || true
    fi
    echo "E2E EXIT:$status"
}
trap finish EXIT

launch() { # game world
    local game=$1 world=$2
    rm -f "$SOCK"
    "$CTL" --socket "$SOCK" launch \
        --game "$game" --world "$world" --seed 20261109 --creative --offscreen --wait \
        --game-dir "$GAME_DIR" --resources "$RES" >/dev/null
    ctl wait-ready 180 >/dev/null
    ctl wait 10
}

# An Overworld platform at y=100, away from the terrain, and the five tables'
# positions. The player is teleported first so the fills touch loaded chunks.
arena() {
    PX=$(ctl state | jq -r '.player.position[0]' | cut -d. -f1)
    PZ=$(ctl state | jq -r '.player.position[2]' | cut -d. -f1)
    ctl command "fill $((PX-10)) 100 $((PZ-10)) $((PX+10)) 100 $((PZ+10)) minecraft:stone" >/dev/null
    ctl command "fill $((PX-10)) 101 $((PZ-10)) $((PX+10)) 110 $((PZ+10)) minecraft:air" >/dev/null
    ctl tp "$PX.5" 101 "$((PZ+4)).5" >/dev/null
    ctl wait 10
    ctl command "gamerule spawn_mobs false" >/dev/null
    ctl command "gamerule spawn_monsters false" >/dev/null
    ctl command "kill @e[type=!minecraft:player]" >/dev/null
    ctl wait 10
    Y=102
    T1X=$PX;            T1Z=$((PZ + 1))
    T2X=$((PX - 3));    T2Z=$((PZ + 1))
    T3X=$((PX - 6));    T3Z=$((PZ + 1))
    T4X=$((PX - 9));    T4Z=$((PZ + 1))
    T5X=$((PX - 3));    T5Z=$((PZ - 2))
    ctl look 180 20
    ctl wait 4
}

# The control: a launcher build without this package. None of the three surface
# answers may work, so the main run's table can only come from the package.
control_leg() {
    say "control: a launcher build without this package"
    launch "$CONTROL_GAME" "$CONTROL_WORLD"
    arena
    ctl command "give @s $TABLE 1" >/dev/null || true
    ctl wait 3 >/dev/null
    local gave
    gave=$(reply)
    echo "  give: $gave"
    case "$gave" in
        *"Unknown item '$TABLE'"*) ;;
        *) fail "the control game knows the table item: $gave" ;;
    esac
    ctl command "setblock $T1X $Y $T1Z $TABLE" >/dev/null || true
    ctl wait 3 >/dev/null
    local placed name
    placed=$(reply)
    echo "  setblock: $placed"
    case "$placed" in
        *"Unknown block type '$TABLE'"*) ;;
        *) fail "the control game knows the table block: $placed" ;;
    esac
    name=$(ctl block "$T1X" "$Y" "$T1Z" | jq -r '.block // "unknown"')
    [ "$name" = "minecraft:air" ] || fail "the control game holds $name, so the block id was known"
    ctl chat "/disenchanting_table info $T1X $Y $T1Z" >/dev/null
    ctl wait 3 >/dev/null
    local readout
    readout=$(reply)
    echo "  readout: $readout"
    case "$readout" in
        *": input="*) fail "the control game answered a table line: $readout" ;;
    esac
    ctl quit >/dev/null 2>&1 || true
    sleep 2
}

if [ "$CONTROL" = 1 ]; then
    if [ -n "$CONTROL_GAME" ]; then
        control_leg
    else
        echo "== control leg skipped: set CONTROL_GAME to a launcher build without this package =="
    fi
fi

say "launch (offscreen renderer, the package compiled in)"
launch "$GAME" "$WORLD"

say "an Overworld platform at y=100, away from the terrain"
arena

say "survival, at 135 experience points (level 9 exactly)"
ctl command "gamemode survival" >/dev/null
ctl command "xp add @s 135 points" >/dev/null
ctl wait 4
ctl command "clear @s" >/dev/null 2>&1 || true

say "the table places and starts empty"
place_table "$T1X" "$Y" "$T1Z" "$TABLE"
LINE=$(info "$T1X" "$Y" "$T1Z")
echo "readout: $LINE"
[ -n "$LINE" ] || fail "the table has no block entity: the readout is not a table line"
[ "$(field input)" = none ] || fail "the empty table has an input: $LINE"
[ "$(field output)" = none ] || fail "the empty table has an output: $LINE"
[ "$(field ready)" = false ] || fail "an empty table is ready: $LINE"

say "a sharpness-3 sword and a book go into the menu's slots"
place_table "$T2X" "$Y" "$T2Z" "$TABLE"
place_table "$T3X" "$Y" "$T3Z" "$TABLE"
place_table "$T4X" "$Y" "$T4Z" "$TABLE"
put_inputs "$T1X" "$Y" "$T1Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T1X" "$Y" "$T1Z")
echo "readout: $LINE"
[ "$(field input)" = "$SWORD" ] || fail "the input slot did not take the sword: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the enchant did not land on the sword: $LINE"
[ "$(field book)" = "$BOOK" ] || fail "the book slot did not take a book: $LINE"
[ "$(field output)" = none ] || fail "a result appeared before the click: $LINE"
[ "$(field ready)" = true ] || fail "the table is not ready with a sword and a book: $LINE"
[ "$(field cost)" = 25 ] || fail "the readout cost is $(field cost), expected 25"

say "the right-click dis-enchants and charges 25 points"
BEFORE=$(field xp)
echo "experience before: $BEFORE"
ctl interact "$T1X" "$Y" "$T1Z" >/dev/null || fail "the dis-enchant click failed"
ctl wait 10
LINE=$(info "$T1X" "$Y" "$T1Z")
echo "readout: $LINE"
[ "$(field input)" = "$SWORD" ] || fail "the stripped item is gone: $LINE"
[ "$(field input_ench)" = none ] || fail "the sword kept its enchantment: $LINE"
[ "$(field book)" = none ] || fail "the book was not spent: $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "no enchanted book was produced: $LINE"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the book does not carry sharpness 3: $LINE"
[ "$(field ready)" = false ] || fail "a done table is still ready: $LINE"
AFTER=$(field xp)
echo "experience after: $AFTER (cost 25)"
[ "$AFTER" = "$((BEFORE - 25))" ] || fail "the charge was $((BEFORE - AFTER)) points, expected 25"

say "the output book is taken through the menu"
open_menu "$T1X" "$Y" "$T1Z"
ctl click-slot 302 >/dev/null || fail "cannot take the output book"
ctl wait 2 >/dev/null
ctl close >/dev/null 2>&1 || true
ctl wait 4 >/dev/null
books=$(count_item minecraft:enchanted_book)
echo "enchanted books held: $books"
[ "$books" -ge 1 ] || fail "the produced book never reached the inventory"
LINE=$(info "$T1X" "$Y" "$T1Z")
[ "$(field output)" = none ] || fail "the output slot still holds the book: $LINE"

say "control: an unenchanted item never enters the input slot"
clear_hand
give_and_hold "$SWORD"
open_menu "$T2X" "$Y" "$T2Z"
put_in_slot 300 "$SWORD"
ctl close >/dev/null 2>&1 || true
ctl wait 4
LINE=$(info "$T2X" "$Y" "$T2Z")
echo "readout: $LINE"
[ "$(field input)" = none ] || fail "a plain sword entered the input slot: $LINE"
[ "$(count_item "$SWORD")" -ge 1 ] || fail "the refused plain sword was lost"
ctl interact "$T2X" "$Y" "$T2Z" >/dev/null || fail "the plain-item click failed"
ctl wait 8
ctl close >/dev/null 2>&1 || true
LINE=$(info "$T2X" "$Y" "$T2Z")
echo "after the click: $LINE"
[ "$(field output)" = none ] || fail "an empty table produced a book: $LINE"

say "control: an enchanted item with no book dis-enchants nothing"
clear_hand
give_and_hold "$SWORD" minecraft:sharpness 3
open_menu "$T3X" "$Y" "$T3Z"
put_in_slot 300 "$SWORD"
ctl close >/dev/null 2>&1 || true
ctl wait 4
LINE=$(info "$T3X" "$Y" "$T3Z")
echo "readout: $LINE"
[ "$(field book)" = none ] || fail "the no-book control has a book: $LINE"
[ "$(field ready)" = false ] || fail "a table with no book is ready: $LINE"
ctl interact "$T3X" "$Y" "$T3Z" >/dev/null || fail "the no-book click failed"
ctl wait 8
ctl close >/dev/null 2>&1 || true
LINE=$(info "$T3X" "$Y" "$T3Z")
echo "after the click: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the no-book control lost the enchantment: $LINE"
[ "$(field output)" = none ] || fail "the no-book control produced a book: $LINE"

say "control: no experience, no dis-enchant, and nothing is lost"
put_inputs "$T4X" "$Y" "$T4Z" "$SWORD" minecraft:sharpness 3
# `xp set 0 points` only clears the bar's progress; taking points away
# (`giveExperiencePoints(-1000)`) clamps the level and the points at 0.
ctl command "xp add @s -1000 points" >/dev/null
ctl wait 4
LINE=$(info "$T4X" "$Y" "$T4Z")
echo "readout at 0 points: $LINE"
[ "$(field xp)" = 0 ] || fail "the player still has experience: $LINE"
ctl interact "$T4X" "$Y" "$T4Z" >/dev/null || fail "the poor-player click failed"
ctl wait 8
ctl close >/dev/null 2>&1 || true
LINE=$(info "$T4X" "$Y" "$T4Z")
echo "after the click: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "a poor player lost the enchantment: $LINE"
[ "$(field book)" = "$BOOK" ] || fail "a poor player lost the book: $LINE"
[ "$(field output)" = none ] || fail "a poor player got a book: $LINE"
[ "$(field xp)" = 0 ] || fail "the refused click still charged: $LINE"
ctl command "xp add @s 135 points" >/dev/null
ctl wait 4

say "control: a vanilla enchanting table is untouched"
place_table "$T5X" "$Y" "$T5Z" minecraft:enchanting_table
clear_hand
give_and_hold "$SWORD" minecraft:sharpness 3
ctl interact "$T5X" "$Y" "$T5Z" >/dev/null || fail "the vanilla table click failed"
ctl wait 6
SCREEN=$(ctl state | jq -r '.screen // ""')
echo "vanilla enchanting table screen: $SCREEN"
# The control protocol names a vanilla station menu `station`; the table's own
# mod menu is `container`, so this also proves the click did not reach it.
case "$SCREEN" in
    station|*enchant*) ;;
    *) fail "the vanilla enchanting table opened '$SCREEN', not a station menu" ;;
esac
ctl close >/dev/null 2>&1 || true
ctl wait 4
LINE=$(info "$T4X" "$Y" "$T4Z")
echo "the dis-enchanting table is unchanged: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the vanilla table's click reached the dis-enchanting table: $LINE"

# The hopper insertion rules are the automatic-mode half of upstream's
# canPlaceItem gate (manual mode refuses every push: the push gate leg below).
# Automatic is on for the leg, but automatic_disenchanting_ticks is raised to
# 1000 first (the same knob the screen leg uses), so the fire cannot complete
# while the table is being filled and the pushed slots stay readable.
CFG=$(find "$SCRATCH" -name 'disenchanting_table-server.toml' | head -1)
[ -n "$CFG" ] || fail "the game wrote no disenchanting_table-server.toml under $SCRATCH"
cfg_set automatic_disenchanting_ticks 1000
cfg_set automatic_disenchanting true
ctl wait 100

say "hopper path: the container's canPlaceItem applies the same slot rules"
T17X=$((PX + 8)); T17Z=$((PZ + 5))
place_table "$T17X" "$Y" "$T17Z" "$TABLE"
HOPPER=$((Y + 1))
ctl setblock "$T17X" "$HOPPER" "$T17Z" minecraft:hopper >/dev/null || fail "cannot place the hopper"
ctl wait 4
hopper_item() { # x hopper-y z item [count]
    ctl command "item replace block $1 $2 $3 container.0 with $4 ${5:-1}" >/dev/null \
        || fail "cannot fill the hopper with $4"
    ctl wait 40
}
hopper_refresh() { LINE=$(info "$T17X" "$Y" "$T17Z"); echo "readout: $LINE"; }
hopper_contents() { # x y z -> the data-get reply for the block's Items
    # ctl messages lists the newest chat line first, and the data-get reply is
    # the newest one two ticks after the command.
    ctl command "data get block $1 $2 $3 Items" >/dev/null
    ctl wait 2 >/dev/null
    ctl messages 6 | jq -r '.chat | first' | tr '\n' '|'
}
# an unenchanted item is refused by both slots
hopper_item "$T17X" "$HOPPER" "$T17Z" minecraft:stick
hopper_refresh
HOPPER_STICK_INPUT=$(field input)
[ "$HOPPER_STICK_INPUT" = none ] || fail "the hopper pushed a plain stick into the input slot: $LINE"
[ "$(field book)" = none ] || fail "the hopper pushed a plain stick into the book slot: $LINE"
# an enchanted book with no enchantments is neither disenchantable nor a book
hopper_item "$T17X" "$HOPPER" "$T17Z" minecraft:enchanted_book
hopper_refresh
[ "$(field input)" = none ] || fail "the hopper pushed an empty enchanted book into the input slot: $LINE"
[ "$(field book)" = none ] || fail "the hopper pushed an enchanted book into the book slot: $LINE"
# a plain book skips the input (nothing to dis-enchant) and lands in the book slot
hopper_item "$T17X" "$HOPPER" "$T17Z" "$BOOK"
hopper_refresh
[ "$(field book)" = "$BOOK" ] || fail "the hopper's book did not reach the book slot: $LINE"
[ "$(field input)" = none ] || fail "the hopper's book landed in the input slot: $LINE"
# an enchanted sword lands in the input slot
clear_hand
give_and_hold "$SWORD" minecraft:sharpness 3
ctl command "item replace block $T17X $HOPPER $T17Z container.0 from entity @s hotbar.0" >/dev/null \
    || fail "cannot put the enchanted sword into the hopper"
ctl wait 40
hopper_refresh
[ "$(field input)" = "$SWORD" ] || fail "the hopper's enchanted sword did not reach the input slot: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the hopper's sword lost its enchantment: $LINE"
[ "$(field ready)" = true ] || fail "the hopper-filled table is not ready: $LINE"
# Leave no eligible table in range for the automatic legs (the 0.2.4 double
# charge: a second loaded table fires too and charges the same player again).
ctl command "setblock $T17X $Y $T17Z minecraft:air" >/dev/null
ctl command "setblock $T17X $HOPPER $T17Z minecraft:air" >/dev/null
ctl wait 4
cfg_set automatic_disenchanting false
cfg_set automatic_disenchanting_ticks 10
ctl wait 100

say "config leg: experience_cost = 30 reloads live and charges 30"
CFG=$(find "$SCRATCH" -name 'disenchanting_table-server.toml' | head -1)
[ -n "$CFG" ] || fail "the game wrote no disenchanting_table-server.toml under $SCRATCH"
echo "config file: $CFG"
grep -q '^experience_cost = 25$' "$CFG" \
    || fail "the written default config is not cost 25: $(cat "$CFG")"
sed -i 's/^experience_cost = 25$/experience_cost = 30/' "$CFG"
grep -q '^experience_cost = 30$' "$CFG" \
    || fail "could not set experience_cost = 30 in $CFG: $(cat "$CFG")"
echo "config now: $(grep '^experience_cost' "$CFG")"
ctl wait 100 >/dev/null
put_inputs "$T1X" "$Y" "$T1Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T1X" "$Y" "$T1Z")
echo "readout under the cost-30 config: $LINE"
[ "$(field cost)" = 30 ] || fail "the reloaded config did not take: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the config-leg sword lost its enchantment early: $LINE"
[ "$(field ready)" = true ] || fail "the config-leg table is not ready: $LINE"
CFG_BEFORE=$(field xp)
ctl interact "$T1X" "$Y" "$T1Z" >/dev/null || fail "the cost-30 click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T1X" "$Y" "$T1Z")
echo "readout after the cost-30 click: $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "no enchanted book was produced under cost 30: $LINE"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the cost-30 book does not carry sharpness 3: $LINE"
CFG_AFTER=$(field xp)
CFG_OBSERVED=$((CFG_BEFORE - CFG_AFTER))
echo "config-leg charge: $CFG_OBSERVED (xp $CFG_BEFORE -> $CFG_AFTER)"
[ "$CFG_OBSERVED" = 30 ] || fail "the cost-30 config charged $CFG_OBSERVED points (xp $CFG_BEFORE -> $CFG_AFTER), expected 30"

say "automatic leg: off produces nothing, on dis-enchants by itself, out of range produces nothing"
# The main automatic table and the out-of-range table sit 17 blocks apart:
# the player standing at the main table is always >16 from the far one.
T6X=$((PX + 8));  T6Z=$((PZ - 2))
T7X=$((PX - 9));  T7Z=$((PZ - 2))
place_table "$T6X" "$Y" "$T6Z" "$TABLE"
place_table "$T7X" "$Y" "$T7Z" "$TABLE"
ctl command "xp add @s -1000 points" >/dev/null
ctl wait 4 >/dev/null
ctl command "xp add @s 135 points" >/dev/null
ctl wait 4 >/dev/null

# Fill the far table while automatic is still off: setting it up in range
# after enabling would (legitimately) fire it before any teleport away.
say "automatic differential setup: the far table is loaded while automatic is off"
put_inputs "$T7X" "$Y" "$T7Z" "$SWORD" minecraft:sharpness 3

say "automatic differential: automatic off, player in range, nothing happens"
put_inputs "$T6X" "$Y" "$T6Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T6X" "$Y" "$T6Z")
echo "readout before the off wait: $LINE"
[ "$(field xp)" = 135 ] || fail "the automatic-off leg does not start at 135 points: $LINE"
[ "$(field cost)" = 30 ] || fail "the automatic-off leg is not under the cost-30 config: $LINE"
ctl wait 60 >/dev/null
LINE=$(info "$T6X" "$Y" "$T6Z")
echo "readout after 60 ticks with automatic off: $LINE"
[ "$(field output)" = none ] || fail "automatic off produced a book: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "automatic off stripped the sword: $LINE"
[ "$(field xp)" = 135 ] || fail "automatic off charged anyway: $LINE"

# The 0-xp control left T4 loaded with an eligible sword+book inside range:
# automatic-on would legitimately fire there too and charge again, so clear
# it before the measured fire (its assertions already passed above).
ctl command "setblock $T4X $Y $T4Z minecraft:air" >/dev/null
ctl wait 4 >/dev/null

say "automatic on: zero clicks, the table dis-enchants itself for the player in range"
grep -q '^automatic_disenchanting = false$' "$CFG" \
    || fail "the written default config is not automatic off: $(cat "$CFG")"
sed -i 's/^automatic_disenchanting = false$/automatic_disenchanting = true/' "$CFG"
grep -q '^automatic_disenchanting = true$' "$CFG" \
    || fail "could not set automatic_disenchanting = true in $CFG: $(cat "$CFG")"
echo "config now: $(grep '^automatic_disenchanting' "$CFG")"
ctl wait 100 >/dev/null
AUTO_BEFORE=$(field xp)
ctl wait 40 >/dev/null
LINE=$(info "$T6X" "$Y" "$T6Z")
echo "readout after the automatic wait (no click on the table): $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "automatic mode produced no book: $LINE"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the automatic book does not carry sharpness 3: $LINE"
[ "$(field input_ench)" = none ] || fail "the automatic sword kept its enchantment: $LINE"
AUTO_AFTER=$(field xp)
echo "automatic charge: $((AUTO_BEFORE - AUTO_AFTER)) (xp $AUTO_BEFORE -> $AUTO_AFTER)"
[ "$AUTO_AFTER" = "$((AUTO_BEFORE - 30))" ] || fail "automatic charged $((AUTO_BEFORE - AUTO_AFTER)) points, expected the configured 30"

say "automatic differential: the far table (>16 blocks away) never fired"
LINE=$(info "$T7X" "$Y" "$T7Z")
echo "readout of the far table after the automatic fire: $LINE"
[ "$(field output)" = none ] || fail "automatic mode fired with the player out of range: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the out-of-range table stripped the sword: $LINE"
[ "$(field xp)" = "$AUTO_AFTER" ] || fail "the out-of-range leg charged anyway: $LINE"

say "knob legs: levels charge, points control, free take, repair-cost reset on/off"
T8X=$((PX + 2));  T8Z=$((PZ - 2))
T9X=$((PX + 3));  T9Z=$((PZ - 2))
T10X=$((PX + 4)); T10Z=$((PZ - 2))
T11X=$((PX + 6)); T11Z=$((PZ - 2))
T12X=$((PX + 7)); T12Z=$((PZ - 2))
for TX in "$T8X" "$T9X" "$T10X" "$T11X" "$T12X"; do
    place_table "$TX" "$Y" "$T8Z" "$TABLE"
done
cfg_set automatic_disenchanting false
ctl wait 100 >/dev/null
reset_xp135

say "uses_points=false + experience_cost=2: exactly 2 levels charged, book produced"
cfg_set uses_points false
cfg_set experience_cost 2
ctl wait 100 >/dev/null
put_inputs "$T8X" "$Y" "$T8Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T8X" "$Y" "$T8Z")
echo "readout under the levels config: $LINE"
[ "$(field level)" = 9 ] || fail "the levels leg does not start at level 9: $LINE"
[ "$(field xp)" = 135 ] || fail "the levels leg does not start at 135 points: $LINE"
[ "$(field cost)" = 2 ] || fail "the levels config did not take (cost=$(field cost)): $LINE"
KNOB_LEVEL_BEFORE=$(field level)
KNOB_XP_BEFORE=$(field xp)
ctl interact "$T8X" "$Y" "$T8Z" >/dev/null || fail "the levels click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T8X" "$Y" "$T8Z")
echo "readout after the levels click: $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "no enchanted book was produced under levels: $LINE"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the levels book does not carry sharpness 3: $LINE"
[ "$(field level)" = 7 ] || fail "the levels charge did not drop exactly 2 levels: $LINE"
[ "$(field xp)" = 91 ] || fail "the levels charge did not keep zero progress at the level-7 bank (91): $LINE"
KNOB_LEVEL_AFTER=$(field level)
KNOB_XP_AFTER=$(field xp)
echo "levels charge: level $KNOB_LEVEL_BEFORE -> $KNOB_LEVEL_AFTER (xp $KNOB_XP_BEFORE -> $KNOB_XP_AFTER)"

say "points control: uses_points=true charges points instead"
cfg_set uses_points true
ctl wait 100 >/dev/null
reset_xp135
put_inputs "$T9X" "$Y" "$T9Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T9X" "$Y" "$T9Z")
[ "$(field cost)" = 2 ] || fail "the points control is not under cost 2: $LINE"
ctl interact "$T9X" "$Y" "$T9Z" >/dev/null || fail "the points-control click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T9X" "$Y" "$T9Z")
echo "readout after the points-control click: $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "no enchanted book was produced under points control: $LINE"
[ "$(field xp)" = 133 ] || fail "the points control did not charge exactly 2 points: $LINE"
# 135 is exactly the level-9 bank, so 2 points spent crosses into level 8
# (bank 112) with progress into it — the points path on total points.
[ "$(field level)" = 8 ] || fail "the points control did not cross to level 8 at 133 points: $LINE"

say "requires_experience=false: a 0-xp player dis-enchants for free"
cfg_set requires_experience false
cfg_set experience_cost 30
ctl wait 100 >/dev/null
ctl command "xp add @s -1000 points" >/dev/null
ctl wait 4 >/dev/null
put_inputs "$T10X" "$Y" "$T10Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T10X" "$Y" "$T10Z")
echo "readout at 0 points under requires_experience=false: $LINE"
[ "$(field xp)" = 0 ] || fail "the free leg does not start at 0 points: $LINE"
[ "$(field cost)" = 0 ] || fail "the free leg's readout cost is not 0: $LINE"
ctl interact "$T10X" "$Y" "$T10Z" >/dev/null || fail "the free click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T10X" "$Y" "$T10Z")
echo "readout after the free click: $LINE"
[ "$(field output)" = "minecraft:enchanted_book" ] || fail "no enchanted book was produced for free: $LINE"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the free book does not carry sharpness 3: $LINE"
[ "$(field xp)" = 0 ] || fail "the free leg charged anyway: $LINE"
cfg_set requires_experience true
cfg_set experience_cost 25
ctl wait 100 >/dev/null
reset_xp135

say "resets_repair_cost=true (baked default): the stripped sword keeps no repair cost"
give_repair_sword() { # x y z -> fills that table with a repair-cost-7 sharpness sword + book
    clear_hand
    ctl command "item replace entity @s hotbar.0 with minecraft:diamond_sword[repair_cost=7] 1" >/dev/null \
        || fail "cannot give the repair-cost sword"
    ctl select 1 >/dev/null || fail "cannot select the repair-cost sword"
    ctl wait 2 >/dev/null
    ctl command "enchant @s minecraft:sharpness 3" >/dev/null || fail "cannot enchant the repair-cost sword"
    ctl wait 3 >/dev/null
    local inv
    inv=$(ctl command "data get entity @s Inventory")
    case "$inv" in
        *repair_cost*) echo "repair sword in hand: $(echo "$inv" | grep -o 'repair_cost[^,]*' | head -1)" ;;
        *) fail "the given sword carries no repair_cost (data get: $inv)" ;;
    esac
    open_menu "$1" "$2" "$3"
    put_in_slot 300 "$SWORD"
    ctl close >/dev/null 2>&1 || true
    ctl wait 3 >/dev/null
    clear_hand
    ctl command "item replace entity @s hotbar.0 with $BOOK 1" >/dev/null || fail "cannot give a book for the repair leg"
    ctl wait 2 >/dev/null
    open_menu "$1" "$2" "$3"
    put_in_slot 301 $BOOK
    ctl close >/dev/null 2>&1 || true
    ctl wait 4 >/dev/null
}
give_repair_sword "$T11X" "$Y" "$T11Z"
LINE=$(info "$T11X" "$Y" "$T11Z")
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the repair-leg sword lost its enchantment early: $LINE"
ctl interact "$T11X" "$Y" "$T11Z" >/dev/null || fail "the resets=true click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T11X" "$Y" "$T11Z")
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the resets=true leg produced no sharpness book: $LINE"
take_input_sword "$T11X" "$Y" "$T11Z"
INV=$(ctl command "data get entity @s Inventory")
INV=${INV//\\}
echo "inventory after resets=true take: $(echo "$INV" | grep -o 'repair_cost[^,]*' | head -1 || echo '(none)')"
# The engine dumps a removed component as its `!id: {}` marker; a kept one
# shows the value. Only the value form means the cost survived.
case "$INV" in
    *'repair_cost": 7'*|*'repair_cost: 7'*) fail "resets_repair_cost=true kept a repair cost: $INV" ;;
esac

say "resets_repair_cost=false: the stripped sword keeps its repair cost"
cfg_set resets_repair_cost false
ctl wait 100 >/dev/null
reset_xp135
give_repair_sword "$T12X" "$Y" "$T12Z"
LINE=$(info "$T12X" "$Y" "$T12Z")
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the resets=false sword lost its enchantment early: $LINE"
ctl interact "$T12X" "$Y" "$T12Z" >/dev/null || fail "the resets=false click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T12X" "$Y" "$T12Z")
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the resets=false leg produced no sharpness book: $LINE"
take_input_sword "$T12X" "$Y" "$T12Z"
INV=$(ctl command "data get entity @s Inventory")
INV=${INV//\\}
echo "inventory after resets=false take: $(echo "$INV" | grep -o 'repair_cost[^,]*' | head -1 || echo '(none)')"
case "$INV" in
    *'repair_cost": 7'*|*'repair_cost: 7'*) ;;
    *) fail "resets_repair_cost=false cleared the repair cost anyway: $INV" ;;
esac

say "sound legs: manual success +1, refused click +0, automatic fire +1"
heard() { ctl status | jq -r '.heard["minecraft:block.end_portal_frame.fill"] // 0'; }
T13X=$((PX + 1)); T13Z=$((PZ - 2))
T14X=$((PX + 5)); T14Z=$((PZ - 2))
T15X=$((PX + 9)); T15Z=$((PZ - 2))
for TX in "$T13X" "$T14X" "$T15X"; do
    place_table "$TX" "$Y" "$T13Z" "$TABLE"
done
reset_xp135

say "manual success plays the dis-enchant sound exactly once"
put_inputs "$T13X" "$Y" "$T13Z" "$SWORD" minecraft:sharpness 3
SND_BEFORE=$(heard)
ctl interact "$T13X" "$Y" "$T13Z" >/dev/null || fail "the manual sound click failed"
ctl wait 10 >/dev/null
LINE=$(info "$T13X" "$Y" "$T13Z")
SND_AFTER=$(heard)
echo "heard count around the manual click: $SND_BEFORE -> $SND_AFTER"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the manual sound leg produced no book: $LINE"
[ "$SND_AFTER" = "$((SND_BEFORE + 1))" ] || fail "manual success heard $((SND_AFTER - SND_BEFORE)), expected 1: $LINE"

say "refused click (no book) plays no sound"
clear_hand
give_and_hold "$SWORD" minecraft:sharpness 3
open_menu "$T14X" "$Y" "$T14Z"
put_in_slot 300 "$SWORD"
ctl close >/dev/null 2>&1 || true
ctl wait 4 >/dev/null
SND_REFUSED_BEFORE=$(heard)
ctl interact "$T14X" "$Y" "$T14Z" >/dev/null || fail "the refused click failed"
ctl wait 8 >/dev/null
ctl close >/dev/null 2>&1 || true
LINE=$(info "$T14X" "$Y" "$T14Z")
echo "readout after the refused click: $LINE"
SND_REFUSED_AFTER=$(heard)
echo "heard count around the refused click: $SND_REFUSED_BEFORE -> $SND_REFUSED_AFTER"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the refused click stripped the sword: $LINE"
[ "$SND_REFUSED_AFTER" = "$SND_REFUSED_BEFORE" ] || fail "a refused click played the dis-enchant sound"

say "automatic fire plays the dis-enchant sound exactly once, no click"
cfg_set automatic_disenchanting true
ctl wait 100 >/dev/null
reset_xp135
SND_AUTO_BEFORE=$(heard)
put_inputs "$T15X" "$Y" "$T15Z" "$SWORD" minecraft:sharpness 3
ctl wait 40 >/dev/null
LINE=$(info "$T15X" "$Y" "$T15Z")
SND_AUTO_AFTER=$(heard)
echo "heard count around the automatic fire: $SND_AUTO_BEFORE -> $SND_AUTO_AFTER ($LINE)"
[ "$(field output_ench)" = "minecraft:sharpness:3" ] || fail "the automatic sound leg produced no book: $LINE"
[ "$SND_AUTO_AFTER" = "$((SND_AUTO_BEFORE + 1))" ] || fail "automatic fire heard $((SND_AUTO_AFTER - SND_AUTO_BEFORE)), expected 1: $LINE"

say "screenshot: the table area with its portal particles (frame judged after the run)"
SHOT_DIR=${SHOT_DIR:-$SCRATCH/shots}
mkdir -p "$SHOT_DIR"
stand_near "$T15X" "$Y" "$T15Z"
ctl wait 30 >/dev/null
SHOT_PATH="$SHOT_DIR/disenchanting-table.png"
ctl screenshot "$SHOT_PATH" >/dev/null || fail "the screenshot failed"
ctl wait 2 >/dev/null
[ -s "$SHOT_PATH" ] || fail "the screenshot is missing or empty: $SHOT_PATH"
echo "screenshot: $SHOT_PATH ($(stat -c %s "$SHOT_PATH") bytes)"

say "automatic menu legs: refusal under automatic, progress + mode readout"
cfg_set automatic_disenchanting_ticks 1000
ctl wait 100 >/dev/null
T16X=$((PX + 2)); T16Z=$((PZ + 3))
place_table "$T16X" "$Y" "$T16Z" "$TABLE"
# Load only the sword while automatic is on: with no book the click refuses
# and the menu opens (a loaded table would disenchant on interact instead).
clear_hand
give_and_hold "$SWORD" minecraft:sharpness 3
open_menu "$T16X" "$Y" "$T16Z"
put_in_slot 300 "$SWORD"
ctl close >/dev/null 2>&1 || true
ctl wait 4 >/dev/null
LINE=$(info "$T16X" "$Y" "$T16Z")
echo "readout under automatic (sword loaded): $LINE"
[ "$(field mode)" = automatic ] || fail "the readout mode is not automatic: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the menu-leg sword lost its enchantment in setup: $LINE"
[ "$(field book)" = none ] || fail "the menu leg already has a book: $LINE"

say "refusal: a plain sword into the book slot under automatic changes nothing"
clear_hand
give_and_hold "$SWORD"
open_menu "$T16X" "$Y" "$T16Z"
put_in_slot 301 "$SWORD"
ctl close >/dev/null 2>&1 || true
ctl wait 4 >/dev/null
LINE=$(info "$T16X" "$Y" "$T16Z")
echo "readout after the refused placement: $LINE"
[ "$(field book)" = none ] || fail "the plain sword entered the book slot under automatic: $LINE"
[ "$(field input_ench)" = "minecraft:sharpness:3" ] || fail "the refusal attempt stripped the sword: $LINE"
[ "$(field output)" = none ] || fail "the refusal attempt produced a book: $LINE"
COST_A=$(field cost)
[ "$COST_A" = 25 ] || fail "the menu leg does not start under the default cost 25: cost=$COST_A"

say "acceptance + menu screenshot: the book lands under automatic, screen shows mode + progress"
clear_hand
ctl command "item replace entity @s hotbar.0 with $BOOK 1" >/dev/null || fail "cannot give a book for the menu leg"
ctl wait 2 >/dev/null
open_menu "$T16X" "$Y" "$T16Z"
put_in_slot 301 $BOOK
ctl wait 10 >/dev/null
MENU_SHOT="$SHOT_DIR/automatic-menu.png"
mkdir -p "$SHOT_DIR"
ctl screenshot "$MENU_SHOT" >/dev/null || fail "the automatic-menu screenshot failed"
ctl wait 2 >/dev/null
[ -s "$MENU_SHOT" ] || fail "the automatic-menu screenshot is missing or empty: $MENU_SHOT"
echo "screenshot: $MENU_SHOT ($(stat -c %s "$MENU_SHOT") bytes)"
# The drawn mode label: the same open menu once more after automatic_disenchanting
# reloads off. The label is drawn from the menu's data slots, so the region must
# change between the two frames (AUTOMATIC's nine glyphs against MANUAL's six).
say "mode label: the same open menu under automatic then manual (reloaded live)"
cfg_set automatic_disenchanting false
ctl wait 100 >/dev/null
MENU_MANUAL_SHOT="$SHOT_DIR/manual-menu.png"
ctl screenshot "$MENU_MANUAL_SHOT" >/dev/null || fail "the manual-menu screenshot failed"
ctl wait 2 >/dev/null
[ -s "$MENU_MANUAL_SHOT" ] || fail "the manual-menu screenshot is missing or empty: $MENU_MANUAL_SHOT"
echo "screenshot: $MENU_MANUAL_SHOT ($(stat -c %s "$MENU_MANUAL_SHOT") bytes)"
cfg_set automatic_disenchanting true
ctl wait 100 >/dev/null
MODE_LOG=$(python3 "$PORT/tools/mode_label_check.py" "$MENU_SHOT" "$MENU_MANUAL_SHOT") \
    || { echo "$MODE_LOG"; fail "the drawn mode label did not follow the mode"; }
echo "$MODE_LOG"
MODE_DIFF=$(echo "$MODE_LOG" | sed -n 's/^mode-label-diff=\([^ ]*\) .*/\1/p')
MODE_TEXT_AUTO=$(echo "$MODE_LOG" | sed -n 's/.*automatic-text=\([0-9]*\) manual-text=.*/\1/p')
MODE_TEXT_MANUAL=$(echo "$MODE_LOG" | sed -n 's/.*manual-text=\([0-9]*\).*/\1/p')
# The carried GUI texture draws behind the slots: its inventory-slot interior
# colour (0x45327f, exactly 9216 texels at 1:1) is absent from Horizon's plain
# panel (which uses only 55/139/198/255 greys). Count it in the frame; the
# threshold tolerates items drawn over slots and any GUI scale.
TEX_COLOUR=45327f
TEX_COUNT=$(count_colour "$MENU_SHOT" "$TEX_COLOUR")
echo "carried GUI texture: $TEX_COUNT pixels of $TEX_COLOUR (the texture has 9216 slot-interior texels at 1:1; plain panel has none)"
[ "$TEX_COUNT" -ge 1000 ] || fail "the carried GUI texture was not drawn: only $TEX_COUNT pixels of $TEX_COLOUR"
# The drawn cost text: the same open menu again after experience_cost = 30
# reloads live. The frame region at the cost text (derived from the carried
# texture's slot grid) must change between the two frames - the drawn digits
# followed the config - and both parsed readouts bracket it (25 -> 30).
cfg_set experience_cost 30
ctl wait 100 >/dev/null
MENU30_SHOT="$SHOT_DIR/cost-30-menu.png"
ctl screenshot "$MENU30_SHOT" >/dev/null || fail "the cost-30 menu screenshot failed"
ctl wait 2 >/dev/null
[ -s "$MENU30_SHOT" ] || fail "the cost-30 menu screenshot is missing or empty: $MENU30_SHOT"
echo "screenshot: $MENU30_SHOT ($(stat -c %s "$MENU30_SHOT") bytes)"
ctl close >/dev/null 2>&1 || true
ctl wait 4 >/dev/null
LINE=$(info "$T16X" "$Y" "$T16Z")
COST_B=$(field cost)
[ "$COST_B" = 30 ] || fail "the cost-30 reload did not take for the drawn-text leg: cost=$COST_B ($LINE)"
COST_LOG=$(python3 "$PORT/tools/cost_text_check.py" "$MENU_SHOT" "$MENU30_SHOT" "$COST_A" "$COST_B") \
    || { echo "$COST_LOG"; fail "the drawn cost text did not follow the configured cost"; }
echo "$COST_LOG"
COST_DIFF=$(echo "$COST_LOG" | sed -n 's/^drawn-cost-diff=\([^ ]*\) .*/\1/p')
[ -n "$COST_DIFF" ] && [ "$COST_DIFF" != none ] || fail "the drawn-cost diff is missing: $COST_LOG"
cfg_set experience_cost 25
ctl wait 100 >/dev/null
LINE=$(info "$T16X" "$Y" "$T16Z")
echo "readout after the eligible book placement: $LINE"
[ "$(field book)" = "$BOOK" ] || fail "the eligible book was refused under automatic: $LINE"
MENU_MODE=$(field mode)
MENU_PROGRESS=$(field progress)
[ "$MENU_MODE" = automatic ] || fail "the readout mode is not automatic: $LINE"
[ "$MENU_PROGRESS" -ge 1 ] 2>/dev/null || fail "progress did not count in range: $LINE"

say "automatic off: the readout returns to manual, nothing fires"
cfg_set automatic_disenchanting false
ctl wait 100 >/dev/null
LINE=$(info "$T16X" "$Y" "$T16Z")
echo "readout under manual mode: $LINE"
[ "$(field mode)" = manual ] || fail "the readout mode is not manual after switching off: $LINE"
[ "$(field output)" = none ] || fail "manual mode produced a book: $LINE"

say "hopper take: refused in manual mode, allowed in automatic mode"
T18X=$((PX + 6)); T18Z=$((PZ - 4))
place_table "$T18X" "$Y" "$T18Z" "$TABLE"
reset_xp135
put_inputs "$T18X" "$Y" "$T18Z" "$SWORD" minecraft:sharpness 3
LINE=$(info "$T18X" "$Y" "$T18Z")
[ "$(field ready)" = true ] || fail "the take table is not ready: $LINE"
# Produce the result through the automatic fire the earlier legs already
# prove (the same take plan), then switch back to manual for the take check.
# The menu leg left automatic_disenchanting_ticks at 1000 and T16 eligible:
# clear it and restore the 10-tick cadence first (the 0.2.4 double-fire class).
ctl command "setblock $T16X $Y $T16Z minecraft:air" >/dev/null
cfg_set automatic_disenchanting_ticks 10
ctl wait 100
cfg_set automatic_disenchanting true
ctl wait 100
LINE=$(info "$T18X" "$Y" "$T18Z")
echo "readout after the automatic produce: $LINE"
[ "$(field output)" = minecraft:enchanted_book ] || fail "no output book to take: $LINE"
cfg_set automatic_disenchanting false
ctl wait 100
# The hopper goes under the table only now: placed earlier it would drain
# the input and the take leg would never see a result.
HOPPER_TAKE=$((Y - 1))
ctl setblock "$T18X" "$HOPPER_TAKE" "$T18Z" minecraft:hopper >/dev/null \
    || fail "cannot place the take hopper"
ctl wait 40
LINE=$(info "$T18X" "$Y" "$T18Z")
echo "readout after 40 ticks in manual mode: $LINE"
HOPPER_TAKE_MANUAL_OUTPUT=$(field output)
[ "$HOPPER_TAKE_MANUAL_OUTPUT" = minecraft:enchanted_book ] \
    || fail "the hopper took from the table in manual mode: $LINE"
cfg_set automatic_disenchanting true
ctl wait 100
LINE=$(info "$T18X" "$Y" "$T18Z")
echo "readout after 100 ticks in automatic mode: $LINE"
[ "$(field output)" = none ] || fail "the hopper did not take in automatic mode: $LINE"
ctl command "data get block $T18X $HOPPER_TAKE $T18Z Items" >/dev/null
ctl wait 2
TAKEN=$(ctl messages 6 | jq -r '.chat[]' | tr '\n' '|')
echo "hopper items: $TAKEN"
case "$TAKEN" in
    *minecraft:enchanted_book*) ;;
    *) fail "the hopper does not hold the taken book: $TAKEN" ;;
esac
cfg_set automatic_disenchanting false
ctl command "setblock $T18X $Y $T18Z minecraft:air" >/dev/null
ctl command "setblock $T18X $HOPPER_TAKE $T18Z minecraft:air" >/dev/null
ctl wait 4

say "hopper push: manual mode refuses it, automatic mode lands it, a chest still accepts"
# A station 22 blocks out, >16 from every loaded table, so toggling automatic
# here cannot make another table fire (and this table only ever holds a book,
# which is not eligible without an input).
PUSHX=$((PX + 22)); PUSHZ=$((PZ + 22))
CHESTX=$((PUSHX + 3)); CHESTZ=$PUSHZ
ctl command "fill $((PUSHX - 1)) 101 $((PUSHZ - 1)) $((CHESTX + 1)) 101 $((PUSHZ + 1)) minecraft:stone" >/dev/null
ctl command "fill $((PUSHX - 1)) 102 $((PUSHZ - 1)) $((CHESTX + 1)) 104 $((PUSHZ + 1)) minecraft:air" >/dev/null
place_table "$PUSHX" "$Y" "$PUSHZ" "$TABLE"
PUSH_HOPPER=$((Y + 1))
ctl setblock "$PUSHX" "$PUSH_HOPPER" "$PUSHZ" minecraft:hopper >/dev/null \
    || fail "cannot place the push hopper"
ctl wait 4
cfg_set automatic_disenchanting false
ctl wait 100
hopper_item "$PUSHX" "$PUSH_HOPPER" "$PUSHZ" "$BOOK"
LINE=$(info "$PUSHX" "$Y" "$PUSHZ")
echo "manual push readout: $LINE"
HOPPER_PUSH_MANUAL_BOOK=$(field book)
[ "$HOPPER_PUSH_MANUAL_BOOK" = none ] \
    || fail "the hopper pushed a book into the table in manual mode: $LINE"
PUSH_MANUAL_ITEMS=$(hopper_contents "$PUSHX" "$PUSH_HOPPER" "$PUSHZ")
echo "manual push hopper items: $PUSH_MANUAL_ITEMS"
case "$PUSH_MANUAL_ITEMS" in
    *minecraft:book*) ;;
    *) fail "the refused book left the hopper: $PUSH_MANUAL_ITEMS" ;;
esac
cfg_set automatic_disenchanting true
ctl wait 100
LINE=$(info "$PUSHX" "$Y" "$PUSHZ")
echo "automatic push readout: $LINE"
[ "$(field book)" = "$BOOK" ] || fail "the hopper's book did not land in automatic mode: $LINE"
cfg_set automatic_disenchanting false
ctl wait 100
# Differential: the same hopper pushing the same book into a chest is not gated.
place_table "$CHESTX" "$Y" "$CHESTZ" minecraft:chest
ctl setblock "$CHESTX" "$PUSH_HOPPER" "$CHESTZ" minecraft:hopper >/dev/null \
    || fail "cannot place the chest hopper"
ctl wait 4
hopper_item "$CHESTX" "$PUSH_HOPPER" "$CHESTZ" "$BOOK"
CHEST_ITEMS=$(hopper_contents "$CHESTX" "$Y" "$CHESTZ")
echo "chest items: $CHEST_ITEMS"
case "$CHEST_ITEMS" in
    *minecraft:book*) ;;
    *) fail "the chest refused the same push in manual mode: $CHEST_ITEMS" ;;
esac
ctl command "setblock $PUSHX $Y $PUSHZ minecraft:air" >/dev/null
ctl command "setblock $PUSHX $PUSH_HOPPER $PUSHZ minecraft:air" >/dev/null
ctl command "setblock $CHESTX $PUSH_HOPPER $CHESTZ minecraft:air" >/dev/null
ctl wait 4

say "recipe: the carried shaped recipe crafts the table and consumes every ingredient"
T19X=$((PX + 8)); T19Z=$((PZ + 3))
place_table "$T19X" "$Y" "$T19Z" minecraft:crafting_table
ctl command "gamemode survival" >/dev/null
ctl wait 2
RECIPE_LOG=$(python3 "$PORT/tools/craft_check.py" "$SOCK" "$CTL" "$T19X" "$Y" "$T19Z") \
    || { echo "$RECIPE_LOG"; fail "the carried recipe check failed"; }
echo "$RECIPE_LOG"
RECIPE_OUTPUT=$(echo "$RECIPE_LOG" | sed -n 's/^recipe-output=//p')
RECIPE_CONTROL=$(echo "$RECIPE_LOG" | sed -n 's/^recipe-control=//p')
[ "$RECIPE_OUTPUT" = "$TABLE" ] || fail "the recipe crafted '$RECIPE_OUTPUT', expected $TABLE"
[ "$RECIPE_CONTROL" = none ] || fail "the missing-lapis control crafted $RECIPE_CONTROL"

say "loot table: a stone pickaxe drops the table itself"
T20X=$((PX + 2)); T20Z=$((PZ - 4))
T21X=$((PX + 3)); T21Z=$((PZ - 4))
place_table "$T20X" "$Y" "$T20Z" "$TABLE"
place_table "$T21X" "$Y" "$T21Z" "$TABLE"
# Stand on the arena floor two blocks north of the block and aim at it: the
# break action mines what the crosshair points at, and the south side is the
# row the other tables occupy (a block there would hide the target). The
# teleport is the server's own `/tp`: the control `tp` is client-side and was
# swallowed right after the crafting menu closed (measured twice: the break
# aimed from the old spot with T8 in the way).
break_setup() { # x y z
    ctl command "tp @s $1.5 $((Y - 1)) $(($3 - 2)).5" >/dev/null
    ctl wait 4
    echo "break stance: $(ctl state | jq -c '.player.position')"
    ctl look-at-block "$1" "$Y" "$3" >/dev/null || true
    ctl wait 2
}
clear_hand
ctl command "item replace entity @s hotbar.0 with minecraft:stone_pickaxe 1" >/dev/null
ctl select 1 >/dev/null
ctl wait 3
break_setup "$T20X" "$Y" "$T20Z"
BROKEN=$(ctl break "$T20X" "$Y" "$T20Z" --timeout 60) || { echo "break reply: $BROKEN"; fail "the stone-pickaxe break failed"; }
echo "$BROKEN" | jq -c '{block,block_before,drops}'
[ "$(echo "$BROKEN" | jq -r '.block')" = minecraft:air ] || fail "the table did not break under a stone pickaxe"
STONE_DROP=$(echo "$BROKEN" | jq -r --arg i "$TABLE" '.drops[$i] // 0')
echo "stone pickaxe dropped: $TABLE x$STONE_DROP"
[ "$STONE_DROP" -ge 1 ] || fail "a stone pickaxe dropped no table (x$STONE_DROP): the loot table or the harvest tag is broken"

say "loot table: a wooden pickaxe drops nothing (needs_stone_tool)"
ctl command "item replace entity @s hotbar.0 with minecraft:wooden_pickaxe 1" >/dev/null
ctl select 1 >/dev/null
ctl wait 3
break_setup "$T21X" "$Y" "$T21Z"
WOOD=$(ctl break "$T21X" "$Y" "$T21Z" --timeout 120) || { echo "break reply: $WOOD"; fail "the wooden-pickaxe break failed"; }
echo "$WOOD" | jq -c '{block,block_before,drops}'
[ "$(echo "$WOOD" | jq -r '.block')" = minecraft:air ] || fail "the table did not break under a wooden pickaxe"
WOOD_DROP=$(echo "$WOOD" | jq -r --arg i "$TABLE" '.drops[$i] // 0')
echo "wooden pickaxe dropped: $TABLE x$WOOD_DROP"
[ "$WOOD_DROP" -eq 0 ] || fail "a wooden pickaxe dropped the table (x$WOOD_DROP): the needs_stone_tool gate did not apply"
clear_hand

say "enchanted-book input: a two-enchantment book splits on a click and under automatic mode"
# Back to the defaults this family reads, then a station far from every loaded
# table (>16 blocks from the arena) so no other table can fire or charge.
CFG=$(find "$SCRATCH" -name 'disenchanting_table-server.toml' | head -1)
[ -n "$CFG" ] || fail "the game wrote no disenchanting_table-server.toml under $SCRATCH"
cfg_set automatic_disenchanting false
cfg_set automatic_disenchanting_ticks 10
cfg_set experience_cost 25
cfg_set uses_points true
cfg_set requires_experience true
cfg_set resets_repair_cost true
ctl wait 100 >/dev/null
clear_hand
reset_xp135

BSX=$((PX + 25)); BSZ=$((PZ + 22))
ctl command "fill $((BSX-4)) 101 $((BSZ-4)) $((BSX+4)) 101 $((BSZ+4)) minecraft:stone" >/dev/null
ctl command "fill $((BSX-4)) 102 $((BSZ-4)) $((BSX+4)) 106 $((BSZ+4)) minecraft:air" >/dev/null
ctl wait 4

# The split's whole setup: a book carrying two stored enchantments in the input
# slot (given as a component, the item argument's own syntax, so the exact pair
# is known) and a plain book in the extra slot.
put_book_split_inputs() { # x y z
    clear_hand
    # SNBT unquoted keys are [A-Za-z0-9_-+. only] (horizon-core nbt_snbt.rs
    # `unquoted`), so an id with a colon must be quoted or the whole item
    # argument fails to parse (run 50422205863: the give was refused and the
    # slot search found nothing).
    ctl command "item replace entity @s hotbar.0 with minecraft:enchanted_book[minecraft:stored_enchantments={\"minecraft:sharpness\":3,\"minecraft:unbreaking\":2}] 1" >/dev/null \
        || fail "cannot give the two-enchantment enchanted book"
    ctl select 1 >/dev/null || fail "cannot select the enchanted book"
    ctl wait 2 >/dev/null
    open_menu "$1" "$2" "$3"
    put_in_slot 300 minecraft:enchanted_book
    ctl close >/dev/null 2>&1 || true
    ctl wait 3 >/dev/null
    clear_hand
    ctl command "item replace entity @s hotbar.0 with $BOOK 1" >/dev/null || fail "cannot give a book for the split"
    ctl wait 2 >/dev/null
    open_menu "$1" "$2" "$3"
    put_in_slot 301 $BOOK
    ctl close >/dev/null 2>&1 || true
    ctl wait 4 >/dev/null
}

# Both enchantments landed in the input book, in whichever order the engine lists them.
book_pair_landed() { # label list
    case "$2" in
        *minecraft:sharpness:3*minecraft:unbreaking:2*|*minecraft:unbreaking:2*minecraft:sharpness:3*) ;;
        *) fail "$1: the book's stored pair did not land: $2" ;;
    esac
}

# The split as a partition: one enchantment in exactly one of the two lists and
# both together the given pair (asserted set-wise, not by the engine's order).
check_book_split() { # label kept moved
    local label=$1 kept=$2 moved=$3
    [ "$kept" != none ] && [ "$moved" != none ] \
        || fail "$label: the split left a side empty (kept=$kept moved=$moved)"
    [ "$(echo "$kept" | tr ',' '\n' | wc -l)" = 1 ] \
        || fail "$label: the kept list is not exactly one enchantment: $kept"
    [ "$(echo "$moved" | tr ',' '\n' | wc -l)" = 1 ] \
        || fail "$label: the moved list is not exactly one enchantment: $moved"
    case ",$kept,$moved," in
        *",minecraft:sharpness:3,minecraft:unbreaking:2,"*|*",minecraft:unbreaking:2,minecraft:sharpness:3,"*) ;;
        *) fail "$label: kept+moved is not the given pair: kept=$kept moved=$moved" ;;
    esac
}

say "manual: the two-enchantment book keeps one and gives the other on the click"
TB1X=$BSX; TB1Z=$BSZ
place_table "$TB1X" "$Y" "$TB1Z" "$TABLE"
put_book_split_inputs "$TB1X" "$Y" "$TB1Z"
LINE=$(info "$TB1X" "$Y" "$TB1Z")
echo "readout before the split: $LINE"
[ "$(field input)" = minecraft:enchanted_book ] || fail "the input slot did not take the book: $LINE"
book_pair_landed "manual setup" "$(field input_ench)"
[ "$(field book)" = "$BOOK" ] || fail "the extra book did not land: $LINE"
[ "$(field output)" = none ] || fail "a split result appeared before the click: $LINE"
[ "$(field ready)" = true ] || fail "the table is not ready with the book pair: $LINE"
SPLIT_XP_BEFORE=$(field xp)
[ "$SPLIT_XP_BEFORE" = 135 ] || fail "the manual split leg does not start at 135 points: $LINE"
ctl interact "$TB1X" "$Y" "$TB1Z" >/dev/null || fail "the manual split click failed"
ctl wait 10 >/dev/null
LINE=$(info "$TB1X" "$Y" "$TB1Z")
echo "readout after the split click: $LINE"
BOOK_MANUAL_KEPT=$(field input_ench)
BOOK_MANUAL_MOVED=$(field output_ench)
[ "$(field input)" = minecraft:enchanted_book ] || fail "the manual split consumed the input book whole: $LINE"
[ "$(field output)" = minecraft:enchanted_book ] || fail "the manual split produced no enchanted book: $LINE"
[ "$(field book)" = none ] || fail "the manual split did not spend the extra book: $LINE"
check_book_split "manual" "$BOOK_MANUAL_KEPT" "$BOOK_MANUAL_MOVED"
SPLIT_XP_AFTER=$(field xp)
echo "manual split charge: $((SPLIT_XP_BEFORE - SPLIT_XP_AFTER)) (xp $SPLIT_XP_BEFORE -> $SPLIT_XP_AFTER)"
[ "$SPLIT_XP_AFTER" = "$((SPLIT_XP_BEFORE - 25))" ] \
    || fail "the manual split charged $((SPLIT_XP_BEFORE - SPLIT_XP_AFTER)) points, expected 25"
ctl command "setblock $TB1X $Y $TB1Z minecraft:air" >/dev/null
ctl wait 4 >/dev/null

say "automatic: the same book pair splits with no click"
reset_xp135
TB2X=$((BSX + 2)); TB2Z=$BSZ
place_table "$TB2X" "$Y" "$TB2Z" "$TABLE"
put_book_split_inputs "$TB2X" "$Y" "$TB2Z"
LINE=$(info "$TB2X" "$Y" "$TB2Z")
echo "readout before the automatic split: $LINE"
[ "$(field output)" = none ] || fail "the automatic split produced a result before it was on: $LINE"
AUTO_SPLIT_XP_BEFORE=$(field xp)
[ "$AUTO_SPLIT_XP_BEFORE" = 135 ] || fail "the automatic split leg does not start at 135 points: $LINE"
cfg_set automatic_disenchanting true
ctl wait 100 >/dev/null
LINE=$(info "$TB2X" "$Y" "$TB2Z")
echo "readout after the automatic split (no click): $LINE"
BOOK_AUTO_KEPT=$(field input_ench)
BOOK_AUTO_MOVED=$(field output_ench)
[ "$(field input)" = minecraft:enchanted_book ] || fail "the automatic split consumed the input book whole: $LINE"
[ "$(field output)" = minecraft:enchanted_book ] || fail "automatic mode produced no split book: $LINE"
check_book_split "automatic" "$BOOK_AUTO_KEPT" "$BOOK_AUTO_MOVED"
AUTO_SPLIT_XP_AFTER=$(field xp)
echo "automatic split charge: $((AUTO_SPLIT_XP_BEFORE - AUTO_SPLIT_XP_AFTER)) (xp $AUTO_SPLIT_XP_BEFORE -> $AUTO_SPLIT_XP_AFTER)"
[ "$AUTO_SPLIT_XP_AFTER" = "$((AUTO_SPLIT_XP_BEFORE - 25))" ] \
    || fail "the automatic split charged $((AUTO_SPLIT_XP_BEFORE - AUTO_SPLIT_XP_AFTER)) points, expected 25"
cfg_set automatic_disenchanting false
ctl wait 100 >/dev/null
ctl command "setblock $TB2X $Y $TB2Z minecraft:air" >/dev/null
ctl wait 4 >/dev/null

if [ "$SELFTEST" = 1 ]; then
    say "selftest: expect the hopper's plain stick in the input slot, the manual screen under automatic-on, no GUI texture, no drawn-cost change, no mode-label change, the manual hopper take, the manual hopper push into the table, no recipe output, the wooden pickaxe's table drop and the input book consumed whole (must fail)"
    observed=""
    [ "$HOPPER_STICK_INPUT" = minecraft:stick ] || observed="$observed hopper-input=$HOPPER_STICK_INPUT"
    [ "$MENU_MODE" = manual ] || observed="$observed mode=$MENU_MODE progress=$MENU_PROGRESS"
    [ "${TEX_COUNT:-0}" -lt 1000 ] || observed="$observed gui-texture=$TEX_COUNT"
    [ -z "$COST_DIFF" ] || observed="$observed drawn-cost-diff=$COST_DIFF (cost $COST_A -> $COST_B)"
    [ "$MODE_DIFF" = none ] || observed="$observed mode-label-diff=$MODE_DIFF (automatic-text=$MODE_TEXT_AUTO manual-text=$MODE_TEXT_MANUAL)"
    [ "$HOPPER_TAKE_MANUAL_OUTPUT" = none ] || observed="$observed hopper-take-output=$HOPPER_TAKE_MANUAL_OUTPUT"
    [ "$HOPPER_PUSH_MANUAL_BOOK" = "$BOOK" ] || observed="$observed hopper-push-book=$HOPPER_PUSH_MANUAL_BOOK"
    [ "$RECIPE_OUTPUT" = none ] || observed="$observed recipe-output=$RECIPE_OUTPUT"
    [ "$WOOD_DROP" -ge 1 ] || observed="$observed wooden-loot=$WOOD_DROP"
    [ "$BOOK_MANUAL_KEPT" = none ] || observed="$observed book-split-input=$BOOK_MANUAL_KEPT book-split-output=$BOOK_MANUAL_MOVED"
    [ "$BOOK_AUTO_KEPT" = none ] || observed="$observed auto-book-split-input=$BOOK_AUTO_KEPT auto-book-split-output=$BOOK_AUTO_MOVED"
    [ -z "$observed" ] || fail "SELFTEST (selftest, must fail): expected the impossible:$observed"
    echo "SELFTEST unexpectedly observed every inverted value"
    exit 0
fi

echo "PASS: the table dis-enchants a sharpness-3 sword onto a book for exactly 25 points, spends the book and keeps the item; an enchanted book with two enchantments keeps one and gives the other on a click and with no click under automatic mode; an unenchanted item, a missing book, no experience and a vanilla enchanting table all dis-enchant nothing and lose nothing; automatic mode fires zero-click and stays off out of range; uses_points, requires_experience and resets_repair_cost each reload live and behave as configured; the dis-enchant sound plays once per success and never on refusal; a hopper fills only the slots the same rules admit in automatic mode, can neither fill nor drain the table in manual mode, and the same push into a chest lands"
