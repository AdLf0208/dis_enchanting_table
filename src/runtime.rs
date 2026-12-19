// The Dis-Enchanting Table's pure engine: which item may be dis-enchanted,
// what the output book takes, what each menu slot accepts, and the experience
// cost model.
//
// Game-free: the build script's block entity, menu rules, interaction and
// command are thin adapters over these functions, and the same file is the
// standalone library's `cargo test` target.
//
// Read from Dis-Enchanting Table 5.0.2 (`DisEnchantingHelper`,
// `DisEnchantingStrategy`, `DisEnchantingMenu`, `ExperienceHelper`) on the
// upstream 1.21.6 branch; see `../../FINDINGS.md`. The experience thresholds are
// vanilla's, not upstream's half-dropping `n / 2` sum.

/// The item the extra slot takes (`SlotPredicates.VALID_EXTRA`).
pub const BOOK_ITEM: &str = "minecraft:book";

/// The item whose enchantments are stored, not applied.
pub const ENCHANTED_BOOK_ITEM: &str = "minecraft:enchanted_book";

/// The block this port registers (`ModBlocks` uses `mod_id` for its own path).
pub const TABLE_BLOCK: &str = "disenchanting_table:disenchanting_table";

/// The menu type the content mod declares (`data/<id>/horizon/menu/<name>.json`).
pub const TABLE_MENU: &str = "disenchanting_table:disenchanting_table";

/// `TileEntityConstants.INPUT_SLOT` / `EXTRA_SLOT` / `OUTPUT_SLOT`.
pub const INPUT_SLOT: usize = 0;
pub const BOOK_SLOT: usize = 1;
pub const OUTPUT_SLOT: usize = 2;
pub const SLOT_COUNT: usize = 3;

/// `disenchanting_table-server.toml`'s defaults.
pub const DEFAULT_SETTINGS: Settings = Settings {
    automatic_disenchanting: false,
    automatic_disenchanting_ticks: 10,
    resets_repair_cost: true,
    requires_experience: true,
    uses_points: true,
    experience_cost: 25,
};

/// The server config's knobs. Only `experience_cost` is carried by a config
/// file so far (plus its default text); the rest stay at these baked values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `automatic_disenchanting`: a 10-tick auto mode; not ported (gap).
    pub automatic_disenchanting: bool,
    /// `automatic_disenchanting_ticks`.
    pub automatic_disenchanting_ticks: u32,
    /// `resets_repair_cost`: clear the input's prior-work penalty.
    pub resets_repair_cost: bool,
    /// `requires_experience`.
    pub requires_experience: bool,
    /// `uses_points`: charge points (true) or levels (false).
    pub uses_points: bool,
    /// `experience_cost`: points or levels, by `uses_points`.
    pub experience_cost: u32,
}

/// The `experience_cost` a config text carries, over the baked default.
///
/// Upstream reads its hand-rolled TOML once at startup
/// (`DisEnchantingTableServer.createOrLoadConfiguration`): a missing file
/// copies the bundled asset unparsed, and `experience_cost` is read with no
/// default (`getLong` + `toIntExact`, so an absent or overflowing value
/// throws). This port instead keeps the baked default for a missing or
/// unparsable value and clamps out-of-range values into the Java `int` range
/// upstream stores, warning either way; unknown keys are ignored, so a full
/// upstream six-key file loads cleanly until those knobs are carried too.
#[must_use]
pub fn parse_experience_cost(text: &str) -> (u32, Vec<String>) {
    let (settings, warnings) = parse_settings(text);
    (settings.experience_cost, warnings)
}

/// The settings a config text carries, over the baked defaults: the knobs
/// this build enforces (`experience_cost`, `automatic_disenchanting`,
/// `automatic_disenchanting_ticks`). Unknown keys are ignored; a bad value
/// keeps the baked default (or clamps into the Java `int` range upstream
/// stores) with a warning either way.
#[must_use]
pub fn parse_settings(text: &str) -> (Settings, Vec<String>) {
    let mut settings = DEFAULT_SETTINGS;
    let mut warnings = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            warnings.push(format!("ignored line: {line}"));
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "experience_cost" => {
                settings.experience_cost = parse_clamped_u32(value, key, &mut warnings);
            }
            "automatic_disenchanting_ticks" => {
                settings.automatic_disenchanting_ticks =
                    parse_clamped_u32(value, key, &mut warnings);
            }
            "automatic_disenchanting" => match value {
                "true" => settings.automatic_disenchanting = true,
                "false" => settings.automatic_disenchanting = false,
                _ => warnings.push(format!("{key}: not a boolean: {value}")),
            },
            "resets_repair_cost" => match value {
                "true" => settings.resets_repair_cost = true,
                "false" => settings.resets_repair_cost = false,
                _ => warnings.push(format!("{key}: not a boolean: {value}")),
            },
            "requires_experience" => match value {
                "true" => settings.requires_experience = true,
                "false" => settings.requires_experience = false,
                _ => warnings.push(format!("{key}: not a boolean: {value}")),
            },
            "uses_points" => match value {
                "true" => settings.uses_points = true,
                "false" => settings.uses_points = false,
                _ => warnings.push(format!("{key}: not a boolean: {value}")),
            },
            _ => {}
        }
    }
    (settings, warnings)
}

