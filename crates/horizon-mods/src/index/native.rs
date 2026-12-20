//! Source-only native mixin bundles. Reading a bundle never executes its code.
use super::{Facts, valid_id};
use crate::{Capability, Side};
use quote::ToTokens;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::Path};

pub const MANIFEST: &str = "horizon-native.json";

/// Why a native mod may not carry `mod.wasm`: WebAssembly mods don't run any more.
pub const WASM_GONE: &str = "mod.wasm: WebAssembly mods don't run any more, port the code to a native mod (docs/native-mods.md)";

// One bounded bridge from the current SDK's source-only `.hmod` format to
// Pavo's existing static Hooks compiler. This is the registry's exact asset,
// not a general SDK/DLL compatibility claim.
const WHENCHAT_ARCHIVE_SHA256: &str =
    "54a09cf8395878b61ca586d1a7d47e33f59d4f2a7aa0a334c24d6fa19f51cd82";
const WHENCHAT_ARCHIVE_SIZE: u64 = 7_296;
const WHENCHAT_USES_SHA256: &str =
    "defd76e1dd42725cfb37c8159f5687feb1b8f6f3a176baceed1d2a5b61fd1d4d";
const WHENCHAT_SOURCE_REVISION: &str = "0e815040a6aa3e65aee3461dea79793ea5dfe6c5";
const WHENCHAT_HORIZON: &str = "5ef7734fdd854add5efd6817178be3c988d8d050";
const WHENCHAT_MIXINS: &str = "e59da9094f0c2fdda6c627fe9eff22dec6a906f0";
const WHENCHAT_HOOKS_API: u32 = 403;
const WHENCHAT_ID: &str = "whenchat";
const WHENCHAT_VERSION: &str = "0.2.0";
const WHENCHAT_REQUIRED_FILES: [&str; 8] = [
    "horizon-mod.toml",
    "Cargo.toml",
    "Cargo.lock",
    "uses.json",
    "src/lib.rs",
    "src/local_time.rs",
    "LICENSE",
    "NOTICE.md",
];
const WHENCHAT_ALLOWED_FILES: [&str; 8] = [
    "horizon-mod.toml",
    "Cargo.toml",
    "Cargo.lock",
    "uses.json",
    "src/lib.rs",
    "src/local_time.rs",
    "LICENSE",
    "NOTICE.md",
];

fn whenchat_fixture(name: &str) -> &'static [u8] {
    match name {
        "horizon-mod.toml" => include_bytes!("../../testdata/whenchat-0.2.0/horizon-mod.toml"),
        "Cargo.toml" => include_bytes!("../../testdata/whenchat-0.2.0/Cargo.toml"),
        "Cargo.lock" => include_bytes!("../../testdata/whenchat-0.2.0/Cargo.lock"),
        "uses.json" => include_bytes!("../../testdata/whenchat-0.2.0/uses.json"),
        "src/lib.rs" => include_bytes!("../../testdata/whenchat-0.2.0/src/lib.rs"),
        "src/local_time.rs" => {
            include_bytes!("../../testdata/whenchat-0.2.0/src/local_time.rs")
        }
        "LICENSE" => include_bytes!("../../testdata/whenchat-0.2.0/LICENSE"),
        "NOTICE.md" => include_bytes!("../../testdata/whenchat-0.2.0/NOTICE.md"),
        _ => &[],
    }
}

/// Whether `path` names a native mod's file: an `.hnmod`, or a `.hmod` holding native code
/// (one file for content and code, docs/native-mods.md).
pub fn is_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e == "hnmod" || e == "hmod")
}

/// Whether the mod file at `path` carries native code ([`MANIFEST`]): every `.hnmod`, and a
/// `.hmod` with code beside or instead of its content.
pub fn holds(path: &Path) -> bool {
    is_file(path) && (legacy_holds(path) || whenchat_archive_matches(path))
}

fn legacy_holds(path: &Path) -> bool {
    std::fs::File::open(path)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
        .is_some_and(|mut zip| zip.by_name(MANIFEST).is_ok())
}

/// The current-format exception is deliberately an exact registry asset hash.
/// A package with the same id/version but changed source remains unsupported.
fn whenchat_archive_matches(path: &Path) -> bool {
    if path.extension().and_then(|extension| extension.to_str()) != Some("hmod") {
        return false;
    }
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if metadata.len() != WHENCHAT_ARCHIVE_SIZE || metadata.len() > super::MAX_FILE {
        return false;
    }
    std::fs::read(path)
        .is_ok_and(|bytes| format!("{:x}", Sha256::digest(bytes)) == WHENCHAT_ARCHIVE_SHA256)
}

/// Whether a `.hmod`'s entry `name` is its content's (`horizon-mod.toml`, `assets/`, `data/`),
/// which [`crate::Content`] reads and checks, not the native build.
fn content(name: &str) -> bool {
    name == crate::manifest::MANIFEST || name.starts_with("assets/") || name.starts_with("data/")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub id: String,
    pub version: String,
    pub game: String,
    /// Exact source revisions tested together, never mutable tags.
    pub horizon: String,
    pub mixins: String,
    /// The version of Horizon's native hook points (`game/native_hooks.rs`,
    /// `NATIVE_HOOKS_API`) a mod that hooks nothing else needs: the launcher
    /// builds it on any Horizon with that version or a later one, and
    /// `horizon` is only the revision it was tested on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<u32>,
}

