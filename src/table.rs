//! The table's glue: the block entity Part, the click and menu Parts, the
//! declarations, the deferred experience charge and the `/disenchanting_table
//! info` readout.
//!
//! Every rule lives in [`crate::runtime`] (the retired bundle's `runtime.rs`,
//! byte-identical); this file reads the game, calls it and writes the result
//! back. Its tests pin what it *declares* (three slots and the menu, the panel
//! geometry), which component an item's enchantments live in, the exact patches
//! a strip and an output book carry, and the readout's field formatting.
use std::sync::{Arc, Mutex, PoisonError};

use mod_api::{
    BlockClick, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockEntityTypeKey, BlockPart, CanPlaceItemEvent,
    ClientHost, CommandArgumentValue, ComponentId, Compound, Host, HostTransaction, Identifier,
    InteractionResult, ItemKey, ItemResource, ItemStack, LevelRef, LevelSide, MenuPart,
    MenuSlotRulesEvent, ModContainer, PlayerRef, Registrar, Screen, ScreenDrawEvent, ScreenEvent,
    ServerHost, Tag, Text, UseItemOnEvent, UseWithoutItemEvent,
};

use crate::runtime::{
    BOOK_SLOT, Charge, DEFAULT_SETTINGS, ENCHANTED_BOOK_ITEM, INPUT_SLOT, LEVEL_EVENT_DISENCHANT,
    OUTPUT_SLOT, Plan, SLOT_COUNT, Settings, TABLE_MENU, admits, affordable_with,
    automatic_advance, charge, is_book, plan as plan_take, slot_rule, total_points,
    within_automatic_range,
};

/// The block entity type's path, in this mod's namespace.
pub(crate) const TABLE_TYPE: &str = "disenchanting_table";

/// `minecraft:enchantments`: an item's applied enchantments.
const KEY_ENCHANTMENTS: &str = "minecraft:enchantments";
/// `minecraft:stored_enchantments`: an enchanted book's own ones.
const KEY_STORED_ENCHANTMENTS: &str = "minecraft:stored_enchantments";
/// `minecraft:repair_cost`: the anvil's prior-work penalty (`resets_repair_cost`).
const KEY_REPAIR_COST: &str = "minecraft:repair_cost";

/// The fields the readout prints for one block: the three slots, the cost, the
/// player's experience and whether a click would dis-enchant.
pub(crate) struct TableSlots {
    input: Option<ItemStack>,
    book: Option<ItemStack>,
    output: Option<ItemStack>,
}

/// The carried GUI texture, as the GUI atlas names a content mod's file:
/// `assets/disenchanting_table/textures/gui/container/disenchanting_table.png`
/// is `disenchanting_table:gui/container/disenchanting_table` (namespace and
/// path under `textures/`).
const GUI_TEXTURE: &str = "disenchanting_table:gui/container/disenchanting_table";

/// The panel texture's source region (the jar's 176 × 166 panel at the top
/// left of its 256 × 256 file) and where it lands on the screen: at the menu's
/// origin, one GUI pixel per texture pixel.
fn background(origin: [f32; 2]) -> ([f32; 4], [f32; 4]) {
    let [x, y] = origin;
    ([0.0, 0.0, 176.0, 166.0], [x, y, 176.0, 166.0])
}

// ---------------------------------------------------------------------------
// Declarations
// ---------------------------------------------------------------------------

/// The block entity type declared for the table, built in `Hooks::register`.
pub(crate) fn declare(registrar: &mut dyn Registrar) -> BlockEntityTypeKey {
    registrar
        .block_entity_type(TABLE_TYPE)
        .blocks(&[TABLE_TYPE])
        .build()
}

/// The table's container: three slots every face reaches — input 0, book 1,
/// output 2 — with the input and book filling and the input and output
/// emptying, and the table's menu. Upstream's `DisEnchantingStrategy
/// .canOutputToHopper` lets a hopper put an input and a book in and take a
/// dis-enchanted item out.
pub(crate) fn container() -> ModContainer {
    let all = [INPUT_SLOT, BOOK_SLOT, OUTPUT_SLOT];
    ModContainer {
        slots: SLOT_COUNT,
        faces: std::array::from_fn(|_| all.to_vec()),
        inputs: vec![INPUT_SLOT, BOOK_SLOT],
        outputs: vec![INPUT_SLOT, OUTPUT_SLOT],
        menu: Some(TABLE_MENU.to_owned()),
    }
}

/// The table's menu (`native_screen`, API 19 at the retired pin):
/// `DisEnchantingMenu`'s 27 / 76 / 134 at y 47, in a 176 × 166 screen.
///
/// The jar's GUI texture is carried but not drawn: Horizon's plain panel and
/// slot frames are used (a gap, see `notes.md`).
pub(crate) fn menu() -> Screen {
    Screen {
        width: 176.0,
        height: 166.0,
        slots: vec![Some([27.0, 47.0]), Some([76.0, 47.0]), Some([134.0, 47.0])],
        inventory_y: 84.0,
        inventory_x: 8.0,
        own_labels: false,
        own_background: false,
        ..Screen::default()
    }
}

// ---------------------------------------------------------------------------
// Enchantments: reading a stack, writing a component
// ---------------------------------------------------------------------------

/// The component an item's enchantments live in: `crafting_enchantments` keeps
/// a book's own ones in `stored_enchantments` and every other item's applied
/// ones in `enchantments`.
fn enchantment_component(item: &str) -> &'static str {
    if crate::runtime::is_enchanted_book(item) {
        KEY_STORED_ENCHANTMENTS
    } else {
        KEY_ENCHANTMENTS
    }
}

