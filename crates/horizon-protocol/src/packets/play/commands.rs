//! The command tree (`ClientboundCommandsPacket`): its nodes, the 26.4
//! argument types and their parser properties.
use crate::{
    Result,
    buf::{Codec, Reader, Writer},
};
use horizon_world::nbt::Tag;

/// One entry of ClientboundCommandsPacket: a literal or an argument node.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandNode {
    /// 0 root, 1 literal, 2 argument.
    pub kind: u8,
    pub executable: bool,
    pub restricted: bool,
    pub children: Vec<i32>,
    pub redirect: Option<i32>,
    pub name: String,
    /// Pinned argument parser registry id and its property bytes.
    pub parser: Option<(i32, Vec<u8>)>,
    /// The node's suggestion provider (`ArgumentNodeStubWithSuggestion`).
    pub suggestions: Option<NodeSuggestions>,
}

/// A `SerializableCustomSuggestion`: a type of the `minecraft:command_suggestion_type` registry
/// and its fields. Before 26.4 the node carried only the provider's name.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeSuggestions {
    /// A provider without fields by name (`minecraft:ask_server`, `minecraft:available_sounds`, ...).
    Provider(String),
    /// `minecraft:literal` (`SuggestLiteralString`): fixed strings, e.g. `/tick rate`'s.
    Literal(Vec<String>),
}
impl NodeSuggestions {
    pub const ASK_SERVER: &str = "minecraft:ask_server";
    pub fn ask_server() -> Self {
        Self::Provider(Self::ASK_SERVER.to_owned())
    }
    /// The provider's name, as 26.4 registers it and older releases sent it.
    pub fn name(&self) -> &str {
        match self {
            Self::Provider(name) => name,
            Self::Literal(_) => "minecraft:literal",
        }
    }
    /// `SerializableSuggestionTypes.STREAM_CODEC`; the provider's registry id and fields.
    fn read(r: &mut Reader) -> Result<Self> {
        let id = r.varint()?;
        match usize::try_from(id)
            .ok()
            .and_then(|i| SUGGESTION_TYPES.get(i))
        {
            Some(&"minecraft:literal") => {
                let n = r.count(r.remaining())?;
                let values = (0..n).map(|_| r.string(32767)).collect::<Result<_>>()?;
                Ok(Self::Literal(values))
            }
            Some(name) => Ok(Self::Provider((*name).to_owned())),
            None => Err(crate::Error::new("Unknown command suggestion type")),
        }
    }
    /// 26.4's layout. A provider 26.4 lacks (an older server's `minecraft:all_recipes`) asks the server.
    fn write(&self, w: &mut Writer) {
        let id = SUGGESTION_TYPES
            .iter()
            .position(|t| *t == self.name())
            .unwrap_or(0);
        w.varint(id as i32);
        if let Self::Literal(values) = self {
            w.varint(values.len() as i32);
            values.iter().for_each(|v| w.string(v));
        }
    }
    /// Before 26.4 (`SuggestionProviders.getName`): the provider's name. A client before 26.4 knows no
    /// literal provider, so its strings come from the server.
    pub fn write_before_26_4(&self, w: &mut Writer) {
        match self {
            Self::Provider(name) => w.string(name),
            Self::Literal(_) => w.string(Self::ASK_SERVER),
        }
    }
}

