//! In-game controller guide: contextual prompts placed around the existing HUD.
use super::super::{Game, Screen};
use horizon_client::gamepad::{GuideDetail, Rect};
use horizon_client::gameplay_guide::{self, Active, Facts, MenuFacts, Row, Target, Under, Verb};
use horizon_client::hud::HudBatch;
use horizon_client::items::ItemStack;
use horizon_client::pad_glyph;
use winit::keyboard::KeyCode;

const BACKDROP_SHARE: f32 = 0.9;

impl Game<'_> {
    fn pad_guide_shows(&self) -> bool {
        let c = &self.settings.controller;
        c.enabled
            && c.hud
            && c.guide_detail != GuideDetail::Off
            && self.pad.in_use
            && !self.pad_in_menu()
            && self.screen == Screen::Playing
            && !self.screen_over_playing()
            && self.title.is_none()
            && self.sleeping.is_none()
            && self.player.is_some()
    }

    pub(in crate::game) fn draw_pad_guide(&mut self, batch: &mut HudBatch, from: usize) {
        if !self.pad_guide_shows() {
            return;
        }
        let facts = self.pad_guide_facts();
        let guide = gameplay_guide::resolve(&facts, &self.settings.controller)
            .at_detail(self.settings.controller.guide_detail);
        let mut taken = Self::guide_taken(batch, from);
        for (left, rows) in [(false, &guide.right), (true, &guide.left)] {
            self.draw_guide_column(batch, left, false, rows, &mut taken);
        }
    }

    pub(in crate::game) fn draw_pad_menu_guide(&mut self, batch: &mut HudBatch, from: usize) {
        let detail = self.settings.controller.guide_detail;
        let enabled = self.settings.controller.enabled;
        let hud = self.settings.controller.hud;
        if !enabled
            || !hud
            || detail == GuideDetail::Off
            || !self.pad.in_use
            || self.pad.menu.osk.is_some()
            || !matches!(self.screen, Screen::Inventory | Screen::Creative)
            || self.title.is_some()
            || self.ui.hide_gui
        {
            return;
        }
        let facts = self.pad_menu_guide_facts(batch);
        let guide = gameplay_guide::resolve_menu(&facts).at_detail(detail);
        let mut taken = Self::guide_taken(batch, from);
        for (left, rows) in [(false, &guide.right), (true, &guide.left)] {
            self.draw_guide_column(batch, left, true, rows, &mut taken);
        }
    }

    fn pad_menu_guide_facts(&mut self, batch: &HudBatch) -> MenuFacts {
        let creative = self.screen == Screen::Creative;
        let under = if creative || self.spectator() {
            Under::Nothing
        } else if let Some(recipe) = self.pad_recipe_guide_under_cursor() {
            match recipe {
                Some(alternatives) => Under::Recipe {
                    direct_craft: false,
                    alternatives,
                },
                None => Under::Control,
            }
        } else if let Some(slot) = self.slot_at(batch, self.cursor.0, self.cursor.1) {
            let stack = self.slot_view(slot);
            let same = match (&stack, &self.carried) {
                (Some(a), Some(b)) => a.same_item_same_components(b),
                _ => false,
            };
            let accepts =
                self.carried.as_ref().is_none_or(|carried| {
                    if self.refuses(slot, carried) {
                        return false;
                    }
                    if (500..504).contains(&slot) {
                        const ARMOR: [&str; 4] = ["head", "chest", "legs", "feet"];
                        return self.res.items().get(&carried.item).is_some_and(|item| {
                            item.equip_slot.as_deref() == Some(ARMOR[slot - 500])
                        });
                    }
                    let max = self
                        .res
                        .items()
                        .get(&carried.item)
                        .map_or(64, |item| item.max_stack);
                    !stack.as_ref().is_some_and(|there| {
                        there.same_item_same_components(carried) && there.count >= max
                    })
                });
            Under::Slot {
                item: stack.is_some(),
                same,
                result: slot == 200,
                accepts,
            }
        } else {
            Under::Nothing
        };
        MenuFacts {
            under,
            carrying: self.carried.is_some(),
            book: self.pad_recipe_book_showing(),
            tabs: creative,
        }
    }

    fn guide_taken(batch: &HudBatch, from: usize) -> Vec<Rect> {
        let (w, h) = (batch.width, batch.height);
        batch.vertices[from.min(batch.vertices.len())..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|tri| {
                let xs = tri.iter().map(|v| v.pos[0]);
                let ys = tri.iter().map(|v| v.pos[1]);
                let (x0, x1) = (
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                );
                let (y0, y1) = (
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                );
                [x0, y0, x1 - x0, y1 - y0]
            })
            .filter(|r| r[2] * r[3] < w * h * BACKDROP_SHARE)
            .collect()
    }

    fn draw_guide_column(
        &mut self,
        batch: &mut HudBatch,
        left: bool,
        up: bool,
        rows: &[Row],
        taken: &mut Vec<Rect>,
    ) {
        let atlas = &self.gui.atlas;
        let style = self.ui.options.pad_style;
        let captions: Vec<String> = rows.iter().map(|r| guide_caption(r.caption)).collect();
        let widths: Vec<f32> = rows
            .iter()
            .zip(&captions)
            .map(|(r, c)| {
                Self::guide_keys_width(atlas, r, style)
                    + HudBatch::text_width(atlas, c).ceil()
                    + 6.0
            })
            .collect();
        let view = [batch.width, batch.height];
        let places = if up {
            gameplay_guide::place_column_up(view, left, &widths, taken)
        } else {
            gameplay_guide::place_column(view, left, &widths, taken)
        };
        for ((row, caption), place) in rows.iter().zip(&captions).zip(places) {
            let Some([x, y, w, h]) = place else { continue };
            let key = Self::guide_keys_width(atlas, row, style);
            let (key_x, text_x) = if left {
                (x + 1.0, x + key + 3.0)
            } else {
                (x + w - key + 1.0, x + 3.0)
            };
            batch.fill(atlas, x, y, w, h, self.settings.text_background(0.4));
            let mut glyph_x = key_x;
            if let Some(with) = row.with {
                pad_glyph::draw(batch, atlas, with, style, glyph_x, y + 1.0);
                glyph_x += pad_glyph::width(atlas, with, style) + 1.0;
            }
            pad_glyph::draw(batch, atlas, row.button, style, glyph_x, y + 1.0);
            batch.text(atlas, caption, text_x, y + 1.0, u32::MAX, true);
        }
    }

    /// Whether Pick Block would put the selected entity's item in the inventory.
    fn pad_guide_can_pick(&self, stack: &ItemStack) -> bool {
        self.creative
            || self.inventory[..36]
                .iter()
                .flatten()
                .any(|item| item.same_item_same_components(stack))
    }

    /// Contextual action for boats, minecarts, paintings and item frames.
    fn pad_guide_object(&self, id: i32, distance: f64) -> Option<Verb> {
        let sneaking = self.keys.contains(&KeyCode::ShiftLeft);
        if let Some(cart) = self.carts.iter().find(|cart| cart.id as i32 == id) {
            use super::super::minecarts::CartKind;
            let ridden = self.riding == Some(cart.id)
                || self.mobs.iter().any(|mob| mob.extra.mount == Some(cart.id));
            let game_master = self.can_use_game_master_blocks();
            return match cart.kind {
                _ if cart.kind.interact_passes(sneaking, ridden, game_master) => None,
                CartKind::Rideable => Some(Verb::Ride),
                CartKind::Chest | CartKind::Hopper => Some(Verb::Open),
                _ => Some(Verb::Use),
            };
        }
        if let Some(index) = self.boats.iter().position(|boat| boat.id as i32 == id) {
            let boat = &self.boats[index];
            let room = self.boat_has_room(index);
            if boat.chest && (sneaking || self.riding.is_some() || !room) {
                return Some(Verb::Open);
            }
            let rideable = !sneaking && boat.out_of_control < 60.0 && self.riding.is_none() && room;
            return rideable.then_some(Verb::Ride);
        }
        if self
            .painting_hit()
            .is_some_and(|(_, hit_distance)| (hit_distance - distance).abs() < 1e-6)
        {
            return None;
        }
        if let Some(frame) = self.item_frames.iter().find(|frame| frame.id as i32 == id) {
            let hands_full = self.held().is_some() || self.offhand.is_some();
            if frame.fixed || (frame.item.is_none() && !hands_full) {
                return None;
            }
        }
        Some(Verb::Use)
    }

    fn guide_keys_width(
        atlas: &horizon_client::hud::HudAtlas,
        row: &Row,
        style: horizon_client::gamepad::GlyphStyle,
    ) -> f32 {
        let key = pad_glyph::width(atlas, row.button, style);
        row.with
            .map_or(key, |with| pad_glyph::width(atlas, with, style) + 1.0 + key)
    }

    fn pad_guide_facts(&self) -> Facts {
        let player = self.player.as_ref();
        let main = self
            .inventory
            .get(self.selected)
            .and_then(Option::as_ref)
            .is_some();
        let off = self.offhand.is_some();
        let attack = self.pick_entity_hit();
        let object = self
            .remote_object_hit(false)
            .filter(|hit| self.before_block(hit.distance))
            .filter(|hit| {
                self.mob_hit()
                    .is_none_or(|(_, distance)| hit.distance < distance)
            });
        let mob = self
            .mob_hit()
            .filter(|(_, distance)| object.is_none() && self.before_block(*distance));
        let entity = attack.is_some() || object.is_some() || mob.is_some();
        let block = if entity { None } else { self.pick() };
        let held = self.held().or(self.offhand.as_ref());

        // Don't label every creature as a generic attack target: show the action
        // its held-item interaction would actually suggest when the local data knows it.
        let sneaking = self.keys.contains(&KeyCode::ShiftLeft);
        let mob_takes = mob.as_ref().and_then(|(index, _)| {
            let target = self.mobs.get(*index)?;
            let action = |stack: Option<&ItemStack>| -> Option<Verb> {
                let item = stack.map_or("", |held| &*held.item);
                let species = target.kind.id.as_str();
                if target.kind.food.iter().any(|food| food.as_str() == item) {
                    return Some(Verb::Feed);
                }
                Some(match species {
                    "minecraft:villager" | "minecraft:wandering_trader"
                        if !target.is_baby() && item != "minecraft:villager_spawn_egg" =>
                    {
                        Verb::Trade
                    }
                    "minecraft:horse"
                    | "minecraft:donkey"
                    | "minecraft:mule"
                    | "minecraft:llama"
                    | "minecraft:trader_llama"
                    | "minecraft:camel"
                    | "minecraft:camel_husk"
                        if !target.is_baby() =>
                    {
                        Verb::Ride
                    }
                    "minecraft:pig" | "minecraft:strider" if target.extra.saddled && !sneaking => {
                        Verb::Ride
                    }
                    "minecraft:happy_ghast" if !target.is_baby() && target.extra.body.is_some() => {
                        Verb::Ride
                    }
                    "minecraft:wolf" | "minecraft:cat" | "minecraft:parrot"
                        if target.extra.tame =>
                    {
                        Verb::Use
                    }
                    "minecraft:cow" | "minecraft:goat"
                        if item == "minecraft:bucket" && !target.is_baby() =>
                    {
                        Verb::Use
                    }
                    "minecraft:mooshroom"
                        if !target.is_baby()
                            && matches!(
                                item,
                                "minecraft:bucket" | "minecraft:bowl" | "minecraft:shears"
                            ) =>
                    {
                        Verb::Use
                    }
                    "minecraft:sheep" if item == "minecraft:shears" => Verb::Use,
                    "minecraft:snow_golem"
                        if item == "minecraft:shears" && !target.extra.sheared =>
                    {
                        Verb::Use
                    }
                    "minecraft:creeper"
                        if matches!(
                            item,
                            "minecraft:flint_and_steel" | "minecraft:fire_charge"
                        ) =>
                    {
                        Verb::Use
                    }
                    "minecraft:zombie_villager" if item == "minecraft:golden_apple" => Verb::Use,
                    "minecraft:allay" if stack.is_some() => Verb::Use,
                    _ => return None,
                })
            };
            action(self.held())
                .or_else(|| action(self.offhand.as_ref()))
                .or_else(|| {
                    (matches!(
                        target.kind.id.as_str(),
                        "minecraft:wolf" | "minecraft:cat" | "minecraft:parrot"
                    ) && target.extra.tame
                        || held.is_some())
                    .then_some(Verb::Use)
                })
        });

        let breakable = block.as_ref().is_some_and(|hit| {
            !self.spectator()
                && !self.block_action_restricted(hit.pos)
                && self
                    .res
                    .items()
                    .can_destroy_block(self.held(), self.creative)
                && (self.creative
                    || self
                        .res
                        .facts()
                        .get(self.world.block(hit.pos[0], hit.pos[1], hit.pos[2]))
                        .hardness
                        >= 0.0)
        });
        // Block clicks are predicted against the remote server's last input,
        // while mob/object guide hints continue to use local key state.
        let click_sneaking = if self.remote.is_some() {
            self.remote_shift_down()
        } else {
            sneaking
        };
        let block_takes = block.as_ref().and_then(|hit| {
            let name = self
                .res
                .facts()
                .get(self.world.block(hit.pos[0], hit.pos[1], hit.pos[2]))
                .name
                .clone();
            let opens = matches!(
                name.as_ref(),
                "minecraft:chest"
                    | "minecraft:trapped_chest"
                    | "minecraft:ender_chest"
                    | "minecraft:barrel"
                    | "minecraft:hopper"
                    | "minecraft:dispenser"
                    | "minecraft:dropper"
                    | "minecraft:furnace"
                    | "minecraft:blast_furnace"
                    | "minecraft:smoker"
                    | "minecraft:brewing_stand"
                    | "minecraft:beacon"
                    | "minecraft:crafting_table"
                    | "minecraft:enchanting_table"
                    | "minecraft:anvil"
                    | "minecraft:chipped_anvil"
                    | "minecraft:damaged_anvil"
                    | "minecraft:smithing_table"
                    | "minecraft:grindstone"
                    | "minecraft:loom"
                    | "minecraft:cartography_table"
                    | "minecraft:stonecutter"
            ) || name.ends_with("_shulker_box");
            let interactive = name.ends_with("_door")
                || name.ends_with("_trapdoor")
                || name.ends_with("_fence_gate")
                || name.ends_with("_button")
                || matches!(
                    name.as_ref(),
                    "minecraft:lever"
                        | "minecraft:bell"
                        | "minecraft:note_block"
                        | "minecraft:jukebox"
                        | "minecraft:composter"
                        | "minecraft:respawn_anchor"
                        | "minecraft:campfire"
                        | "minecraft:cauldron"
                );
            let secondary = block_click_secondary(click_sneaking, main, off);
            if self.spectator() {
                opens.then_some(Verb::Open)
            } else if secondary {
                None
            } else if opens {
                Some(Verb::Open)
            } else if interactive {
                Some(Verb::Use)
            } else {
                None
            }
        });

        let object_takes = object
            .as_ref()
            .and_then(|hit| self.pad_guide_object(hit.id, hit.distance));
        let entity_takes = if self.spectator() {
            self.spectator_crosshair().then_some(Verb::Open)
        } else {
            object_takes.or(mob_takes)
        };
        let picked = if entity {
            attack
                .flatten()
                .and_then(|id| self.entity_pick_result(id))
                .is_some_and(|stack| self.pad_guide_can_pick(&stack))
        } else {
            block.as_ref().is_some_and(|hit| {
                self.picked_stack(hit.pos, false)
                    .is_some_and(|stack| self.pad_guide_can_pick(&stack))
            })
        };
        let target = if entity {
            Target::Entity {
                attackable: attack.is_some(),
                takes: entity_takes,
            }
        } else if block.is_some() {
            Target::Block {
                breakable,
                takes: block_takes,
            }
        } else {
            Target::None
        };

        let item_use_for = |stack: &ItemStack| {
            let info = self.res.items().get(&stack.item)?;
            let id = info.id.trim_start_matches("minecraft:");
            Some(match id {
                "bow" => {
                    let has_ammo = self.creative
                        || self.inventory.iter().flatten().any(|item| {
                            matches!(
                                &*item.item,
                                "minecraft:arrow"
                                    | "minecraft:spectral_arrow"
                                    | "minecraft:tipped_arrow"
                            )
                        })
                        || self.offhand.as_ref().is_some_and(|item| {
                            matches!(
                                &*item.item,
                                "minecraft:arrow"
                                    | "minecraft:spectral_arrow"
                                    | "minecraft:tipped_arrow"
                            )
                        });
                    if !has_ammo {
                        return None;
                    }
                    Verb::Shoot
                }
                "crossbow" => {
                    if stack.data().is_some_and(|data| !data.charged.is_empty()) {
                        Verb::Shoot
                    } else {
                        let has_ammo = self.creative
                            || self.inventory.iter().flatten().any(|item| {
                                matches!(
                                    &*item.item,
                                    "minecraft:arrow"
                                        | "minecraft:spectral_arrow"
                                        | "minecraft:tipped_arrow"
                                        | "minecraft:firework_rocket"
                                )
                            })
                            || self.offhand.as_ref().is_some_and(|item| {
                                matches!(
                                    &*item.item,
                                    "minecraft:arrow"
                                        | "minecraft:spectral_arrow"
                                        | "minecraft:tipped_arrow"
                                        | "minecraft:firework_rocket"
                                )
                            });
                        if !has_ammo {
                            return None;
                        }
                        Verb::Load
                    }
                }
                "trident" | "snowball" | "egg" | "blue_egg" | "brown_egg" | "ender_pearl"
                | "ender_eye" | "wind_charge" | "splash_potion" | "lingering_potion"
                | "experience_bottle" => Verb::Throw,
                "fishing_rod" => Verb::Fish,
                "spyglass" => Verb::Zoom,
                "firework_rocket" if player.is_some_and(|p| p.fall_flying) => Verb::Boost,
                _ if info.blocks_attacks.is_some() => Verb::Raise,
                _ if let Some(consumable) = &info.consumable => {
                    use horizon_world::consumable::UseAnimation;
                    match consumable.animation {
                        UseAnimation::Eat => Verb::Eat,
                        UseAnimation::Drink => Verb::Drink,
                        _ => Verb::Use,
                    }
                }
                _ if info.swappable
                    && matches!(
                        info.equip_slot.as_deref(),
                        Some("head" | "chest" | "legs" | "feet")
                    ) =>
                {
                    Verb::Equip
                }
                _ if info.block.is_some() && block.is_some() => Verb::Place,
                _ => return None,
            })
        };
        let item_use = self
            .held()
            .and_then(item_use_for)
            .or_else(|| self.offhand.as_ref().and_then(item_use_for))
            .or_else(|| held.map(|_| Verb::Use));

        let active =
            self.using.map(
                |(slot, _)| match self.stack_in(slot).map(|stack| &*stack.item) {
                    Some("minecraft:bow") => Active::Shoot,
                    Some("minecraft:trident") => Active::Throw,
                    _ => Active::Stop,
                },
            );
        let (on_ground, in_water, flying, may_fly, gliding, can_glide, can_sprint) =
            player.map_or((false, false, false, false, false, false, false), |p| {
                let ground = p.ground.on_ground;
                let water = p.fluids.was_touching_water;
                let glide = self.glider_worn();
                let crouching = p.pose == horizon_client::pose::Pose::Crouching;
                let blind = self.potions.effects.get("blindness").is_some();
                (
                    ground,
                    water,
                    p.flying,
                    p.may_fly,
                    p.fall_flying,
                    glide && !ground && !p.fall_flying && !water && self.riding.is_none(),
                    !p.sprinting
                        && self.riding.is_none()
                        && !p.fall_flying
                        && !crouching
                        && !blind
                        && self.using.is_none()
                        && (p.may_fly || p.health.food.has_enough_food()),
                )
            });
        let sneaking = self.keys.contains(&KeyCode::ShiftLeft);
        Facts {
            spectator: self.spectator(),
            target,
            item_use: if self.spectator() || block_takes.is_some() || entity_takes.is_some() {
                None
            } else {
                item_use
            },
            can_pick: picked && !self.spectator(),
            using: active,
            hands_busy: self.hands_busy(),
            riding: self.riding.is_some(),
            vehicle_jumps: self.jumpable_mount(),
            on_ground,
            in_water,
            flying,
            may_fly,
            gliding,
            can_glide,
            sneak_latched: sneaking
                && (self.settings.controller.toggle_sneak || self.settings.toggle_crouch),
            can_sprint,
            main_hand_item: main,
            off_hand_item: off,
        }
    }
}

