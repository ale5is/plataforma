//! `horizon-mod.toml`, a mod's manifest, and the `.hmod` file around it.
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    io::Read,
    path::{Path, PathBuf},
};

/// The manifest's file name, beside `mod.wasm`.
pub const MANIFEST: &str = "horizon-mod.toml";
/// The component's file name in a `.hmod` or a mod folder.
pub const WASM: &str = "mod.wasm";
/// The API (WIT package `horizon:mods`) versions this build runs: a mod
/// built for any 0.1.x SDK.
pub const API: &str = "0.1";
/// The manifest `api` lines this build loads. 0.2 is 0.1 plus content:
/// `assets/` and `data/` in the `.hmod`, with blocks, items, creative tabs, mob effects,
/// entity types and menu types declared in `data/<id>/horizon/` (docs/mods.md). Code still links API 0.1.
/// 0.3 is a server mod (experimental): the `horizon-server-mod` world.
pub const APIS: [&str; 3] = [API, "0.2", SERVER_API];
/// The line of server mods, experimental: `side = "server"`.
pub const SERVER_API: &str = "0.3";
/// Namespaces no mod may claim: vanilla's, the convention tags' (mods add
/// to those, docs/mods.md) and the game's own.
const RESERVED_NAMESPACES: [&str; 3] = ["minecraft", "c", "horizon"];
/// A mod's data (capability `storage`), in `horizon-mods/` beside the mods
/// (`find` never mistakes it for a mod: it has no manifest).
pub const STORAGE_DIR: &str = ".horizon-mod-data";
/// The biggest `mod.wasm` a mod may ship (the official package format limit).
const MAX_WASM: u64 = 64 << 20;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// `[a-z0-9_]`, 1 to 64 characters: the mod's folder, log and settings key.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub license_url: Option<String>,
    #[serde(default)]
    pub credits: String,
    /// Optional project links supplied by the official registry.
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub issues: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    /// The API line the mod was built for: `0.1`, or `0.2` for content.
    pub api: String,
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// Namespaces besides `id` that the mod's `assets/` and `data/` use, for
    /// a content mod whose files sit under other names than its id (Towns
    /// and Towers ships `kaisyn` and `towns_and_towers`). No two content mods
    /// that are on may share one (`content::clash`).
    #[serde(default)]
    pub namespaces: Vec<String>,
    /// The experimental capabilities the mod opts into (`["ui"]`): each one
    /// it lists in `capabilities` must be named here too, since it may change
    /// in any release (docs/api/stability.md). One no longer experimental is
    /// accepted here, so the manifest keeps loading once it is promoted.
    #[serde(default)]
    pub experimental: Vec<Capability>,
    /// Current registry metadata retained for the Mods page and dependency
    /// planner. Pavo validates the table shapes but does not execute it.
    #[serde(default)]
    pub dependencies: std::collections::BTreeMap<String, DependencyMetadata>,
    #[serde(default)]
    pub incompatible: std::collections::BTreeMap<String, RuleMetadata>,
    #[serde(default)]
    pub discouraged: std::collections::BTreeMap<String, RuleMetadata>,
    #[serde(default)]
    pub load_before: Vec<String>,
    #[serde(default)]
    pub jar: Vec<JarMetadata>,
    #[serde(default)]
    pub wasm_memory_mib: Option<u32>,
    #[serde(default)]
    pub internals: Vec<InternalMetadata>,
    #[serde(default)]
    pub properties: std::collections::BTreeMap<String, Property>,
    #[serde(default)]
    pub ported_from: Option<PortedFrom>,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
    #[serde(default)]
    pub legacy_enabled_from: Vec<LegacyEnabledFrom>,
    /// Metadata for current official WebAssembly packages. Pavo still treats
    /// code WASM mods as stopped; parsing their manifest must not reject the
    /// package before the launcher can install it.
    #[serde(default)]
    pub wasm: Option<WasmMetadata>,
    /// Current official native packages use `[native]` in this same manifest.
    /// Their source is inspected as data only; Pavo's legacy native builder
    /// does not execute or compile this format.
    #[serde(default)]
    pub native: Option<NativeMetadata>,
}

/// The strict metadata table emitted by `cargo horizon-mod build --wasm`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WasmMetadata {
    pub sha512: String,
    pub toolchain: String,
    #[serde(default)]
    pub linked: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub built_with: Option<String>,
}