pub fn revision(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Manifest {
    pub fn check(&self) -> Result<(), String> {
        if self.schema != 1
            || !valid_id(&self.id)
            || self.version.is_empty()
            || self.game.is_empty()
            || !revision(&self.horizon)
            || !revision(&self.mixins)
            || self.hooks == Some(0)
        {
            return Err(
                "invalid native manifest: schema 1, id, version, game and exact revisions required"
                    .into(),
            );
        }
        Ok(())
    }

    /// Carries the exact native compatibility contract in the index's API field.
    pub fn api(&self) -> String {
        format!("native-1/{}/{}", self.horizon, self.mixins)
    }

    pub fn facts(&self) -> Facts {
        Facts {
            id: Some(self.id.clone()),
            version: Some(self.version.clone()),
            api: self.api(),
            game: Some(self.game.clone()),
            hooks: self.hooks,
            ..Facts::default()
        }
    }
}

pub struct Bundle {
    pub manifest: Manifest,
    /// Validated relative paths: Rust and TOML, plus files under `mixins/<id>/data/` or a
    /// `data/` folder deeper in (a crate's). A `.hmod`'s content files are not among them.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Validated top-level content of a combined `.hmod`, including its manifest.
    /// Legacy `.hnmod` files stay code-only.
    pub content: BTreeMap<String, Vec<u8>>,
}

/// Whether `rest` (a path inside `mixins/<id>/`) is a data file: under the bundle's `data/`, or
/// under the top-level `data/` of a folder of it (a crate's, `engine/data/`), not any folder
/// named `data` deeper in.
fn in_data(rest: &str) -> bool {
    let parts: Vec<&str> = rest.split('/').collect();
    parts.len() >= 2 && (parts[0] == "data" || (parts.len() >= 3 && parts[1] == "data"))
}

/// Whether `rest` is one of the text files a crate folder usually carries, which a crate may need
/// to compile (`#![doc = include_str!("../README.md")]`): `README*`, `LICENSE*`, `COPYING*`,
/// `NOTICE*` and `.gitignore`, in the bundle's folder or a top-level folder of it.
fn text(rest: &str) -> bool {
    let parts: Vec<&str> = rest.split('/').collect();
    let name = parts[parts.len() - 1];
    parts.len() <= 2
        && (["README", "LICENSE", "LICENCE", "COPYING", "NOTICE"]
            .iter()
            .any(|p| name.starts_with(p))
            || name == ".gitignore")
}

/// Whether a bundle may carry the file `rest` (its path under `mixins/<id>/`): sources and
/// manifests, data, and the text files of a crate folder.
pub fn allowed(rest: &str) -> bool {
    rest.ends_with(".rs") || rest.ends_with(".toml") || in_data(rest) || text(rest)
}

impl Bundle {
    /// All original files that affect the build, in path order for stable digests.
    pub fn source_files(&self) -> BTreeMap<&str, &[u8]> {
        self.files
            .iter()
            .chain(&self.content)
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect()
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        if whenchat_archive_matches(path) {
            return read_whenchat(path);
        }
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        let mut files = BTreeMap::new();
        let mut names = std::collections::BTreeSet::new();
        let mut content_id = None;
        let mut total = 0u64;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = entry.name().map_err(|e| e.to_string())?.into_owned();
            if entry.is_dir() {
                continue;
            }
            if entry
                .unix_mode()
                .is_some_and(|m| m & 0o170000 != 0 && m & 0o170000 != 0o100000)
                || name.contains('\\')
                || name
                    .split('/')
                    .any(|p| p.is_empty() || p == "." || p == "..")
                || name.starts_with('/')
                || name.contains(':')
            {
                return Err(format!("invalid native bundle path: {name}"));
            }
            if !names.insert(name.clone()) {
                return Err("duplicate native bundle path".into());
            }
            if name == crate::manifest::WASM {
                return Err(WASM_GONE.into());
            }
            if content(&name) {
                if name == crate::manifest::MANIFEST {
                    if entry.size() > 1 << 20 {
                        return Err("native content manifest exceeds 1 MiB".into());
                    }
                    let mut text = String::new();
                    (&mut entry)
                        .take(1 << 20)
                        .read_to_string(&mut text)
                        .map_err(|e| format!("{name}: {e}"))?;
                    content_id = Some(crate::Manifest::parse(&text)?.id);
                }
                continue;
            }
            if files.len() >= 512 {
                return Err("native bundle has too many entries".into());
            }
            let mut bytes = Vec::new();
            (&mut entry)
                .take(super::MAX_FILE + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            total += bytes.len() as u64;
            if total > super::MAX_FILE {
                return Err("native bundle expands beyond 64 MiB".into());
            }
            if files.insert(name, bytes).is_some() {
                return Err("duplicate native bundle path".into());
            }
        }
        let manifest: Manifest =
            serde_json::from_slice(files.get(MANIFEST).ok_or("missing horizon-native.json")?)
                .map_err(|e| e.to_string())?;
        manifest.check()?;
        if let Some(id) = content_id.as_ref().filter(|id| **id != manifest.id) {
            return Err(format!(
                "its {} is mod {id}, its {MANIFEST} {}: one file is one mod",
                crate::manifest::MANIFEST,
                manifest.id
            ));
        }
        let prefix = format!("mixins/{}/", manifest.id);
        for name in files.keys().filter(|n| n.as_str() != MANIFEST) {
            let Some(rest) = name.strip_prefix(&prefix) else {
                return Err(format!("unexpected native source: {name}"));
            };
            if !allowed(rest) {
                return Err(format!("unexpected native source: {name}"));
            }
        }
        let source = files
            .get(&format!("{prefix}horizon-mixin.toml"))
            .ok_or("missing horizon-mixin.toml")?;
        let source: toml::Value =
            toml::from_str(std::str::from_utf8(source).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if source
            .get("mod")
            .and_then(|v| v.get("id"))
            .and_then(|v| v.as_str())
            != Some(&manifest.id)
            || source
                .get("mod")
                .and_then(|v| v.get("version"))
                .and_then(|v| v.as_str())
                != Some(&manifest.version)
            || source
                .get("compatibility")
                .and_then(|v| v.get("horizon_revision"))
                .and_then(|v| v.as_str())
                != Some(&manifest.horizon)
        {
            return Err("native manifest and mixin identity/revision differ".into());
        }
        let mut content = BTreeMap::new();
        if path
            .extension()
            .is_some_and(|extension| extension == "hmod")
            && content_id.is_some()
        {
            let package = crate::manifest::Package::read(path)?;
            let checked = crate::Content::read(path, &package.manifest)?;
            let mut reader = checked.reader()?;
            for name in &checked.files {
                content.insert(name.clone(), reader.read(name)?);
            }
            let mut bytes = Vec::new();
            zip.by_name(crate::manifest::MANIFEST)
                .map_err(|e| e.to_string())?
                .take((1 << 20) + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() > 1 << 20 {
                return Err("native content manifest exceeds 1 MiB".into());
            }
            content.insert(crate::manifest::MANIFEST.into(), bytes);
        }
        Ok(Self {
            manifest,
            files,
            content,
        })
    }
}

/// Read the pinned WhenChat `.hmod` and turn it into the legacy bundle shape
/// consumed by Pavo's static `native-game` compiler. No DLL or runtime loader
/// is produced. The source is the repository snapshot named below; the .hmod
/// itself is accepted only when its published registry SHA-256 matches.
fn read_whenchat(path: &Path) -> Result<Bundle, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if zip.len() > 16 {
        return Err("WhenChat 0.2.0 has unexpected package entries".into());
    }
    let mut files = BTreeMap::new();
    let mut names = std::collections::BTreeSet::new();
    let mut total = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 != 0 && mode & 0o170000 != 0o100000)
            || !WHENCHAT_ALLOWED_FILES.contains(&name.as_str())
            || !names.insert(name.clone())
        {
            return Err(format!("WhenChat 0.2.0 has unsupported entry: {name}"));
        }
        if entry.size() > (1 << 20) {
            return Err(format!("WhenChat 0.2.0 entry is too large: {name}"));
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take((1 << 20) + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        total += bytes.len();
        if bytes.len() > (1 << 20) || total > (4 << 20) {
            return Err("WhenChat 0.2.0 expands beyond its source budget".into());
        }
        files.insert(name, bytes);
    }
    for name in WHENCHAT_REQUIRED_FILES {
        if !files.contains_key(name) {
            return Err(format!("WhenChat 0.2.0 is missing {name}"));
        }
    }
    if !files.contains_key("Cargo.lock") {
        return Err("WhenChat 0.2.0 is missing its pinned Cargo.lock".into());
    }
    validate_whenchat_uses(
        files
            .get("uses.json")
            .ok_or("WhenChat 0.2.0 is missing uses.json")?,
    )?;
    adapt_whenchat_files(&files)
}

const WHENCHAT_USE_IDS: &[&str] = &[
    "capability:registries",
    "handle:text::Text::append",
    "handle:text::Text::literal",
    "hook:client_chat_received",
    "hook:client_chat_received.message",
    "hook:client_chat_received.overlay",
    "macro:horizon_mod",
    "method:Hooks::client_chat_received",
    "method:prelude::ClientInputClientHost::millis",
    "trait:ClientHost",
    "trait:Hooks",
    "trait:prelude::ClientInputClientHost",
    "type:ChatFilter",
    "type:ClientChatReceivedEvent",
    "type:ClientChatReceivedEvent.message",
    "type:ClientChatReceivedEvent.overlay",
    "type:Compound",
    "type:PlayerChatInfo",
    "type:Tag",
    "type:Tag.String",
    "type:runtime::Flow",
    "type:runtime::Flow.Continue",
    "type:text::Text",
    "type:text::TextClick",
    "type:text::TextContent",
    "type:text::TextHover",
    "type:text::TextHover.Text",
    "type:text::TextNbtSource",
    "type:text::TextObject",
    "type:text::TextProfile",
    "type:text::TextProfileProperty",
    "type:text::TextProfileProperty.value",
    "type:text::TextStyle",
];

fn validate_whenchat_uses(bytes: &[u8]) -> Result<(), String> {
    if format!("{:x}", Sha256::digest(bytes)) != WHENCHAT_USES_SHA256 {
        return Err("WhenChat 0.2.0 uses.json differs from the published API-use table".into());
    }
    let uses: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("WhenChat uses.json: {e}"))?;
    // This is the SDK's transitive closure, not a list of direct calls: Text's
    // signature brings its component types and ClientHost brings its input
    // subtrait. The source snapshot below limits direct code use to
    // client_chat_received, event.overlay/message and Text::literal/append.
    validate_whenchat_uses_table(&uses)
}

fn validate_whenchat_uses_table(uses: &serde_json::Value) -> Result<(), String> {
    let entries = uses["entries"]
        .as_array()
        .ok_or("WhenChat uses.json has no entries array")?;
    let ids: Vec<&str> = entries
        .iter()
        .map(|entry| {
            entry["id"]
                .as_str()
                .ok_or("WhenChat uses.json has an entry without an id")
        })
        .collect::<Result<_, _>>()?;
    if uses["schema"].as_u64() != Some(1)
        || uses["made_for"].as_str() != Some(WHENCHAT_HORIZON)
        || ids.as_slice() != WHENCHAT_USE_IDS
    {
        return Err("WhenChat uses.json is outside the reviewed API-use allowlist".into());
    }
    Ok(())
}

/// Adapt only the exact, reviewed source snapshot. Its published `registries`
/// capability is an over-declaration for this code: the capability is not
/// implemented or propagated into Pavo's legacy bundle. The source has no
/// assets/data, registry imports, native mixins, engine modules or registry
/// operations; the existing full native-code trust warning remains in force.
fn adapt_whenchat_files(files: &BTreeMap<String, Vec<u8>>) -> Result<Bundle, String> {
    for name in WHENCHAT_REQUIRED_FILES {
        let package_source = files
            .get(name)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(|text| text.replace("\r\n", "\n"));
        let reviewed_source = std::str::from_utf8(whenchat_fixture(name))
            .expect("reviewed WhenChat fixture is UTF-8")
            .replace("\r\n", "\n");
        if package_source.as_deref() != Some(reviewed_source.as_str()) {
            return Err(format!(
                "WhenChat 0.2.0 {name} differs from source snapshot {WHENCHAT_SOURCE_REVISION}"
            ));
        }
    }
    if files
        .keys()
        .any(|name| !WHENCHAT_ALLOWED_FILES.contains(&name.as_str()))
    {
        return Err("WhenChat 0.2.0 contains files outside the API-only allowlist".into());
    }

    let manifest_text = std::str::from_utf8(&files["horizon-mod.toml"])
        .map_err(|e| format!("horizon-mod.toml: {e}"))?;
    let manifest = crate::Manifest::parse(manifest_text)?;
    let native = manifest
        .native
        .as_ref()
        .ok_or("WhenChat 0.2.0 is missing [native]")?;
    if manifest.id != WHENCHAT_ID
        || manifest.name != "WhenChat"
        || manifest.version != WHENCHAT_VERSION
        || manifest.api != "0.2"
        || manifest.side != Side::Client
        || manifest.license != "MIT"
        || manifest.capabilities.len() != 1
        || manifest.capabilities.first() != Some(&Capability::Registries)
        || !manifest.namespaces.is_empty()
        || !manifest.experimental.is_empty()
        || !manifest.dependencies.is_empty()
        || !manifest.incompatible.is_empty()
        || !manifest.discouraged.is_empty()
        || !manifest.load_before.is_empty()
        || !manifest.jar.is_empty()
        || !manifest.internals.is_empty()
        || !manifest.properties.is_empty()
        || manifest.wasm.is_some()
        || manifest.wasm_memory_mib.is_some()
        || native.game != "26.3"
        || native.horizon != WHENCHAT_HORIZON
        || native.mixins != WHENCHAT_MIXINS
        || !native.mixin.is_empty()
        || !native.module.is_empty()
        || !native.bridge.is_empty()
        || !native.state.is_empty()
        || !native.r#loop.is_empty()
        || native.world_control
        || native.level_reset
        || native.level_unload
        || native.http
        || native.websocket
        || native.microphone
    {
        return Err("WhenChat 0.2.0 manifest is outside the reviewed API-only contract".into());
    }

    let cargo_text =
        std::str::from_utf8(&files["Cargo.toml"]).map_err(|e| format!("Cargo.toml: {e}"))?;
    let cargo: toml::Value = toml::from_str(cargo_text).map_err(|e| e.to_string())?;
    if cargo["package"]["name"].as_str() != Some("mod-whenchat")
        || cargo["package"]["edition"].as_str() != Some("2024")
        || cargo["dependencies"].as_table().is_none_or(|deps| {
            deps.len() != 1
                || deps["horizon-mod-api"]["path"].as_str()
                    != Some(".horizon/sdk/api/crates/horizon-mod-api")
        })
        || cargo.get("build").is_some()
        || cargo.get("build-dependencies").is_some()
        || cargo.get("dev-dependencies").is_some()
    {
        return Err(
            "WhenChat 0.2.0 Cargo manifest is outside the reviewed API-only contract".into(),
        );
    }

    let source = std::str::from_utf8(&files["src/lib.rs"])
        .map_err(|e| format!("src/lib.rs: {e}"))?
        .replace("\r\n", "\n");
    let source = adapt_whenchat_source(&source)?;
    let local_time = std::str::from_utf8(&files["src/local_time.rs"])
        .map_err(|e| format!("src/local_time.rs: {e}"))?
        .replace("\r\n", "\n");
    let local_time = adapt_whenchat_local_time(&local_time)?;

    // The official [native] pins remain provenance. `hooks = 403` lets the
    // existing launcher choose its already-pinned Pavo Horizon revision only
    // when that revision exposes this hook level or later.
    let legacy = Manifest {
        schema: 1,
        id: WHENCHAT_ID.into(),
        version: WHENCHAT_VERSION.into(),
        game: "26.3".into(),
        horizon: WHENCHAT_HORIZON.into(),
        mixins: WHENCHAT_MIXINS.into(),
        hooks: Some(WHENCHAT_HOOKS_API),
    };
    legacy.check()?;

    let prefix = format!("mixins/{WHENCHAT_ID}/");
    let mixin_manifest = format!(
        "[mod]\nid = \"{WHENCHAT_ID}\"\nversion = \"{WHENCHAT_VERSION}\"\n\n\
         [compatibility]\nhorizon_revision = \"{WHENCHAT_HORIZON}\"\n\n\
         [api]\npath = \"api\"\n"
    );
    let api_manifest = "[package]\nname = \"mod-whenchat\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
                      [dependencies]\nhorizon-client = { path = \"../horizon-client\" }\n";
    let mut output = BTreeMap::new();
    output.insert(
        MANIFEST.into(),
        serde_json::to_vec(&legacy).map_err(|e| e.to_string())?,
    );
    output.insert(
        format!("{prefix}horizon-mixin.toml"),
        mixin_manifest.into_bytes(),
    );
    output.insert(
        format!("{prefix}api/Cargo.toml"),
        api_manifest.as_bytes().to_vec(),
    );
    output.insert(format!("{prefix}api/src/lib.rs"), source.into_bytes());
    output.insert(
        format!("{prefix}api/src/local_time.rs"),
        local_time.into_bytes(),
    );
    output.insert(format!("{prefix}LICENSE"), files["LICENSE"].clone());
    output.insert(format!("{prefix}NOTICE.md"), files["NOTICE.md"].clone());
    Ok(Bundle {
        manifest: legacy,
        files: output,
        content: BTreeMap::new(),
    })
}

/// The SDK proc macro adds a subscription list, factory and wasm export. Pavo's
/// static dispatcher needs only the factory. Validate the single Hooks impl,
/// remove that attribute, and provide the factory plus a narrow type facade
/// over Pavo's public trait API. `ClientHost` is only the unused `_host`
/// parameter in this pinned source; aliasing Pavo's `Host` preserves the hook
/// signature without claiming its extra methods.
fn adapt_whenchat_source(source: &str) -> Result<String, String> {
    let parsed = syn::parse_file(source).map_err(|e| format!("WhenChat src/lib.rs: {e}"))?;
    let mut found_impl = false;
    for item in &parsed.items {
        match item {
            syn::Item::Use(_) => {}
            syn::Item::Mod(module) if module.ident == "local_time" && module.content.is_none() => {}
            syn::Item::Struct(item) if item.ident == "Mod" => {}
            syn::Item::Impl(item) => {
                let is_hooks = item.trait_.as_ref().is_some_and(|(_, path, _)| {
                    path.segments.len() == 1 && path.segments[0].ident == "Hooks"
                });
                let is_mod = matches!(&*item.self_ty, syn::Type::Path(ty)
                    if ty.qself.is_none() && ty.path.segments.len() == 1
                        && ty.path.segments[0].ident == "Mod");
                if !is_hooks || !is_mod || found_impl || item.items.len() != 1 {
                    return Err("WhenChat source must contain only impl Hooks for Mod".into());
                }
                let only_chat_hook = matches!(item.items.first(), Some(syn::ImplItem::Fn(method))
                    if method.sig.ident == "client_chat_received");
                let macro_count = item
                    .attrs
                    .iter()
                    .filter(|attr| {
                        attr.path().segments.len() == 2
                            && attr.path().segments[0].ident == "mod_api"
                            && attr.path().segments[1].ident == "horizon_mod"
                    })
                    .count();
                if !only_chat_hook || item.attrs.len() != 1 || macro_count != 1 {
                    return Err("WhenChat source uses an unsupported Hooks API surface".into());
                }
                found_impl = true;
            }
            _ => return Err("WhenChat source contains an unsupported top-level item".into()),
        }
    }
    if !found_impl || source.matches("#[mod_api::horizon_mod]").count() != 1 {
        return Err("WhenChat source is missing its single SDK Hooks macro".into());
    }
    let source = source.replacen("#[mod_api::horizon_mod]\n", "", 1);
    let adapted = format!(
        "{source}\n\
         pub mod mod_api {{\n\
             pub use horizon_client::mod_api::Host as ClientHost;\n\
             pub use horizon_client::mod_api::{{ClientChatReceivedEvent, Flow, Hooks, Text}};\n\
         }}\n\
         pub fn hooks() -> Box<dyn mod_api::Hooks> {{\n\
             Box::new(Mod::default())\n\
         }}\n"
    );
    syn::parse_file(&adapted).map_err(|e| format!("adapted WhenChat source: {e}"))?;
    Ok(adapted)
}

/// The upstream source comment assumes MinGW supplies kernel32 implicitly.
/// Pavo builds with MSVC too, so make this one FFI link explicit in the
/// generated source while retaining the pinned upstream fixture unchanged.
fn adapt_whenchat_local_time(source: &str) -> Result<String, String> {
    const OLD_COMMENT: &str = "//! Windows reads the OS local time through `GetLocalTime` (kernel32, linked by\n//! the MinGW toolchain); other targets fall back to UTC from `SystemTime`.";
    const NEW_COMMENT: &str = "//! Windows reads the OS local time through `GetLocalTime` from kernel32.\n//! The adapter links it explicitly for MSVC and GNU; other targets fall back\n//! to UTC from `SystemTime`.";
    const EXTERN_BLOCK: &str = "    unsafe extern \"system\" {";
    if source.matches(OLD_COMMENT).count() != 1 || source.matches(EXTERN_BLOCK).count() != 1 {
        return Err(
            "WhenChat local-time source differs from the reviewed Windows FFI block".into(),
        );
    }
    let source = source.replacen(OLD_COMMENT, NEW_COMMENT, 1);
    let adapted = source.replacen(
        EXTERN_BLOCK,
        "    #[link(name = \"kernel32\")]\n    unsafe extern \"system\" {",
        1,
    );
    if adapted.matches("#[link(name = \"kernel32\")]").count() != 1 {
        return Err("WhenChat local-time adapter did not add one kernel32 link".into());
    }
    syn::parse_file(&adapted).map_err(|e| format!("adapted WhenChat local_time.rs: {e}"))?;
    Ok(adapted)
}

/// Validates a current official SDK `.hmod` native package without compiling
/// or executing its Rust source. The old `horizon-native.json` bundles remain
/// handled by [`Bundle::read`] so local and previously installed packages keep
/// their existing format.
pub fn registry_facts(path: &Path) -> Result<Facts, String> {
    let package = crate::Package::read(path)?;
    let manifest = package.manifest;
    let native = manifest
        .native
        .as_ref()
        .ok_or("native .hmod is missing its [native] declaration")?;
    if package.wasm.is_some() {
        return Err("a native package cannot carry mod.wasm".into());
    }

    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut names = std::collections::BTreeSet::new();
    let mut source_files = 0usize;
    let mut total = 0u64;
    let mut cargo = false;
    let mut entry_point = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        if entry.is_dir() {
            continue;
        }
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 != 0 && mode & 0o170000 != 0o100000)
            || name.contains('\\')
            || name
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
            || name.starts_with('/')
            || name.contains(':')
        {
            return Err(format!("invalid native package path: {name}"));
        }
        if !names.insert(name.clone()) {
            return Err(format!("duplicate native package path: {name}"));
        }
        let allowed = content(&name)
            || name == "Cargo.toml"
            || name.ends_with("/Cargo.toml")
            || name == "Cargo.lock"
            || name.ends_with("/Cargo.lock")
            || name == "uses.json"
            || name == "icon.png"
            || name.ends_with(".rs")
            || name.ends_with(".toml")
            || (name.starts_with("src/") && name.ends_with(".json"))
            || text(&name);
        if !allowed {
            return Err(format!("unexpected native package file: {name}"));
        }
        // Content has its own larger, per-file and per-mod limits in
        // Content::read; the 64 MiB source budget applies only to Cargo/Rust
        // and the small root metadata files.
        if content(&name) {
            continue;
        }
        source_files += 1;
        if source_files > 65_536 {
            return Err("native package has too many source files".into());
        }
        let mut bytes = Vec::new();
        (&mut entry)
            .take(super::MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > super::MAX_FILE {
            return Err("native package file exceeds 64 MiB".into());
        }
        if name == "uses.json" && bytes.len() as u64 > (4 << 20) {
            return Err("native package uses.json exceeds 4 MiB".into());
        }
        total += bytes.len() as u64;
        if total > super::MAX_FILE {
            return Err("native package expands beyond 64 MiB".into());
        }
        cargo |= name == "Cargo.toml";
        entry_point |= name == "src/lib.rs";
    }
    if !cargo || !entry_point {
        return Err("native .hmod needs Cargo.toml and src/lib.rs".into());
    }

    crate::Content::read(path, &manifest)?;
    Ok(Facts {
        id: Some(manifest.id),
        version: Some(manifest.version),
        api: format!("native-1/{}/{}", native.horizon, native.mixins),
        game: Some(native.game.clone()),
        ..Facts::default()
    })
}

/// Whether `path` is a current official SDK native `.hmod` rather than one
/// of the legacy `horizon-native.json` bundles.
pub fn registry_holds(path: &Path) -> bool {
    !holds(path)
        && path
            .extension()
            .is_some_and(|extension| extension == "hmod")
        && crate::Package::read(path)
            .ok()
            .is_some_and(|package| package.manifest.native.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn manifest() -> Manifest {
        Manifest {
            schema: 1,
            id: "veinminer".into(),
            version: "0.3.0".into(),
            game: "26.3".into(),
            horizon: "a".repeat(40),
            mixins: "b".repeat(40),
            hooks: None,
        }
    }
    fn read(name: &str, extras: &[(&str, &[u8])], mixin: &str) -> Result<Bundle, String> {
        read_format(name, "hnmod", extras, mixin)
    }
    fn read_format(
        name: &str,
        extension: &str,
        extras: &[(&str, &[u8])],
        mixin: &str,
    ) -> Result<Bundle, String> {
        let path = std::env::temp_dir().join(format!(
            "native-bundle-{name}-{}.{}",
            std::process::id(),
            extension
        ));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(MANIFEST, options).unwrap();
        zip.write_all(&serde_json::to_vec(&manifest()).unwrap())
            .unwrap();
        zip.start_file("mixins/veinminer/horizon-mixin.toml", options)
            .unwrap();
        zip.write_all(mixin.as_bytes()).unwrap();
        for (name, bytes) in extras {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        let result = Bundle::read(&path);
        std::fs::remove_file(path).unwrap();
        result
    }
    fn read_registry(
        name: &str,
        extras: &[(&str, &[u8])],
        manifest: &str,
    ) -> Result<Facts, String> {
        let path = std::env::temp_dir().join(format!(
            "native-registry-{name}-{}.hmod",
            std::process::id()
        ));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(crate::manifest::MANIFEST, options).unwrap();
        zip.write_all(manifest.as_bytes()).unwrap();
        zip.start_file("Cargo.toml", options).unwrap();
        zip.write_all(
            b"[package]\nname = \"accel_torch\"\nversion = \"0.2.1\"\nedition = \"2021\"\n",
        )
        .unwrap();
        zip.start_file("src/lib.rs", options).unwrap();
        zip.write_all(b"pub struct Hooks;\n").unwrap();
        zip.start_file("uses.json", options).unwrap();
        zip.write_all(b"{}\n").unwrap();
        for (name, bytes) in extras {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        assert!(registry_holds(&path));
        let result = crate::index::inspect(&crate::index::Kind::NativeMod, &path);
        std::fs::remove_file(path).unwrap();
        result
    }
    fn registry_manifest() -> &'static str {
        r#"id = "accel_torch"
name = "加速火把 (Accel Torch)"
version = "0.2.1"
description = "Three accelerating torches after Torcherino."
authors = ["Wen"]
api = "0.2"
side = "both"
capabilities = ["registries"]

[native]
game = "26.3"
horizon = "0a875da91dbb0fdcb7ba8c42c11341aa229af51a"
mixins = "e59da9094f0c2fdda6c627fe9eff22dec6a906f0"
"#
    }
    fn mixin() -> String {
        format!(
            "[mod]\nid = \"veinminer\"\nversion = \"0.3.0\"\n[compatibility]\nhorizon_revision = \"{}\"\n",
            "a".repeat(40)
        )
    }
    #[test]
    fn source_bundle_carries_exact_compatibility_into_index_facts() {
        let bundle = read(
            "valid",
            &[("mixins/veinminer/hook.rs", b"fn hook() {}")],
            &mixin(),
        )
        .unwrap();
        assert_eq!(bundle.manifest, manifest());
        let facts = bundle.manifest.facts();
        assert_eq!(
            facts.api,
            format!("native-1/{}/{}", "a".repeat(40), "b".repeat(40))
        );
        assert_eq!(facts.id.as_deref(), Some("veinminer"));
        assert_eq!(facts.hooks, None);
        assert!(facts.capabilities.is_empty());
    }
    #[test]
    fn current_official_native_hmod_is_checked_without_running_its_source() {
        let facts = read_registry(
            "official",
            &[
                ("Cargo.lock", b"version = 4\n"),
                ("README.md", b"Official native package fixture"),
                ("LICENSE", b"MIT"),
                ("icon.png", b"PNG fixture"),
                (
                    "assets/accel_torch/lang/en_us.json",
                    b"{\"item.accel_torch.test\":\"Test\"}",
                ),
                (
                    "data/accel_torch/horizon/item/accel_clock.json",
                    b"{\"template\":\"minecraft:clock\"}",
                ),
            ],
            registry_manifest(),
        )
        .unwrap();
        assert_eq!(facts.id.as_deref(), Some("accel_torch"));
        assert_eq!(facts.version.as_deref(), Some("0.2.1"));
        assert_eq!(facts.game.as_deref(), Some("26.3"));
        assert_eq!(facts.side, None);
        assert!(facts.capabilities.is_empty());
        assert_eq!(
            facts.api,
            "native-1/0a875da91dbb0fdcb7ba8c42c11341aa229af51a/e59da9094f0c2fdda6c627fe9eff22dec6a906f0"
        );
    }
    #[test]
    fn current_official_native_hmod_rejects_unexpected_payloads() {
        let error = read_registry(
            "unexpected",
            &[("payload.dll", b"not source")],
            registry_manifest(),
        )
        .err()
        .expect("unexpected binary payload is refused");
        assert!(error.contains("unexpected native package file"), "{error}");
    }
    fn whenchat_source_snapshot() -> BTreeMap<String, Vec<u8>> {
        WHENCHAT_REQUIRED_FILES
            .into_iter()
            .map(|name| (name.to_owned(), super::whenchat_fixture(name).to_vec()))
            .collect()
    }
    #[test]
    fn official_whenchat_source_snapshot_adapts_to_static_hooks() {
        // This fixture is copied from Jorungandr/horizon-rust-mods commit
        // 0e815040...; it is not represented as the binary .hmod archive.
        let bundle = super::adapt_whenchat_files(&whenchat_source_snapshot()).unwrap();
        assert_eq!(bundle.manifest.id, WHENCHAT_ID);
        assert_eq!(bundle.manifest.version, WHENCHAT_VERSION);
        assert_eq!(bundle.manifest.horizon, WHENCHAT_HORIZON);
        assert_eq!(bundle.manifest.mixins, WHENCHAT_MIXINS);
        assert_eq!(bundle.manifest.hooks, Some(WHENCHAT_HOOKS_API));
        assert!(bundle.content.is_empty());
        let legacy_manifest: serde_json::Value =
            serde_json::from_slice(&bundle.files[MANIFEST]).unwrap();
        assert!(legacy_manifest.get("capabilities").is_none());

        let prefix = format!("mixins/{WHENCHAT_ID}/");
        let mixin =
            std::str::from_utf8(&bundle.files[&format!("{prefix}horizon-mixin.toml")]).unwrap();
        assert!(mixin.contains("[api]\npath = \"api\""));
        let cargo = std::str::from_utf8(&bundle.files[&format!("{prefix}api/Cargo.toml")]).unwrap();
        assert!(cargo.contains("horizon-client = { path = \"../horizon-client\" }"));
        assert!(!cargo.contains("horizon-mod-api"));

        let source =
            std::str::from_utf8(&bundle.files[&format!("{prefix}api/src/lib.rs")]).unwrap();
        let source_fixture =
            include_str!("../../../horizon-client/tests/whenchat_static_adapter/mod.rs");
        let source_tokens = syn::parse_file(source)
            .unwrap()
            .into_token_stream()
            .to_string();
        let fixture_tokens = syn::parse_file(source_fixture)
            .unwrap()
            .into_token_stream()
            .to_string();
        assert_eq!(
            source_tokens, fixture_tokens,
            "the compiled Pavo fixture must match the generated adapter source"
        );
        assert!(!source.contains("#[mod_api::horizon_mod]"));
        assert!(!source.contains("__horizon_mod_hooks"));
        assert!(!source.contains("fn subscribed"));
        assert!(source.contains("pub use horizon_client::mod_api::Host as ClientHost;"));
        assert!(source.contains("pub fn hooks() -> Box<dyn mod_api::Hooks>"));
        assert!(source.contains("Box::new(Mod::default())"));
        assert!(source.contains("if event.overlay"));
        assert!(source.contains("let original = std::mem::take(&mut *event.message);"));
        assert!(source.contains("Text::literal(format!(\"{} \", hms())).append(original)"));
        let local_time =
            std::str::from_utf8(&bundle.files[&format!("{prefix}api/src/local_time.rs")]).unwrap();
        let local_time_fixture =
            include_str!("../../../horizon-client/tests/whenchat_static_adapter/local_time.rs");
        let local_time_tokens = syn::parse_file(local_time)
            .unwrap()
            .into_token_stream()
            .to_string();
        let local_time_fixture_tokens = syn::parse_file(local_time_fixture)
            .unwrap()
            .into_token_stream()
            .to_string();
        assert_eq!(
            local_time_tokens, local_time_fixture_tokens,
            "the compiled Pavo fixture must match the generated local-time adapter"
        );
        assert!(local_time.contains("#[link(name = \"kernel32\")]"));
        assert!(local_time.contains("GetLocalTime"));
        assert!(local_time.contains("explicitly for MSVC and GNU"));
    }
    #[test]
    fn whenchat_registry_capability_does_not_enable_content_or_extra_apis() {
        let mut files = whenchat_source_snapshot();
        files.insert(
            "data/whenchat/horizon/item/example.json".into(),
            b"{}".to_vec(),
        );
        let error = super::adapt_whenchat_files(&files).err().unwrap();
        assert!(error.contains("outside the API-only allowlist"), "{error}");

        let source = std::str::from_utf8(super::whenchat_fixture("src/lib.rs")).unwrap();
        let extra_hook = source.replace("fn client_chat_received", "fn client_chat_sent");
        assert!(super::adapt_whenchat_source(&extra_hook).is_err());
    }
    #[test]
    fn whenchat_uses_table_is_exactly_the_reviewed_hook_and_type_closure() {
        let uses = serde_json::json!({
            "schema": 1,
            "made_for": WHENCHAT_HORIZON,
            "entries": WHENCHAT_USE_IDS
                .iter()
                .map(|id| serde_json::json!({ "id": id, "hash": "pinned" }))
                .collect::<Vec<_>>(),
        });
        super::validate_whenchat_uses_table(&uses).unwrap();

        let mut widened = uses;
        widened["entries"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({ "id": "hook:player_logged_in", "hash": "other" }));
        assert!(super::validate_whenchat_uses_table(&widened).is_err());
    }
    #[test]
    fn official_whenchat_hmod_is_read_as_a_static_bundle_only() {
        let path = std::env::temp_dir().join(format!(
            "pavo-whenchat-{}-{:?}.hmod",
            std::process::id(),
            std::thread::current().id()
        ));
        // The fixture is the exact official 7,296-byte registry asset, pinned
        // by WHENCHAT_ARCHIVE_SHA256; it is not a locally rebuilt package.
        std::fs::write(&path, include_bytes!("../../testdata/whenchat-0.2.0.hmod")).unwrap();
        assert!(super::holds(&path));
        assert!(!super::registry_holds(&path));
        let result = super::Bundle::read(&path);
        let _ = std::fs::remove_file(&path);
        let bundle = result.unwrap();
        assert_eq!(bundle.manifest.id, WHENCHAT_ID);
        assert_eq!(bundle.manifest.hooks, Some(WHENCHAT_HOOKS_API));
        assert!(bundle.content.is_empty());
        assert!(bundle.files.contains_key("horizon-native.json"));
        assert!(bundle.files.contains_key("mixins/whenchat/api/src/lib.rs"));
        assert!(
            bundle
                .files
                .contains_key("mixins/whenchat/api/src/local_time.rs")
        );
    }
    #[test]
    fn combined_content_is_validated_and_kept_separate_from_native_sources() {
        let manifest = b"id=\"veinminer\"\nname=\"Sound proof\"\nversion=\"0.3.0\"\napi=\"0.2\"\ncapabilities=[\"registries\"]\n";
        let extras: &[(&str, &[u8])] = &[
            ("horizon-mod.toml", manifest),
            (
                "assets/veinminer/sounds.json",
                b"{\"proof\":{\"sounds\":[\"veinminer:proof\"]}}",
            ),
            (
                "assets/veinminer/sounds/proof.ogg",
                b"synthetic audio marker",
            ),
        ];
        let combined = read_format("sounds", "hmod", extras, &mixin()).unwrap();
        assert_eq!(combined.content.len(), 3);
        assert_eq!(combined.source_files().len(), combined.files.len() + 3);
        assert!(
            !combined
                .files
                .keys()
                .any(|path| path.starts_with("assets/"))
        );
        assert!(combined.content.contains_key(crate::manifest::MANIFEST));
        let legacy = read_format("legacy-sounds", "hnmod", extras, &mixin()).unwrap();
        assert!(legacy.content.is_empty(), "legacy bundles stay code-only");
        for bad in ["assets/Other/sounds.json", "assets/../sounds.json"] {
            assert!(
                read_format(
                    "bad-sound",
                    "hmod",
                    &[("horizon-mod.toml", manifest), (bad, b"{}")],
                    &mixin()
                )
                .is_err()
            );
        }
    }
    #[test]
    fn a_zip_with_a_native_manifest_but_the_wrong_extension_is_not_a_native_file() {
        let path = std::env::temp_dir().join(format!(
            "native-bundle-wrong-extension-{}.zip",
            std::process::id()
        ));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file(MANIFEST, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&serde_json::to_vec(&manifest()).unwrap())
            .unwrap();
        zip.finish().unwrap();
        assert!(!holds(&path));
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn accepts_binary_data_in_the_bundle_data_directory() {
        let bytes = [0, 255, 42];
        let bundle = read(
            "data",
            &[
                ("mixins/veinminer/data/nested/table.bin", &bytes),
                ("mixins/veinminer/engine/data/model.bin", &bytes),
                ("mixins/veinminer/engine/README.md", b"# engine"),
                ("mixins/veinminer/engine/LICENSE-MIT", b"MIT"),
                ("mixins/veinminer/.gitignore", b"target/"),
            ],
            &mixin(),
        )
        .unwrap();
        assert_eq!(
            bundle.files["mixins/veinminer/data/nested/table.bin"],
            bytes
        );
    }
    #[test]
    fn rejects_path_traversal_and_non_source_payloads() {
        for (i, name) in [
            "../escape.rs",
            "/absolute.rs",
            "mixins/other/hook.rs",
            "mixins/veinminer/code.dll",
            "mixins/veinminer/data/../code.dll",
            "mixins/veinminer/database/file.bin",
            "mixins/veinminer/engine/data.bin",
            "mixins/veinminer/engine/src/data/blob.bin",
            "mixins/veinminer/engine/src/README.md",
            "mixins/veinminer/engine/README.dll/x.bin",
            "mixins/veinminer/engine/Cargo.lock",
            "mixins/other/data/file.bin",
            "mixins\\veinminer\\hook.rs",
        ]
        .iter()
        .enumerate()
        {
            assert!(read(&format!("bad-path-{i}"), &[(name, b"bad")], &mixin()).is_err());
        }
    }
    #[test]
    fn one_hmod_carries_content_beside_its_native_code() {
        let toml = r#"id = "veinminer"
name = "Veinminer"
version = "0.3.0"
api = "0.2"
capabilities = ["registries"]
"#;
        let bundle = read(
            "unified",
            &[
                ("horizon-mod.toml", toml.as_bytes()),
                ("assets/veinminer/lang/en_us.json", b"{}"),
                ("data/veinminer/tags/item/ores.json", b"{}"),
                ("mixins/veinminer/hook.rs", b"fn hook() {}"),
            ],
            &mixin(),
        )
        .unwrap();
        let names: Vec<&str> = bundle.files.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                MANIFEST,
                "mixins/veinminer/hook.rs",
                "mixins/veinminer/horizon-mixin.toml"
            ]
        );
        let other = toml.replace(r#""veinminer""#, r#""other""#);
        let e = read(
            "two-ids",
            &[("horizon-mod.toml", other.as_bytes())],
            &mixin(),
        )
        .err()
        .unwrap();
        assert!(e.contains("one file is one mod"), "{e}");
        let e = read("wasm", &[("mod.wasm", b"\0asm")], &mixin())
            .err()
            .unwrap();
        assert_eq!(e, WASM_GONE);
    }
    #[test]
    fn rejects_missing_or_mismatched_mixin_identity_without_panicking() {
        assert!(read("missing-mod", &[], "[unrelated]\nvalue = 1").is_err());
        assert!(
            read(
                "wrong-revision",
                &[],
                &mixin().replace(&"a".repeat(40), &"c".repeat(40))
            )
            .is_err()
        );
        assert!(read("wrong-version", &[], &mixin().replace("0.3.0", "0.2.0")).is_err());
        assert!(
            Manifest {
                horizon: "nightly".into(),
                ..manifest()
            }
            .check()
            .is_err()
        );
    }
    #[test]
    fn hooks_is_optional_and_kept() {
        let hooked = Manifest {
            hooks: Some(1),
            ..manifest()
        };
        assert!(hooked.check().is_ok());
        let text = serde_json::to_string(&hooked).unwrap();
        assert!(text.contains("\"hooks\":1"), "{text}");
        assert_eq!(serde_json::from_str::<Manifest>(&text).unwrap(), hooked);
        let plain = serde_json::to_string(&manifest()).unwrap();
        assert!(!plain.contains("hooks"), "{plain}");
        let zero = Manifest {
            hooks: Some(0),
            ..manifest()
        };
        assert!(zero.check().is_err());
    }
}