/// A stack's enchantments as `(id, level)`, namespaced, in the engine's own
/// order. Reads the item's effective component (its own, else the item's
/// default) and accepts the pre-1.21.5 `{levels: {…}}` wrapper the engine still
/// reads, so an item carried from an older world dis-enchants too.
fn levels_of(host: &dyn Host, stack: &ItemStack) -> Vec<(String, u32)> {
    let item = stack.item().id(host);
    let Some(component) = ComponentId::new(enchantment_component(&item)) else {
        return Vec::new();
    };
    let Some(Tag::Compound(map)) = ItemResource::of(stack).value(host, &component) else {
        return Vec::new();
    };
    let wrapped = map.iter().find_map(|(key, value)| match value {
        Tag::Compound(inner) if key.to_string_lossy() == "levels" => Some(inner),
        _ => None,
    });
    wrapped
        .unwrap_or(&map)
        .iter()
        .filter_map(|(key, value)| {
            let Tag::Int(level) = value else {
                return None;
            };
            if !(1..=255).contains(level) {
                return None;
            }
            let id = key.to_string_lossy();
            let id = if id.contains(':') {
                id
            } else {
                format!("minecraft:{id}")
            };
            Some((id, u32::try_from(*level).ok()?))
        })
        .collect()
}

/// The enchantment count of a stack's own component patch, without a host
/// (the hopper-path hook has none): `stored` picks the book's component
/// exactly as [`enchantment_component`] does. Only the stack's overrides are
/// visible here, not its item's defaults, and the pre-1.21.5 `{levels: {…}}`
/// wrapper is read as [`levels_of`] reads it.
fn patch_enchantments(stack: &ItemStack, stored: bool) -> usize {
    let key = if stored {
        KEY_STORED_ENCHANTMENTS
    } else {
        KEY_ENCHANTMENTS
    };
    let Some(patch) = stack.components() else {
        return 0;
    };
    let Some(Tag::Compound(map)) = patch
        .as_nbt()
        .iter()
        .find(|(id, _)| id.to_string_lossy() == key)
        .map(|(_, value)| value)
    else {
        return 0;
    };
    let wrapped = map.iter().find_map(|(id, value)| match value {
        Tag::Compound(inner) if id.to_string_lossy() == "levels" => Some(inner),
        _ => None,
    });
    wrapped
        .unwrap_or(map)
        .iter()
        .filter(|(_, value)| matches!(value, Tag::Int(level) if (1..=255).contains(level)))
        .count()
}

/// The level map the engine writes for `minecraft:enchantments` and
/// `minecraft:stored_enchantments` in 26.3: `{id: level}` with no wrapper.
fn levels_component(levels: &[(String, u32)]) -> Tag {
    Tag::compound(levels.iter().map(|(id, level)| {
        (
            id.as_str(),
            Tag::Int(i32::try_from(*level).unwrap_or(i32::MAX)),
        )
    }))
}

/// The component patch that makes an item the stripped (or split) input of
/// `plan`: the enchantments removed, or a book's first kept, and the
/// prior-work penalty cleared (`resets_repair_cost`).
fn strip_patch(item: &str, plan: &Plan, resets_repair_cost: bool) -> Compound {
    /// The engine's explicit removal marker for one component: `!id` with an
    /// empty compound, which `apply_components` reads as "this stack has none",
    /// not as "leave the item's default".
    fn remove(patch: &mut Compound, key: &str) {
        patch.insert(
            format!("!{key}").as_str().into(),
            Tag::Compound(Compound::new()),
        );
    }
    let mut patch = Compound::new();
    match plan {
        Plan::Whole { .. } => remove(&mut patch, enchantment_component(item)),
        // A book keeps its first enchantment (`onTake`'s book branch).
        Plan::Split { kept, .. } => {
            patch.insert(
                KEY_STORED_ENCHANTMENTS.into(),
                levels_component(std::slice::from_ref(kept)),
            );
        }
    }
    if resets_repair_cost {
        remove(&mut patch, KEY_REPAIR_COST);
    }
    patch
}

/// A new enchanted book carrying `moved`.
fn book_with(host: &dyn Host, moved: &[(String, u32)]) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(ENCHANTED_BOOK_ITEM).ok()?)?;
    let mut book = ItemStack::of(key);
    let Tag::Compound(patch) = Tag::compound([(KEY_STORED_ENCHANTMENTS, levels_component(moved))])
    else {
        return None;
    };
    book.apply_components(&patch).ok()?;
    Some(book)
}

// ---------------------------------------------------------------------------
// The dis-enchant
// ---------------------------------------------------------------------------

/// A take waiting for the server tick that can charge it: the console is
/// the only surface that takes points (`give_experience_points` only gives
/// them, and `commands()` refuses inside a player's hook). The result is
/// granted *after* the charge runs, so no output ever exists before it is
/// paid for. The charge travels with the take in the units it was priced.
pub(crate) struct PendingTake {
    name: String,
    uuid: u128,
    /// The dimension the click happened in: the charged tick must commit to that
    /// table, not to a table at the same coordinates in whichever level the player
    /// now stands in.
    dimension: String,
    pos: [i32; 3],
    plan: Plan,
    moved: Vec<(String, u32)>,
    /// What the input slot held when the plan was made.
    input: InputIdentity,
    charge: Charge,
}

/// The points a charge reserves against (levels and free takes reserve none).
fn charge_points(charge: Charge) -> u32 {
    match charge {
        Charge::Points(points) => points,
        Charge::Levels(_) | Charge::Nothing => 0,
    }
}