/// The official SDK's native package declaration. Nested declarations are
/// retained as TOML values because the launcher only needs the pinned build
/// identity to verify an install; it never compiles or executes them here.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct NativeMetadata {
    pub game: String,
    pub horizon: String,
    pub mixins: String,
    #[serde(default)]
    pub mixin: Vec<toml::Value>,
    #[serde(default)]
    pub module: Vec<toml::Value>,
    #[serde(default)]
    pub bridge: Vec<toml::Value>,
    #[serde(default)]
    pub state: Vec<toml::Value>,
    #[serde(default)]
    pub r#loop: Vec<toml::Value>,
    #[serde(default)]
    pub world_control: bool,
    #[serde(default)]
    pub level_reset: bool,
    #[serde(default)]
    pub level_unload: bool,
    #[serde(default)]
    pub http: bool,
    #[serde(default)]
    pub websocket: bool,
    #[serde(default)]
    pub microphone: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum DependencyMetadata {
    Version(String),
    Detailed(DependencyDetails),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DependencyDetails {
    pub version: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default, rename = "default-features")]
    pub default_features: Option<bool>,
    #[serde(default = "default_both")]
    pub side: Side,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub order: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum RuleMetadata {
    Version(String),
    Detailed(RuleDetails),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RuleDetails {
    #[serde(default = "default_any_version")]
    pub version: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default = "default_both")]
    pub side: Side,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct JarMetadata {
    pub id: String,
    pub version: String,
    pub sha512: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub take: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct InternalMetadata {
    pub path: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub hash: Option<String>,
}

/// Values exposed to other mods; the official format deliberately excludes
/// arrays, tables and TOML datetimes.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Property {
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PortedFrom {
    pub id: String,
    pub version: String,
    pub license: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LegacyEnabledFrom {
    pub file: String,
    pub key: String,
}

fn default_true() -> bool {
    true
}

fn default_both() -> Side {
    Side::Both
}

fn default_any_version() -> String {
    "*".into()
}

fn valid_sha512(value: &str) -> bool {
    value.len() == 128
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_manifest_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn valid_revision(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_http_url(value: &str) -> bool {
    value.len() <= 2048 && (value.starts_with("https://") || value.starts_with("http://"))
}

fn valid_https_url(value: &str) -> bool {
    let Some(authority) = value.strip_prefix("https://") else {
        return false;
    };
    let authority = authority.split(['/', '?', '#']).next().unwrap_or_default();
    !authority.is_empty() && !authority.contains(['@', ':']) && value.len() <= 2048
}

fn valid_dependency(value: &DependencyMetadata) -> bool {
    match value {
        DependencyMetadata::Version(version) => !version.is_empty(),
        DependencyMetadata::Detailed(details) => {
            !details.version.is_empty()
                && details.features.iter().all(|feature| !feature.is_empty())
                && details.url.as_deref().is_none_or(valid_https_url)
                && details
                    .order
                    .as_deref()
                    .is_none_or(|order| matches!(order, "before" | "after" | "none"))
        }
    }
}

fn valid_rule(value: &RuleMetadata) -> bool {
    match value {
        RuleMetadata::Version(version) => !version.is_empty(),
        RuleMetadata::Detailed(details) => {
            !details.version.is_empty() && details.url.as_deref().is_none_or(valid_https_url)
        }
    }
}

fn valid_jar(jar: &JarMetadata) -> bool {
    !jar.id.is_empty()
        && !jar.version.is_empty()
        && valid_sha512(&jar.sha512)
        && jar.url.as_deref().is_none_or(valid_https_url)
        && jar.take.as_ref().is_none_or(|take| {
            !take.is_empty()
                && take.iter().all(|prefix| {
                    (prefix.starts_with("assets/") || prefix.starts_with("data/"))
                        && !prefix.contains('\\')
                        && !prefix
                            .split('/')
                            .any(|part| part.is_empty() || part == "." || part == "..")
                })
        })
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Runs in the player's game only (HUD, keys, chat commands).
    #[default]
    Client,
    /// Runs where the world is simulated (rules, blocks): `api = "0.3"`.
    Server,
    /// Both, and the server tells clients which version it expects.
    Both,
}

/// What a mod may do beyond writing its log. Each is a WIT interface the
/// component imports; the player sees them before turning the mod on.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    GameRead,
    Chat,
    Hud,
    Storage,
    /// Runs vanilla commands as the player, with the player's permissions.
    Command,
    /// New blocks, items and mob effects from the mod's `data/` (API 0.2): no WIT
    /// interface, the game reads them before the world loads.
    Registries,
    /// A screen the mod owns and a settings page in Options > Mods, drawn
    /// with the menus' own widgets (interface `ui`, calls `ui-events`).
    Ui,
    /// Shapes on the HUD and the camera's shake, drawn by the game's own
    /// renderer (interface `render`).
    Render,
    /// The use button on items the mod claims, and its own keys
    /// (interface `input`).
    Input,
    /// The players on the server and messages to them (server mods).
    Players,
    /// Blocks in the server's loaded chunks, and changes to them (server
    /// mods; client mods later, where the game runs the world).
    World,
    /// The recipes and items the game knows, for recipe viewers
    /// (interface `recipes`).
    Recipes,
}
impl Capability {
    pub const ALL: [Capability; 12] = [
        Capability::GameRead,
        Capability::Chat,
        Capability::Hud,
        Capability::Storage,
        Capability::Command,
        Capability::Registries,
        Capability::Ui,
        Capability::Render,
        Capability::Input,
        Capability::Players,
        Capability::World,
        Capability::Recipes,
    ];
    /// Whether a server mod may have it: the others act on a local player.
    pub fn on_server(self) -> bool {
        matches!(
            self,
            Capability::Storage | Capability::Players | Capability::World
        )
    }
    /// The WIT interface it grants, in `horizon:mods`.
    pub fn interface(self) -> &'static str {
        match self {
            Capability::GameRead => "game",
            Capability::Chat => "chat",
            Capability::Hud => "hud",
            Capability::Storage => "storage",
            Capability::Command => "command",
            Capability::Registries => "registries",
            Capability::Ui => "ui",
            Capability::Render => "render",
            Capability::Input => "input",
            Capability::Players => "players",
            Capability::World => "world",
            Capability::Recipes => "recipes",
        }
    }
    /// May change in any release: a mod uses it only with
    /// `experimental = ["<name>"]` in its manifest.
    pub fn is_experimental(self) -> bool {
        matches!(
            self,
            Capability::Ui | Capability::Render | Capability::Input | Capability::Recipes
        )
    }
    /// What the player reads before turning the mod on: "May <this>".
    pub fn describe(self) -> &'static str {
        match self {
            Capability::GameRead => "see your position, health and the time",
            Capability::Chat => "show you chat messages",
            Capability::Hud => "draw text on your screen",
            Capability::Storage => "save its own settings to disk",
            Capability::Command => "run commands as you, with your permissions",
            Capability::Registries => {
                "add blocks, items, mob effects and entity types to your worlds"
            }
            Capability::Ui => "show its own screens and a settings page",
            Capability::Render => "draw on your screen, shake and zoom the camera",
            Capability::Input => {
                "see the keys you hold and your clicks, take over the use button on its own items and the mouse wheel, and add keys"
            }
            Capability::Players => "see who is on the server and message them",
            Capability::World => "read and change the world's blocks",
            Capability::Recipes => {
                "read the game's recipes and items and which recipes you know, place recipes in your crafting grid and, in creative mode, give you items"
            }
        }
    }
    /// The capability a component import needs, `Ok(None)` for one every
    /// mod has; `Err` for an import Horizon does not offer.
    pub fn of_import(name: &str) -> Result<Option<Capability>, String> {
        let unknown = || format!("imports {name}, which Horizon does not offer");
        let rest = name.strip_prefix("horizon:mods/").ok_or_else(unknown)?;
        let (interface, version) = rest.split_once('@').ok_or_else(unknown)?;
        if !version.starts_with("0.1.") {
            return Err(format!("needs API {version}; this Horizon runs {API}"));
        }
        if interface == "log" {
            return Ok(None);
        }
        // A recipe viewer's panel is part of capability `ui`.
        if interface == "browser" {
            return Ok(Some(Capability::Ui));
        }
        Capability::ALL
            .into_iter()
            .filter(|c| *c != Capability::Registries)
            .find(|c| c.interface() == interface)
            .map(Some)
            .ok_or_else(unknown)
    }
}
impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Capability::GameRead => "game-read",
            Capability::Chat => "chat",
            Capability::Hud => "hud",
            Capability::Storage => "storage",
            Capability::Command => "command",
            Capability::Registries => "registries",
            Capability::Ui => "ui",
            Capability::Render => "render",
            Capability::Input => "input",
            Capability::Players => "players",
            Capability::World => "world",
            Capability::Recipes => "recipes",
        };
        f.write_str(name)
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let m: Manifest = toml::from_str(text).map_err(|e| format!("{MANIFEST}: {e}"))?;
        let id_ok = (1..=64).contains(&m.id.len())
            && m.id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !id_ok {
            return Err(format!(
                "{MANIFEST}: id {:?} is not [a-z0-9_]{{1,64}}",
                m.id
            ));
        }
        if !APIS.contains(&m.api.as_str()) {
            return Err(format!(
                "built for API {}; this Horizon runs {}",
                m.api,
                APIS.join(" and ")
            ));
        }
        if let Some(wasm) = &m.wasm {
            if !valid_sha512(&wasm.sha512) {
                return Err(format!(
                    "{MANIFEST}: [wasm] sha512 must be 128 lowercase hex digits"
                ));
            }
            if wasm.toolchain.is_empty()
                || wasm.built_with.as_deref().is_some_and(str::is_empty)
                || wasm.linked.values().any(|hash| !valid_sha512(hash))
            {
                return Err(format!(
                    "{MANIFEST}: invalid [wasm] toolchain or linked metadata"
                ));
            }
        }
        if let Some(native) = &m.native {
            if m.wasm.is_some()
                || native.game.is_empty()
                || !valid_revision(&native.horizon)
                || !valid_revision(&native.mixins)
                || native
                    .mixin
                    .iter()
                    .chain(&native.module)
                    .chain(&native.bridge)
                    .chain(&native.state)
                    .chain(&native.r#loop)
                    .any(|entry| !entry.is_table())
            {
                return Err(format!(
                    "{MANIFEST}: [native] needs a game and exact lowercase Horizon/mixins revisions, and cannot accompany [wasm]"
                ));
            }
        }
        if m.wasm_memory_mib
            .is_some_and(|memory| !(1..=4096).contains(&memory))
        {
            return Err(format!(
                "{MANIFEST}: wasm_memory_mib must be between 1 and 4096"
            ));
        }
        if m.dependencies
            .values()
            .any(|value| !valid_dependency(value))
            || m.dependencies
                .keys()
                .chain(m.incompatible.keys())
                .chain(m.discouraged.keys())
                .any(|id| !valid_manifest_id(id))
            || m.load_before.iter().any(|id| !valid_manifest_id(id))
            || m.incompatible.values().any(|value| !valid_rule(value))
            || m.discouraged.values().any(|value| !valid_rule(value))
            || m.jar.iter().any(|jar| !valid_jar(jar))
            || m.internals.iter().any(|internal| {
                internal.path.is_empty()
                    || internal.kind.as_ref().is_some_and(String::is_empty)
                    || internal.hash.as_ref().is_some_and(String::is_empty)
            })
        {
            return Err(format!("{MANIFEST}: invalid registry metadata table shape"));
        }
        let mut internals = std::collections::BTreeSet::new();
        if m.internals
            .iter()
            .any(|internal| !internals.insert((&internal.path, &internal.kind)))
        {
            return Err(format!("{MANIFEST}: duplicate internal path and kind"));
        }
        if !m.internals.is_empty() && m.native.is_none() && m.wasm.is_none() {
            return Err(format!(
                "{MANIFEST}: internals need a [native] or [wasm] mod"
            ));
        }
        if let Some(ported) = &m.ported_from {
            if ported.id.is_empty()
                || ported.version.is_empty()
                || ported.license.is_empty()
                || !valid_http_url(&ported.url)
            {
                return Err(format!("{MANIFEST}: invalid ported_from metadata"));
            }
        }
        if (!m.builtin && !m.default_enabled) || (!m.builtin && !m.legacy_enabled_from.is_empty()) {
            return Err(format!(
                "{MANIFEST}: default_enabled and legacy_enabled_from require builtin = true"
            ));
        }
        for entry in &m.legacy_enabled_from {
            if entry.file.is_empty()
                || entry.file.contains('/')
                || entry.file.contains('\\')
                || entry.file.contains(':')
                || entry.file == "."
                || entry.file == ".."
                || entry.file.chars().any(char::is_control)
                || entry.key.is_empty()
                || entry
                    .key
                    .chars()
                    .any(|c| c == ':' || c.is_whitespace() || c.is_control())
            {
                return Err(format!(
                    "{MANIFEST}: invalid legacy_enabled_from file or key"
                ));
            }
        }
        if m.capabilities.contains(&Capability::Registries) && m.api == API {
            return Err(format!(
                "{MANIFEST}: capability registries needs api = \"0.2\""
            ));
        }
        let server = m.side == Side::Server;
        if server != (m.api == SERVER_API) {
            return Err(format!(
                "{MANIFEST}: a server mod is side = \"server\" with api = \"{SERVER_API}\", and only it"
            ));
        }
        if let Some(c) = m
            .capabilities
            .iter()
            .find(|c| c.on_server() != server && **c != Capability::Storage)
        {
            let side = if server { "client" } else { "server" };
            return Err(format!("{MANIFEST}: capability {c} is for {side} mods"));
        }
        if let Some(c) = m
            .capabilities
            .iter()
            .find(|c| c.is_experimental() && !m.experimental.contains(c))
        {
            return Err(format!(
                "{MANIFEST}: capability {c} is experimental and may change in any release: \
                 add experimental = [\"{c}\"] to use it"
            ));
        }
        if !m.namespaces.is_empty() && !m.capabilities.contains(&Capability::Registries) {
            return Err(format!(
                "{MANIFEST}: namespaces are for content, which needs capability registries"
            ));
        }
        for (i, ns) in m.namespaces.iter().enumerate() {
            // Vanilla's namespace characters, at most as long as an id.
            let chars_ok = (1..=64).contains(&ns.len())
                && ns
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b));
            if !chars_ok {
                return Err(format!(
                    "{MANIFEST}: namespace {ns:?} is not [a-z0-9_.-]{{1,64}}"
                ));
            }
            if RESERVED_NAMESPACES.contains(&ns.as_str()) {
                return Err(format!(
                    "{MANIFEST}: namespace {ns} is not a mod's to claim (only to add to its tags)"
                ));
            }
            if *ns == m.id || m.namespaces[..i].contains(ns) {
                return Err(format!("{MANIFEST}: namespace {ns} is listed twice"));
            }
        }
        Ok(m)
    }
    /// The namespaces the mod's content owns: its id, then `namespaces`.
    pub fn owned_namespaces(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.id.as_str()).chain(self.namespaces.iter().map(String::as_str))
    }
    /// Checks that the component's imports need only declared capabilities.
    pub fn check_imports<'a>(
        &self,
        imports: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), String> {
        for name in imports {
            if let Some(c) = Capability::of_import(name)?
                && !self.capabilities.contains(&c)
            {
                return Err(format!("uses capability {c}, missing from {MANIFEST}"));
            }
        }
        Ok(())
    }
}