/// One integer knob: an unparsable value keeps the baked default for its key,
/// an out-of-range one clamps into `0..=i32::MAX`; both warn.
fn parse_clamped_u32(value: &str, key: &str, warnings: &mut Vec<String>) -> u32 {
    let fallback = match key {
        "automatic_disenchanting_ticks" => DEFAULT_SETTINGS.automatic_disenchanting_ticks,
        _ => DEFAULT_SETTINGS.experience_cost,
    };
    match value.parse::<i64>() {
        Ok(parsed) if parsed < 0 => {
            warnings.push(format!("{key}: clamped from {parsed} to 0"));
            0
        }
        Ok(parsed) if parsed > i64::from(i32::MAX) => {
            warnings.push(format!(
                "{key}: clamped from {parsed} to {i32_MAX}",
                i32_MAX = i32::MAX
            ));
            u32::try_from(i32::MAX).expect("i32 length fits in u32")
        }
        Ok(parsed) => u32::try_from(parsed).expect("a clamped value fits in u32"),
        Err(_) => {
            warnings.push(format!("{key}: not a number: {value}"));
            fallback
        }
    }
}

/// The config file's default text: every carried knob, with upstream's
/// wording (the full six-key upstream inventory).
#[must_use]
pub fn experience_cost_toml(cost: u32) -> String {
    settings_toml(&Settings {
        experience_cost: cost,
        ..DEFAULT_SETTINGS
    })
}

/// The config file's text for a settings value.
#[must_use]
pub fn settings_toml(settings: &Settings) -> String {
    format!(
        "# Disenchanting will occur automatically, taking XP from the nearest player\n\
         automatic_disenchanting = {}\n\
         \n\
         # How long (in ticks) until automatic disenchanting occurs\n\
         automatic_disenchanting_ticks = {}\n\
         \n\
         # Disenchanting an item will also reset its repair cost at anvils\n\
         resets_repair_cost = {}\n\
         \n\
         # If 'false', disenchanting will not remove experience from players\n\
         requires_experience = {}\n\
         \n\
         # If 'false', disenchanting will remove XP levels instead of points\n\
         uses_points = {}\n\
         \n\
         # The amount of XP points or levels removed from the player after disenchanting\n\
         experience_cost = {}\n",
        settings.automatic_disenchanting,
        settings.automatic_disenchanting_ticks,
        settings.resets_repair_cost,
        settings.requires_experience,
        settings.uses_points,
        settings.experience_cost,
    )
}

/// How far (in blocks) the nearest player may be for an automatic take:
/// upstream's `getNearestPlayer(x, y, z, 16.0, false)`.
pub const AUTOMATIC_RANGE: f64 = 16.0;

/// The menu data slots: `[progress, mode]` — the automatic count and
/// whether automatic mode is on (1) or manual (0). Upstream syncs the
/// same pair as its one `ContainerData` slot plus the mode itself; here
/// both ride the block entity's data slots so the client screen can draw
/// them without settings propagation of its own.
#[must_use]
pub fn menu_data(settings: &Settings, progress: u32) -> [i32; 2] {
    let progress = i32::try_from(progress).unwrap_or(i32::MAX);
    [progress, i32::from(settings.automatic_disenchanting)]
}

/// The mode label the screen draws.
#[must_use]
pub fn mode_label(automatic: bool) -> &'static str {
    if automatic { "AUTOMATIC" } else { "MANUAL" }
}

/// The level event a successful take plays: upstream registers no sound
/// event, it calls `level.levelEvent(1503, pos, 0)` from both the manual
/// take (`DisEnchantingMenu.onTake`) and the automatic fire (the block
/// entity tick). Vanilla maps 1503 to the end-portal-frame fill sound.
pub const LEVEL_EVENT_DISENCHANT: i32 = 1503;

/// One portal particle of the block's ambient animate tick, upstream's
/// `DisEnchantingTableBlock.animateTick` arithmetic: `x_mod`/`z_mod` are
/// the drawn signs (-1 or 1), `fx`/`fz` the outward speed draws and
/// `fy_pos`/`fy_vel` the separate height and rise draws. Returns the
/// spawn position and velocity.
#[must_use]
pub fn portal_particle(
    pos: [i32; 3],
    x_mod: i32,
    z_mod: i32,
    fx: f32,
    fy_pos: f32,
    fy_vel: f32,
    fz: f32,
) -> ([f64; 3], [f64; 3]) {
    let at = [
        f64::from(pos[0]) + 0.5 + 0.25 * f64::from(x_mod),
        f64::from(pos[1]) + f64::from(fy_pos),
        f64::from(pos[2]) + 0.5 + 0.25 * f64::from(z_mod),
    ];
    let velocity = [
        f64::from(fx) * f64::from(x_mod),
        (f64::from(fy_vel) - 0.5) * 0.125,
        f64::from(fz) * f64::from(z_mod),
    ];
    (at, velocity)
}