/// The `minecraft:command_suggestion_type` registry of 26.4 in id order
/// (`SerializableSuggestionTypes.bootstrap`).
pub const SUGGESTION_TYPES: &[&str] = &[
    "minecraft:ask_server",
    "minecraft:available_sounds",
    "minecraft:summonable_entities",
    "minecraft:post_effects",
    "minecraft:literal",
];
/// The `minecraft:command_argument_type` registry of 26.4 in id order
/// (`SerializableArgumentTypes.bootstrap`).
pub const ARGUMENT_TYPES: &[&str] = &[
    "minecraft:angle",
    "minecraft:block_pos",
    "minecraft:block_predicate",
    "minecraft:block_state",
    "minecraft:bool",
    "minecraft:column_pos",
    "minecraft:component",
    "minecraft:context_float_provider",
    "minecraft:context_int_provider",
    "minecraft:dialog",
    "minecraft:dimension",
    "minecraft:double",
    "minecraft:entity",
    "minecraft:entity_anchor",
    "minecraft:feature",
    "minecraft:float",
    "minecraft:float_range",
    "minecraft:function",
    "minecraft:game_profile",
    "minecraft:gamemode",
    "minecraft:greedy_string",
    "minecraft:heightmap",
    "minecraft:hex_color",
    "minecraft:int_range",
    "minecraft:integer",
    "minecraft:item_predicate",
    "minecraft:item_slot",
    "minecraft:item_slots",
    "minecraft:item_stack",
    "minecraft:long",
    "minecraft:loot_modifier",
    "minecraft:loot_predicate",
    "minecraft:loot_table",
    "minecraft:message",
    "minecraft:nbt_compound_tag",
    "minecraft:nbt_path",
    "minecraft:nbt_tag",
    "minecraft:objective",
    "minecraft:objective_criteria",
    "minecraft:operation",
    "minecraft:particle",
    "minecraft:pattern",
    "minecraft:quoted_string",
    "minecraft:resource",
    "minecraft:resource_location",
    "minecraft:resource_or_tag",
    "minecraft:resource_selector",
    "minecraft:rotation",
    "minecraft:score_holder",
    "minecraft:scoreboard_slot",
    "minecraft:slot_source",
    "minecraft:style",
    "minecraft:swing_animation",
    "minecraft:swizzle",
    "minecraft:team",
    "minecraft:team_color",
    "minecraft:template_mirror",
    "minecraft:template_rotation",
    "minecraft:time",
    "minecraft:uuid",
    "minecraft:vec2",
    "minecraft:vec3",
    "minecraft:word",
];

/// The properties of an argument parser (`SerializableArgument.Type.streamCodec`) as
/// one of the 26.4 parsers decoded from the network.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgumentProperties {
    None,
    Integer {
        min: Option<i32>,
        max: Option<i32>,
    },
    Long {
        min: Option<i64>,
        max: Option<i64>,
    },
    Float {
        min: Option<f32>,
        max: Option<f32>,
    },
    Double {
        min: Option<f64>,
        max: Option<f64>,
    },
    Entity {
        single: bool,
        players_only: bool,
    },
    ScoreHolder {
        multiple: bool,
    },
    Time {
        min: Option<i32>,
        max: Option<i32>,
    },
    /// ValidatableArgument.codecWithValidation carries a context_key_set registry id.
    Context(i32),
    /// The resource arguments' registry.
    Registry(String),
    Vec2 {
        center_correct: bool,
    },
    Vec3 {
        center_correct: bool,
    },
    /// `ByteBufCodecs.PATTERN` followed by an optional trusted text component.
    Pattern {
        pattern: String,
        error_message: Option<Tag>,
    },
}

impl ArgumentProperties {
    pub fn uses_context(name: &str) -> bool {
        matches!(
            name,
            "minecraft:context_float_provider"
                | "minecraft:context_int_provider"
                | "minecraft:loot_modifier"
                | "minecraft:loot_predicate"
                | "minecraft:loot_table"
                | "minecraft:slot_source"
        )
    }