/// A mod as found on disk: its manifest and component bytes.
pub struct Package {
    pub manifest: Manifest,
    /// None for a content-only mod (capability `registries`, no code).
    pub wasm: Option<Vec<u8>>,
}
impl Package {
    /// A `.hmod` (a zip holding `horizon-mod.toml`, `mod.wasm` and, for
    /// content, `assets/` and `data/`) or a folder holding the same.
    pub fn read(path: &Path) -> Result<Self, String> {
        let (toml, wasm) = if path.is_dir() {
            let toml = std::fs::read_to_string(path.join(MANIFEST));
            let wasm = path.join(WASM);
            let wasm = match wasm.exists() {
                true => Some(std::fs::read(wasm).map_err(|e| format!("{WASM}: {e}"))?),
                false => None,
            };
            (toml.map_err(|e| format!("{MANIFEST}: {e}"))?, wasm)
        } else {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut entry = |name: &str| -> Result<Option<Vec<u8>>, String> {
                let f = match zip.by_name(name) {
                    Ok(f) => f,
                    Err(zip::result::ZipError::FileNotFound) => return Ok(None),
                    Err(e) => return Err(format!("{name}: {e}")),
                };
                let mut out = Vec::new();
                f.take(MAX_WASM + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| e.to_string())?;
                Ok(Some(out))
            };
            let toml = entry(MANIFEST)?.ok_or_else(|| format!("{MANIFEST}: missing"))?;
            let toml = String::from_utf8(toml).map_err(|_| format!("{MANIFEST}: not UTF-8"))?;
            (toml, entry(WASM)?)
        };
        if wasm.as_ref().is_some_and(|w| w.len() as u64 > MAX_WASM) {
            return Err(format!("{WASM} is over {} MiB", MAX_WASM >> 20));
        }
        let manifest = Manifest::parse(&toml)?;
        if manifest.wasm.is_some() && wasm.is_none() {
            return Err(format!(
                "{WASM}: [wasm] is declared but the package has no {WASM}"
            ));
        }
        if wasm.is_none()
            && manifest.native.is_none()
            && !manifest.capabilities.contains(&Capability::Registries)
        {
            return Err(format!(
                "{WASM}: missing (only a content mod, with capability registries, may have no code)"
            ));
        }
        Ok(Package { manifest, wasm })
    }
    /// Whether the mod at `path` (a `.hmod` or a folder) has a [`MANIFEST`].
    /// Current native `.hmod`s also carry one; legacy native bundles may not.
    pub fn has_manifest(path: &Path) -> bool {
        if path.is_dir() {
            return path.join(MANIFEST).is_file();
        }
        std::fs::File::open(path)
            .ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
            .is_some_and(|mut zip| zip.by_name(MANIFEST).is_ok())
    }
    /// The `.hmod` bytes for `manifest_text` and a component.
    pub fn write(manifest_text: &str, wasm: &[u8]) -> Result<Vec<u8>, String> {
        Self::write_files(manifest_text, Some(wasm), &[])
    }
    /// The `.hmod` bytes for `manifest_text`, a component if the mod has
    /// code, and content `files` (`assets/...`, `data/...`) by path.
    pub fn write_files(
        manifest_text: &str,
        wasm: Option<&[u8]>,
        files: &[(&str, &[u8])],
    ) -> Result<Vec<u8>, String> {
        use std::io::Write;
        Manifest::parse(manifest_text)?;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        let err = |e: zip::result::ZipError| e.to_string();
        let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
            zip.start_file(name, options).map_err(err)?;
            zip.write_all(bytes).map_err(|e| e.to_string())
        };
        put(MANIFEST, manifest_text.as_bytes())?;
        if let Some(wasm) = wasm {
            put(WASM, wasm)?;
        }
        for (name, bytes) in files {
            crate::content::check_path(name)?;
            put(name, bytes)?;
        }
        Ok(zip.finish().map_err(err)?.into_inner())
    }
}