/// What the click saw in the input slot. The deferred take is bound to it: a hopper
/// (or the player) can change the input between the click and the charged tick, and
/// applying the old plan to the new item is how a book with the previous item's
/// enchantments could be made while the original stayed intact.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InputIdentity {
    item: String,
    levels: Vec<(String, u32)>,
}

impl InputIdentity {
    fn of(host: &dyn Host, stack: &ItemStack) -> Self {
        let mut levels = levels_of(host, stack);
        levels.sort();
        Self {
            item: stack.item().id(host),
            levels,
        }
    }

    /// Whether `item` with `levels` is the input this identity was taken from.
    fn matches(&self, item: &str, levels: &[(String, u32)]) -> bool {
        let mut levels = levels.to_vec();
        levels.sort();
        self.item == item && self.levels == levels
    }
}

/// The takes a click queued and the points they already promised, by player:
/// the bar has not moved yet, so a second click would otherwise pass the same
/// affordability check.
#[derive(Default)]
pub(crate) struct Charges {
    pending: Mutex<Vec<PendingTake>>,
    reserved: Mutex<Vec<(u128, u64)>>,
}

impl Charges {
    fn reserve(&self, uuid: u128, points: u32) {
        let mut guard = self.reserved.lock().unwrap_or_else(PoisonError::into_inner);
        match guard.iter_mut().find(|(id, _)| *id == uuid) {
            Some((_, total)) => *total += u64::from(points),
            None => guard.push((uuid, u64::from(points))),
        }
    }

    fn promised(&self, uuid: u128) -> u64 {
        let guard = self.reserved.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|(id, _)| *id == uuid)
            .map_or(0, |(_, total)| *total)
    }

    fn release(&self, uuid: u128, points: u32) {
        let mut guard = self.reserved.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, total)) = guard.iter_mut().find(|(id, _)| *id == uuid) {
            *total = total.saturating_sub(u64::from(points));
        }
        guard.retain(|(_, total)| *total > 0);
    }

    fn queue(&self, take: PendingTake) {
        // An identical take is already pending (a fast second click sees
        // the same uncharged slots): queueing it again would charge twice
        // for one dis-enchant. Drop the duplicate and its reservation.
        // Keyed on the table and its bound input, not the player: the two
        // guests of an integrated game hold different uuids for the same
        // player, which is exactly how the duplicate slips in.
        let duplicate = {
            let pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            pending.iter().any(|held| {
                held.dimension == take.dimension
                    && held.pos == take.pos
                    && held.input.matches(&take.input.item, &take.input.levels)
            })
        };
        if duplicate {
            self.release(take.uuid, charge_points(take.charge));
            return;
        }
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(take);
    }

    fn take_pending(&self) -> Vec<PendingTake> {
        let mut guard = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

/// The live settings: the server config's carried knobs (`experience_cost`,
/// `automatic_disenchanting`, `automatic_disenchanting_ticks`), read at load
/// and re-read when the file changes on disk. The remaining knobs stay at the
/// baked defaults inside every snapshot.
pub(crate) struct LiveSettings {
    current: Mutex<Settings>,
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            current: Mutex::new(DEFAULT_SETTINGS),
        }
    }
}

impl LiveSettings {
    pub(crate) fn set(&self, settings: Settings) {
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = settings;
    }