fn block_click_secondary(sneaking: bool, main: bool, off: bool) -> bool {
    sneaking && (main || off)
}

#[cfg(test)]
mod tests {
    use super::block_click_secondary;

    #[test]
    fn block_click_uses_secondary_action_only_when_remote_sneak_and_a_hand_is_full() {
        assert!(block_click_secondary(true, true, false));
        assert!(block_click_secondary(true, false, true));
        assert!(!block_click_secondary(true, false, false));
        assert!(!block_click_secondary(false, true, false));
        assert!(!block_click_secondary(false, false, true));
    }
}

fn guide_caption(key: &str) -> String {
    let fallback = match key {
        "horizon.controller.guide.drop" => "Drop",
        "horizon.controller.guide.swap" => "Swap offhand",
        "horizon.controller.guide.break" => "Break",
        "horizon.controller.guide.attack" => "Attack",
        "horizon.controller.guide.use" => "Use item",
        "horizon.controller.guide.open" => "Open",
        "horizon.controller.guide.place" => "Place",
        "horizon.controller.guide.eat" => "Eat",
        "horizon.controller.guide.drink" => "Drink",
        "horizon.controller.guide.shoot" => "Shoot",
        "horizon.controller.guide.load" => "Load",
        "horizon.controller.guide.throw" => "Throw",
        "horizon.controller.guide.raise" => "Block",
        "horizon.controller.guide.equip" => "Equip",
        "horizon.controller.guide.fish" => "Fish",
        "horizon.controller.guide.zoom" => "Zoom",
        "horizon.controller.guide.boost" => "Boost",
        "horizon.controller.guide.feed" => "Feed",
        "horizon.controller.guide.trade" => "Trade",
        "horizon.controller.guide.ride" => "Ride",
        "horizon.controller.guide.dismount" => "Dismount",
        "horizon.controller.guide.fly" => "Start flying",
        "horizon.controller.guide.fly_up" => "Fly up",
        "horizon.controller.guide.fly_down" => "Fly down",
        "horizon.controller.guide.swim_up" => "Swim up",
        "horizon.controller.guide.swim_down" => "Swim down",
        "horizon.controller.guide.glide" => "Start gliding",
        "horizon.controller.guide.stand" => "Stand up",
        "horizon.controller.guide.spectate" => "Spectate",
        "horizon.controller.guide.spectator_menu" => "Teleport menu",
        "horizon.controller.guide.release_shoot" => "Release to shoot",
        "horizon.controller.guide.release_throw" => "Release to throw",
        "horizon.controller.guide.release_stop" => "Release",
        "horizon.controller.guide.take" => "Take",
        "horizon.controller.guide.quick_move" => "Quick move",
        "horizon.controller.guide.take_half" => "Take half",
        "horizon.controller.guide.put" => "Put",
        "horizon.controller.guide.put_one" => "Put one",
        "horizon.controller.guide.swap_stack" => "Swap stacks",
        "horizon.controller.guide.drop_stack" => "Drop stack",
        "horizon.controller.guide.place_recipe" => "Place recipe",
        "horizon.controller.guide.place_recipe_all" => "Place all",
        "horizon.controller.guide.alternatives" => "Alternatives",
        "horizon.controller.guide.select" => "Select",
        "horizon.controller.guide.pages" => "Recipe pages",
        "horizon.controller.guide.categories" => "Recipe categories",
        "horizon.controller.guide.tabs" => "Switch tabs",
        "horizon.controller.guide.close" => "Close",
        "horizon.controller.direct_craft" => "Craft directly",
        _ => key,
    };
    horizon_client::lang::get_or(key, fallback)
}