    /// `SerializableArgument.Type.streamCodec` for the pinned parser `id`.
    pub fn read(r: &mut Reader, id: i32) -> Result<Self> {
        let name = Self::name(id)?;
        let flagged = |r: &mut Reader| -> Result<(bool, bool)> {
            let f = r.u8()?;
            Ok((f & 1 != 0, f & 2 != 0))
        };
        Ok(match name {
            "minecraft:integer" => {
                let (min, max) = flagged(r)?;
                let min = if min { Some(r.i32()?) } else { None };
                let max = if max { Some(r.i32()?) } else { None };
                Self::Integer { min, max }
            }
            "minecraft:long" => {
                let (min, max) = flagged(r)?;
                let min = if min { Some(r.i64()?) } else { None };
                let max = if max { Some(r.i64()?) } else { None };
                Self::Long { min, max }
            }
            "minecraft:float" => {
                let (min, max) = flagged(r)?;
                let min = if min { Some(r.f32()?) } else { None };
                let max = if max { Some(r.f32()?) } else { None };
                Self::Float { min, max }
            }
            "minecraft:double" => {
                let (min, max) = flagged(r)?;
                let min = if min { Some(r.f64()?) } else { None };
                let max = if max { Some(r.f64()?) } else { None };
                Self::Double { min, max }
            }
            "minecraft:entity" => {
                let f = r.u8()?;
                Self::Entity {
                    single: f & 1 != 0,
                    players_only: f & 2 != 0,
                }
            }
            "minecraft:score_holder" => Self::ScoreHolder {
                multiple: r.bool()?,
            },
            "minecraft:time" => {
                let (min, max) = flagged(r)?;
                let min = if min { Some(r.i32()?) } else { None };
                let max = if max { Some(r.i32()?) } else { None };
                Self::Time { min, max }
            }
            "minecraft:resource" | "minecraft:resource_or_tag" | "minecraft:resource_selector" => {
                Self::Registry(r.string(32767)?)
            }
            "minecraft:vec2" => Self::Vec2 {
                center_correct: r.bool()?,
            },
            "minecraft:vec3" => Self::Vec3 {
                center_correct: r.bool()?,
            },
            "minecraft:pattern" => Self::Pattern {
                pattern: r.string(32767)?,
                error_message: if r.bool()? { Some(r.nbt()?) } else { None },
            },
            name if Self::uses_context(name) => Self::Context(r.varint()?),
            _ => Self::None,
        })
    }
    /// Decodes a node's raw `parser` bytes in the pinned layout.
    pub fn decode(id: i32, bytes: &[u8]) -> Result<Self> {
        Self::read(&mut Reader::new(bytes), id)
    }
    fn name(id: i32) -> Result<&'static str> {
        usize::try_from(id)
            .ok()
            .and_then(|i| ARGUMENT_TYPES.get(i))
            .copied()
            .ok_or_else(|| crate::Error::new(format!("unknown argument type {id}")))
    }
}

const WORD: i32 = 62;
const QUOTED_STRING: i32 = 42;
const GREEDY_STRING: i32 = 20;

/// Reads an older server's parser id and properties and returns the pinned id and properties.
fn read_argument_parser(r: &mut Reader, raw_id: i32) -> Result<(i32, Vec<u8>)> {
    let id = raw_id;
    let start = r.position();
    ArgumentProperties::read(r, id)?;
    Ok((id, r.since(start).to_vec()))
}

/// Whether following `edges` from any node never comes back to it. An index
/// outside the nodes leads nowhere (the dispatcher drops it).
fn acyclic(nodes: &[CommandNode], edges: impl Fn(&CommandNode) -> &[i32]) -> bool {
    const NEW: u8 = 0;
    const ON_PATH: u8 = 1;
    const DONE: u8 = 2;
    let mut state = vec![NEW; nodes.len()];
    // Depth first without recursion: a node and how many of its edges are followed.
    let mut path: Vec<(usize, usize)> = Vec::new();
    for start in 0..nodes.len() {
        if state[start] != NEW {
            continue;
        }
        state[start] = ON_PATH;
        path.push((start, 0));
        while let Some(&(node, followed)) = path.last() {
            let Some(&edge) = edges(&nodes[node]).get(followed) else {
                state[node] = DONE;
                path.pop();
                continue;
            };
            if let Some(top) = path.last_mut() {
                top.1 += 1;
            }
            let Some(next) = usize::try_from(edge).ok().filter(|&e| e < nodes.len()) else {
                continue;
            };
            match state[next] {
                ON_PATH => return false,
                NEW => {
                    state[next] = ON_PATH;
                    path.push((next, 0));
                }
                _ => {}
            }
        }
    }
    true
}

