#!/usr/bin/env python3
"""Apply the remote native-build adapter to one pinned arismoko/horizon checkout."""
from pathlib import Path
import sys

if len(sys.argv) != 2:
    raise SystemExit("usage: apply_remote_patches.py <horizon-checkout>")

root = Path(sys.argv[1]).resolve()

backend_path = root / "launcher/src/backend.rs"
backend = backend_path.read_text(encoding="utf-8")
start = backend.index("fn download_for_owner(")
end = backend.index("\n}\n", start) + 3
replacement = '''fn download_from_mojang(
    pins: &sources::Pins,
    dir: &Path,
    fetch: sources::Fetch,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let version = &pins.version;
    let os = match sources::Os::current() {
        sources::Os::Linux => "linux",
        sources::Os::MacOs => "osx",
        sources::Os::Windows => "windows",
    };
    log(format!("Downloading Minecraft {version} directly from Mojang"));
    mojang::download(pins, dir, os, 8, fetch, &mojang::CANCEL, log)
        .map_err(|e| format!("\\\\n  • Download from Mojang failed: {e}"))
}
'''
backend = backend[:start] + replacement + backend[end:]
backend = backend.replace("download_for_owner(", "download_from_mojang(")

# Replace stale owner-gate documentation around the public downloader.
doc_anchor = backend.index("Downloads the pinned version from Mojang into")
doc_start = backend.rfind("///", 0, doc_anchor)
function_start = backend.index("fn download_from_mojang(", doc_anchor)
backend = backend[:doc_start] + """/// Downloads the pinned public game files from Mojang. No Microsoft sign-in or ownership
/// lookup is required; every downloaded file is still checked against Mojang's metadata.
""" + backend[function_start:]

# Remove the old owner-verification helper, now unused.
helper_anchor = backend.index("owner gate's answer:")
helper_start = backend.rfind("///", 0, helper_anchor)
helper_end = backend.index("/// The Java home for this version:", helper_anchor)
backend = backend[:helper_start] + backend[helper_end:]

# Update the preparation source description and the legacy function's documentation.
version_fn_start = backend.index("pub fn download_version_for_owner(")
version_doc_start = backend.rfind("///", 0, version_fn_start)
backend = backend[:version_doc_start] + """/// Downloads Minecraft id from Mojang into Horizon's own game folder, in the official
/// launcher's layout. Returns that folder; no account ownership lookup is performed.
""" + backend[version_fn_start:]

refill_fn_start = backend.index("fn refill_own_store(")
refill_start = backend.rfind("///", 0, refill_fn_start)
backend = backend[:refill_start] + """/// Horizon's public Mojang download may have stopped before the sounds and languages.
/// Complete-assets recovery retries missing files once per run, keeping files already whole.
""" + backend[refill_fn_start:]

enum_anchor = backend.index("pub enum MinecraftFrom")
enum_start = backend.rfind("///", 0, enum_anchor)
enum_end = backend.index("}", enum_anchor)
enum_block = backend[enum_start:enum_end]
old_install = """    /// The player's own install (any launcher's); Mojang only when none has the version and an
    /// account that owns the game is signed in.
    Install,
    /// Mojang, for the signed-in account that owns the game ("Download and prepare").
    Mojang,
"""
new_install = """    /// The player's own install (any launcher's); missing game files can be fetched publicly.
    Install,
    /// Download the pinned game files directly from Mojang, without Microsoft sign-in.
    Mojang,
"""
if enum_block.count(old_install) != 1:
    raise SystemExit("backend.rs: MinecraftFrom documentation changed unexpectedly")
