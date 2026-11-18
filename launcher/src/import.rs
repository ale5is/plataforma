//! A file dropped on the window (or given to `instance import`): what it is, and an instance
//! made from a shared one.
//!
//! - A `.mrpack` that needs no mod loader (only `minecraft` in its dependencies), such as
//!   [`crate::export`] writes, or a `.zip` laid out as a game folder: a new instance. Its
//!   `overrides/` (and `client-overrides/`) go into the instance's folder; each of its `files`
//!   is downloaded from Modrinth and checked against its SHA-512 (`browser::download`).
//! - A `.mrpack` for a mod loader, or a CurseForge modpack zip (`manifest.json`): a Java
//!   modpack, for the Modpacks import (`modpacks::import`).
//! - A zip with `pack.mcmeta`: a data pack (`data/`) or a resource pack; with `shaders/`, or a
//!   `.hshader`: a shader pack.
//!
//! Only what an instance holds is taken from a shared zip ([`crate::export::FILES`],
//! [`crate::export::FOLDERS`], `saves/`), and every path is checked to stay inside its folder.
use crate::browser::{download, installed, FileRef, Kind as BrowserKind, SourceId};
use crate::export::{FILES, FOLDERS};
use crate::instances::{self, Instance};
use crate::packs;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

const INDEX: &str = "modrinth.index.json";
/// The `.mrpack` folders copied into the game folder; `server-overrides/` is a server's.
const OVERRIDES: [&str; 2] = ["overrides/", "client-overrides/"];

/// What a dropped file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// A shared instance: a new instance is made from it.
    Instance,
    /// A Java modpack, for the Modpacks import.
    Modpack,
    /// A resource or shader pack, for the selected instance.
    Pack(packs::Kind),
    /// A data pack: it goes into a world.
    DataPack,
    /// A game build: a `horizon-client` program, or a release archive or an
    /// Actions artifact around one. `build_import` installs it as its own
    /// version beside the releases, so a build can be played without waiting
    /// for a Nightly.
    Build,
    /// A locally downloaded Java `.jar`, Horizon content `.hmod` or native `.hnmod`.
    ModFile,
}

/// Whether `file` holds a game build (`build_import::holds_game`). Asked only
/// where the cheap checks have not matched: it reads the whole program.
fn is_build(file: &Path) -> bool {
    crate::build_import::holds_game(file)
}

fn open(file: &Path) -> Result<zip::ZipArchive<fs::File>, String> {
    fs::File::open(file)
        .ok()
        .and_then(|f| zip::ZipArchive::new(f).ok())
        .ok_or_else(|| format!("{} is not a zip file that can be read.", name_of(file)))
}