/// Whether a player's feet sit within `AUTOMATIC_RANGE` of the block at
/// `pos` (upstream measures from the player's position to the block
/// coordinates), squared-distance compared so the boundary is exact.
#[must_use]
pub fn within_automatic_range(feet: [f64; 3], pos: [i32; 3]) -> bool {
    let dx = feet[0] - f64::from(pos[0]);
    let dy = feet[1] - f64::from(pos[1]);
    let dz = feet[2] - f64::from(pos[2]);
    dx * dx + dy * dy + dz * dz <= AUTOMATIC_RANGE * AUTOMATIC_RANGE
}

/// One automatic-mode tick of progress, upstream's check-then-increment:
/// ineligible resets to 0; eligible at or past `ticks` fires (and restarts
/// from 1, upstream's increment after firing); otherwise counts up.
/// Returns `(next_progress, fired)`.
#[must_use]
pub fn automatic_advance(progress: u32, eligible: bool, ticks: u32) -> (u32, bool) {
    if !eligible {
        (0, false)
    } else if progress >= ticks {
        (1, true)
    } else {
        (progress + 1, false)
    }
}

/// Whether `block` is this mod's table (never vanilla's enchanting table).
#[must_use]
pub fn is_table(block: &str) -> bool {
    block == TABLE_BLOCK
}

/// Whether a hopper's take from a block is refused: upstream's
/// `DisEnchantingTableMenu.canTakeItemThroughFace` answers false in manual
/// mode, so automation cannot take from the table until automatic is on.
/// `source_block` is the block the move takes from; the hook names
/// containers, not slots, so the refusal covers the table's whole outgoing
/// move.
#[must_use]
pub fn hopper_take_refused(source_block: &str, automatic: bool) -> bool {
    is_table(source_block) && !automatic
}

/// Whether a hopper's push into a block is refused: upstream's automation
/// handler answers `canPlaceItem` false in manual mode, so nothing enters the
/// table until automatic is on. `destination_block` is the block the move goes
/// into; like the take gate this names containers, not slots, so it covers the
/// table's whole incoming move. In automatic mode the per-slot rules still
/// apply ([`admits`]).
#[must_use]
pub fn hopper_push_refused(destination_block: &str, automatic: bool) -> bool {
    is_table(destination_block) && !automatic
}

/// Whether `item` is the extra slot's book (`Items.BOOK`, not a writable one).
#[must_use]
pub fn is_book(item: &str) -> bool {
    item == BOOK_ITEM
}

/// Whether `item` stores its enchantments rather than applying them.
#[must_use]
pub fn is_enchanted_book(item: &str) -> bool {
    item == ENCHANTED_BOOK_ITEM
}

/// Whether `slot` admits a stack with these facts, for every insertion face
/// (the menu's `mayPlace` and the container's `canPlaceItem`, which the
/// hopper path asks): the input takes a disenchantable stack, the extra slot
/// only a book, the output nothing. `None` for a slot that is not ours.
#[must_use]
pub fn admits(
    slot: usize,
    is_book: bool,
    is_enchanted_book: bool,
    enchantments: usize,
) -> Option<bool> {
    match slot {
        INPUT_SLOT => Some(can_disenchant_facts(is_enchanted_book, enchantments)),
        BOOK_SLOT => Some(is_book),
        OUTPUT_SLOT => Some(false),
        _ => None,
    }
}

/// The eligibility rule over the facts the hopper path can know without a
/// host: whether the stack is an enchanted book and how many enchantments it
/// carries.
fn can_disenchant_facts(is_enchanted_book: bool, enchantments: usize) -> bool {
    if enchantments == 0 {
        return false;
    }
    // A one-enchantment book would leave nothing behind, so it is refused.
    !is_enchanted_book || enchantments >= 2
}

/// `DisEnchantingHelper.canDisenchant`: `enchantments` are the stack's
/// crafting enchantments (`ItemStack.crafting_enchantments`: the stored ones
/// for an enchanted book, the applied ones otherwise).
#[must_use]
pub fn can_disenchant(item: &str, enchantments: &[(&str, u32)]) -> bool {
    can_disenchant_facts(is_enchanted_book(item), enchantments.len())
}