    pub(crate) fn settings(&self) -> Settings {
        *self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A right click on the table with an eligible input, a book and an empty
/// output slot: upstream's `onTake` in one step — strip or split the input,
/// spend one book, put the produced enchanted book in the output slot, charge
/// the experience — and consume the click. Anything else answers `None`, so the
/// click falls through to the template's use path and opens the menu, and every
/// refusal leaves all three slots exactly as they were.
pub(crate) fn disenchant(
    charges: &Charges,
    live: &LiveSettings,
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
) -> Option<InteractionResult> {
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let entity = host.block_entity(level, click.pos)?;
    let slots = read_slots(&*host, entity)?;
    // The produced book waits in the output slot; a click then opens the menu.
    if slots.output.is_some() {
        return None;
    }
    // The book slot must hold an actual book, not merely nothing: a hopper can
    // put anything in, and the take spends whatever sits there.
    let book = slots.book?;
    if !is_book(&book.item().id(&*host)) {
        return None;
    }
    let input = slots.input?;
    let levels = levels_of(&*host, &input);
    let view: Vec<(&str, u32)> = levels
        .iter()
        .map(|(id, level)| (id.as_str(), *level))
        .collect();
    let plan = plan_take(&input.item().id(&*host), &view)?;
    // Bound now, so the charged tick can refuse if the slot changed in between.
    let identity = InputIdentity::of(&*host, &input);
    let moved = match &plan {
        Plan::Whole { moved } | Plan::Split { moved, .. } => moved.clone(),
    };
    let settings = live.settings();
    let cost = charge(settings, player.is_creative(&*host).unwrap_or(false));
    let (xp_level, xp_progress) = player.experience(&*host).map_or((0, 0.0), |experience| {
        (experience.level, experience.progress)
    });
    // A take already queued this tick has promised its points but not spent
    // them, so the bar still reads the old balance.
    if !affordable_with(cost, xp_level, xp_progress, charges.promised(player.uuid())) {
        let _ = player.action_bar(host, Text::literal("Not enough experience to dis-enchant"));
        return None;
    }
    match cost {
        // Paid in points: charge first, next tick, then hand the result over.
        Charge::Points(points) => {
            let name = player.name(&*host)?;
            charges.reserve(player.uuid(), points);
            charges.queue(PendingTake {
                name,
                uuid: player.uuid(),
                dimension: level
                    .dimension()
                    .id(&*host)
                    .unwrap_or_else(|| host.dimension().to_owned()),
                pos: click.pos,
                plan,
                moved,
                input: identity,
                charge: Charge::Points(points),
            });
            let _ = player.action_bar(
                host,
                Text::literal(format!("Dis-enchanting costs {points} experience")),
            );
            Some(InteractionResult::Consume)
        }
        // Levels come off here, where the acting player is reachable.
        Charge::Levels(levels) => {
            let levels = i32::try_from(levels).unwrap_or(i32::MAX);
            if !player.give_levels(host, -levels) {
                return None;
            }
            if !finish(
                host,
                level,
                click.pos,
                &plan,
                &moved,
                Some(&identity),
                &settings,
            ) {
                // The write did not happen: give the levels back.
                let _ = player.give_levels(host, levels);
            } else {
                play_disenchant_sound(host, level, click.pos);
            }
            Some(InteractionResult::Consume)
        }
        Charge::Nothing => {
            if finish(
                host,
                level,
                click.pos,
                &plan,
                &moved,
                Some(&identity),
                &settings,
            ) {
                play_disenchant_sound(host, level, click.pos);
                Some(InteractionResult::Consume)
            } else {
                None
            }
        }
    }
}

/// Strips or splits the input, spends one book and puts the produced book in the
/// output slot — upstream's `onTake` in one step. Every slot write is in the
/// caller's transaction, so a refusal anywhere leaves all three as they were.
fn finish(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    plan: &Plan,
    moved: &[(String, u32)],
    expected: Option<&InputIdentity>,
    settings: &Settings,
) -> bool {
    host.transaction(|host, tx| -> Result<bool, ()> {
        // The table itself must still be there: the block entity alone could be
        // another block's, or the table could have been broken and replaced.
        let Some(block) = level.block(&*host, pos) else {
            return Ok(false);
        };
        if !crate::runtime::is_table(&block.id(&*host)) {
            return Ok(false);
        }
        let Some(entity) = host.block_entity(level, pos) else {
            return Ok(false);
        };
        let Ok(input) = entity.item_slot(&*host, INPUT_SLOT as u32) else {
            return Ok(false);
        };
        let Ok(book) = entity.item_slot(&*host, BOOK_SLOT as u32) else {
            return Ok(false);
        };
        let Ok(output) = entity.item_slot(&*host, OUTPUT_SLOT as u32) else {
            return Ok(false);
        };
        if output.is_some_and(|stack| stack.count() > 0) {
            return Ok(false);
        }
        let Some(input) = input.filter(|stack| stack.count() > 0) else {
            return Ok(false);
        };
        // The book is spent here, so it must still be one: a hopper, a save, or
        // the tick between the click and the charge may have put something else
        // there.
        let Some(book) =
            book.filter(|stack| stack.count() > 0 && is_book(&stack.item().id(&*host)))
        else {
            return Ok(false);
        };
        let item = input.item().id(&*host);
        // The deferred take is bound to what the click saw. A changed input would
        // otherwise get the old item's enchantments on a book while the original
        // stayed intact.
        if let Some(expected) = expected
            && !expected.matches(&item, &levels_of(&*host, &input))
        {
            return Ok(false);
        }
        let patch = strip_patch(&item, plan, settings.resets_repair_cost);
        let mut stripped = input;
        stripped.apply_components(&patch).map_err(|_| ())?;
        let produced = book_with(&*host, moved).ok_or(())?;
        let left = book.count().saturating_sub(1);
        let mut book_left = book;
        let book_left = (left > 0 && book_left.set_count(left).is_ok()).then_some(book_left);
        entity
            .set_item_slot(host, tx, INPUT_SLOT as u32, Some(stripped))
            .map_err(|_| ())?;
        entity
            .set_item_slot(host, tx, BOOK_SLOT as u32, book_left)
            .map_err(|_| ())?;
        entity
            .set_item_slot(host, tx, OUTPUT_SLOT as u32, Some(produced))
            .map_err(|_| ())?;
        // Vanilla's `setChanged`: comparators and any open menu re-read the
        // slots, as upstream's own slot writes notify.
        let _ = entity.set_changed(host);
        Ok(true)
    })
    .unwrap_or(false)
}

/// The take sound: upstream plays level event 1503 at the table on every
/// successful take (manual `onTake`, automatic fire), never on a refusal —
/// `level_event` is the server route to the near players, actor included.
fn play_disenchant_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let _ = level.level_event(host, LEVEL_EVENT_DISENCHANT, pos, 0);
}

/// End of a running server tick (`server_tick`): run the charges the clicks
/// queued. `commands().run_command` is the only surface that takes experience
/// points, and it refuses inside a player's hook, so the click cannot charge
/// itself.
pub(crate) fn run_charges(charges: &Charges, live: &LiveSettings, host: &mut dyn ServerHost) {
    for take in charges.take_pending() {
        let reserved = charge_points(take.charge);
        let charged = match take.charge {
            Charge::Points(points) => host
                .commands()
                .run_command(&format!("xp add {} -{points} points", take.name)),
            Charge::Levels(levels) => host
                .commands()
                .run_command(&format!("xp add {} -{levels} levels", take.name)),
            Charge::Nothing => true,
        };
        if !charged {
            // Nothing was charged and nothing is granted; the promise goes.
            charges.release(take.uuid, reserved);
            continue;
        }
        // The click's own dimension, not wherever the player stands now.
        let level = host.level(&take.dimension);
        let settings = live.settings();
        let applied = level.is_some_and(|level| {
            finish(
                host,
                level,
                take.pos,
                &take.plan,
                &take.moved,
                Some(&take.input),
                &settings,
            )
        });
        if applied {
            if let Some(level) = level {
                play_disenchant_sound(host, level, take.pos);
            }
        } else {
            // The table or its output slot is gone: refund, so a paid-for take
            // never vanishes. By the same console name the charge used, so
            // the refund travels the same route as the charge.
            let refund = match take.charge {
                Charge::Points(points) => {
                    format!("xp add {} {points} points", take.name)
                }
                Charge::Levels(levels) => {
                    format!("xp add {} {levels} levels", take.name)
                }
                Charge::Nothing => String::new(),
            };
            if !refund.is_empty() {
                let _ = host.commands().run_command(&refund);
            }
        }
        charges.release(take.uuid, reserved);
    }
}

// ---------------------------------------------------------------------------
// The readout
// ---------------------------------------------------------------------------

/// The `/disenchanting_table info <pos>` line: one line with the input, book and
/// output slots and their enchantments, the cost, the player's points and
/// level, and whether the slots hold what a dis-enchant needs (the experience is
/// reported beside it, not folded in).
pub(crate) fn readout(
    host: &mut dyn ServerHost,
    pos: [i32; 3],
    player: Option<PlayerRef>,
    live: &LiveSettings,
) -> String {
    let level = player
        .and_then(|player| player.level(&*host))
        .or_else(|| host.level(host.dimension()));
    let Some(level) = level else {
        return "minecraft:air: not a dis-enchanting table".to_owned();
    };
    let block = level
        .block(&*host, pos)
        .map_or_else(|| "minecraft:air".to_owned(), |block| block.id(&*host));
    if !crate::runtime::is_table(&block) {
        return format!("{block}: not a dis-enchanting table");
    }
    let entity = host.block_entity(level, pos);
    let Some(slots) = entity.and_then(|entity| read_slots(&*host, entity)) else {
        return format!("{block}: not a dis-enchanting table");
    };
    let progress = entity
        .and_then(|entity| entity.data(&*host))
        .map_or(0, |data| saved_int(&Tag::Compound(data), "Progress"));
    let mode = if live.settings().automatic_disenchanting {
        "automatic"
    } else {
        "manual"
    };
    let cost = match charge(live.settings(), false) {
        Charge::Points(points) => u64::from(points),
        Charge::Levels(levels) => u64::from(levels),
        Charge::Nothing => 0,
    };
    let (points, experience_level) =
        player
            .and_then(|player| player.experience(&*host))
            .map_or((0, 0), |experience| {
                (
                    total_points(experience.level, experience.progress),
                    experience.level,
                )
            });
    let ready = slots.output.is_none()
        && slots.input.as_ref().is_some_and(|input| {
            let levels = levels_of(&*host, input);
            let view: Vec<(&str, u32)> = levels
                .iter()
                .map(|(id, level)| (id.as_str(), *level))
                .collect();
            crate::runtime::can_disenchant(&input.item().id(&*host), &view)
        })
        && slots
            .book
            .as_ref()
            .is_some_and(|book| is_book(&book.item().id(&*host)));
    let name = |stack: Option<&ItemStack>| {
        stack.map_or_else(|| "none".to_owned(), |stack| stack.item().id(&*host))
    };
    let enchantments = |stack: Option<&ItemStack>| {
        stack.map_or_else(
            || "none".to_owned(),
            |stack| enchant_list(&levels_of(&*host, stack)),
        )
    };
    format!(
        "{block}: input={} input_ench={} book={} output={} output_ench={} cost={cost} mode={mode} \
         progress={progress} xp={points} level={experience_level} ready={ready}",
        name(slots.input.as_ref()),
        enchantments(slots.input.as_ref()),
        name(slots.book.as_ref()),
        name(slots.output.as_ref()),
        enchantments(slots.output.as_ref()),
    )
}

/// `minecraft:sharpness:3,minecraft:unbreaking:2`, or `none` when there are no
/// enchantments.
fn enchant_list(levels: &[(String, u32)]) -> String {
    if levels.is_empty() {
        return "none".to_owned();
    }
    levels
        .iter()
        .map(|(id, level)| format!("{id}:{level}"))
        .collect::<Vec<_>>()
        .join(",")
}

// ---------------------------------------------------------------------------
// Shared reads
// ---------------------------------------------------------------------------

/// The table's three slots, cloned out of its block entity.
fn read_slots(host: &dyn Host, entity: BlockEntityRef) -> Option<TableSlots> {
    let slot = |index: usize| {
        entity
            .item_slot(host, index as u32)
            .ok()
            .flatten()
            .filter(|stack| stack.count() > 0)
    };
    Some(TableSlots {
        input: slot(INPUT_SLOT),
        book: slot(BOOK_SLOT),
        output: slot(OUTPUT_SLOT),
    })
}

/// The command's `<pos>` argument, resolved by the server's dispatcher.
pub(crate) fn block_pos(argument: Option<&CommandArgumentValue>) -> Option<[i32; 3]> {
    match argument? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Parts
// ---------------------------------------------------------------------------

/// The table's declaration parts: the block entity and its screen.
pub(crate) struct TablePart {
    pub(crate) charges: Arc<Charges>,
    pub(crate) live: Arc<LiveSettings>,
    /// The item keys the hostless hopper-path admission compares against,
    /// resolved at registration (an `ItemKey` is opaque without a host).
    pub(crate) book: ItemKey,
    pub(crate) enchanted_book: ItemKey,
}

#[mod_api::horizon_part]
impl BlockPart for TablePart {}

#[mod_api::horizon_part]
impl BlockEntityPart for TablePart {
    /// `EntityBlock.newBlockEntity`: the slots are its whole state, so it saves
    /// nothing of its own and a reverted write inside a tick has nothing to lose.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// The table's three-slot layout on an open menu.
    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(menu())
    }

    /// The mode label and (in automatic mode) the progress count at the
    /// top of the panel, the cost under the book slot. Mode and progress
    /// ride the synced menu data slots the tick writes, so the client
    /// draws the server's state, not its own settings copy.
    ///
    /// The jar's own GUI texture is drawn first, over the plain panel the
    /// menu already laid down: a missing sprite (`false`) leaves that panel
    /// visible, so the screen stays usable.
    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        let (src, dst) = background(event.origin);
        let _ = event.draw.sprite(GUI_TEXTURE, src, dst, None);
        let cost = match charge(self.live.settings(), false) {
            Charge::Points(points) => format!("{points} XP"),
            Charge::Levels(levels) => format!("{levels} levels"),
            Charge::Nothing => "free".to_owned(),
        };
        let [x, y] = event.origin;
        let progress = event.data.first().copied().unwrap_or(0);
        let automatic = event.data.get(1).copied().unwrap_or(0) != 0;
        event.draw.text(
            crate::runtime::mode_label(automatic),
            [x + 8.0, y + 20.0],
            0xFF404040,
            false,
        );
        if automatic {
            event.draw.text(
                &format!("{progress}"),
                [x + 120.0, y + 68.0],
                0xFF40_4040,
                false,
            );
        }
        event
            .draw
            .text(&cost, [x + 8.0, y + 68.0], 0xFF40_4040, false);
    }

