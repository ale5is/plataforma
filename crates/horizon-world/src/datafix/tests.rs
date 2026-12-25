use super::*;
use crate::nbt::parse_snbt;

fn snbt(s: &str) -> Tag {
    parse_snbt(s).unwrap().0
}

#[test]
fn current_data_is_left_alone() {
    let mut tag = snbt(&format!(
        "{{DataVersion: {CURRENT}, Status: \"minecraft:full\"}}"
    ));
    let before = tag.clone();
    update_chunk(&mut tag, "minecraft:overworld", Some("minecraft:noise"));
    assert_eq!(tag, before);
}

#[test]
fn item_stacks_of_1_20_take_components() {
    let mut player = snbt(
        "{DataVersion: 3465, Inventory: [{Slot: 0b, id: \"minecraft:diamond_sword\", Count: 1b, \
         tag: {Damage: 5, display: {Name: '{\"text\":\"Blade\"}'}}}]}",
    );
    update_player(&mut player);
    let stack = &dynamic::stream(player.get("Inventory"))[0];
    assert_eq!(
        dynamic::as_str(stack.get("id")).as_deref(),
        Some("minecraft:diamond_sword")
    );
    assert_eq!(stack.get("count"), Some(&Tag::Int(1)));
    let components = stack.get("components").expect("components");
    assert_eq!(components.get("minecraft:damage"), Some(&Tag::Int(5)));
    assert_eq!(
        components.get("minecraft:custom_name"),
        Some(&Tag::compound([("text", dynamic::string("Blade"))]))
    );
}

#[test]
fn level_data_of_1_20_moves_to_the_new_fields() {
    let mut level = snbt(
        "{DataVersion: 3465, Difficulty: 3b, DifficultyLocked: 1b, hardcore: 0b, SpawnX: 1, SpawnY: 64, SpawnZ: -3, \
         SpawnAngle: 90.0f, GameRules: {doFireTick: \"false\", keepInventory: \"true\", randomTickSpeed: \"5\"}}",
    );
    update(Ty::Level, &mut level, 3465, CURRENT);
    let settings = level
        .get("difficulty_settings")
        .expect("difficulty settings");
    assert_eq!(
        dynamic::as_str(settings.get("difficulty")).as_deref(),
        Some("hard")
    );
    assert_eq!(settings.get("locked"), Some(&Tag::Byte(1)));
    let rules = level.get("game_rules").expect("game rules");
    assert_eq!(rules.get("minecraft:keep_inventory"), Some(&Tag::Byte(1)));
    assert_eq!(rules.get("minecraft:random_tick_speed"), Some(&Tag::Int(5)));
    assert_eq!(
        rules.get("minecraft:fire_spread_radius_around_player"),
        Some(&Tag::Int(0))
    );
    assert_eq!(
        level.get("spawn").and_then(|s| s.get("pos")),
        Some(&Tag::IntArray(vec![1, 64, -3]))
    );
}

#[test]
fn block_states_take_their_new_field_names() {
    let mut chunk = snbt(
        "{DataVersion: 4903, Status: \"minecraft:full\", sections: [{Y: 0b, block_states: \
         {palette: [{Name: \"minecraft:chain\", Properties: {axis: \"y\"}}]}}]}",
    );
    update_chunk(&mut chunk, "minecraft:the_nether", Some("minecraft:noise"));
    let section = &dynamic::stream(chunk.get("sections"))[0];
    let state = &dynamic::stream(section.get("block_states").and_then(|b| b.get("palette")))[0];
    assert_eq!(
        dynamic::as_str(state.get("id")).as_deref(),
        Some("minecraft:chain")
    );
    assert!(state.get("properties").is_some());
    assert_eq!(chunk.get("DataVersion"), Some(&Tag::Int(CURRENT)));
}

/// 26.4 (5116) moves the 26.3 biome palette to noise_biomes and schedules retrogen.
#[test]
fn chunk_noise_biomes_and_retrogen_are_migrated() {
    let mut chunk = snbt(
        "{DataVersion: 5115, Status: \"minecraft:full\", sections: [{Y: 0b, biomes: {palette: [\"minecraft:plains\"]}}]}",
    );
    update_chunk(&mut chunk, "minecraft:overworld", Some("minecraft:noise"));
    let section = &dynamic::stream(chunk.get("sections"))[0];
    assert_eq!(
        section.get("noise_biomes").and_then(|b| b.get("palette")),
        Some(&Tag::List(vec![dynamic::string("minecraft:plains")]))
    );
    assert!(section.get("biomes").is_none());
    assert_eq!(
        dynamic::as_str(chunk.get("status")).as_deref(),
        Some("minecraft:noise_biomes")
    );
    assert_eq!(
        chunk
            .get("retrogen")
            .and_then(|r| r.get("statuses_to_rerun")),
        Some(&Tag::List(vec![dynamic::string("minecraft:biomes")]))
    );
}