fn name_of(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn read_index(zip: &mut zip::ZipArchive<fs::File>) -> Result<serde_json::Value, String> {
    let mut text = Vec::new();
    zip.by_name(INDEX)
        .map_err(|_| format!("It has no {INDEX}: not a .mrpack."))?
        .take(16 << 20)
        .read_to_end(&mut text)
        .map_err(|e| e.to_string())?;
    serde_json::from_slice(&text).map_err(|e| format!("{INDEX}: {e}"))
}

/// What `file` is, from its name and what is inside.
pub fn what(file: &Path) -> Result<Dropped, String> {
    let name = name_of(file);
    let ext = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("jar" | "hmod" | "hnmod") => return Ok(Dropped::ModFile),
        Some("hshader") => return Ok(Dropped::Pack(packs::Kind::Shader)),
        // A game build: the program itself, or a release archive around it.
        // Taken on the extension alone, unread, so that `build_import` is the
        // one to say why a file with this name is not a game -- a better answer
        // than this function's "nothing in it that Horizon reads".
        Some("exe" | "gz" | "tgz") => return Ok(Dropped::Build),
        Some("mrpack") => {
            let index = read_index(&mut open(file)?)?;
            let loaders = index["dependencies"]
                .as_object()
                .is_some_and(|d| d.keys().any(|k| k != "minecraft"));
            return Ok(match loaders {
                true => Dropped::Modpack,
                false => Dropped::Instance,
            });
        }
        Some("zip") => {}
        // A build for Linux or macOS is named `horizon-client` with no
        // extension, so a file nothing else claims is read before giving up.
        _ if is_build(file) => return Ok(Dropped::Build),
        _ => {
            let kinds = crate::i18n::tr("a .jar, a .hmod, a .hnmod, a .mrpack, a .zip, a .hshader or a Horizon game build");
            return Err(crate::i18n::trf("{name} can't be imported: drop {kinds}.", &[("name", &name), ("kinds", kinds)]));
        }
    }
    let zip = open(file)?;
    let has = |n: &str| zip.index_for_name(n).is_some();
    let names: Vec<_> = zip
        .file_names()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let under = |p: &str| names.iter().any(|n| n.starts_with(p));
    if has("manifest.json") && !has("pack.mcmeta") {
        return Ok(Dropped::Modpack);
    }
    if has("pack.mcmeta") {
        return Ok(match under("data/") {
            true => Dropped::DataPack,
            false => Dropped::Pack(packs::Kind::Resource),
        });
    }
    if under("shaders/") {
        return Ok(Dropped::Pack(packs::Kind::Shader));
    }
    if FILES.iter().any(|f| has(f))
        || under("saves/")
        || FOLDERS.iter().any(|f| under(&format!("{f}/")))
    {
        return Ok(Dropped::Instance);
    }
    // An Actions artifact is a zip holding the release archive: the last thing
    // a zip can be, once nothing a pack or an instance holds has matched.
    if is_build(file) {
        return Ok(Dropped::Build);
    }
    Err(format!(
        "{name} is neither a pack, a shared instance nor a game build: nothing in it that Horizon reads."
    ))
}

/// Where an archive entry goes in the instance's folder, when it is one an instance holds and
/// stays inside it. A Java instance (`java`) holds whatever its pack carries (`mods/`,
/// `kubejs/`...), as long as it stays inside.
fn target(home: &Path, relative: &str, java: bool) -> Option<PathBuf> {
    let path = Path::new(relative);
    if relative.ends_with('/') || !path.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    // The browser's list of what it installed is the launcher's, never a pack's: it names the
    // files Update and Remove delete.
    if relative.eq_ignore_ascii_case(installed::MANIFEST) {
        return None;
    }
    if java {
        return Some(home.join(path));
    }
    let top = relative.split('/').next()?;
    let kept = FILES.contains(&relative)
        || (relative.contains('/') && (FOLDERS.contains(&top) || top == "saves"));
    kept.then(|| home.join(path))
}

/// Makes a new instance from a shared one: `file` is a `.mrpack` without mod loaders or a game
/// folder `.zip`. Named after the pack (or the file), with "(2)" when the name is taken.
pub fn import_instance(file: &Path, progress: &dyn Fn(&str, f32)) -> Result<Instance, String> {
    import_into(file, progress, &|name| instances::create(name, None))
}

/// The most a shared instance or a `.mrpack` may unpack to, all files together. A zip's sizes are its
/// own claim, so [`fill`] counts the bytes actually inflated: a few kilobytes of zip bomb can't fill the
/// disk.
pub const MAX_IMPORT: u64 = 8 << 30;

/// [`import_instance`] with the instance made by `create`.
pub fn import_into(
    file: &Path,
    progress: &dyn Fn(&str, f32),
    create: &dyn Fn(&str) -> Result<Instance, String>,
) -> Result<Instance, String> {
    if what(file)? != Dropped::Instance {
        return Err(format!("{} is not a shared instance.", name_of(file)));
    }
    import_any(file, progress, create, false, MAX_IMPORT)
}

/// A `.mrpack`'s index.
pub fn mrpack_index(file: &Path) -> Result<serde_json::Value, String> {
    read_index(&mut open(file)?)
}

/// A `.mrpack`, with or without mod loaders, into the Java instance `create` makes
/// (`crate::instances_mrpack`): every override and file it carries.
pub fn import_mrpack_into(
    file: &Path,
    progress: &dyn Fn(&str, f32),
    create: &dyn Fn(&str) -> Result<Instance, String>,
) -> Result<Instance, String> {
    mrpack_index(file)?;
    import_any(file, progress, create, true, MAX_IMPORT)
}