    /// The table ticks: upstream's automatic mode counts eligible ticks in
    /// its saved `Progress` and fires a bound take for the nearest player.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One server tick of this table: with automatic mode off, nothing (and
    /// no write-back) happens; on, progress advances per
    /// `runtime::automatic_advance` and a fired take joins the same deferred
    /// charge queue a click uses, so the production lands through `finish`
    /// at the tick's end exactly as a manual take does.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        automatic_tick(&self.charges, &self.live, host, event);
    }

    /// The hopper path's admission (`Container.canPlaceItem`): hoppers,
    /// droppers, `/loot insert` and the item capability ask it before a stack
    /// moves into the input or book slot. Upstream's `canPlaceItem` is the
    /// menu's `mayPlace` rule, so it answers with the same [`admits`]. It has
    /// no host, so the stack is read from what it carries: the item keys
    /// resolved at registration and the enchantments in its component patch.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let slot = usize::try_from(event.slot).ok()?;
        let item = event.stack.item();
        let is_enchanted_book = item == self.enchanted_book;
        admits(
            slot,
            item == self.book,
            is_enchanted_book,
            patch_enchantments(event.stack, is_enchanted_book),
        )
    }
}

/// The level in place for a hook that isn't told it (`block_entity_tick`
/// included), as the proven ticking-block pattern resolves it.
fn in_place_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// A saved int, 0 when absent or of another type.
fn saved_int(saved: &Tag, key: &str) -> u32 {
    match saved.get(key) {
        Some(Tag::Int(value)) => u32::try_from(*value).unwrap_or(0),
        _ => 0,
    }
}