backend = backend[:enum_start] + enum_block.replace(old_install, new_install, 1) + backend[enum_end:]
# Replace the old ownership-gate tests with a test of the public downloader.
test_start = backend.index("/// The launcher downloads Mojang's game files")
test_end = backend.index("/// A preparation that reuses the imported game files", test_start)
new_test = """    /// Public Mojang game-file downloads do not require a Microsoft account.
    #[test]
    fn mojang_download_does_not_require_sign_in() {
        let dir = std::env::temp_dir().join(format!("horizon-public-mojang-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let pins = sources::Pins::read(&serde_json::json!({ "minecraft": {
            "version": "26.3",
            "client_sha1": "00",
            "manifest_sha1": "00",
        }})).unwrap();
        let asked = std::sync::Mutex::new(Vec::<String>::new());
        let fetch = |url: &str| -> Result<Vec<u8>, String> {
            asked.lock().unwrap().push(url.to_string());
            Err("network intentionally disabled in test".into())
        };
        let log = |_: String| {};
        assert!(download_from_mojang(&pins, &dir, &fetch, &log).is_err());
        assert!(!asked.lock().unwrap().is_empty());
        let _ = fs::remove_dir_all(&dir);

        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![src.clone()];
        let mut sources = Vec::new();
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                let in_tests = name.contains("tests") || path.parent().unwrap() != src;
                let mut text = fs::read_to_string(&path).unwrap().replace("\\r\\n", "\\n");
                text.truncate(text.find("#[cfg(test)]").unwrap_or(text.len()));
                sources.push((name, in_tests, text));
            }
        }
        let calls: Vec<_> = sources
            .iter()
            .filter(|(_, tests, _)| !tests)
            .flat_map(|(name, _, text)| text.matches("mojang::download(").map(move |_| name.as_str()))
            .collect();
        assert_eq!(calls, ["backend.rs"]);
        let backend = &sources.iter().find(|(n, ..)| n == "backend.rs").unwrap().2;
        let body = |f: &str| {
            let start = backend.find(&format!("\\nfn {f}(")).unwrap();
            &backend[start..start + backend[start + 1..].find("\\n}\\n").unwrap()]
        };
        assert!(body("download_from_mojang").contains("mojang::download("));
        assert!(!backend.contains("download_for_owner("));
        assert!(!backend.contains("fn download_for("));
        assert!(body("refill_own_store").contains("download_from_mojang("));
        assert!(!body("refill_own_store").contains("account::launch("));
        let public = |f: &str| {
            let start = backend.find(&format!("\\npub fn {f}(")).unwrap();
            &backend[start..start + backend[start + 1..].find("\\n}\\n").unwrap()]
        };
        assert!(public("reuse_prepared_everywhere").contains("refill_own_store("));
        assert!(!public("complete_assets").contains("refill_own_store("));
        for host in ["piston-data", "libraries.minecraft.net", "resources.download.minecraft.net"] {
            for (name, tests, text) in &sources {
                assert!(*tests || name == "mojang.rs" || !text.contains(host), "{name} names {host}");
            }
        }
    }

"""
backend = backend[:test_start] + new_test + backend[test_end:]

backend_path.write_text(backend, encoding="utf-8", newline="\n")

native_path = root / "launcher/src/native_mods.rs"
native = native_path.read_text(encoding="utf-8")
if "pub fn build_client(" in native:
    raise SystemExit("native_mods.rs: client export is already present")
marker = "/// Copies the built version folder"
if native.count(marker) != 1:
    raise SystemExit("native_mods.rs: could not find the client-export insertion point")
client_fn = r'''
/// Builds native mods for the playable client and exports its version overlay to output.
/// The overlay contains the built client and native-mod metadata, not the base's shared prepared
/// resources: the receiving launcher must have the same base version installed and prepared.
/// No instance is edited or selected.
pub fn build_client(
    base: &str,
    folder: &Path,
    output: &Path,
    profile: Option<Profile>,
    progress: impl Fn(Step),
    registry_consent: impl Fn(&RegistryInventory) -> bool,
) -> Result<(String, PathBuf), Failed> {
    require_consent()?;
    CANCEL.store(false, Ordering::Relaxed);
    logged(|cache| {
        if output.symlink_metadata().is_ok() {
            return Err(trf(
                "{path} already exists. Move it away, or build into another folder.",
                &[("path", &output.display().to_string())],
            ));
        }
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let output = parent.canonicalize().map_err(|e| e.to_string())?.join(
            output
                .file_name()
                .ok_or_else(|| tr("Choose a new folder for the client export."))?,
        );
        for managed in [backend::version_dir(""), root()] {
            if managed
                .canonicalize()
                .is_ok_and(|dir| output.starts_with(dir))
            {
                return Err(tr("Export the client outside the launcher's managed folders.").into());
            }
        }
        let lease = cache.map_err(str::to_owned)?;
        let profile = select_build_profile(Profile::default(), profile, || {
            planning::classify(folder, Some(base), lease)
        })?;
        let built = pipeline(
            lease,
            base,
            folder,
            profile,
            Target::Client,
            BuildOptions {
                registry_consent: Some(&registry_consent),
                ..BuildOptions::default()
            },
            &progress,
        )
        .map_err(String::from)?;
        export(&Target::Client.directory(&built.version), &output)?;
        if built.plan != Plan::UpToDate {
            progress(Step::Done {
                secs: built.secs,
                profile: built.profile,
                plan: built.plan,
            });
        }
        let version = built.version.clone();
        let metadata = serde_json::json!({
            "schema": 1,
            "version": &version,
            "base": base,
            "target": "client",
            "os": std::env::consts::OS,
            "architecture": std::env::consts::ARCH
        });
        let bytes = serde_json::to_vec_pretty(&metadata).map_err(|e| e.to_string())?;
        fs::write(output.join("remote-build.json"), bytes).map_err(|e| e.to_string())?;
        let client = output.join(Target::Client.binary());
        Ok((
            version,
            std::path::absolute(&client).unwrap_or(client),
        ))
    })
    .map_err(Failed::Other)
}

'''
native = native.replace(marker, client_fn + marker, 1)
native_path.write_text(native, encoding="utf-8", newline="\n")