/// [`import_into`] without asking what the file is, into a Java instance when `java`, with at most
/// `limit` bytes unpacked from the archive.
fn import_any(
    file: &Path,
    progress: &dyn Fn(&str, f32),
    create: &dyn Fn(&str) -> Result<Instance, String>,
    java: bool,
    limit: u64,
) -> Result<Instance, String> {
    let mut zip = open(file)?;
    let mrpack = zip.index_for_name(INDEX).is_some();
    let index = match mrpack {
        true => Some(read_index(&mut zip)?),
        false => None,
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Imported".into());
    let base = index
        .as_ref()
        .and_then(|i| i["name"].as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or(stem);
    let instance = (1..20)
        .map(|n| match n {
            1 => base.clone(),
            n => format!("{base} ({n})"),
        })
        .find_map(|name| create(&name).ok())
        .ok_or_else(|| format!("Could not make an instance called {base}."))?;
    let home = instance.home.clone();
    let filled = fill(&mut zip, index.as_ref(), &home, java, progress, limit);
    if let Err(e) = filled {
        let _ = fs::remove_dir_all(&home);
        return Err(e);
    }
    Ok(instance)
}

/// `limit` as people read it: GiB from 1 GiB up, else KiB.
fn size_text(limit: u64) -> String {
    if limit >= 1 << 30 {
        format!("{} GiB", limit >> 30)
    } else {
        format!("{} KiB", limit.div_ceil(1024))
    }
}

fn fill(
    zip: &mut zip::ZipArchive<fs::File>,
    index: Option<&serde_json::Value>,
    home: &Path,
    java: bool,
    progress: &dyn Fn(&str, f32),
    limit: u64,
) -> Result<(), String> {
    let count = zip.len();
    let mut total = 0u64;
    for i in 0..count {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let relative = match index {
            Some(_) => match OVERRIDES.iter().find_map(|o| name.strip_prefix(o)) {
                Some(r) => r.to_string(),
                None => continue,
            },
            None => name.clone(),
        };
        let Some(to) = target(home, &relative, java) else {
            continue;
        };
        fs::create_dir_all(to.parent().expect("inside home")).map_err(|e| e.to_string())?;
        let mut out = fs::File::create(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        // At most one byte past what is left: reading it means the archive holds more than `limit`.
        let room = limit.saturating_sub(total);
        let written = std::io::copy(&mut (&mut entry).take(room.saturating_add(1)), &mut out)
            .map_err(|e| format!("{}: {e}", to.display()))?;
        total = total.saturating_add(written);
        if written > room {
            return Err(crate::i18n::trf(
                "{file} unpacks to more than {limit}: it isn't imported.",
                &[("file", &name_of(&to)), ("limit", &size_text(limit))],
            ));
        }
        progress(
            &format!("Copying {relative}"),
            (i + 1) as f32 / count as f32,
        );
    }
    let files = index
        .and_then(|i| i["files"].as_array())
        .cloned()
        .unwrap_or_default();
    for f in files {
        if f["env"]["client"] == "unsupported" {
            continue;
        }
        let relative = f["path"].as_str().unwrap_or_default();
        let to = target(home, relative, java)
            .ok_or_else(|| format!("{relative} isn't a place an instance keeps files."))?;
        let file = FileRef {
            url: f["downloads"][0].as_str().unwrap_or_default().to_string(),
            name: to.file_name().unwrap().to_string_lossy().into_owned(),
            size: f["fileSize"].as_u64().unwrap_or(0),
            sha512: f["hashes"]["sha512"].as_str().map(str::to_ascii_lowercase),
            sha256: None,
            sha1: f["hashes"]["sha1"].as_str().map(str::to_ascii_lowercase),
            primary: true,
        };
        let folder = to.parent().expect("inside home");
        download::fetch(&file, folder, &|p| progress(&file.name, p))
            .map_err(|e| format!("{relative}: {e}"))?;
    }
    Ok(())
}


/// Formats local-import failures with a key available in every launcher language.
fn local_install_error(name: &str, error: impl std::fmt::Display) -> String {
    let error = error.to_string();
    crate::i18n::trf(
        "Could not install {name}: {error}",
        &[("name", name), ("error", &error)],
    )
}

/// Whether a local bundle contains native code and therefore needs the trust notice.
/// A native `.hnmod` is native by definition; a hybrid `.hmod` is detected from its manifest.
pub fn local_mod_has_native_code(file: &Path) -> Result<bool, String> {
    let name = name_of(file);
    match file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("hnmod") => Ok(true),
        Some("hmod") => {
            let archive = open(file).map_err(|e| local_install_error(name.as_ref(), e))?;
            Ok(archive
                .index_for_name(horizon_mods::index::native::MANIFEST)
                .is_some())
        }
        _ => Ok(false),
    }
}

/// Installs a downloaded mod file into the selected instance. Java jars belong to a Java
/// instance's loader folder; native Horizon bundles are validated before they are copied.
pub fn install_local_mod(
    home: &Path,
    file: &Path,
    java_instance: bool,
    java_has_loader: bool,
) -> Result<String, String> {
    let name = name_of(file);
    if !file.is_file() {
        return Err(crate::i18n::trf(
            "{name} is not a readable file.",
            &[("name", &name)],
        ));
    }
    match file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jar") => {
            if !java_instance || !java_has_loader {
                return Err(crate::i18n::tr(
                    "A .jar requires a Java instance with Fabric, Forge, NeoForge or Quilt installed. Horizon instances use .hnmod native mods.",
                )
                .to_owned());
            }
            let mut archive = open(file).map_err(|e| local_install_error(name.as_ref(), e))?;
            let has_metadata = [
                "fabric.mod.json",
                "quilt.mod.json",
                "META-INF/neoforge.mods.toml",
                "META-INF/mods.toml",
                "mcmod.info",
            ]
            .iter()
            .any(|entry| archive.index_for_name(entry).is_some());
            if !has_metadata {
                return Err(crate::i18n::trf(
                    "{name} has no supported Java mod metadata.",
                    &[("name", &name)],
                ));
            }
            drop(archive);
            let info = horizon_port_pack::jar::read(file).map_err(|e| {
                crate::i18n::trf(
                    "{name} is not a supported Java mod: {error}",
                    &[("name", &name), ("error", &e)],
                )
            })?;
            let dir = home.join("mods");
            fs::create_dir_all(&dir).map_err(|e| local_install_error(name.as_ref(), e))?;
            for entry in fs::read_dir(&dir).map_err(|e| local_install_error(name.as_ref(), e))? {
                let path = entry.map_err(|e| local_install_error(name.as_ref(), e))?.path();
                let filename = path.file_name().unwrap_or_default().to_string_lossy();
                let is_jar = path.extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("jar"))
                    || filename.to_ascii_lowercase().ends_with(".jar.disabled");
                if path.is_file() && is_jar {
                    if let Ok(existing) = horizon_port_pack::jar::read(&path) {
                        if !info.mod_id.is_empty() && existing.mod_id == info.mod_id {
                            return Err(crate::i18n::trf(
                                "Java mod {id} is already installed. Remove it before replacing it.",
                                &[("id", &info.mod_id)],
                            ));
                        }
                    }
                }
            }
            let mut installed_list = installed::Installed::load(home);
            if installed_list.entries.iter().any(|entry| entry.project == info.mod_id) {
                return Err(crate::i18n::trf(
                    "Java mod {id} is already listed as installed. Remove it before replacing it.",
                    &[("id", &info.mod_id)],
                ));
            }
            let jar_name = format!(
                "{}.jar",
                file.file_stem().unwrap_or_default().to_string_lossy()
            );
            let target = unique_file(&dir, std::ffi::OsStr::new(&jar_name));
            let part = target.with_extension("jar.part");
            let _ = fs::remove_file(&part);
            if let Err(error) = fs::copy(file, &part) {
                let _ = fs::remove_file(&part);
                return Err(crate::i18n::trf(
                    "Could not copy {name}: {error}",
                    &[("name", &name), ("error", &error.to_string())],
                ));
            }
            fs::rename(&part, &target).map_err(|e| {
                let _ = fs::remove_file(&part);
                crate::i18n::trf(
                    "Could not install {name}: {error}",
                    &[("name", &name), ("error", &e.to_string())],
                )
            })?;
            let filename = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let title = if info.name.is_empty() {
                filename.clone()
            } else {
                info.name.clone()
            };
            installed_list.entries.push(installed::Entry {
                source: SourceId::Horizon,
                project: info.mod_id.clone(),
                slug: info.mod_id.clone(),
                title,
                kind: BrowserKind::Mod,
                version: info.version.clone(),
                number: info.version.clone(),
                file: format!("mods/{filename}"),
                checksum: "LOCAL".into(),
                page: String::new(),
                dependency: false,
                verdict: Some("Local".into()),
                skipped: Vec::new(),
                namespaces: Vec::new(),
            });
            if let Err(error) = installed_list.save(home) {
                let _ = fs::remove_file(&target);
                return Err(local_install_error(name.as_ref(), error));
            }
            Ok(crate::i18n::trf(
                "Installed {file} into the Java instance's mods folder.",
                &[("file", &filename)],
            ))
        }
        Some("hmod") => {
            if java_instance {
                return Err(crate::i18n::tr(
                    "A .hmod is a Horizon content mod; select a Horizon instance to install it.",
                )
                .to_owned());
            }
            let mut archive = open(file).map_err(|e| local_install_error(name.as_ref(), e))?;
            let has_native = archive
                .index_for_name(horizon_mods::index::native::MANIFEST)
                .is_some();
            drop(archive);
            if has_native {
                install_native_hmod(home, file, &name)
            } else {
                install_content_hmod(home, file, java_instance, &name)
            }
        },
        Some("hnmod") => {
            if java_instance {
                return Err(crate::i18n::tr(
                    "A .hnmod is a Horizon native mod; select a Horizon instance to install it.",
                )
                .to_owned());
            }
            let bundle = horizon_mods::index::native::Bundle::read(file).map_err(|e| {
                crate::i18n::trf(
                    "{name} is not a valid Horizon native mod: {error}",
                    &[("name", &name), ("error", &e)],
                )
            })?;
            let dir = home.join(crate::native_mods::INSTALLED);
            fs::create_dir_all(&dir).map_err(|e| local_install_error(name.as_ref(), e))?;
            for entry in fs::read_dir(&dir).map_err(|e| local_install_error(name.as_ref(), e))? {
                let entry = entry.map_err(|e| local_install_error(name.as_ref(), e))?;
                if entry.path().extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("hnmod")) {
                    if let Ok(existing) =
                        horizon_mods::index::native::Bundle::read(&entry.path())
                    {
                        if existing.manifest.id == bundle.manifest.id {
                            return Err(crate::i18n::trf(
                                "Native mod {id} is already installed. Remove it before replacing it.",
                                &[("id", &bundle.manifest.id)],
                            ));
                        }
                    }
                }
            }
            let target = dir.join(format!("{}.hnmod", bundle.manifest.id));
            let content_file = home.join(format!(
                "{}/{}.hmod",
                crate::browser::java::MODS_DIR,
                bundle.manifest.id
            ));
            let installed_list = installed::Installed::load(home);
            if target.exists()
                || content_file.exists()
                || installed_list
                    .entries
                    .iter()
                    .any(|e| e.project == bundle.manifest.id)
            {
                return Err(crate::i18n::trf(
                    "Horizon mod {id} is already installed. Remove it before replacing it.",
                    &[("id", &bundle.manifest.id)],
                ));
            }
            let part = dir.join(format!(".{}.part", bundle.manifest.id));
            let _ = fs::remove_file(&part);
            if let Err(error) = fs::copy(file, &part) {
                let _ = fs::remove_file(&part);
                return Err(crate::i18n::trf(
                    "Could not copy {name}: {error}",
                    &[("name", &name), ("error", &error.to_string())],
                ));
            }
            if let Err(e) = fs::rename(&part, &target) {
                let _ = fs::remove_file(&part);
                return Err(crate::i18n::trf(
                    "Could not install {name}: {error}",
                    &[("name", &name), ("error", &e.to_string())],
                ));
            }
            if let Err(e) =
                crate::browser::java::set_enabled(home, &bundle.manifest.id, true)
            {
                let _ = fs::remove_file(&target);
                return Err(local_install_error(name.as_ref(), e));
            }
            Ok(crate::i18n::trf(
                "Installed native mod {id} {version}. Build the game before playing with it.",
                &[
                    ("id", &bundle.manifest.id),
                    ("version", &bundle.manifest.version),
                ],
            ))
        }
        _ => Err(crate::i18n::trf(
            "{name} is not a supported local mod. Choose a .jar, .hmod or .hnmod file.",
            &[("name", &name)],
        )),
    }
}