/// Write the menu data slots `[progress, mode]`; true when they changed
/// (the tick then answers Changed so the sync goes out this tick).
fn write_menu_data(
    event: &mut BlockEntityTickEvent<'_>,
    settings: &Settings,
    progress: u32,
) -> bool {
    if event.entity.data.len() < 2 {
        event.entity.data.resize(2, 0);
    }
    let values = crate::runtime::menu_data(settings, progress);
    if event.entity.data[..2] == values {
        return false;
    }
    event.entity.data[..2].copy_from_slice(&values);
    true
}

/// Write one int into a saved compound.
fn set_saved_int(saved: &mut Tag, key: &str, value: u32) {
    if let Tag::Compound(nbt) = saved {
        let value = i32::try_from(value).unwrap_or(i32::MAX);
        nbt.insert(key.into(), Tag::Int(value));
    }
}

/// Upstream's automatic tick (`DisEnchantingTableBlockEntity.tick`): count
/// eligible ticks in the saved `Progress`, then fire one bound take charged
/// to the nearest player in range. The block entity is out of the world
/// during its own tick, so validation reads the event's slots and the take
/// itself is queued for the end-of-tick charge, like a click's.
fn automatic_tick(
    charges: &Charges,
    live: &LiveSettings,
    host: &mut dyn ServerHost,
    event: &mut BlockEntityTickEvent<'_>,
) {
    let settings = live.settings();
    if event.entity.items.len() != SLOT_COUNT {
        event.entity.items.resize(SLOT_COUNT, None);
    }
    let pos = event.pos;
    let level = in_place_level(&*host);
    let dimension = level
        .and_then(|level| level.dimension().id(&*host))
        .unwrap_or_else(|| host.dimension().to_owned());
    if !settings.automatic_disenchanting {
        // Manual mode still publishes its (preserved) progress and the
        // manual mode flag, so an open screen draws the right label — but
        // only from the guest that loaded the config: the integrated
        // client guest tick writes from default settings and would
        // overwrite the server's synced mode/progress every tick
        // (measured: the frame drew MANUAL under automatic-on).
        if settings == DEFAULT_SETTINGS {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let saved_progress = saved_int(&Tag::Compound(event.entity.nbt.clone()), "Progress");
        if !write_menu_data(event, &settings, saved_progress) {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
        return;
    }
    // The slots, from the event's own copies: eligible input, a real book,
    // empty output — the same gates the menu rules and the click apply.
    let plan_and_identity = (|| {
        let input = event.entity.items[INPUT_SLOT].as_ref()?;
        let book = event.entity.items[BOOK_SLOT].as_ref()?;
        if !is_book(&book.item().id(&*host)) {
            return None;
        }
        if event.entity.items[OUTPUT_SLOT]
            .as_ref()
            .is_some_and(|stack| stack.count() > 0)
        {
            return None;
        }
        let levels = levels_of(&*host, input);
        let view: Vec<(&str, u32)> = levels
            .iter()
            .map(|(id, level)| (id.as_str(), *level))
            .collect();
        let plan = plan_take(&input.item().id(&*host), &view)?;
        let moved = match &plan {
            Plan::Whole { moved } | Plan::Split { moved, .. } => moved.clone(),
        };
        Some((plan, moved, InputIdentity::of(&*host, input)))
    })();
    // Upstream picks the nearest player first (`getNearestPlayer`), then
    // requires that player to afford the take; nobody in range, or the
    // nearest unable to pay, resets the count.
    let nearest = level.and_then(|level| {
        let players = level.online_players(&*host)?;
        let mut best: Option<(f64, PlayerRef)> = None;
        for player in players {
            let Some(feet) = player.entity().position(&*host) else {
                continue;
            };
            if !within_automatic_range(feet, pos) {
                continue;
            }
            let dx = feet[0] - f64::from(pos[0]);
            let distance_sq = dx * dx
                + (feet[1] - f64::from(pos[1])).powi(2)
                + (feet[2] - f64::from(pos[2])).powi(2);
            if best.as_ref().is_none_or(|(held, _)| distance_sq < *held) {
                best = Some((distance_sq, player));
            }
        }
        best.map(|(_, player)| player)
    });
    let payer = nearest.and_then(|player| {
        let cost = charge(settings, player.is_creative(&*host).unwrap_or(false));
        let (xp_level, xp_progress) = player.experience(&*host).map_or((0, 0.0), |experience| {
            (experience.level, experience.progress)
        });
        affordable_with(cost, xp_level, xp_progress, charges.promised(player.uuid()))
            .then_some((player, cost))
    });
    let eligible = plan_and_identity.is_some() && payer.is_some();
    let mut saved = Tag::Compound(std::mem::take(&mut event.entity.nbt));
    let progress = saved_int(&saved, "Progress");
    let (next, fired) =
        automatic_advance(progress, eligible, settings.automatic_disenchanting_ticks);
    set_saved_int(&mut saved, "Progress", next);
    if let Tag::Compound(nbt) = saved {
        event.entity.nbt = nbt;
    }
    if fired
        && let (Some((plan, moved, identity)), Some((player, cost))) = (plan_and_identity, payer)
    {
        // Every charge kind takes the click's deferred route here: the
        // block entity is out of the world during its tick, so the take
        // itself lands at tick end through `finish`, charged by name in
        // the units it was priced.
        if let Some(name) = player.name(&*host) {
            charges.reserve(player.uuid(), charge_points(cost));
            charges.queue(PendingTake {
                name,
                uuid: player.uuid(),
                dimension,
                pos,
                plan,
                moved,
                input: identity,
                charge: cost,
            });
        }
    }
    let data_changed = write_menu_data(event, &settings, next);
    if next == progress && !fired && !data_changed {
        *event.reply = BlockEntityTickReply::Unchanged;
    }
}

/// The click: a right click with a hand, either empty or full.
pub(crate) struct ClickPart {
    pub(crate) charges: Arc<Charges>,
    pub(crate) live: Arc<LiveSettings>,
}

#[mod_api::horizon_part]
impl BlockPart for ClickPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        disenchant(&self.charges, &self.live, host, event.click)
    }

    /// The same click with an empty hand: the SDK asks `use_without_item` for
    /// the main hand when the block's `use_item_on` asks for it, and an empty
    /// hand must dis-enchant too.
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        disenchant(&self.charges, &self.live, host, event.click)
    }
}

