//! Context-sensitive controller prompts, resolved from the player's state and current target.
use crate::gamepad::{Button, GuideDetail, PadSettings, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Use,
    Open,
    Feed,
    Trade,
    Ride,
    Place,
    Eat,
    Drink,
    Shoot,
    Load,
    Throw,
    Raise,
    Equip,
    Fish,
    Zoom,
    Boost,
}
impl Verb {
    pub fn caption(self) -> &'static str {
        match self {
            Self::Use => "horizon.controller.guide.use",
            Self::Open => "horizon.controller.guide.open",
            Self::Feed => "horizon.controller.guide.feed",
            Self::Trade => "horizon.controller.guide.trade",
            Self::Ride => "horizon.controller.guide.ride",
            Self::Place => "horizon.controller.guide.place",
            Self::Eat => "horizon.controller.guide.eat",
            Self::Drink => "horizon.controller.guide.drink",
            Self::Shoot => "horizon.controller.guide.shoot",
            Self::Load => "horizon.controller.guide.load",
            Self::Throw => "horizon.controller.guide.throw",
            Self::Raise => "horizon.controller.guide.raise",
            Self::Equip => "horizon.controller.guide.equip",
            Self::Fish => "horizon.controller.guide.fish",
            Self::Zoom => "horizon.controller.guide.zoom",
            Self::Boost => "horizon.controller.guide.boost",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Active {
    Shoot,
    Throw,
    Stop,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    None,
    Block {
        breakable: bool,
        takes: Option<Verb>,
    },
    Entity {
        attackable: bool,
        takes: Option<Verb>,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub spectator: bool,
    pub target: Target,
    pub item_use: Option<Verb>,
    pub can_pick: bool,
    pub using: Option<Active>,
    pub hands_busy: bool,
    pub riding: bool,
    pub vehicle_jumps: bool,
    pub on_ground: bool,
    pub in_water: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub gliding: bool,
    pub can_glide: bool,
    pub sneak_latched: bool,
    pub can_sprint: bool,
    pub main_hand_item: bool,
    pub off_hand_item: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub with: Option<Button>,
    pub button: Button,
    pub caption: &'static str,
}
impl Row {
    fn new(button: Button, caption: &'static str) -> Self {
        Self {
            with: None,
            button,
            caption,
        }
    }
    fn pair(with: Button, button: Button, caption: &'static str) -> Self {
        Self {
            with: Some(with),
            button,
            caption,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Guide {
    pub left: Vec<Row>,
    pub right: Vec<Row>,
}
impl Guide {
    pub fn at_detail(self, detail: GuideDetail) -> Self {
        match detail {
            GuideDetail::Full => self,
            GuideDetail::Basic => Self {
                left: Vec::new(),
                right: self.right,
            },
            GuideDetail::Off => Self::default(),
        }
    }
}
pub fn resolve(f: &Facts, settings: &PadSettings) -> Guide {
    let row = |action: &str, caption: Option<&'static str>| {
        let button = settings.binding(action).filter(|b| *b != Button::Start)?;
        Some(Row::new(button, caption?))
    };
    let player = !f.spectator;
    let any_item = f.main_hand_item || f.off_hand_item;
    Guide {
        left: [
            row("key.jump", jump_caption(f)),
            row("key.sneak", sneak_caption(f)),
            row("key.sprint", f.can_sprint.then_some("key.sprint")),
            row("key.inventory", player.then_some("key.inventory")),
            row(
                "key.drop",
                (player && f.main_hand_item).then_some("horizon.controller.guide.drop"),
            ),
            row(
                "key.swapOffhand",
                (player && any_item).then_some("horizon.controller.guide.swap"),
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        right: [
            row("key.attack", attack_caption(f)),
            row("key.use", use_caption(f)),
            row("key.pickItem", pick_caption(f)),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}
fn jump_caption(f: &Facts) -> Option<&'static str> {
    if f.riding {
        f.vehicle_jumps.then_some("key.jump")
    } else if f.flying {
        Some("horizon.controller.guide.fly_up")
    } else if f.gliding {
        None
    } else if f.in_water {
        Some("horizon.controller.guide.swim_up")
    } else if f.on_ground {
        Some("key.jump")
    } else if f.can_glide {
        Some("horizon.controller.guide.glide")
    } else {
        f.may_fly.then_some("horizon.controller.guide.fly")
    }
}
fn sneak_caption(f: &Facts) -> Option<&'static str> {
    if f.riding {
        Some("horizon.controller.guide.dismount")
    } else if f.flying {
        Some("horizon.controller.guide.fly_down")
    } else if f.gliding {
        None
    } else if f.in_water && !f.on_ground {
        Some("horizon.controller.guide.swim_down")
    } else if f.sneak_latched {
        Some("horizon.controller.guide.stand")
    } else {
        Some("key.sneak")
    }
}
fn attack_caption(f: &Facts) -> Option<&'static str> {
    if f.using.is_some() || f.hands_busy {
        return None;
    }
    match f.target {
        Target::Entity {
            attackable: true, ..
        } if f.spectator => Some("horizon.controller.guide.spectate"),
        Target::Entity {
            attackable: true, ..
        } => Some("horizon.controller.guide.attack"),
        Target::Block {
            breakable: true, ..
        } => Some("horizon.controller.guide.break"),
        _ => None,
    }
}
fn use_caption(f: &Facts) -> Option<&'static str> {
    match f.using {
        Some(Active::Shoot) => return Some("horizon.controller.guide.release_shoot"),
        Some(Active::Throw) => return Some("horizon.controller.guide.release_throw"),
        Some(Active::Stop) => return Some("horizon.controller.guide.release_stop"),
        None => {}
    }
    if f.hands_busy {
        return None;
    }
    match f.target {
        Target::Block { takes, .. } | Target::Entity { takes, .. } => {
            takes.or(f.item_use).map(Verb::caption)
        }
        Target::None => f.item_use.map(Verb::caption),
    }
}
fn pick_caption(f: &Facts) -> Option<&'static str> {
    if f.spectator {
        Some("horizon.controller.guide.spectator_menu")
    } else {
        (f.can_pick && f.using.is_none()).then_some("key.pickItem")
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Under {
    #[default]
    Nothing,
    Slot {
        item: bool,
        same: bool,
        result: bool,
        accepts: bool,
    },
    Recipe {
        direct_craft: bool,
        alternatives: bool,
    },
    Control,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuFacts {
    pub under: Under,
    pub carrying: bool,
    pub book: bool,
    pub tabs: bool,
}
pub fn resolve_menu(f: &MenuFacts) -> Guide {
    use Button::{
        East, LeftBumper, LeftStick, LeftTrigger, North, RightBumper, RightTrigger, Select, South,
        West,
    };
    let under = match f.under {
        Under::Slot {
            item: true,
            result: true,
            same,
            ..
        } if !f.carrying || same => vec![
            Row::new(South, "horizon.controller.guide.take"),
            Row::new(North, "horizon.controller.guide.quick_move"),
        ],
        Under::Slot { result: true, .. } => Vec::new(),
        Under::Slot { accepts: false, .. } if f.carrying => Vec::new(),
        Under::Slot { item, same, .. } if f.carrying => vec![
            Row::new(
                South,
                if item && !same {
                    "horizon.controller.guide.swap_stack"
                } else {
                    "horizon.controller.guide.put"
                },
            ),
            Row::new(West, "horizon.controller.guide.put_one"),
        ],
        Under::Slot { item: true, .. } => vec![
            Row::new(South, "horizon.controller.guide.take"),
            Row::new(West, "horizon.controller.guide.take_half"),
            Row::new(North, "horizon.controller.guide.quick_move"),
            Row::new(Select, "horizon.controller.guide.drop"),
            Row::new(LeftStick, "horizon.controller.guide.drop_stack"),
        ],
        Under::Recipe {
            direct_craft,
            alternatives,
        } => [
            Some(Row::new(South, "horizon.controller.guide.place_recipe")),
            direct_craft.then_some(Row::pair(
                LeftTrigger,
                South,
                "horizon.controller.direct_craft",
            )),
            Some(Row::new(North, "horizon.controller.guide.place_recipe_all")),
            alternatives.then_some(Row::new(West, "horizon.controller.guide.alternatives")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        Under::Control => vec![Row::new(South, "horizon.controller.guide.select")],
        Under::Nothing | Under::Slot { .. } => Vec::new(),
    };
    let screen = [
        f.book.then_some(Row::pair(
            LeftBumper,
            RightBumper,
            "horizon.controller.guide.pages",
        )),
        f.book.then_some(Row::pair(
            LeftTrigger,
            RightTrigger,
            "horizon.controller.guide.categories",
        )),
        (f.tabs && !f.book).then_some(Row::pair(
            LeftBumper,
            RightBumper,
            "horizon.controller.guide.tabs",
        )),
    ];
    let rows = std::iter::once(Row::new(East, "horizon.controller.guide.close"))
        .chain(under)
        .chain(screen.into_iter().flatten());
    let (right, left) =
        rows.partition(|r| r.with.is_none() && matches!(r.button, South | East | West | North));
    Guide { left, right }
}
pub const ROW_HEIGHT: f32 = 11.0;
const MARGIN: f32 = 2.0;
fn overlap(a: &Rect, b: &Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}
pub fn place_column(
    view: [f32; 2],
    left: bool,
    widths: &[f32],
    taken: &mut Vec<Rect>,
) -> Vec<Option<Rect>> {
    place(view, left, false, widths, taken)
}
pub fn place_column_up(
    view: [f32; 2],
    left: bool,
    widths: &[f32],
    taken: &mut Vec<Rect>,
) -> Vec<Option<Rect>> {
    place(view, left, true, widths, taken)
}
fn place(
    view: [f32; 2],
    left: bool,
    up: bool,
    widths: &[f32],
    taken: &mut Vec<Rect>,
) -> Vec<Option<Rect>> {
    let mut y = if up {
        view[1] - MARGIN - ROW_HEIGHT
    } else {
        MARGIN
    };
    widths
        .iter()
        .map(|&width| {
            if width > view[0] - 2.0 * MARGIN {
                return None;
            }
            let x = if left {
                MARGIN
            } else {
                view[0] - MARGIN - width
            };
            let mut at = y;
            loop {
                let outside = if up {
                    at < view[1] * 0.75
                } else {
                    at + ROW_HEIGHT > view[1] * 0.75
                };
                if outside {
                    return None;
                }
                let rect = [x, at, width, ROW_HEIGHT];
                let mut past = if up { f32::INFINITY } else { f32::NEG_INFINITY };
                for t in taken.iter().filter(|t| overlap(&rect, t)) {
                    past = if up {
                        past.min(t[1])
                    } else {
                        past.max(t[1] + t[3])
                    };
                }
                if past.is_infinite() {
                    taken.push(rect);
                    y = if up {
                        at - ROW_HEIGHT - 1.0
                    } else {
                        at + ROW_HEIGHT + 1.0
                    };
                    return Some(rect);
                }
                at = if up {
                    past.floor() - ROW_HEIGHT - 1.0
                } else {
                    past.ceil() + 1.0
                };
            }
        })
        .collect()
}