/// Installs a native .hmod bundle. A bundle may also carry content: in that case both
/// parts are installed under the same mod id and enabled together.
fn install_native_hmod(home: &Path, file: &Path, name: &str) -> Result<String, String> {
    let bundle = horizon_mods::index::native::Bundle::read(file).map_err(|e| {
        crate::i18n::trf(
            "{name} is not a valid Horizon native mod: {error}",
            &[("name", name), ("error", &e)],
        )
    })?;
    let mut archive = open(file).map_err(|e| local_install_error(name.as_ref(), e))?;
    let content_manifest = if archive
        .index_for_name(horizon_mods::manifest::MANIFEST)
        .is_some()
    {
        let mut text = String::new();
        archive
            .by_name(horizon_mods::manifest::MANIFEST)
            .map_err(|e| local_install_error(name.as_ref(), e))?
            .take(1 << 20)
            .read_to_string(&mut text)
            .map_err(|e| local_install_error(name.as_ref(), e))?;
        let manifest = horizon_mods::manifest::Manifest::parse(&text).map_err(|e| {
            crate::i18n::trf(
                "{name} has an invalid Horizon content manifest: {error}",
                &[("name", name), ("error", &e)],
            )
        })?;
        if manifest.id != bundle.manifest.id
            || manifest.api != "0.2"
            || !manifest.capabilities.contains(&horizon_mods::Capability::Registries)
            || manifest
                .capabilities
                .iter()
                .any(|c| *c != horizon_mods::Capability::Registries)
        {
            return Err(crate::i18n::tr(
                "A native .hmod bundle may only combine matching API 0.2 data-only content.",
            )
            .to_owned());
        }
        Some(manifest)
    } else {
        None
    };
    drop(archive);
    if let Some(manifest) = &content_manifest {
        horizon_mods::Content::read(file, manifest).map_err(|e| {
            crate::i18n::trf(
                "{name} is not valid Horizon content: {error}",
                &[("name", name), ("error", &e)],
            )
        })?;
    }

    let id = &bundle.manifest.id;
    let native_dir = home.join(crate::native_mods::INSTALLED);
    let native_target = native_dir.join(format!("{id}.hnmod"));
    let native_relative = format!("{}/{}.hnmod", crate::native_mods::INSTALLED, id);
    let content_relative = format!("{}/{}.hmod", crate::browser::java::MODS_DIR, id);
    let content_target = home.join(&content_relative);
    let installed_list = installed::Installed::load(home);
    let native_conflict = native_dir.is_dir()
        && fs::read_dir(&native_dir)
            .map_err(|e| local_install_error(name.as_ref(), e))?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("hnmod")))
            .any(|entry| {
                horizon_mods::index::native::Bundle::read(&entry.path())
                    .is_ok_and(|existing| existing.manifest.id == *id)
            });
    if native_target.exists()
        || native_conflict
        || content_target.exists()
        || installed_list.entries.iter().any(|entry| entry.project == *id)
    {
        return Err(crate::i18n::trf(
            "Horizon mod {id} is already installed. Remove it before replacing it.",
            &[("id", id)],
        ));
    }

    fs::create_dir_all(&native_dir).map_err(|e| local_install_error(name.as_ref(), e))?;
    let native_part = native_dir.join(format!(".{id}.part"));
    let _ = fs::remove_file(&native_part);
    if let Err(e) = fs::copy(file, &native_part) {
        let _ = fs::remove_file(&native_part);
        return Err(crate::i18n::trf(
            "Could not copy {name}: {error}",
            &[("name", name), ("error", &e.to_string())],
        ));
    }
    if let Err(e) = fs::rename(&native_part, &native_target) {
        let _ = fs::remove_file(&native_part);
        return Err(crate::i18n::trf(
            "Could not install {name}: {error}",
            &[("name", name), ("error", &e.to_string())],
        ));
    }

    if content_manifest.is_some() {
        let content_dir = content_target.parent().expect("content path has a parent");
        if let Err(e) = fs::create_dir_all(content_dir) {
            let _ = fs::remove_file(&native_target);
            return Err(local_install_error(name.as_ref(), e));
        }
        let content_part = content_target.with_extension("hmod.part");
        let _ = fs::remove_file(&content_part);
        if let Err(e) = fs::copy(file, &content_part) {
            let _ = fs::remove_file(&content_part);
            let _ = fs::remove_file(&native_target);
            return Err(crate::i18n::trf(
                "Could not copy {name}: {error}",
                &[("name", name), ("error", &e.to_string())],
            ));
        }
        if let Err(e) = fs::rename(&content_part, &content_target) {
            let _ = fs::remove_file(&content_part);
            let _ = fs::remove_file(&native_target);
            return Err(crate::i18n::trf(
                "Could not install {name}: {error}",
                &[("name", name), ("error", &e.to_string())],
            ));
        }
    }

    if let Err(e) = crate::browser::java::set_enabled(home, id, true) {
        let _ = fs::remove_file(&native_target);
        if content_manifest.is_some() {
            let _ = fs::remove_file(&content_target);
        }
        return Err(local_install_error(name.as_ref(), e));
    }
    if let Some(manifest) = content_manifest {
        let mut list = installed_list;
        list.entries.push(installed::Entry {
            source: SourceId::Horizon,
            project: id.clone(),
            slug: id.clone(),
            title: manifest.name.clone(),
            kind: BrowserKind::Mod,
            version: manifest.version.clone(),
            number: manifest.version.clone(),
            // Track the native bundle: browser removal also removes its sibling .hmod.
            file: native_relative,
            checksum: "LOCAL".into(),
            page: String::new(),
            dependency: false,
            verdict: Some("Local".into()),
            skipped: Vec::new(),
            namespaces: manifest.namespaces.clone(),
        });
        if let Err(e) = list.save(home) {
            let _ = fs::remove_file(&native_target);
            let _ = fs::remove_file(&content_target);
            let _ = crate::browser::java::set_enabled(home, id, false);
            return Err(local_install_error(name.as_ref(), e));
        }
    }
    Ok(crate::i18n::trf(
        "Installed native Horizon mod {id} {version}. Build the game before playing with it.",
        &[("id", id), ("version", &bundle.manifest.version)],
    ))
}