/// The menu's slot rules.
pub(crate) struct MenuRulesPart;

#[mod_api::horizon_part]
impl MenuPart for MenuRulesPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let item = event.stack.item().id(host);
        let levels = levels_of(host, event.stack);
        let view: Vec<(&str, u32)> = levels
            .iter()
            .map(|(id, level)| (id.as_str(), *level))
            .collect();
        slot_rule(
            event.menu,
            event.slot,
            &item,
            &view,
            &mut event.may_place,
            &mut event.max_stack,
        );
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_deferred_take_is_bound_to_the_input_it_saw() {
        let seen = InputIdentity {
            item: "minecraft:diamond_sword".to_owned(),
            levels: vec![("minecraft:sharpness".to_owned(), 5)],
        };
        assert!(seen.matches(
            "minecraft:diamond_sword",
            &[("minecraft:sharpness".to_owned(), 5)]
        ));
        assert!(
            !seen.matches(
                "minecraft:iron_sword",
                &[("minecraft:sharpness".to_owned(), 5)]
            ),
            "a different item must not receive the old plan"
        );
        assert!(
            !seen.matches(
                "minecraft:diamond_sword",
                &[("minecraft:smite".to_owned(), 1)]
            ),
            "different enchantments must not receive the old plan"
        );
    }

    use super::*;
    use crate::runtime::TABLE_BLOCK;

    #[test]
    fn a_duplicate_pending_take_is_queued_once() {
        // The block-entity tick can fire twice in one tick (integrated
        // client + server), and a fast second click sees the same uncharged
        // slots: the identical bound take must not queue (or charge) twice.
        fn take(uuid: u128) -> PendingTake {
            PendingTake {
                name: "Player".to_owned(),
                uuid,
                dimension: "minecraft:overworld".to_owned(),
                pos: [0, 102, 0],
                plan: Plan::Whole {
                    moved: vec![("minecraft:sharpness".to_owned(), 3)],
                },
                moved: vec![("minecraft:sharpness".to_owned(), 3)],
                input: InputIdentity {
                    item: "minecraft:diamond_sword".to_owned(),
                    levels: vec![("minecraft:sharpness".to_owned(), 3)],
                },
                charge: Charge::Points(30),
            }
        }
        let charges = Charges::default();
        charges.reserve(42, 30);
        charges.queue(take(42));
        // The integrated double-tick sees the same player under a second
        // guest uuid: the duplicate must still be dropped (and its
        // reservation released), or the take charges twice.
        charges.reserve(43, 30);
        charges.queue(take(43));
        assert_eq!(charges.take_pending().len(), 1);
        assert_eq!(charges.promised(42), 30);
        assert_eq!(charges.promised(43), 0);
    }

    #[test]
    fn the_table_declares_three_slots_and_its_menu() {
        let container = container();
        assert_eq!(container.slots, SLOT_COUNT, "input, book and output");
        assert_eq!(container.inputs, vec![INPUT_SLOT, BOOK_SLOT]);
        assert_eq!(
            container.outputs,
            vec![INPUT_SLOT, OUTPUT_SLOT],
            "upstream's canOutputToHopper"
        );
        assert_eq!(
            container.faces,
            std::array::from_fn(|_| vec![INPUT_SLOT, BOOK_SLOT, OUTPUT_SLOT]),
            "a hopper reaches all three from every face"
        );
        assert_eq!(container.menu.as_deref(), Some(TABLE_MENU));
    }

    #[test]
    fn the_declared_type_is_the_table_s_own_block() {
        assert_eq!(
            format!("disenchanting_table:{TABLE_TYPE}"),
            TABLE_BLOCK,
            "the type's blocks are bare names in the mod's namespace"
        );
    }

    #[test]
    fn the_screen_is_upstream_s_panel_with_three_slots() {
        let screen = menu();
        assert_eq!([screen.width, screen.height], [176.0, 166.0]);
        assert_eq!(
            screen.slots,
            vec![Some([27.0, 47.0]), Some([76.0, 47.0]), Some([134.0, 47.0])],
            "DisEnchantingMenu's input, book and output"
        );
        assert_eq!([screen.inventory_x, screen.inventory_y], [8.0, 84.0]);
        assert!(!screen.own_labels && !screen.own_background);
    }

    #[test]
    fn the_enchantment_component_follows_the_item() {
        assert_eq!(
            enchantment_component("minecraft:diamond_sword"),
            KEY_ENCHANTMENTS
        );
        assert_eq!(
            enchantment_component(ENCHANTED_BOOK_ITEM),
            KEY_STORED_ENCHANTMENTS,
            "crafting_enchantments keeps a book's own ones"
        );
    }

    #[test]
    fn the_output_component_is_the_direct_level_map_the_engine_writes() {
        let moved = vec![("minecraft:sharpness".to_owned(), 3)];
        let Tag::Compound(map) = levels_component(&moved) else {
            panic!("the level map is a compound");
        };
        assert_eq!(map.len(), 1);
        assert_eq!(
            Tag::Compound(map).get("minecraft:sharpness"),
            Some(&Tag::Int(3)),
            "26.3 writes the map directly, with no `levels` wrapper"
        );
    }

    #[test]
    fn an_item_gives_every_enchantment_and_keeps_none() {
        let plan = plan_take("minecraft:diamond_sword", &[("minecraft:sharpness", 3)])
            .expect("an enchanted item has a plan");
        let patch = Tag::Compound(strip_patch("minecraft:diamond_sword", &plan, true));
        assert_eq!(
            patch.get("!minecraft:enchantments"),
            Some(&Tag::Compound(Compound::new())),
            "the component is removed, not left empty"
        );
        assert_eq!(
            patch.get("!minecraft:repair_cost"),
            Some(&Tag::Compound(Compound::new())),
            "resets_repair_cost clears the prior-work penalty"
        );
    }

    #[test]
    fn a_book_keeps_its_first_enchantment() {
        let plan = plan_take(
            ENCHANTED_BOOK_ITEM,
            &[("minecraft:sharpness", 3), ("minecraft:unbreaking", 2)],
        )
        .expect("a two-enchantment book has a plan");
        let patch = Tag::Compound(strip_patch(ENCHANTED_BOOK_ITEM, &plan, true));
        let Some(Tag::Compound(kept)) = patch.get(KEY_STORED_ENCHANTMENTS) else {
            panic!("a split sets the book's own component");
        };
        assert_eq!(kept.len(), 1);
        assert_eq!(
            Tag::Compound(kept.clone()).get("minecraft:sharpness"),
            Some(&Tag::Int(3))
        );
    }

    #[test]
    fn the_screen_texture_is_the_carried_gui_file_at_the_panel() {
        assert_eq!(
            GUI_TEXTURE, "disenchanting_table:gui/container/disenchanting_table",
            "the GUI atlas names a content mod's file namespace:path under textures/"
        );
        let (src, dst) = background([12.0, 34.0]);
        assert_eq!(
            src,
            [0.0, 0.0, 176.0, 166.0],
            "the 176x166 panel in the file"
        );
        assert_eq!(
            dst,
            [12.0, 34.0, 176.0, 166.0],
            "drawn at the screen origin"
        );
    }

    #[test]
    fn the_readout_lists_enchantments_compactly() {
        let levels = vec![
            ("minecraft:sharpness".to_owned(), 3),
            ("minecraft:unbreaking".to_owned(), 2),
        ];
        assert_eq!(
            enchant_list(&levels),
            "minecraft:sharpness:3,minecraft:unbreaking:2"
        );
        assert_eq!(enchant_list(&[]), "none");
    }
}