#[test]
fn chunk_fluid_ticks_rename_flowing_fluids() {
    let mut chunk = snbt(
        "{DataVersion: 5122, fluid_ticks: [{i: \"flowing_water\"}], UpgradeData: {neighbor_fluid_ticks: [{i: \"minecraft:flowing_lava\"}]}}",
    );
    update_chunk(&mut chunk, "minecraft:overworld", Some("minecraft:noise"));
    assert_eq!(
        chunk.get("fluid_ticks"),
        Some(&snbt("[{i: \"minecraft:water\"}]"))
    );
    assert_eq!(
        chunk
            .get("UpgradeData")
            .and_then(|u| u.get("neighbor_fluid_ticks")),
        Some(&snbt("[{i: \"minecraft:lava\"}]"))
    );
}

#[test]
fn blending_data_is_rebuilt_for_26_4_overworld_chunks() {
    let mut chunk =
        snbt("{DataVersion: 5121, status: \"minecraft:full\", blending_data: {old: 1}}");
    update_chunk(&mut chunk, "minecraft:overworld", Some("minecraft:noise"));
    assert_eq!(
        chunk.get("blending_data"),
        Some(&snbt("{min_section: -4, max_section: 20}"))
    );

    let mut nether =
        snbt("{DataVersion: 5121, status: \"minecraft:full\", blending_data: {old: 1}}");
    update_chunk(&mut nether, "minecraft:the_nether", Some("minecraft:noise"));
    assert!(nether.get("blending_data").is_none());
}

/// V5121 registers the 26.4 ice-ball entity's nested Item as an ItemStack.
#[test]
fn ice_ball_item_stack_uses_the_5121_entity_schema() {
    let mut entity = snbt(
        "{id: \"minecraft:ice_ball\", Item: {id: \"minecraft:leather_boots\", count: 1, components: {\"minecraft:equippable\": {}}}}",
    );
    update(Ty::Entity, &mut entity, 5121, CURRENT);
    assert_eq!(
        entity
            .get("Item")
            .and_then(|item| item.get("components"))
            .and_then(|components| components.get("minecraft:equippable"))
            .and_then(|equippable| equippable.get("equip_sound")),
        Some(&dynamic::string("minecraft:item.armor.equip_generic"))
    );
}

#[test]
fn component_default_sounds_are_added_without_overwriting_custom_values() {
    let mut components = snbt(
        "{\"minecraft:equippable\": {equip_sound: \"custom:equip\"}, \"minecraft:consumable\": {}}",
    );
    update(Ty::DataComponents, &mut components, 5124, CURRENT);
    assert_eq!(
        components
            .get("minecraft:equippable")
            .and_then(|e| e.get("equip_sound")),
        Some(&dynamic::string("custom:equip"))
    );
    assert_eq!(
        components
            .get("minecraft:equippable")
            .and_then(|e| e.get("shearing_sound")),
        Some(&dynamic::string("minecraft:item.shears.snip"))
    );
    assert_eq!(
        components
            .get("minecraft:consumable")
            .and_then(|c| c.get("sound")),
        Some(&dynamic::string("minecraft:entity.generic.eat"))
    );
}

/// 26.4.1 (5138) clears runtime heightmaps from older full chunks, retaining worldgen maps.
#[test]
fn chunk_heightmaps_saved_before_5138_are_cleared() {
    let mut chunk = snbt(
        "{Heightmaps: {WORLD_SURFACE: [L; 1L], OCEAN_FLOOR: [L; 2L], MOTION_BLOCKING: [L; 3L], MOTION_BLOCKING_NO_LEAVES: [L; 4L], WORLD_SURFACE_WG: [L; 5L], OCEAN_FLOOR_WG: [L; 6L]}}",
    );
    update(Ty::Chunk, &mut chunk, 5136, 5141);
    assert_eq!(
        chunk,
        snbt("{Heightmaps: {WORLD_SURFACE_WG: [L; 5L], OCEAN_FLOOR_WG: [L; 6L]}}"),
    );

    let mut newer = snbt("{Heightmaps: {WORLD_SURFACE: [L; 1L]}}");
    update(Ty::Chunk, &mut newer, 5138, 5141);
    assert_eq!(newer, snbt("{Heightmaps: {WORLD_SURFACE: [L; 1L]}}"));

    let mut none = snbt("{status: \"minecraft:full\"}");
    update(Ty::Chunk, &mut none, 5136, 5141);
    assert_eq!(none, snbt("{status: \"minecraft:full\"}"));
}