/// What a dis-enchant would produce and what would stay behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// The input was an ordinary enchanted item: the output book takes every
    /// enchantment and the item keeps none.
    Whole { moved: Vec<(String, u32)> },
    /// The input was an enchanted book: it keeps its first enchantment and the
    /// output book takes the rest.
    Split {
        kept: (String, u32),
        moved: Vec<(String, u32)>,
    },
}

fn owned(levels: &[(&str, u32)]) -> Vec<(String, u32)> {
    levels
        .iter()
        .map(|(id, level)| ((*id).to_owned(), *level))
        .collect()
}

/// `DisEnchantingMenu.createResult`: the plan, or none when the input may not
/// be dis-enchanted. The output is a new enchanted book of `moved`.
#[must_use]
pub fn plan(item: &str, enchantments: &[(&str, u32)]) -> Option<Plan> {
    if !can_disenchant(item, enchantments) {
        return None;
    }
    if !is_enchanted_book(item) {
        return Some(Plan::Whole {
            moved: owned(enchantments),
        });
    }
    let ((id, level), rest) = enchantments.split_first()?;
    Some(Plan::Split {
        kept: ((*id).to_owned(), *level),
        moved: owned(rest),
    })
}

/// What a take costs, by `DisEnchantingStrategy.hasEnoughExperience`'s rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    /// Free: experience is not required, the cost is zero, or creative.
    Nothing,
    /// `Player.giveExperiencePoints(-cost)`.
    Points(u32),
    /// `Player.giveExperienceLevels(-cost)`.
    Levels(u32),
}

/// The charge a take at the player's side needs. Creative is free because
/// vanilla's `hasEnoughExperience` answers true there and the engine clamps the
/// points at 0.
#[must_use]
pub fn charge(settings: Settings, creative: bool) -> Charge {
    if creative || !settings.requires_experience || settings.experience_cost == 0 {
        return Charge::Nothing;
    }
    if settings.uses_points {
        Charge::Points(settings.experience_cost)
    } else {
        Charge::Levels(settings.experience_cost)
    }
}

/// `Player.getXpNeededForNextLevel`: the points from `level` to `level + 1`.
#[must_use]
pub fn points_to_next_level(level: u32) -> u32 {
    if level < 15 {
        7 + level * 2
    } else if level < 30 {
        37 + (level - 15) * 5
    } else {
        112 + (level - 30) * 9
    }
}

/// The points a player has banked once they reach `level` with no progress.
#[must_use]
pub fn points_at_level(level: u32) -> u64 {
    (0..level)
        .map(|each| u64::from(points_to_next_level(each)))
        .sum()
}

/// A player's total points from their own `experienceLevel` and
/// `experienceProgress` (`ExperienceHelper.getTotalPlayerExperiencePoints`,
/// with vanilla's thresholds).
#[must_use]
pub fn total_points(level: i32, progress: f32) -> u64 {
    let level = u32::try_from(level).unwrap_or(0);
    let next = u64::from(points_to_next_level(level));
    let extra = (f64::from(progress.clamp(0.0, 1.0)) * next as f64).round() as u64;
    points_at_level(level) + extra
}

/// The level and progress `points` buys (`ExperienceHelper.getLevelFromExperiencePoints`,
/// with vanilla's thresholds).
#[must_use]
pub fn level_after_points(points: u64) -> (u32, f32) {
    let mut level = 0_u32;
    let mut rest = points;
    loop {
        let next = u64::from(points_to_next_level(level));
        if rest < next {
            return (level, rest as f32 / next as f32);
        }
        rest -= next;
        level += 1;
    }
}

/// Whether the player's own `experienceLevel` / `experienceProgress` pay
/// `charge`.
#[must_use]
pub fn affordable(charge: Charge, xp_level: i32, xp_progress: f32) -> bool {
    match charge {
        Charge::Nothing => true,
        Charge::Points(cost) => total_points(xp_level, xp_progress) >= u64::from(cost),
        Charge::Levels(cost) => u32::try_from(xp_level).unwrap_or(0) >= cost,
    }
}

/// [`affordable`] once `reserved` points are already promised to earlier
/// transactions of the same tick: the bar has not moved yet, so the second
/// check sees the same balance the first one passed on.
#[must_use]
pub fn affordable_with(charge: Charge, xp_level: i32, xp_progress: f32, reserved: u64) -> bool {
    match charge {
        Charge::Nothing => true,
        Charge::Points(cost) => {
            total_points(xp_level, xp_progress).saturating_sub(reserved) >= u64::from(cost)
        }
        Charge::Levels(_) => affordable(charge, xp_level, xp_progress) && reserved == 0,
    }
}