/// The `.hmod` files and mod folders in `dir`, by name.
pub fn find(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|name| name.to_str()).unwrap_or("");
            // Interrupted installs used hidden staging directories such as `.id.part`. Never
            // expose those partial manifests to the game as installed mods.
            !(name.starts_with('.')
                && (name.ends_with(".part")
                    || name.ends_with(".backup")
                    || name.starts_with(".staging-")))
                && (p.extension().is_some_and(|e| e == "hmod") || p.join(MANIFEST).is_file())
        })
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
id = "coords_hud"
name = "Coordinates HUD"
version = "0.1.0"
api = "0.1"
capabilities = ["game-read", "hud"]
"#;

    #[test]
    fn parses_and_checks_imports() {
        let m = Manifest::parse(EXAMPLE).unwrap();
        assert_eq!(m.side, Side::Client);
        assert_eq!(m.capabilities, [Capability::GameRead, Capability::Hud]);
        let ok = [
            "horizon:mods/log@0.1.0",
            "horizon:mods/game@0.1.0",
            "horizon:mods/hud@0.1.2",
        ];
        assert_eq!(m.check_imports(ok), Ok(()));
        let chat = m.check_imports(["horizon:mods/chat@0.1.0"]);
        assert_eq!(
            chat,
            Err("uses capability chat, missing from horizon-mod.toml".into())
        );
        assert!(m.check_imports(["wasi:filesystem/types@0.2.0"]).is_err());
        assert!(m.check_imports(["horizon:mods/game@0.2.0"]).is_err());
        let storage = m.check_imports(["horizon:mods/storage@0.1.0"]);
        assert_eq!(
            storage,
            Err("uses capability storage, missing from horizon-mod.toml".into())
        );
        assert_eq!(
            m.check_imports(["horizon:mods/command@0.1.0"]),
            Err("uses capability command, missing from horizon-mod.toml".into())
        );
        let with_storage = EXAMPLE.replace("\"hud\"", "\"hud\", \"storage\"");
        let m = Manifest::parse(&with_storage).unwrap();
        assert_eq!(m.check_imports(["horizon:mods/storage@0.1.0"]), Ok(()));
    }

    #[test]
    fn accepts_optional_homepage_metadata() {
        let text = format!(
            "{EXAMPLE}homepage = \"https://github.com/horizon-rust/horizon-mods/tree/main/native/zoom\"\n"
        );
        let manifest = Manifest::parse(&text).unwrap();
        assert_eq!(
            manifest.homepage.as_deref(),
            Some("https://github.com/horizon-rust/horizon-mods/tree/main/native/zoom")
        );

        // Keep rejecting misspelled or unsupported fields; accepting homepage
        // must not turn strict manifest validation off.
        assert!(Manifest::parse(&format!("{text}home_page = \"https://example.com\"\n")).is_err());
    }

    #[test]
    fn parses_the_current_official_zoom_manifest() {
        // Exact metadata shape from horizon-rust/horizon-mods native/zoom at
        // the current registry revision (Zoom 3.0.3).
        const ZOOM: &str = r#"
id = "zoom"
name = "Zoom"
version = "3.0.3"
description = "Hold a key (Z by default) to zoom in; the mouse wheel changes the zoom while you hold it."
authors = ["Horizon"]
license = "MIT"
homepage = "https://github.com/horizon-rust/horizon-mods/tree/main/native/zoom"
api = "0.2"
side = "client"
capabilities = ["registries"]

[wasm]
sha512 = "1bdad615bc54b17a3e14c9cbeeb710538d9cbf769eb8ab2867c1dc1a5dd86a19109ddaa7a32ed9a46714a3ca5c6d9fb4653e9bf87d2048fd28e94173985a4253"
toolchain = "1.99.1 58cf8f9c35b355199727627d07ae34a4e2846d67"
"#;
        let manifest = Manifest::parse(ZOOM).unwrap();
        assert_eq!(manifest.id, "zoom");
        assert_eq!(manifest.license, "MIT");
        assert_eq!(
            manifest.homepage.as_deref(),
            Some("https://github.com/horizon-rust/horizon-mods/tree/main/native/zoom")
        );
        let wasm = manifest.wasm.expect("official Zoom declares [wasm]");
        assert_eq!(
            wasm.toolchain,
            "1.99.1 58cf8f9c35b355199727627d07ae34a4e2846d67"
        );
        assert!(valid_sha512(&wasm.sha512));

        let bytes = Package::write(ZOOM, b"component fixture").unwrap();
        let path = std::env::temp_dir().join(format!("official-zoom-{}.hmod", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let package = Package::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(package.manifest.id, "zoom");
        assert!(package.wasm.is_some());

        // The nested table remains strict, just like top-level manifest fields.
        assert!(Manifest::parse(&format!("{ZOOM}unknown_wasm_field = true\n")).is_err());
        assert!(Manifest::parse(&ZOOM.replace(&wasm.sha512, "bad-hash")).is_err());
    }

    #[test]
    fn a_declared_official_wasm_module_must_be_present() {
        const WASM_MANIFEST: &str = r#"
id = "zoom"
name = "Zoom"
version = "3.0.3"
api = "0.2"
capabilities = ["registries"]
[wasm]
sha512 = "1bdad615bc54b17a3e14c9cbeeb710538d9cbf769eb8ab2867c1dc1a5dd86a19109ddaa7a32ed9a46714a3ca5c6d9fb4653e9bf87d2048fd28e94173985a4253"
toolchain = "1.99.1"
"#;
        let bytes = Package::write_files(WASM_MANIFEST, None, &[]).unwrap();
        let path =
            std::env::temp_dir().join(format!("official-wasm-missing-{}.hmod", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let result = Package::read(&path)
            .err()
            .expect("missing mod.wasm is refused");
        std::fs::remove_file(path).unwrap();
        assert!(result.contains("[wasm] is declared"));
    }

    #[test]
    fn parses_current_registry_metadata_without_weakening_top_level_strictness() {
        let text = format!(
            "{EXAMPLE}license = \"MIT\"\nlicense_url = \"https://example.com/license\"\ncredits = \"Authors\"\nissues = \"https://example.com/issues\"\nnative = {{ game = \"26.3\", horizon = \"{}\", mixins = \"{}\" }}\ndependencies = {{ other = \">=1.0\" }}\nincompatible = {{ conflict = \"*\" }}\ndiscouraged = {{ optional = {{ version = \">=2.0\", reason = \"test\" }} }}\nload_before = [\"other\"]\njar = [{{ id = \"example\", version = \"1.0\", sha512 = \"{}\" }}]\nwasm_memory_mib = 512\ninternals = [{{ path = \"game::Player\", kind = \"struct\" }}]\nproperties = {{ enabled = true, label = \"value\" }}\nported_from = {{ id = \"example\", version = \"1.0\", license = \"MIT\", url = \"https://example.com\" }}\nbuiltin = true\ndefault_enabled = false\nlegacy_enabled_from = [{{ file = \"horizon-extras.txt\", key = \"zoom\" }}]\n",
            "a".repeat(40),
            "b".repeat(40),
            "c".repeat(128)
        );
        let manifest = Manifest::parse(&text).unwrap();
        assert_eq!(manifest.dependencies.len(), 1);
        assert_eq!(manifest.jar.len(), 1);
        assert_eq!(manifest.internals.len(), 1);
        assert_eq!(manifest.wasm_memory_mib, Some(512));
        assert!(manifest.builtin);
        assert!(!manifest.default_enabled);
        assert_eq!(manifest.legacy_enabled_from[0].key, "zoom");
        assert!(Manifest::parse(&format!("{text}not_an_official_field = true\n")).is_err());
    }

    #[test]
    fn refuses_bad_ids_and_apis() {
        let bad_id = EXAMPLE.replace("coords_hud", "Coords HUD");
        assert!(Manifest::parse(&bad_id).unwrap_err().contains("is not"));
        let bad_api = EXAMPLE.replace("api = \"0.1\"", "api = \"0.4\"");
        assert!(Manifest::parse(&bad_api).unwrap_err().contains("API 0.4"));
        let unknown = format!("{EXAMPLE}network = true\n");
        assert!(Manifest::parse(&unknown).is_err());
    }

    #[test]
    fn server_mods_are_api_0_3_with_server_capabilities() {
        let server = |api: &str, side: &str, caps: &str| {
            Manifest::parse(&format!(
                "id = \"w\"\nname = \"W\"\nversion = \"1\"\napi = \"{api}\"\nside = \"{side}\"\ncapabilities = [{caps}]\n"
            ))
        };
        let m = server("0.3", "server", "\"players\", \"storage\"").unwrap();
        let imports = ["horizon:mods/players@0.1.0", "horizon:mods/storage@0.1.0"];
        assert_eq!(m.check_imports(imports), Ok(()));
        for (api, side) in [("0.3", "client"), ("0.3", "both"), ("0.1", "server")] {
            let e = server(api, side, "").unwrap_err();
            assert!(e.contains("a server mod is side"), "{e}");
        }
        let e = server("0.3", "server", "\"hud\"").unwrap_err();
        assert!(e.contains("capability hud is for client mods"), "{e}");
        let e = server("0.1", "client", "\"players\"").unwrap_err();
        assert!(e.contains("capability players is for server mods"), "{e}");
    }

    #[test]
    fn checks_extra_namespaces() {
        let content = "id = \"t_and_t\"\nname = \"T\"\nversion = \"1\"\napi = \"0.2\"\ncapabilities = [\"registries\"]\n";
        let with = |list: &str| Manifest::parse(&format!("{content}namespaces = [{list}]\n"));
        let m = with("\"kaisyn\", \"towns_and_towers\"").unwrap();
        let owned: Vec<&str> = m.owned_namespaces().collect();
        assert_eq!(owned, ["t_and_t", "kaisyn", "towns_and_towers"]);
        for reserved in ["minecraft", "c", "horizon"] {
            let e = with(&format!("\"{reserved}\"")).unwrap_err();
            assert!(e.contains("not a mod's to claim"), "{e}");
        }
        assert!(with("\"t_and_t\"").unwrap_err().contains("twice"));
        assert!(with("\"a\", \"a\"").unwrap_err().contains("twice"));
        assert!(with("\"Kaisyn\"").unwrap_err().contains("is not"));
        assert!(with("\"\"").unwrap_err().contains("is not"));
        let code = format!("{EXAMPLE}namespaces = [\"kaisyn\"]\n");
        assert!(Manifest::parse(&code).unwrap_err().contains("registries"));
    }

    #[test]
    fn hmod_round_trips() {
        let dir = std::env::temp_dir().join(format!("horizon-mods-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("coords_hud.hmod");
        std::fs::write(&path, Package::write(EXAMPLE, b"\0asm").unwrap()).unwrap();
        let p = Package::read(&path).unwrap();
        assert_eq!(p.manifest.id, "coords_hud");
        assert_eq!(p.wasm.as_deref(), Some(&b"\0asm"[..]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn find_ignores_interrupted_install_staging_directories() {
        let dir = std::env::temp_dir().join(format!("horizon-mod-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let partial = dir.join(".coords_hud.part");
        let staging = dir.join(".staging-next");
        let installed = dir.join("coords_hud");
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::create_dir_all(&installed).unwrap();
        std::fs::write(partial.join(MANIFEST), EXAMPLE).unwrap();
        std::fs::write(staging.join(MANIFEST), EXAMPLE).unwrap();
        std::fs::write(installed.join(MANIFEST), EXAMPLE).unwrap();

        assert_eq!(find(&dir), vec![installed]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn experimental_capabilities_need_the_opt_in() {
        let base = "id = \"m\"\nname = \"M\"\nversion = \"1\"\napi = \"0.1\"\n";
        let err = Manifest::parse(&format!("{base}capabilities = [\"ui\"]\n")).unwrap_err();
        assert!(err.contains("experimental = [\"ui\"]"), "{err}");
        let m = Manifest::parse(&format!(
            "{base}capabilities = [\"ui\"]\nexperimental = [\"ui\"]\n"
        ))
        .unwrap();
        assert_eq!(m.experimental, [Capability::Ui]);
        // A capability that is (or became) stable is fine in the list.
        Manifest::parse(&format!(
            "{base}capabilities = [\"hud\"]\nexperimental = [\"hud\"]\n"
        ))
        .unwrap();
    }
}