cli_path = root / "launcher/src/cli.rs"
cli = cli_path.read_text(encoding="utf-8")
cli = cli.replace(
    'conflicts_with_all = ["server_output", "instance", "version", "update", "profile"]',
    'conflicts_with_all = ["server_output", "client_output", "instance", "version", "update", "profile"]',
    1,
)
cli = cli.replace(
    'conflicts_with_all = ["sync_internals", "server_output", "instance", "version", "update", "profile"]',
    'conflicts_with_all = ["sync_internals", "server_output", "client_output", "instance", "version", "update", "profile"]',
    1,
)
server_field = """        server_output: Option<PathBuf>,
"""
client_field = """        server_output: Option<PathBuf>,
        /// Export the playable client build overlay into this new directory. It needs the same
        /// base version and prepared resources on the receiving launcher; no instance is changed.
        #[arg(
            long = "client-output",
            value_name = "DIR",
            conflicts_with_all = ["server_output", "instance", "sync_internals", "catalog"],
            requires = "folder"
        )]
        client_output: Option<PathBuf>,
"""
if cli.count(server_field) != 1:
    raise SystemExit("cli.rs: expected one server_output field")
cli = cli.replace(server_field, client_field, 1)
cli = cli.replace(
    '#[arg(long, conflicts_with = "server_output")]\n        back_up_worlds: bool,',
    '#[arg(long, conflicts_with_all = ["server_output", "client_output"])]\n        back_up_worlds: bool,',
    1,
)
destructure = """            folder,
            server_output,
            allow_jar_downloads,
"""
if cli.count(destructure) != 1:
    raise SystemExit("cli.rs: could not find NativeBuild match fields")
cli = cli.replace(
    destructure,
    """            folder,
            server_output,
            client_output,
            allow_jar_downloads,
""",
    1,
)
branch_marker = """            if let Some(output) = server_output {
"""
client_branch = """            if let Some(output) = client_output {
                let folder = folder.unwrap();
                let base = match &version {
                    Some(v) => backend::resolve_version(Some(v))?,
                    None => native_mods::base_for(None, &backend::installed(), update)
                        .ok_or_else(backend::no_version_installed)?,
                };
                let (built_version, built) = native_mods::build_client(
                    &base,
                    &folder,
                    &output,
                    profile,
                    steps,
                    registry_consent,
                )?;
                println!(
                    "Built client overlay {built_version}: {}",
                    built.display()
                );
                println!(
                    "The receiving launcher needs base {base} installed and prepared; the overlay does not contain shared Minecraft resources."
                );
                return Ok(0);
            }
"""
if cli.count(branch_marker) != 1:
    raise SystemExit("cli.rs: could not find server-output dispatch point")
cli = cli.replace(branch_marker, client_branch + branch_marker, 1)
old_prepare_help = """        /// Download Minecraft from Mojang for the signed-in account that owns it, instead of
        /// using an install
"""
if cli.count(old_prepare_help) != 1:
    raise SystemExit("cli.rs: could not find the old prepare --download help text")
cli = cli.replace(
    old_prepare_help,
    """        /// Download Minecraft's public game files directly from Mojang, instead of using an install
""",
    1,
)
cli_path.write_text(cli, encoding="utf-8", newline="\n")

print("Applied remote client export and public Mojang download patches.")