/// Installs a data-only Horizon content mod. WebAssembly mods are no longer run by Horizon.
fn install_content_hmod(
    home: &Path,
    file: &Path,
    java_instance: bool,
    name: &str,
) -> Result<String, String> {
    if java_instance {
        return Err(crate::i18n::tr(
            "A .hmod is a Horizon content mod; select a Horizon instance to install it.",
        )
        .to_owned());
    }
    let mut zip = open(file).map_err(|e| local_install_error(name.as_ref(), e))?;
    if zip
        .index_for_name(horizon_mods::index::native::MANIFEST)
        .is_some()
    {
        return Err(crate::i18n::tr(
            "This .hmod contains native code. Install its .hnmod bundle instead.",
        )
        .to_owned());
    }
    let mut text = String::new();
    zip.by_name(horizon_mods::manifest::MANIFEST)
        .map_err(|_| {
            crate::i18n::trf(
                "{name} has no Horizon content manifest.",
                &[("name", name)],
            )
        })?
        .take(1 << 20)
        .read_to_string(&mut text)
        .map_err(|e| local_install_error(name.as_ref(), e))?;
    if zip
        .index_for_name(horizon_mods::manifest::WASM)
        .is_some()
    {
        return Err(crate::i18n::tr(
            "WebAssembly .hmod mods are not supported. Choose a data-only content mod.",
        )
        .to_owned());
    }
    let manifest = horizon_mods::manifest::Manifest::parse(&text).map_err(|e| {
        crate::i18n::trf(
            "{name} has an invalid Horizon content manifest: {error}",
            &[("name", name), ("error", &e)],
        )
    })?;
    if manifest.api != "0.2"
        || !manifest
            .capabilities
            .contains(&horizon_mods::Capability::Registries)
        || manifest
            .capabilities
            .iter()
            .any(|c| *c != horizon_mods::Capability::Registries)
    {
        return Err(crate::i18n::tr(
            "Only data-only Horizon content mods using API 0.2 can be installed from a local .hmod file.",
        )
        .to_owned());
    }
    drop(zip);
    horizon_mods::Content::read(file, &manifest).map_err(|e| {
        crate::i18n::trf(
            "{name} is not a valid Horizon content mod: {error}",
            &[("name", name), ("error", &e)],
        )
    })?;
    let relative = format!("{}/{}.hmod", crate::browser::java::MODS_DIR, manifest.id);
    let target = home.join(&relative);
    let mut list = installed::Installed::load(home);
    let native_dir = home.join(crate::native_mods::INSTALLED);
    let native_target = native_dir.join(format!("{}.hnmod", manifest.id));
    let native_conflict = native_dir.is_dir()
        && fs::read_dir(&native_dir)
            .map_err(|e| local_install_error(name.as_ref(), e))?
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("hnmod")))
            .any(|entry| {
                horizon_mods::index::native::Bundle::read(&entry.path())
                    .is_ok_and(|bundle| bundle.manifest.id == manifest.id)
            });
    if target.exists()
        || native_target.exists()
        || native_conflict
        || list
            .entries
            .iter()
            .any(|e| e.file == relative || e.project == manifest.id)
    {
        return Err(crate::i18n::trf(
            "Horizon mod {id} is already installed. Remove it before replacing it.",
            &[("id", &manifest.id)],
        ));
    }
    let dir = target.parent().expect("Horizon mod path has a parent");
    fs::create_dir_all(dir).map_err(|e| local_install_error(name.as_ref(), e))?;
    let part = target.with_extension("hmod.part");
    let _ = fs::remove_file(&part);
    if let Err(error) = fs::copy(file, &part) {
        let _ = fs::remove_file(&part);
        return Err(crate::i18n::trf(
            "Could not copy {name}: {error}",
            &[("name", name), ("error", &error.to_string())],
        ));
    }
    if let Err(e) = fs::rename(&part, &target) {
        let _ = fs::remove_file(&part);
        return Err(crate::i18n::trf(
            "Could not install {name}: {error}",
            &[("name", name), ("error", &e.to_string())],
        ));
    }
    if let Err(e) = crate::browser::java::set_enabled(home, &manifest.id, true) {
        let _ = fs::remove_file(&target);
        return Err(local_install_error(name.as_ref(), e));
    }
    list.entries.push(installed::Entry {
        source: SourceId::Horizon,
        project: manifest.id.clone(),
        slug: manifest.id.clone(),
        title: manifest.name.clone(),
        kind: BrowserKind::Mod,
        version: manifest.version.clone(),
        number: manifest.version.clone(),
        file: relative,
        checksum: "LOCAL".into(),
        page: String::new(),
        dependency: false,
        verdict: Some("Local".into()),
        skipped: Vec::new(),
        namespaces: manifest.namespaces.clone(),
    });
    if let Err(e) = list.save(home) {
        let _ = fs::remove_file(&target);
        let _ = crate::browser::java::set_enabled(home, &manifest.id, false);
        return Err(local_install_error(name.as_ref(), e));
    }
    Ok(crate::i18n::trf(
        "Installed Horizon content mod {name} {version}.",
        &[("name", &manifest.name), ("version", &manifest.version)],
    ))
}

/// Chooses a non-existing destination without replacing a file the player already has.
fn unique_file(dir: &Path, name: &std::ffi::OsStr) -> PathBuf {
    let original = Path::new(name);
    let stem = original.file_stem().unwrap_or(name).to_string_lossy();
    let ext = original.extension().map(|e| e.to_string_lossy().into_owned());
    (1..).map(|n| {
        let filename = match (n, ext.as_deref()) {
            (1, _) => name.to_os_string(),
            (_, Some(ext)) => format!("{stem} ({n}).{ext}").into(),
            (_, None) => format!("{stem} ({n})").into(),
        };
        dir.join(filename)
    }).find(|path| !path.exists()).expect("an unused mod filename is available")
}

#[cfg(test)]
#[path = "import/tests.rs"]
mod tests;
