#!/usr/bin/env python3
"""Add a headless client-export mode to the pinned Horizon Offline Launcher source."""
from pathlib import Path
import subprocess
import sys

EXPECTED_SOURCE = "8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f"

if len(sys.argv) != 2:
    raise SystemExit("usage: apply_remote_patches.py <launcher-source-checkout>")

root = Path(sys.argv[1]).resolve()
actual = subprocess.check_output(
    ["git", "-C", str(root), "rev-parse", "HEAD"], text=True
).strip()
if actual != EXPECTED_SOURCE:
    raise SystemExit(
        f"Wrong launcher source revision: expected {EXPECTED_SOURCE}, got {actual}"
    )

def replace_once(path: Path, old: str, new: str) -> None:
    text = path.read_text(encoding="utf-8")
    count = text.count(old)
    if count != 1:
        raise SystemExit(
            f"{path}: expected one patch anchor, found {count}: {old[:100]!r}"
        )
    path.write_text(text.replace(old, new, 1), encoding="utf-8", newline="\n")

# A client export uses the exact same pipeline as the normal instance build, but does not
# edit an instance. Target::Client installation copies the base version folder and its
# resources; export() then stages and atomically renames the complete runtime folder.
native_path = root / "launcher/src/native_mods.rs"
native = native_path.read_text(encoding="utf-8")
if "pub fn build_client(" in native:
    raise SystemExit("native_mods.rs: client export is already present")
marker = "/// Copies the built version folder"
if native.count(marker) != 1:
    raise SystemExit("native_mods.rs: could not find the export insertion point")

client_fn = r'''
/// Builds the native mods for the playable client and exports a complete runtime folder.
/// Unlike the server target, this is the normal Horizon client with its base resources included.
/// No instance is read or changed, and no version is selected.
pub fn build_client(
    base: &str,
    folder: &Path,
    output: &Path,
    anyway: bool,
    on_base: bool,
    profile: Profile,
    progress: impl Fn(Step),
) -> Result<(String, PathBuf), String> {
    if let Some(error) = backend::native_mod_architecture_error() {
        return Err(error);
    }
    logged(|| {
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
        let built = pipeline(
            base,
            folder,
            anyway,
            on_base,
            profile,
            Target::Client,
            &progress,
        )?;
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
            "architecture": std::env::consts::ARCH,
            "profile": built.profile.name()
        });
        let bytes = serde_json::to_vec_pretty(&metadata).map_err(|e| e.to_string())?;
        fs::write(output.join("remote-build.json"), bytes).map_err(|e| e.to_string())?;
        let client = output.join(Target::Client.binary());
        Ok((
            version,
            std::path::absolute(&client).unwrap_or(client),
        ))
    })
}

'''
native = native.replace(marker, client_fn + marker, 1)
native_path.write_text(native, encoding="utf-8", newline="\n")

# Add --client-output to the existing native-build CLI command.
cli_path = root / "launcher/src/cli.rs"
cli = cli_path.read_text(encoding="utf-8")
if "client_output: Option<PathBuf>" in cli:
    raise SystemExit("cli.rs: client-output is already present")

server_field = """        server_output: Option<PathBuf>,
"""
client_field = """        server_output: Option<PathBuf>,
        /// Export a complete playable client runtime into this new folder, without editing an instance.
        #[arg(
            long = "client-output",
            value_name = "DIR",
            conflicts_with_all = ["server_output", "instance"],
            requires = "folder"
        )]
        client_output: Option<PathBuf>,
"""
replace_once(cli_path, server_field, client_field)
cli = cli_path.read_text(encoding="utf-8")

destructure = """            folder,
            server_output,
            instance,
"""
replace_once(
    cli_path,
    destructure,
    """            folder,
            server_output,
            client_output,
            instance,
""",
)
cli = cli_path.read_text(encoding="utf-8")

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
                    allow_version_mismatch,
                    ignore_pins,
                    profile,
                    steps,
                )
                .map_err(|e| match e.starts_with(native_mods::MISMATCH) {
                    true => trf(
                        "{error} They often still build: pass --allow-version-mismatch to try.",
                        &[("error", e.as_str())],
                    ),
                    false => e,
                })?;
                let built = std::path::absolute(&built).unwrap_or(built);
                let path = built.display().to_string();
                println!(
                    "{}",
                    trf(
                        "Built client version {version}: {path}",
                        &[("version", &built_version), ("path", &path)]
                    )
                );
                return Ok(());
            }
"""
replace_once(cli_path, branch_marker, client_branch + branch_marker)

# The main branch already downloads public Mojang files; keep the CLI help accurate.
cli = cli_path.read_text(encoding="utf-8")
old_prepare_help = """        /// Download Minecraft from Mojang for the signed-in account that owns it, instead of
        /// using an install
"""
new_prepare_help = """        /// Download Minecraft's public game files directly from Mojang, without sign-in,
        /// instead of using an install
"""
if cli.count(old_prepare_help) != 1:
    raise SystemExit("cli.rs: could not find the old prepare --download help text")
cli_path.write_text(cli.replace(old_prepare_help, new_prepare_help, 1), encoding="utf-8", newline="\\n")

print("Applied the client-export adapter to the pinned launcher source.")