/// `Slot.mayPlace` for this mod's menu (`native_menu_slot_rules`): the input
/// takes only an item that may be dis-enchanted, the extra slot only a book,
/// the output nothing. Another mod's menu is left alone.
pub fn slot_rule(
    menu: &str,
    slot: usize,
    item: &str,
    enchantments: &[(&str, u32)],
    may_place: &mut bool,
    _max_stack: &mut u32,
) {
    if menu != TABLE_MENU {
        return;
    }
    if let Some(admitted) = admits(
        slot,
        is_book(item),
        is_enchanted_book(item),
        enchantments.len(),
    ) {
        *may_place = admitted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARPNESS: &str = "minecraft:sharpness";
    const UNBREAKING: &str = "minecraft:unbreaking";

    #[test]
    fn only_an_item_with_enchantments_may_be_disenchanted() {
        assert!(!can_disenchant("minecraft:diamond_sword", &[]));
        assert!(can_disenchant("minecraft:diamond_sword", &[(SHARPNESS, 3)]));
        assert!(can_disenchant("minecraft:stick", &[(SHARPNESS, 1)]));
    }

    #[test]
    fn an_enchanted_book_needs_two_enchantments() {
        // Upstream refuses a one-enchantment book: nothing would be left.
        assert!(!can_disenchant(ENCHANTED_BOOK_ITEM, &[(SHARPNESS, 3)]));
        assert!(!can_disenchant(ENCHANTED_BOOK_ITEM, &[]));
        assert!(can_disenchant(
            ENCHANTED_BOOK_ITEM,
            &[(SHARPNESS, 3), (UNBREAKING, 2)]
        ));
    }

    #[test]
    fn a_slot_admits_by_the_same_rule_on_every_insert_face() {
        // The menu's `mayPlace` and the container's `canPlaceItem` (the
        // hopper path) share one rule: the input takes a disenchantable
        // stack, the book slot exactly a book, the output nothing.
        assert_eq!(admits(INPUT_SLOT, false, false, 0), Some(false));
        assert_eq!(admits(INPUT_SLOT, false, false, 1), Some(true));
        assert_eq!(admits(INPUT_SLOT, true, true, 1), Some(false));
        assert_eq!(admits(INPUT_SLOT, true, true, 2), Some(true));
        assert_eq!(admits(BOOK_SLOT, true, false, 0), Some(true));
        assert_eq!(admits(BOOK_SLOT, false, true, 3), Some(false));
        assert_eq!(admits(OUTPUT_SLOT, false, false, 3), Some(false));
        assert_eq!(admits(7, false, false, 3), None);
    }

    #[test]
    fn an_item_gives_the_output_every_enchantment_and_keeps_none() {
        let plan = plan(
            "minecraft:diamond_sword",
            &[(SHARPNESS, 3), (UNBREAKING, 2)],
        );
        assert_eq!(
            plan,
            Some(Plan::Whole {
                moved: vec![(SHARPNESS.to_owned(), 3), (UNBREAKING.to_owned(), 2)],
            })
        );
    }

    #[test]
    fn a_book_keeps_its_first_enchantment_and_gives_the_rest() {
        let plan = plan(
            ENCHANTED_BOOK_ITEM,
            &[(SHARPNESS, 3), (UNBREAKING, 2), ("minecraft:mending", 1)],
        );
        assert_eq!(
            plan,
            Some(Plan::Split {
                kept: (SHARPNESS.to_owned(), 3),
                moved: vec![
                    (UNBREAKING.to_owned(), 2),
                    ("minecraft:mending".to_owned(), 1)
                ],
            })
        );
    }

    #[test]
    fn an_ineligible_input_has_no_plan() {
        assert_eq!(plan("minecraft:diamond_sword", &[]), None);
        assert_eq!(plan(ENCHANTED_BOOK_ITEM, &[(SHARPNESS, 1)]), None);
    }

    #[test]
    fn a_second_take_in_one_tick_cannot_spend_the_same_points_twice() {
        // Level 5 with no progress banks 55 points; two 25-point takes pass on
        // the unchanged bar, so the second must see the first's promise.
        let (level, progress) = (5, 0.0);
        let banked = total_points(level, progress);
        let cost = Charge::Points(25);
        assert!(affordable(cost, level, progress), "the first take is paid");
        // 24 points left after an earlier take's promise: the second 25-point
        // take must be refused on the unchanged bar.
        let promised = banked - 24;
        assert!(
            !affordable_with(cost, level, progress, promised),
            "{} of {} points are already promised",
            promised,
            banked
        );
        assert!(
            affordable_with(cost, level, progress, promised - 1),
            "one point more left pays the take"
        );
        assert!(
            affordable_with(cost, level, progress, 0),
            "nothing promised: the same bar pays once"
        );
        assert!(
            !affordable_with(cost, level, progress, banked),
            "a promise of the whole balance leaves nothing"
        );
    }

    #[test]
    fn the_default_cost_is_twenty_five_points() {
        assert_eq!(charge(DEFAULT_SETTINGS, false), Charge::Points(25));
    }

    #[test]
    fn the_configured_cost_is_thirty_points() {
        let settings = Settings {
            experience_cost: 30,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(charge(settings, false), Charge::Points(30));
        let free = Settings {
            experience_cost: 0,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(charge(free, false), Charge::Nothing);
    }

    #[test]
    fn the_config_text_carries_the_default_cost() {
        let (cost, warnings) = parse_experience_cost(&experience_cost_toml(25));
        assert_eq!(cost, 25);
        assert!(
            warnings.is_empty(),
            "the written default parses clean: {warnings:?}"
        );
        let (cost, _) = parse_experience_cost(&experience_cost_toml(30));
        assert_eq!(cost, 30);
    }

    #[test]
    fn a_config_with_a_cost_parses_it_past_comments_and_other_knobs() {
        let text = "# Dis-Enchanting Table server config\n\
                    automatic_disenchanting = false\n\
                    uses_points = true\n\
                    experience_cost = 30 # points\n";
        let (cost, warnings) = parse_experience_cost(text);
        assert_eq!(cost, 30);
        assert!(
            warnings.is_empty(),
            "other baked knobs are ignored: {warnings:?}"
        );
    }

    #[test]
    fn a_config_without_a_cost_keeps_the_default() {
        let (cost, warnings) = parse_experience_cost("uses_points = false\n");
        assert_eq!(cost, 25);
        assert!(warnings.is_empty(), "{warnings:?}");
        let (cost, _) = parse_experience_cost("");
        assert_eq!(cost, 25);
    }

    #[test]
    fn a_bad_cost_value_keeps_the_default_with_a_warning() {
        let (cost, warnings) = parse_experience_cost("experience_cost = soon\n");
        assert_eq!(cost, 25);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let (cost, warnings) = parse_experience_cost("experience_cost 30\n");
        assert_eq!(cost, 25);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn an_out_of_range_cost_is_clamped_with_a_warning() {
        let (cost, warnings) = parse_experience_cost("experience_cost = -5\n");
        assert_eq!(cost, 0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let (cost, warnings) = parse_experience_cost("experience_cost = 9999999999\n");
        assert_eq!(cost, u32::try_from(i32::MAX).expect("i32 length fits"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn automatic_mode_parses_from_the_config_text() {
        let (settings, warnings) = parse_settings(
            "automatic_disenchanting = true\n\
             automatic_disenchanting_ticks = 10\n\
             experience_cost = 30\n",
        );
        assert!(settings.automatic_disenchanting);
        assert_eq!(settings.automatic_disenchanting_ticks, 10);
        assert_eq!(settings.experience_cost, 30);
        assert!(warnings.is_empty(), "{warnings:?}");

        let (settings, warnings) = parse_settings("");
        assert_eq!(settings, DEFAULT_SETTINGS);
        assert!(warnings.is_empty(), "{warnings:?}");

        let (settings, warnings) = parse_settings(&settings_toml(&DEFAULT_SETTINGS));
        assert_eq!(settings, DEFAULT_SETTINGS);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn the_remaining_knobs_parse_from_the_config_text() {
        let (settings, warnings) = parse_settings(
            "resets_repair_cost = false\n\
             requires_experience = false\n\
             uses_points = false\n",
        );
        assert!(!settings.resets_repair_cost);
        assert!(!settings.requires_experience);
        assert!(!settings.uses_points);
        assert!(warnings.is_empty(), "{warnings:?}");

        // Absent knobs keep the baked defaults.
        let (settings, warnings) = parse_settings("experience_cost = 30\n");
        assert_eq!(
            settings,
            Settings {
                experience_cost: 30,
                ..DEFAULT_SETTINGS
            }
        );
        assert!(warnings.is_empty(), "{warnings:?}");

        // Bad values keep the baked defaults, one warning each.
        let (settings, warnings) = parse_settings(
            "uses_points = maybe\n\
             requires_experience = perhaps\n\
             resets_repair_cost = soon\n",
        );
        assert!(settings.uses_points);
        assert!(settings.requires_experience);
        assert!(settings.resets_repair_cost);
        assert_eq!(warnings.len(), 3, "{warnings:?}");

        // The parsed knobs drive the charge model.
        let (settings, _) = parse_settings("uses_points = false\nexperience_cost = 2\n");
        assert_eq!(charge(settings, false), Charge::Levels(2));
        let (settings, _) = parse_settings("requires_experience = false\n");
        assert_eq!(charge(settings, false), Charge::Nothing);

        // The written default carries every knob and round-trips clean.
        let text = settings_toml(&DEFAULT_SETTINGS);
        for key in [
            "automatic_disenchanting = false",
            "automatic_disenchanting_ticks = 10",
            "resets_repair_cost = true",
            "requires_experience = true",
            "uses_points = true",
            "experience_cost = 25",
        ] {
            assert!(text.contains(key), "written default lacks {key}: {text}");
        }
        let (settings, warnings) = parse_settings(&text);
        assert_eq!(settings, DEFAULT_SETTINGS);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_bad_automatic_value_keeps_the_default_with_a_warning() {
        let (settings, warnings) = parse_settings("automatic_disenchanting = maybe\n");
        assert!(!settings.automatic_disenchanting);
        assert_eq!(warnings.len(), 1, "{warnings:?}");

        let (settings, warnings) = parse_settings("automatic_disenchanting_ticks = -3\n");
        assert_eq!(settings.automatic_disenchanting_ticks, 0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");

        let (settings, warnings) = parse_settings("automatic_disenchanting_ticks = soon\n");
        assert_eq!(settings.automatic_disenchanting_ticks, 10);
        assert_eq!(warnings.len(), 1, "{warnings:?}");

        let (settings, warnings) = parse_settings("automatic_disenchanting_ticks = 9999999999\n");
        assert_eq!(
            settings.automatic_disenchanting_ticks,
            u32::try_from(i32::MAX).expect("i32 length fits")
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn automatic_advance_mirrors_upstreams_check_then_increment() {
        // Eligible ticks count up; the tick that sees progress == ticks fires
        // (upstream checks before incrementing, so ticks=10 fires on the
        // 11th eligible tick) and restarts from 1.
        assert_eq!(automatic_advance(0, true, 10), (1, false));
        assert_eq!(automatic_advance(9, true, 10), (10, false));
        assert_eq!(automatic_advance(10, true, 10), (1, true));
        // Ineligible resets, and a zero tick count fires at once.
        assert_eq!(automatic_advance(7, false, 10), (0, false));
        assert_eq!(automatic_advance(0, true, 0), (1, true));
    }

    #[test]
    fn the_disenchant_sound_is_level_event_1503() {
        // Upstream plays no registered sound: onTake and the automatic fire
        // both call level.levelEvent(1503, pos, 0).
        assert_eq!(LEVEL_EVENT_DISENCHANT, 1503);
    }

    #[test]
    fn a_portal_particle_mirrors_upstreams_animate_tick_math() {
        // xMod/zMod in {-1, 1}; pos offsets 0.5 +/- 0.25 across, one random
        // height inside the block; velocities signed outward, y centred.
        // Upstream draws the height and the y velocity separately.
        let (at, velocity) = portal_particle([10, 102, 20], 1, -1, 0.5, 0.25, 0.75, 0.25);
        assert_eq!(at, [10.75, 102.25, 20.25]);
        assert_eq!(velocity, [0.5, 0.03125, -0.25]);
        let (at, velocity) = portal_particle([10, 102, 20], -1, 1, 0.0, 1.0, 0.0, 0.0);
        assert_eq!(at, [10.25, 103.0, 20.75]);
        assert_eq!(velocity, [0.0, -0.0625, 0.0]);
    }

    #[test]
    fn menu_data_carries_progress_and_mode() {
        let automatic = Settings {
            automatic_disenchanting: true,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(menu_data(&automatic, 7), [7, 1]);
        assert_eq!(menu_data(&DEFAULT_SETTINGS, 7), [7, 0]);
        assert_eq!(menu_data(&automatic, 0), [0, 1]);
        assert_eq!(
            menu_data(&automatic, u32::MAX),
            [i32::MAX, 1],
            "progress clamps into the data slot's i32"
        );
        assert_eq!(mode_label(true), "AUTOMATIC");
        assert_eq!(mode_label(false), "MANUAL");
    }

    #[test]
    fn automatic_range_is_sixteen_blocks_from_the_block_corner() {
        assert!(within_automatic_range([0.5, 102.0, 0.5], [0, 102, 0]));
        assert!(within_automatic_range([16.0, 102.0, 0.0], [0, 102, 0]));
        assert!(!within_automatic_range([16.1, 102.0, 0.0], [0, 102, 0]));
        assert!(!within_automatic_range([0.0, 119.0, 0.0], [0, 102, 0]));
    }

    #[test]
    fn a_creative_player_pays_nothing() {
        // Upstream's `hasEnoughExperience` is always true in creative, and the
        // engine clamps the points at 0, so the take is free there.
        assert_eq!(charge(DEFAULT_SETTINGS, true), Charge::Nothing);
    }

    #[test]
    fn experience_can_be_switched_off_or_charged_in_levels() {
        let free = Settings {
            requires_experience: false,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(charge(free, false), Charge::Nothing);
        let levels = Settings {
            uses_points: false,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(charge(levels, false), Charge::Levels(25));
    }

    #[test]
    fn vanilla_level_thresholds_are_cumulative() {
        assert_eq!(points_to_next_level(0), 7);
        assert_eq!(points_to_next_level(14), 35);
        assert_eq!(points_to_next_level(15), 37);
        assert_eq!(points_to_next_level(29), 107);
        assert_eq!(points_to_next_level(30), 112);
        assert_eq!(points_at_level(0), 0);
        assert_eq!(points_at_level(1), 7);
        assert_eq!(points_at_level(9), 135);
        assert_eq!(points_at_level(15), 315);
        assert_eq!(points_at_level(16), 352);
        assert_eq!(points_at_level(30), 1395);
    }

    #[test]
    fn a_players_points_round_trip_through_the_level() {
        assert_eq!(total_points(0, 0.0), 0);
        assert_eq!(total_points(9, 0.0), 135);
        // 0.6 of the first level's 7 points is 4 points, rounded.
        assert_eq!(total_points(0, 0.6), 4);
        // 110 points is level 7 with 19 of its 21 points.
        let (level, progress) = level_after_points(110);
        assert_eq!(level, 7);
        assert_eq!(total_points(level as i32, progress), 110);
    }

    #[test]
    fn affordability_follows_points_or_levels() {
        let points = Charge::Points(25);
        assert!(affordable(points, 9, 0.0));
        assert!(!affordable(points, 0, 0.0));
        // 27 points at level 3, 16 at level 2.
        assert!(affordable(points, 3, 0.0));
        assert!(!affordable(points, 2, 0.0));
        assert!(affordable(Charge::Nothing, 0, 0.0));
        assert!(!affordable(Charge::Levels(25), 24, 0.9));
        assert!(affordable(Charge::Levels(25), 25, 0.0));
        // A negative level (a broken save) reads as zero.
        assert!(!affordable(points, -3, 0.0));
        assert!(!affordable(Charge::Levels(1), -3, 0.0));
    }

    #[test]
    fn the_input_slot_takes_only_something_worth_disenchanting() {
        let mut may_place = true;
        let mut max_stack = 99;
        slot_rule(
            TABLE_MENU,
            INPUT_SLOT,
            "minecraft:diamond_sword",
            &[(SHARPNESS, 3)],
            &mut may_place,
            &mut max_stack,
        );
        assert!(may_place);
        let mut may_place = true;
        slot_rule(
            TABLE_MENU,
            INPUT_SLOT,
            "minecraft:diamond_sword",
            &[],
            &mut may_place,
            &mut max_stack,
        );
        assert!(!may_place);
        // A one-enchantment book would leave nothing behind, so it is refused.
        assert!(!can_disenchant(ENCHANTED_BOOK_ITEM, &[(SHARPNESS, 1)]));
        assert_eq!(max_stack, 99);
    }

    #[test]
    fn the_book_slot_takes_only_books() {
        let mut may_place = true;
        let mut max_stack = 99;
        slot_rule(
            TABLE_MENU,
            BOOK_SLOT,
            BOOK_ITEM,
            &[],
            &mut may_place,
            &mut max_stack,
        );
        assert!(may_place);
        let mut may_place = true;
        slot_rule(
            TABLE_MENU,
            BOOK_SLOT,
            "minecraft:writable_book",
            &[],
            &mut may_place,
            &mut max_stack,
        );
        assert!(!may_place);
    }

    #[test]
    fn the_output_slot_takes_nothing_and_another_menu_is_untouched() {
        let mut may_place = true;
        let mut max_stack = 99;
        slot_rule(
            TABLE_MENU,
            OUTPUT_SLOT,
            BOOK_ITEM,
            &[],
            &mut may_place,
            &mut max_stack,
        );
        assert!(!may_place);
        let mut may_place = true;
        slot_rule(
            "botanypots:basic_pot_menu",
            INPUT_SLOT,
            "minecraft:stick",
            &[],
            &mut may_place,
            &mut max_stack,
        );
        assert!(may_place, "another mod's menu must be left alone");
    }

    #[test]
    fn the_block_and_menu_ids_are_the_jar_s_own() {
        assert!(is_table(TABLE_BLOCK));
        assert!(!is_table("minecraft:enchanting_table"));
        assert!(!is_table("disenchanting_table:something_else"));
    }

    #[test]
    fn a_hopper_pushes_into_the_table_only_in_automatic_mode() {
        assert!(
            hopper_push_refused(TABLE_BLOCK, false),
            "manual mode must refuse the hopper's push"
        );
        assert!(
            !hopper_push_refused(TABLE_BLOCK, true),
            "automatic mode must allow it"
        );
        assert!(
            !hopper_push_refused("minecraft:chest", false),
            "another block's hopper move must be left alone"
        );
    }

    #[test]
    fn a_hopper_takes_from_the_table_only_in_automatic_mode() {
        assert!(
            hopper_take_refused(TABLE_BLOCK, false),
            "manual mode must refuse the hopper's take"
        );
        assert!(
            !hopper_take_refused(TABLE_BLOCK, true),
            "automatic mode must allow it"
        );
        assert!(
            !hopper_take_refused("minecraft:chest", false),
            "another block's hopper move must be left alone"
        );
    }
}