/// The most nodes a command tree may have. Vanilla reads any number; its own tree has about
/// 2,500 nodes for an operator (the client's copy of it in `horizon-command`), and modded
/// servers add their commands to it, so this leaves about a hundredfold. A node costs a few
/// bytes, so without a bound one packet could hold over a million of them.
pub const MAX_COMMAND_NODES: usize = 262_144;

/// The command tree: nodes and the index of the root.
#[derive(Clone, Debug, PartialEq)]
pub struct Commands {
    pub nodes: Vec<CommandNode>,
    pub root: i32,
}
impl Codec<Commands> for Commands {
    fn read(r: &mut Reader) -> Result<Self> {
        let n = r.count(r.remaining().min(MAX_COMMAND_NODES))?;
        let mut nodes = r.vec_for(n)?;
        for _ in 0..n {
            let flags = r.u8()?;
            let count = r.count(r.remaining())?;
            let mut children = r.vec_for(count)?;
            for _ in 0..count {
                Reader::grow_charged(&mut children, count);
                children.push(r.varint()?);
            }
            let redirect = if flags & 8 != 0 {
                Some(r.varint()?)
            } else {
                None
            };
            let kind = flags & 3;
            let (mut name, mut parser, mut suggestions) = (String::new(), None, None);
            if kind >= 1 {
                name = r.string(32767)?;
            }
            if kind == 2 {
                let raw_id = r.varint()?;
                let (id, properties) = read_argument_parser(r, raw_id)?;
                parser = Some((id, properties));
                if flags & 16 != 0 {
                    suggestions = Some(NodeSuggestions::read(r)?);
                }
            }
            Reader::grow_charged(&mut nodes, n);
            nodes.push(CommandNode {
                kind,
                executable: flags & 4 != 0,
                restricted: flags & 32 != 0,
                children,
                redirect,
                name,
                parser,
                suggestions,
            });
        }
        // ClientboundCommandsPacket.validateEntries: every node's redirect builds
        // first (canBuild), then its children (canResolve). A cycle in either never
        // does, and walking it would recurse without end.
        // The root must be one of the nodes: getRoot looks `rootIndex` up in the list, which
        // an empty tree or an index outside it fails, and the client disconnects.
        let root = r.varint()?;
        let root_in_tree = usize::try_from(root).is_ok_and(|i| i < nodes.len());
        if !root_in_tree
            || !acyclic(&nodes, |n| n.redirect.as_slice())
            || !acyclic(&nodes, |n| &n.children)
        {
            return Err(crate::Error::new("Server sent an impossible command tree"));
        }
        Ok(Self { nodes, root })
    }
    fn write(v: &Self, w: &mut Writer) {
        v.write_suggesting(w, NodeSuggestions::write);
    }
}
impl Commands {
    /// The tree for a client before 26.4, whose nodes name their suggestion providers.
    pub fn write_before_26_4(&self, w: &mut Writer) {
        self.write_suggesting(w, NodeSuggestions::write_before_26_4);
    }
    fn write_suggesting(&self, w: &mut Writer, suggestions: fn(&NodeSuggestions, &mut Writer)) {
        w.varint(self.nodes.len() as i32);
        for n in &self.nodes {
            let mut flags = n.kind & 3;
            if n.executable {
                flags |= 4;
            }
            if n.redirect.is_some() {
                flags |= 8;
            }
            if n.suggestions.is_some() {
                flags |= 16;
            }
            if n.restricted {
                flags |= 32;
            }
            w.u8(flags);
            w.varint(n.children.len() as i32);
            n.children.iter().for_each(|c| w.varint(*c));
            if let Some(r) = n.redirect {
                w.varint(r);
            }
            if n.kind >= 1 {
                w.string(&n.name);
            }
            if n.kind == 2 {
                let (id, props) = n.parser.clone().unwrap_or((WORD, Vec::new()));
                w.varint(id);
                w.bytes(&props);
                if let Some(s) = &n.suggestions {
                    suggestions(s, w);
                }
            }
        }
        w.varint(self.root);
    }
}

