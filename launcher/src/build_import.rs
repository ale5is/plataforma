//! Local client builds the player imports: a `horizon-client` they already have (one built on
//! their fork's Actions, to try a merged change before the next Nightly), installed as its own
//! version beside the releases. The program alone can't start: it needs a version folder's game
//! files. So a local import copies an installed release or Nightly's folder (its research-lock.json,
//! preparer sources and prepared resources) with the picked program in place of that version's own,
//! as a native build is (`native_mods::install`).
//!
//! Player-supplied imports are not signed and are labelled as such. The official upstream Nightly
//! has a separate path: its build-specific signature and signed SDK metadata are checked before
//! the complete archive is installed as an optional external version.

use crate::backend::{self, CLIENT};
use crate::i18n::{tr, trf};
use crate::native_mods::{self, Target};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const PREFIX: &str = "imported-";
/// What an import was made from, in its folder.
const RECORD: &str = "imported.json";
/// The most a program may take: a game build is ~100 MB.
const MAX_PROGRAM: u64 = 1 << 30;

const REMOTE_REPO: &str = "ale5is/plataforma";
const REMOTE_ASSET: &str = "PavoHorizon-client-windows-x64.zip";
const UPSTREAM_REPO: &str = "horizon-rust/horizon";
const UPSTREAM_NIGHTLY_ASSET: &str = "horizon-windows-x64.zip";
const UPSTREAM_SDK_ASSET: &str = "sdk.json";
const OFFICIAL_NIGHTLY_RECORD: &str = "pavohorizon-official-nightly.json";
const MAX_PACKAGE_BYTES: u64 = 4 << 30;
const MAX_PACKAGE_ENTRIES: usize = 100_000;
const MAX_UPSTREAM_SDK_BYTES: u64 = 1 << 20;

/// An immutable, versioned PavoHorizon client release (`client@SEMVER`).
#[derive(Clone, Debug)]
pub struct RemoteRelease {
    /// Version encoded in the release name (for example `client@1.0.3`).
    pub tag: String,
    pub name: String,
    pub date: String,
    pub time: String,
    pub url: String,
    pub size: u64,
    /// GitHub asset digest, used only to detect accidental download corruption.
    pub sha256: String,
}

/// Reads the published versioned client releases and returns them newest first.
pub fn remote_releases() -> Result<Vec<RemoteRelease>, String> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("The published PavoHorizon client is currently for Windows x64.".into());
    }
    let response = backend::get(&format!(
        "https://api.github.com/repos/{REMOTE_REPO}/releases?per_page=100"
    ))?;
    let body = response.into_string().map_err(|e| e.to_string())?;
    let releases: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("GitHub release data: {e}"))?;
    parse_remote_releases(&releases)
}

/// Keeps only valid `client@SEMVER` releases and sorts them by SemVer descending.
fn parse_remote_releases(releases: &serde_json::Value) -> Result<Vec<RemoteRelease>, String> {
    let list = releases
        .as_array()
        .ok_or_else(|| "GitHub returned an invalid PavoHorizon client release list.".to_string())?;
    let mut versioned = Vec::new();
    for release in list {
        match release["tag_name"].as_str() {
            Some(tag) if tag.starts_with("client@") => {
                if let Ok(parsed) = parse_remote_release(release) {
                    versioned.push(parsed);
                }
            }
            _ => {}
        }
    }
    versioned.sort_by(|a, b| {
        let version = |release: &RemoteRelease| {
            semver::Version::parse(release.tag.strip_prefix("client@").unwrap_or_default())
                .expect("parse_remote_release validated the client version")
        };
        version(b).cmp(&version(a))
    });
    if versioned.is_empty() {
        return Err("No published PavoHorizon client@SEMVER release is available.".into());
    }
    Ok(versioned)
}

/// Validates one SemVer versioned release and its only installable asset.
fn parse_remote_release(release: &serde_json::Value) -> Result<RemoteRelease, String> {
    let release_tag = release["tag_name"]
        .as_str()
        .ok_or_else(|| "The PavoHorizon client release has no Git tag.".to_string())?;
    // The client catalog is keyed only by immutable `client@...` tags. Do not
    // classify or filter versions by GitHub's stable/prerelease channel flag.
    if !release_tag.starts_with("client@") || release["draft"].as_bool() != Some(false) {
        return Err("The PavoHorizon versioned client release tag is unavailable.".into());
    }
    let name = release["name"]
        .as_str()
        .ok_or_else(|| "The client release has no semantic-version title.".to_string())?;
    let version = name
        .strip_prefix("PavoHorizon client@")
        .filter(|version| semver::Version::parse(version).is_ok_and(|parsed| parsed.major < 1000))
        .ok_or_else(|| {
            "The client release name must contain a valid client@SemVer version.".to_string()
        })?;
    let tag = format!("client@{version}");
    if release_tag != tag {
        return Err("The client release tag does not match its numeric version.".into());
    }
    let assets = release["assets"]
        .as_array()
        .ok_or_else(|| "The client release has no valid asset list.".to_string())?;
    let mut matching_assets = assets
        .iter()
        .filter(|asset| asset["name"].as_str() == Some(REMOTE_ASSET));
    let asset = matching_assets
        .next()
        .ok_or_else(|| format!("The client release has no {REMOTE_ASSET} asset."))?;
    if matching_assets.next().is_some() {
        return Err(format!(
            "The client release contains more than one {REMOTE_ASSET} asset."
        ));
    }
    // GitHub's release API percent-encodes `@` in the download URL path, even though
    // the immutable Git tag itself is kept verbatim as `client@X.Y.Z`.
    let download_tag = release_tag.replace('@', "%40");
    let expected_url =
        format!("https://github.com/{REMOTE_REPO}/releases/download/{download_tag}/{REMOTE_ASSET}");
    let url = asset["browser_download_url"]
        .as_str()
        .filter(|url| *url == expected_url.as_str())
        .ok_or_else(|| "The client release has an unexpected download URL.".to_string())?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| {
            "GitHub did not provide a valid SHA-256 asset digest for the client package."
                .to_string()
        })?;
    let published_at = release["published_at"].as_str().unwrap_or_default();
    let size = asset["size"]
        .as_u64()
        .ok_or_else(|| "The client release has no valid asset size.".to_string())?;
    if size == 0 || size > MAX_PACKAGE_BYTES {
        return Err("The PavoHorizon client package has an invalid or excessive size.".into());
    }
    Ok(RemoteRelease {
        tag,
        name: name.to_owned(),
        date: published_at.chars().take(10).collect(),
        time: published_at.get(11..16).unwrap_or_default().to_owned(),
        url: url.to_owned(),
        size,
        sha256: sha256.to_ascii_lowercase(),
    })
}

/// Downloads the client archive to a unique temporary file and checks its GitHub asset digest.
pub fn download_remote_release(
    release: &RemoteRelease,
    progress: impl Fn(f32),
) -> Result<PathBuf, String> {
    static DOWNLOADS: AtomicUsize = AtomicUsize::new(0);
    let sequence = DOWNLOADS.fetch_add(1, Ordering::Relaxed);
    let safe_tag: String = release
        .tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '@' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = std::env::temp_dir().join(format!(
        "pavohorizon-{safe_tag}-{}-{sequence}.zip",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);
    if let Err(error) = backend::download(
        &release.url,
        release.size,
        &release.sha256,
        &path,
        &progress,
    ) {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

#[derive(Clone, Debug, PartialEq)]
struct OfficialNightly {
    version: String,
    commit: String,
    name: String,
    date: String,
    time: String,
    url: String,
    size: u64,
    sha256: String,
    sdk_url: String,
    sdk_size: u64,
    sdk_sha256: String,
}

/// Imports the current official Nightly only after its build-specific signature, archive digest,
/// and separately published SDK metadata all agree. This is an explicit import; it is never an
/// automatic update and does not change the selected PavoHorizon version.
pub fn import_latest_official_nightly(progress: impl Fn(f32)) -> Result<String, String> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err(
            tr("Official Horizon Nightly import is currently supported by the Windows x64 launcher only.")
                .to_owned(),
        );
    }
    let response = backend::get(&format!(
        "https://api.github.com/repos/{UPSTREAM_REPO}/releases/tags/nightly"
    ))
    .map_err(|error| {
        trf(
            "Could not check the official Horizon Nightly: {error}",
            &[("error", &error)],
        )
    })?;
    let body = response.into_string().map_err(|e| {
        trf(
            "Official Horizon Nightly metadata: {error}",
            &[("error", &e.to_string())],
        )
    })?;
    let release: serde_json::Value = serde_json::from_str(&body).map_err(|e| {
        trf(
            "Official Horizon Nightly metadata: {error}",
            &[("error", &e.to_string())],
        )
    })?;
    let nightly = parse_official_nightly(&release)?;
    let keys = crate::signed::upstream_release_keys().map_err(|error| {
        trf(
            "Could not load official Horizon release keys: {error}",
            &[("error", &error)],
        )
    })?;

    // Nightly's v2 signature binds the checksum list to the exact date+commit in its title.
    // The channel signature alone is intentionally not accepted: it could replay an older build.
    let signed_digest = |asset| {
        crate::signed::nightly_digest_from_repo(
            UPSTREAM_REPO,
            "nightly",
            &nightly.version,
            asset,
            &keys,
            backend::fetch_small,
        )
    };
    let archive_digest = signed_digest(UPSTREAM_NIGHTLY_ASSET).map_err(|error| {
        trf(
            "Could not verify the official Nightly's {asset} checksum: {error}",
            &[("asset", UPSTREAM_NIGHTLY_ASSET), ("error", &error)],
        )
    })?;
    let sdk_digest = signed_digest(UPSTREAM_SDK_ASSET).map_err(|error| {
        trf(
            "Could not verify the official Nightly's {asset} checksum: {error}",
            &[("asset", UPSTREAM_SDK_ASSET), ("error", &error)],
        )
    })?;
    if archive_digest != nightly.sha256 {
        return Err(tr(
            "GitHub's archive digest does not match the official Nightly's signed checksums.",
        )
        .to_owned());
    }
    if sdk_digest != nightly.sdk_sha256 {
        return Err(tr(
            "GitHub's SDK digest does not match the official Nightly's signed checksums.",
        )
        .to_owned());
    }
    let sdk_bytes = backend::fetch_small(&nightly.sdk_url)
        .map_err(|error| {
            trf(
                "Could not download the official Nightly SDK: {error}",
                &[("error", &error)],
            )
        })?
        .ok_or_else(|| tr("The official Nightly is missing its signed sdk.json.").to_owned())?;
    if sdk_bytes.len() as u64 != nightly.sdk_size
        || horizon_release_sign::sha256_hex(&sdk_bytes) != sdk_digest
    {
        return Err(
            tr("The official Nightly sdk.json failed its signed SHA-256 check.").to_owned(),
        );
    }
    validate_official_sdk(&sdk_bytes, &nightly.version, &nightly.commit)?;

    if backend::installed()
        .iter()
        .any(|tag| tag == &nightly.version)
    {
        let record = fs::read(backend::version_dir(&nightly.version).join(OFFICIAL_NIGHTLY_RECORD))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
        if record.as_ref().is_some_and(|record| {
            official_nightly_record_matches(
                record,
                &nightly.version,
                &nightly.commit,
                &archive_digest,
                &sdk_digest,
            )
        }) {
            return Ok(nightly.version);
        }
        return Err(tr(
            "A Nightly with this version is already installed but is not recorded as a verified official import. Remove it before importing again.",
        )
        .to_owned());
    }
    let install = backend::Release {
        tag: "nightly".into(),
        name: nightly.name,
        date: nightly.date,
        time: nightly.time,
        asset: Some((nightly.url, nightly.size)),
        asset_sha256: None,
        prerelease: true,
        nightly: Some(nightly.version.clone()),
    };
    backend::install_as(&install, &nightly.version, &archive_digest, None, progress).map_err(
        |error| {
            trf(
                "Could not install the official Horizon Nightly: {error}",
                &[("error", &error)],
            )
        },
    )?;
    save_official_nightly_record(
        &nightly.version,
        &nightly.commit,
        &archive_digest,
        &sdk_digest,
    )
    .map_err(|error| {
        trf(
            "The Nightly was installed, but its verification record could not be saved: {error}. Remove it manually before retrying.",
            &[("error", &error)],
        )
    })?;
    Ok(nightly.version)
}

fn official_nightly_record_matches(
    record: &serde_json::Value,
    version: &str,
    commit: &str,
    archive_sha256: &str,
    sdk_sha256: &str,
) -> bool {
    record["schema"].as_u64() == Some(1)
        && record["repository"].as_str() == Some(UPSTREAM_REPO)
        && record["version"].as_str() == Some(version)
        && record["commit"].as_str() == Some(commit)
        && record["archive_sha256"].as_str() == Some(archive_sha256)
        && record["sdk_sha256"].as_str() == Some(sdk_sha256)
        && record["signature"].as_str() == Some("SHA256SUMS.v2.sig")
}

fn save_official_nightly_record(
    version: &str,
    commit: &str,
    archive_sha256: &str,
    sdk_sha256: &str,
) -> Result<(), String> {
    let dir = backend::version_dir(version);
    let path = dir.join(OFFICIAL_NIGHTLY_RECORD);
    let tmp = dir.join(format!(
        ".{OFFICIAL_NIGHTLY_RECORD}.{}.tmp",
        std::process::id()
    ));
    let record = serde_json::json!({
        "schema": 1,
        "repository": UPSTREAM_REPO,
        "version": version,
        "commit": commit,
        "archive_sha256": archive_sha256,
        "sdk_sha256": sdk_sha256,
        "signature": "SHA256SUMS.v2.sig"
    });
    if let Ok(bytes) = fs::read(&path) {
        if serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .is_some_and(|existing| {
                official_nightly_record_matches(
                    &existing,
                    version,
                    commit,
                    archive_sha256,
                    sdk_sha256,
                )
            })
        {
            return Ok(());
        }
        return Err(
            tr("The installed Nightly already has a different verification record.").to_owned(),
        );
    }
    let bytes = serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?;
    if let Err(error) = fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, &path)) {
        if fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|existing| {
                official_nightly_record_matches(
                    &existing,
                    version,
                    commit,
                    archive_sha256,
                    sdk_sha256,
                )
            })
        {
            let _ = fs::remove_file(&tmp);
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
        return Err(trf(
            "Could not save the official Nightly verification record: {error}",
            &[("error", &error.to_string())],
        ));
    }
    Ok(())
}

fn validate_official_sdk(bytes: &[u8], version: &str, expected_commit: &str) -> Result<(), String> {
    let sdk: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| {
        trf(
            "The official Nightly sdk.json is invalid: {error}",
            &[("error", &e.to_string())],
        )
    })?;
    let sdk_commit = sdk["build"]["commit"].as_str().unwrap_or_default();
    let short_commit = version.rsplit('-').next().unwrap_or_default();
    let sdk_date = sdk["build"]["date"].as_str().unwrap_or_default();
    let version_date = version
        .strip_prefix("nightly-")
        .and_then(|rest| rest.get(..10))
        .unwrap_or_default();
    if sdk["schema"].as_u64() != Some(1)
        || sdk["build"]["game"].as_str() != Some(horizon_core::VANILLA_VERSION)
        || sdk["package_format"]
            .as_u64()
            .is_none_or(|format| format == 0)
        || sdk_commit.len() != 40
        || !sdk_commit.bytes().all(|byte| byte.is_ascii_hexdigit())
        || !sdk_commit.starts_with(short_commit)
        || !sdk_commit.eq_ignore_ascii_case(expected_commit)
        || sdk_date != version_date
    {
        return Err(trf(
            "The official Nightly SDK does not match the signed {version} build named by the release.",
            &[("version", horizon_core::VANILLA_VERSION)],
        ));
    }
    Ok(())
}

fn parse_official_nightly(release: &serde_json::Value) -> Result<OfficialNightly, String> {
    if release["tag_name"].as_str() != Some("nightly")
        || release["draft"].as_bool() != Some(false)
        || release["prerelease"].as_bool() != Some(true)
    {
        return Err(
            tr("The official Horizon Nightly channel is not a published pre-release.").to_owned(),
        );
    }
    let name = release["name"]
        .as_str()
        .ok_or_else(|| tr("The official Horizon Nightly has no release title.").to_owned())?;
    let version = horizon_release_sign::nightly_title_version(name).ok_or_else(|| {
        tr("This Nightly's title does not name its signed date and commit.").to_owned()
    })?;
    let short_commit = version.rsplit('-').next().unwrap_or_default();
    let target_commit = release["target_commitish"]
        .as_str()
        .filter(|commit| commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or_else(|| tr("The official Horizon Nightly has no full release commit.").to_owned())?;
    if !target_commit.starts_with(short_commit) {
        return Err(
            tr("The official Nightly's release commit does not match its signed title.").to_owned(),
        );
    }
    let date = version
        .strip_prefix("nightly-")
        .and_then(|rest| rest.get(..10))
        .ok_or_else(|| tr("The official Nightly title has an invalid date.").to_owned())?
        .to_owned();
    let published_at = release["published_at"].as_str().unwrap_or_default();
    let asset = |name: &str, max_size: u64| -> Result<(String, u64, String), String> {
        let assets = release["assets"]
            .as_array()
            .ok_or_else(|| tr("The official Horizon Nightly has no asset list.").to_owned())?;
        let matches: Vec<_> = assets
            .iter()
            .filter(|asset| asset["name"].as_str() == Some(name))
            .collect();
        let [asset] = matches.as_slice() else {
            return Err(trf(
                "The official Horizon Nightly must contain exactly one {asset}.",
                &[("asset", name)],
            ));
        };
        let expected_url =
            format!("https://github.com/{UPSTREAM_REPO}/releases/download/nightly/{name}");
        let url = asset["browser_download_url"]
            .as_str()
            .filter(|url| *url == expected_url.as_str())
            .ok_or_else(|| {
                trf(
                    "The official Nightly has an unexpected {asset} URL.",
                    &[("asset", name)],
                )
            })?;
        let size = asset["size"]
            .as_u64()
            .filter(|size| *size > 0 && *size <= max_size)
            .ok_or_else(|| {
                trf(
                    "The official Nightly has an invalid {asset} size.",
                    &[("asset", name)],
                )
            })?;
        let sha256 = asset["digest"]
            .as_str()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .filter(|digest| {
                digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .ok_or_else(|| {
                trf(
                    "GitHub did not provide a valid SHA-256 digest for {asset}.",
                    &[("asset", name)],
                )
            })?;
        Ok((url.to_owned(), size, sha256.to_ascii_lowercase()))
    };
    let (url, size, sha256) = asset(UPSTREAM_NIGHTLY_ASSET, MAX_PACKAGE_BYTES)?;
    let (sdk_url, sdk_size, sdk_sha256) = asset(UPSTREAM_SDK_ASSET, MAX_UPSTREAM_SDK_BYTES)?;
    Ok(OfficialNightly {
        version,
        commit: target_commit.to_ascii_lowercase(),
        name: name.to_owned(),
        date,
        time: published_at.get(11..16).unwrap_or_default().to_owned(),
        url,
        size,
        sha256,
        sdk_url,
        sdk_size,
        sdk_sha256,
    })
}

/// Whether an installed version is an imported build.
pub fn is_imported(version: &str) -> bool {
    version.starts_with(PREFIX)
}

const PAVO_RECORD: &str = "pavohorizon.json";

/// Whether an externally installed or manually imported game build belongs in Imported.
/// PavoHorizon and native mod builds have their own sections. Nightly is shown here only when an
/// external installation/import has placed its version folder on disk; it is never installed by
/// the official PavoHorizon startup or update flow.
pub fn is_visible_imported_version(version: &str) -> bool {
    visible_imported_version(version, is_pavo(version), native_mods::is_native(version))
}

fn visible_imported_version(version: &str, pavo: bool, native: bool) -> bool {
    !pavo
        && !native
        && (is_imported(version)
            || backend::is_game_tag(version)
            || crate::nightly::date_of(version).is_some())
}

/// Whether this installed game folder has the PavoHorizon client replacing its original program.
pub fn is_pavo(version: &str) -> bool {
    backend::version_dir(version).join(PAVO_RECORD).is_file()
}

/// Whether an installed version belongs in the Play page's version picker.
/// Official upstream Nightlies are selectable alongside PavoHorizon and local imports; other
/// upstream/base releases remain available from Versions without crowding the home picker.
pub fn is_home_picker_version(version: &str) -> bool {
    is_pavo(version) || is_imported(version) || crate::nightly::date_of(version).is_some()
}

fn pavo_label(record: &serde_json::Value) -> String {
    if let Some(tag) = record["release_tag"]
        .as_str()
        .filter(|tag| is_versioned_client_tag(tag))
    {
        return tag.to_owned();
    }
    let version = record["display_version"].as_str().unwrap_or("1.0");
    format!("PavoHorizon {version}")
}

/// The visible name of a PavoHorizon client or a manually imported build.
pub fn label(version: &str) -> Option<String> {
    if is_pavo(version) {
        let record = fs::read_to_string(backend::version_dir(version).join(PAVO_RECORD)).ok()?;
        let json: serde_json::Value = serde_json::from_str(&record).ok()?;
        return Some(pavo_label(&json));
    }
    let date = version.strip_prefix(PREFIX)?.get(..10)?;
    if date.len() == 10
        && date.as_bytes()[4] == b'-'
        && date.as_bytes()[7] == b'-'
        && date
            .bytes()
            .enumerate()
            .all(|(i, byte)| i == 4 || i == 7 || byte.is_ascii_digit())
    {
        Some(trf("Imported · {date}", &[("date", date)]))
    } else {
        None
    }
}

/// The upstream release identifier recorded in an installed PavoHorizon folder.
/// Older in-place installations have no release tag and are offered an update once.
pub fn pavo_release_tag(version: &str) -> Option<String> {
    let record = fs::read_to_string(backend::version_dir(version).join(PAVO_RECORD)).ok()?;
    serde_json::from_str::<serde_json::Value>(&record).ok()?["release_tag"]
        .as_str()
        .map(str::to_owned)
}

/// During an automatic update, keep an explicitly selected older versioned build active if it is
/// still installed. A manual version choice, or a missing selection, selects the newly installed
/// release instead.
pub fn preserve_selected_pavo_version(
    selected: Option<&str>,
    installed: &[String],
    automatic_update: bool,
) -> bool {
    automatic_update
        && selected.is_some_and(|selected| {
            selected.starts_with("client@") && installed.iter().any(|tag| tag == selected)
        })
}

/// The game version whose files an installed PavoHorizon client is based on.
pub fn pavo_base(version: &str) -> Option<String> {
    let record = fs::read_to_string(backend::version_dir(version).join(PAVO_RECORD)).ok()?;
    pavo_base_from_record(&record)
}

fn pavo_base_from_record(record: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(record).ok()?["base"]
        .as_str()
        .map(str::to_owned)
}

/// What an imported build was made from: its `imported.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// The release or Nightly whose game files it plays with.
    pub base: String,
    /// The file the player picked.
    pub file: String,
}

/// What installed imported build `version` was made from; None for any other version.
pub fn about(version: &str) -> Option<About> {
    if !is_imported(version) {
        return None;
    }
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(backend::version_dir(version).join(RECORD)).ok()?)
            .ok()?;
    let field = |name: &str| json[name].as_str().map(str::to_owned);
    Some(About {
        base: field("base")?,
        file: field("file")?,
    })
}

/// The original game installation used by a player-imported client. PavoHorizon installs
/// are complete copies of the prepared base folder, so their source Nightly is not a runtime
/// dependency and need not be kept installed after the copy succeeds.
pub fn base_version(version: &str) -> Option<String> {
    about(version).map(|about| about.base)
}

/// Source versions needed by player-imported clients. PavoHorizon copies all carried-over game
/// files into its own version folder; keeping its original Nightly installed only makes that
/// unrelated Nightly appear in other launchers sharing the versions directory. None means at
/// least one player import has unreadable metadata, so callers must not prune from an incomplete
/// dependency list.
pub fn base_versions(installed: &[String]) -> Option<Vec<String>> {
    installed
        .iter()
        .filter(|version| is_imported(version) && !is_pavo(version))
        .map(|version| base_version(version))
        .collect()
}

/// A version Horizon published: a release or a Nightly.
fn official(version: &str) -> bool {
    backend::is_game_tag(version) || crate::nightly::date_of(version).is_some()
}

/// The installed version an import takes its game files from. An imported version may be
/// used as a base too, which lets a user import another client on top of an externally imported
/// Nightly without making Nightly part of the official install catalog.
fn base_for(
    installed: &[String],
    requested: Option<&str>,
    selected: Option<&str>,
) -> Result<String, String> {
    let usable = |v: &str| (official(v) || is_imported(v)) && installed.iter().any(|tag| tag == v);
    match requested {
        Some(base) if usable(base) => Ok(base.to_owned()),
        Some(base) => Err(format!("{base} is not an installed release or imported build.")),
        None => selected
            .filter(|version| usable(version))
            .map(str::to_owned)
            .or_else(|| native_mods::newest_installed(installed).cloned())
            .ok_or_else(|| {
                tr("Install or import a compatible game build first: an imported client needs its game files.")
                    .to_string()
            }),
    }
}

/// A prepared official or imported installation that can supply the game files for a
/// remotely published PavoHorizon build.
fn remote_base_for(
    installed: &[String],
    requested: Option<&str>,
    selected: Option<&str>,
) -> Result<String, String> {
    let usable = |version: &str| {
        (official(version) || is_imported(version))
            && installed.iter().any(|tag| tag == version)
            && backend::is_prepared(version)
    };
    match requested {
        Some(base) if usable(base) => Ok(base.to_owned()),
        Some(base) => Err(format!("{base} is not an installed, prepared game build.")),
        None => selected
            .filter(|version| usable(version))
            .map(str::to_owned)
            .or_else(|| installed.iter().find(|version| usable(version)).cloned())
            .ok_or_else(|| {
                tr("Install and prepare a release first: PavoHorizon needs its game files.")
                    .to_string()
            }),
    }
}

/// Installs the game program at `path` (or the one inside an archive there) as a new version on
/// the game files of `requested` (default: [`base_for`]), prepared from another version where it
/// can be, and selects it. Importing the same program again selects the version it made before.
pub fn import(path: &Path, requested: Option<&str>) -> Result<String, String> {
    import_inner(path, requested, false, None)
}

/// Imports the remotely published PavoHorizon client. If the same executable is already
/// installed, keep and select that copy even when its original base version differs.
pub fn import_remote(path: &Path, requested: Option<&str>) -> Result<String, String> {
    import_inner(path, requested, true, None)
}

/// Installs the complete PavoHorizon distribution as an independent version folder.
/// No signature or signing key is required; the download digest is checked before extraction.
pub fn import_pavo_remote(path: &Path, expected_sha256: &str) -> Result<String, String> {
    // Recheck the GitHub asset digest at the installation boundary. The temporary download
    // may have been replaced or modified after download_remote_release returned.
    verify_archive_sha256(path, expected_sha256)?;
    let release_tag = remote_tag_from_path(path)
        .ok_or("The downloaded PavoHorizon release has no valid client version.")?;
    install_pavo_package(path, &release_tag, expected_sha256)
}

fn verify_archive_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let size = fs::metadata(path)
        .map_err(|error| format!("Could not inspect the PavoHorizon package: {error}"))?
        .len();
    if size > MAX_PACKAGE_BYTES {
        return Err("PavoHorizon package exceeds the 4 GiB safety limit.".into());
    }
    let mut file = fs::File::open(path)
        .map_err(|error| format!("Could not read the PavoHorizon package: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| format!("Could not hash the PavoHorizon package: {error}"))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != expected {
        return Err(
            "The PavoHorizon package does not match the SHA-256 digest supplied by GitHub.".into(),
        );
    }
    Ok(())
}

/// Extracts the package without allowing absolute paths, parent traversal or oversized
/// entries. The package is staged in a private directory and is not visible as installed yet.
fn extract_pavo_package(archive_path: &Path, destination: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path).map_err(|e| format!("Could not open package: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid PavoHorizon ZIP: {e}"))?;
    if archive.len() > MAX_PACKAGE_ENTRIES {
        return Err(format!(
            "PavoHorizon package contains too many entries ({}; limit {MAX_PACKAGE_ENTRIES}).",
            archive.len()
        ));
    }
    let mut total = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Invalid package entry: {e}"))?;
        let entry_name = entry.name().map_or_else(
            |_| "<invalid entry name>".to_owned(),
            |name| name.into_owned(),
        );
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| format!("Unsafe path in PavoHorizon package: {entry_name}"))?;
        let reserved_staging_name = relative.components().count() == 1
            && relative.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .eq_ignore_ascii_case(".pavohorizon-package.zip")
            });
        if relative.as_os_str().is_empty()
            || reserved_staging_name
            || relative
                .components()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(format!(
                "Unsafe path in PavoHorizon package: {}",
                entry_name
            ));
        }
        let target = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target)
                .map_err(|e| format!("Could not create package directory: {e}"))?;
            continue;
        }
        if !entry.is_file() {
            return Err(format!(
                "Unsupported non-file entry in package: {}",
                entry_name
            ));
        }
        let size = entry.size();
        total = total
            .checked_add(size)
            .ok_or("PavoHorizon package size overflow.")?;
        if size > MAX_PACKAGE_BYTES || total > MAX_PACKAGE_BYTES {
            return Err("PavoHorizon package exceeds the 4 GiB safety limit.".into());
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create package directory: {e}"))?;
        }
        let mut output =
            fs::File::create(&target).map_err(|e| format!("Could not create package file: {e}"))?;
        let copied = std::io::copy(&mut entry, &mut output)
            .map_err(|e| format!("Could not extract {}: {e}", target.display()))?;
        if copied != size {
            return Err(format!("Truncated package entry: {}", target.display()));
        }
        output
            .flush()
            .map_err(|e| format!("Could not flush package file: {e}"))?;
    }
    Ok(())
}

/// Validates the extracted distribution before it can become an installed version.
fn validate_pavo_package(
    dir: &Path,
    release_tag: &str,
    ignore_prepared_runtime_data: bool,
) -> Result<serde_json::Value, String> {
    let metadata_path = dir.join("PavoHorizon-BUILD.json");
    let metadata: serde_json::Value = serde_json::from_slice(
        &fs::read(&metadata_path).map_err(|e| format!("Package metadata is missing: {e}"))?,
    )
    .map_err(|e| format!("Invalid PavoHorizon package metadata: {e}"))?;
    let expected_version = release_tag.strip_prefix("client@").unwrap_or_default();
    let commit = metadata["commit"].as_str().unwrap_or_default();
    if metadata["product"].as_str() != Some("PavoHorizon")
        || metadata["version"].as_str() != Some(expected_version)
        || metadata["platform"].as_str() != Some("windows")
        || metadata["architecture"].as_str() != Some("x86_64")
        || metadata["minecraft_version"].as_str() != Some(horizon_core::version::VERSION_ID)
        || commit.len() != 40
        || !commit.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(
            "PavoHorizon package metadata does not match this versioned Windows x64 release."
                .into(),
        );
    }
    for required in [
        "horizon-client.exe",
        "horizon-prepare.exe",
        "research-lock.json",
        "exporters/manifest.json",
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
        "crates/horizon-prepare/src/lib.rs",
        "tools/prepare_native_client.py",
        "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java",
    ] {
        if !dir.join(required).is_file() {
            return Err(format!(
                "PavoHorizon package is incomplete: missing {required}."
            ));
        }
    }
    // The package must carry the complete, source-matched exporter bytecode. The
    // installed launcher then needs only Mojang's normal Java runtime, never javac or Nightly.
    if !horizon_prepare::exporters::available(dir) {
        return Err(
            "PavoHorizon is missing its verified Java exporter bundle; this package cannot be prepared."
                .into(),
        );
    }
    let lock: serde_json::Value = serde_json::from_slice(
        &fs::read(dir.join("research-lock.json"))
            .map_err(|e| format!("Missing research lock: {e}"))?,
    )
    .map_err(|e| format!("Invalid research-lock.json: {e}"))?;
    if lock["minecraft"]["version"].as_str() != Some(horizon_core::version::VERSION_ID) {
        return Err("PavoHorizon package targets an unexpected Minecraft version.".into());
    }
    if contains_minecraft_jar(dir, ignore_prepared_runtime_data)? {
        return Err("The PavoHorizon package unexpectedly contains a Minecraft JAR.".into());
    }
    let client =
        fs::read(dir.join(CLIENT)).map_err(|e| format!("Could not read game client: {e}"))?;
    if !is_game(&client) || !is_windows_x64_pe(&client) {
        return Err(
            "The package's horizon-client.exe is not a valid PavoHorizon Windows x64 game.".into(),
        );
    }
    let preparer = fs::read(dir.join("horizon-prepare.exe"))
        .map_err(|e| format!("Could not read resource preparer: {e}"))?;
    if !is_windows_x64_pe(&preparer) {
        return Err("The package's horizon-prepare.exe is not a Windows x64 executable.".into());
    }
    Ok(metadata)
}

fn contains_minecraft_jar(dir: &Path, ignore_prepared_runtime_data: bool) -> Result<bool, String> {
    for entry in
        fs::read_dir(dir).map_err(|e| format!("Could not inspect package contents: {e}"))?
    {
        let entry = entry.map_err(|e| format!("Could not inspect package contents: {e}"))?;
        let path = entry.path();
        // A prepared installation stores the player's Mojang JARs and generated resources
        // under .local. Ignore that runtime-only directory only after the package was installed;
        // during extraction, a .local directory is still part of the archive and must be scanned.
        if ignore_prepared_runtime_data && path.file_name().is_some_and(|name| name == ".local") {
            continue;
        }
        if path.is_dir() {
            if contains_minecraft_jar(&path, ignore_prepared_runtime_data)? {
                return Ok(true);
            }
        } else if path
            .extension()
            .is_some_and(|extension| extension.to_string_lossy().eq_ignore_ascii_case("jar"))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_windows_x64_pe(bytes: &[u8]) -> bool {
    if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
        return false;
    }
    let offset = u32::from_le_bytes([bytes[0x3c], bytes[0x3d], bytes[0x3e], bytes[0x3f]]) as usize;
    offset.checked_add(6).is_some_and(|end| end <= bytes.len())
        && &bytes[offset..offset + 4] == b"PE\0\0"
        && u16::from_le_bytes([bytes[offset + 4], bytes[offset + 5]]) == 0x8664
}

/// Publishes the complete package into its immutable, versioned folder only after all checks pass.
fn install_pavo_package(
    path: &Path,
    release_tag: &str,
    expected_sha256: &str,
) -> Result<String, String> {
    let versions = backend::version_dir("");
    let tag = release_tag.to_owned();
    let destination = versions.join(&tag);
    let file_size = fs::metadata(path)
        .map_err(|e| format!("Could not inspect PavoHorizon package: {e}"))?
        .len();
    if file_size > MAX_PACKAGE_BYTES {
        return Err("PavoHorizon package exceeds the 4 GiB safety limit.".into());
    }
    let mut file =
        fs::File::open(path).map_err(|e| format!("Could not read PavoHorizon package: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|e| format!("Could not hash PavoHorizon package: {e}"))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    let archive_hash = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if archive_hash != expected_sha256 {
        return Err(
            "The PavoHorizon package changed before installation; its SHA-256 no longer matches GitHub."
                .into(),
        );
    }
    if destination.join(".installed").is_file() {
        let existing = fs::read_to_string(destination.join(PAVO_RECORD))
            .ok()
            .and_then(|record| serde_json::from_str::<serde_json::Value>(&record).ok());
        if existing
            .as_ref()
            .and_then(|record| record["sha256"].as_str())
            == Some(archive_hash.as_str())
        {
            // A matching archive hash alone does not prove the installed files stayed intact.
            // Revalidate the actual executables, pinned inputs and exporter bundle before reuse.
            validate_pavo_package(&destination, release_tag, true)?;
            // Selection belongs to the launcher UI, not the package installer.
            // This lets a player keep an explicitly selected imported version.
            return Ok(tag);
        }
        return Err(format!(
            "{tag} is already installed with different contents; published releases are immutable."
        ));
    }
    static INSTALLS: AtomicUsize = AtomicUsize::new(0);
    let staging_root = versions.join(".importing");
    fs::create_dir_all(&staging_root)
        .map_err(|e| format!("Could not create PavoHorizon staging directory: {e}"))?;
    // Never reuse a leftover staging folder from an interrupted installation. If a process ID
    // and counter happen to collide with an old folder, simply choose another suffix.
    let partial = loop {
        let suffix = INSTALLS.fetch_add(1, Ordering::Relaxed);
        let candidate = staging_root.join(format!("{}-{}-{suffix}", tag, std::process::id()));
        match fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create a fresh PavoHorizon staging directory: {error}"
                ));
            }
        }
    };
    let result = (|| -> Result<(), String> {
        // Extract only a private staged copy that independently matches the GitHub digest.
        // This prevents a replacement of the shared temporary download between hashing and ZIP
        // extraction from changing the bytes that are actually installed.
        let staged_archive = partial.join(".pavohorizon-package.zip");
        fs::copy(path, &staged_archive)
            .map_err(|e| format!("Could not stage verified PavoHorizon archive: {e}"))?;
        verify_archive_sha256(&staged_archive, expected_sha256)?;
        extract_pavo_package(&staged_archive, &partial)?;
        fs::remove_file(&staged_archive)
            .map_err(|e| format!("Could not remove staged PavoHorizon archive: {e}"))?;
        let metadata = validate_pavo_package(&partial, release_tag, false)?;
        let mut record = pavo_record(None, &archive_hash, release_tag);
        record["commit"] = metadata["commit"].clone();
        record["platform"] = metadata["platform"].clone();
        record["architecture"] = metadata["architecture"].clone();
        fs::write(partial.join(PAVO_RECORD), record.to_string())
            .map_err(|e| format!("Could not save PavoHorizon release metadata: {e}"))?;
        fs::write(partial.join(".installed"), "")
            .map_err(|e| format!("Could not mark PavoHorizon as installed: {e}"))?;
        fs::rename(&partial, &destination)
            .map_err(|e| format!("Could not publish installed PavoHorizon folder: {e}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result?;
    Ok(tag)
}

fn pavo_record(base: Option<&str>, sha256: &str, release_tag: &str) -> serde_json::Value {
    let display_version = release_tag.strip_prefix("client@").unwrap_or_default();
    serde_json::json!({
        "base": base,
        "file": REMOTE_ASSET,
        "sha256": sha256,
        "release_tag": release_tag,
        "display_version": display_version
    })
}

/// Official client tags use `client@` followed by a valid SemVer version.
fn is_versioned_client_tag(tag: &str) -> bool {
    tag.strip_prefix("client@")
        .and_then(|version| semver::Version::parse(version).ok())
        .is_some_and(|version| version.major < 1000)
}

/// Replaces the marker through a same-directory staging file, preserving the old complete
/// record if the new metadata cannot be committed.
fn write_pavo_record(dir: &Path, record: &serde_json::Value) -> Result<(), String> {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    );
    let marker = dir.join(PAVO_RECORD);
    let staged = dir.join(format!(".pavohorizon-record-{suffix}.tmp"));
    let backup = dir.join(format!(".pavohorizon-record-{suffix}.bak"));
    let result = (|| -> Result<(), String> {
        fs::write(&staged, record.to_string())
            .map_err(|e| format!("Could not stage PavoHorizon metadata: {e}"))?;
        let had_marker = marker.exists();
        if had_marker {
            fs::rename(&marker, &backup)
                .map_err(|e| format!("Could not preserve existing PavoHorizon metadata: {e}"))?;
        }
        if let Err(error) = fs::rename(&staged, &marker) {
            if had_marker {
                let _ = fs::rename(&backup, &marker);
            }
            return Err(format!("Could not commit PavoHorizon metadata: {error}"));
        }
        if had_marker {
            let _ = fs::remove_file(&backup);
        }
        Ok(())
    })();
    let _ = fs::remove_file(&staged);
    if result.is_ok() {
        let _ = fs::remove_file(&backup);
    }
    result
}

/// The download filename carries the exact release tag through preparation and installation.
fn remote_tag_from_path(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix("pavohorizon-")?.strip_suffix(".zip")?;
    let mut parts = stem.rsplitn(3, '-');
    let sequence = parts.next()?;
    let process = parts.next()?;
    let tag = parts.next()?;
    if sequence.is_empty()
        || process.is_empty()
        || !sequence.bytes().all(|b| b.is_ascii_digit())
        || !process.bytes().all(|b| b.is_ascii_digit())
        || !is_versioned_client_tag(tag)
    {
        return None;
    }
    Some(tag.to_owned())
}

fn import_inner(
    path: &Path,
    requested: Option<&str>,
    keep_existing: bool,
    pavo_release_tag: Option<&str>,
) -> Result<String, String> {
    let file = if keep_existing {
        REMOTE_ASSET.to_owned()
    } else {
        path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let program = read_program(path, &file)?;
    if !is_game(&program) {
        return Err(not_a_game(&file));
    }
    let selected = backend::Settings::load().selected;
    let installed = backend::installed();
    if keep_existing {
        let hash: String = Sha256::digest(&program)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let suffix = format!("-{}", &hash[..7]);
        if let Some(existing) = installed
            .iter()
            .find(|tag| is_imported(tag) && tag.ends_with(&suffix))
            .cloned()
        {
            if let Some(release_tag) = pavo_release_tag {
                let imported = about(&existing)
                    .ok_or("The installed PavoHorizon build has no import record.")?;
                let client = fs::read(backend::version_dir(&existing).join(CLIENT))
                    .map_err(|e| format!("Could not verify PavoHorizon: {e}"))?;
                let sha256: String = Sha256::digest(&client)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                let marker = pavo_record(Some(&imported.base), &sha256, release_tag);
                write_pavo_record(&backend::version_dir(&existing), &marker)?;
            }
            let mut settings = backend::Settings::load();
            settings.selected = Some(existing.clone());
            settings.save()?;
            return Ok(existing);
        }
    }
    let base = if keep_existing {
        remote_base_for(&installed, requested, selected.as_deref())?
    } else {
        base_for(&installed, requested, selected.as_deref())?
    };
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let marker = pavo_release_tag.map(|release_tag| {
        let sha256: String = Sha256::digest(&program)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        pavo_record(Some(&base), &sha256, release_tag)
    });
    let tag = install_in_with_pavo(
        &backend::version_dir(""),
        &base,
        &program,
        &file,
        &date,
        marker.as_ref(),
    )?;
    if !keep_existing {
        if let Some(made) = about(&tag).filter(|a| requested.is_some() && a.base != base) {
            return Err(format!(
                "{tag} is this program already, on the game files of {}: remove it to import it \
                 on {base}.",
                made.base
            ));
        }
    }
    backend::reuse_prepared_for(&tag);
    // Read again: the window may have saved other settings during the copy.
    let mut settings = backend::Settings::load();
    settings.selected = Some(tag.clone());
    settings.save()?;
    Ok(tag)
}

/// Replaces the executable inside an installed, prepared game version with the
/// published PavoHorizon client. The game files and version folder remain in place.
pub fn replace_remote(path: &Path, requested: Option<&str>) -> Result<String, String> {
    let program = read_program(path, REMOTE_ASSET)?;
    if !is_game(&program) {
        return Err(not_a_game(REMOTE_ASSET));
    }
    let installed = backend::installed();
    let selected = backend::Settings::load().selected;
    let base = remote_base_for(&installed, requested, selected.as_deref())?;
    let dir = backend::version_dir(&base);
    let client = dir.join(CLIENT);
    if !client.is_file() || !dir.join(".installed").is_file() {
        return Err(format!("{base} is missing its installed game executable."));
    }
    let hash: String = Sha256::digest(&program)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    static PAVO_REPLACEMENTS: AtomicUsize = AtomicUsize::new(0);
    let sequence = PAVO_REPLACEMENTS.fetch_add(1, Ordering::Relaxed);
    let suffix = format!("{}-{sequence}", std::process::id());
    let staged = dir.join(format!(".pavohorizon-{suffix}.tmp"));
    let backup = dir.join(format!(".pavohorizon-{suffix}.bak"));
    let marker = dir.join(PAVO_RECORD);
    let marker_staged = dir.join(format!(".pavohorizon-{suffix}.json"));
    let marker_backup = dir.join(format!(".pavohorizon-{suffix}.old.json"));
    let record = serde_json::json!({
        "base": base.as_str(),
        "file": REMOTE_ASSET,
        "sha256": hash
    });
    let result = (|| -> Result<(), String> {
        fs::write(&staged, &program).map_err(|e| format!("Could not stage PavoHorizon: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        fs::write(&marker_staged, record.to_string())
            .map_err(|e| format!("Could not stage PavoHorizon metadata: {e}"))?;
        let had_marker = marker.exists();
        if had_marker {
            fs::rename(&marker, &marker_backup)
                .map_err(|e| format!("Could not stage existing PavoHorizon metadata: {e}"))?;
        }
        if let Err(error) = fs::rename(&client, &backup) {
            if had_marker {
                let _ = fs::rename(&marker_backup, &marker);
            }
            return Err(format!(
                "Could not replace the existing game client (is the game running?): {error}"
            ));
        }
        if let Err(error) = fs::rename(&staged, &client) {
            let _ = fs::rename(&backup, &client);
            if had_marker {
                let _ = fs::rename(&marker_backup, &marker);
            }
            return Err(format!("Could not install the PavoHorizon client: {error}"));
        }
        if let Err(error) = fs::rename(&marker_staged, &marker) {
            let _ = fs::remove_file(&client);
            let _ = fs::rename(&backup, &client);
            if had_marker {
                let _ = fs::rename(&marker_backup, &marker);
            }
            return Err(format!("Could not save PavoHorizon metadata: {error}"));
        }
        let _ = fs::remove_file(backup);
        let _ = fs::remove_file(&marker_backup);
        Ok(())
    })();
    let _ = fs::remove_file(staged);
    let _ = fs::remove_file(marker_staged);
    if result.is_ok() {
        let _ = fs::remove_file(&marker_backup);
    }
    result?;
    let mut settings = backend::Settings::load();
    settings.selected = Some(base.clone());
    settings.save()?;
    Ok(base)
}

/// Whether `path` holds a game build this computer can run: the program itself,
/// or an archive with one inside ([`read_program`]).
///
/// The drop target asks before it calls a dropped file a build
/// (`import::what`), because a file with no extension could be anything.
/// [`import`] checks again and says precisely why a file is not one, so this
/// answers only yes or no. It reads the whole program, so it is asked last.
pub fn holds_game(path: &Path) -> bool {
    let file = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    read_program(path, &file).is_ok_and(|program| is_game(&program))
}

fn not_a_game(file: &str) -> String {
    trf(
        "{file} is not a Horizon game for this computer.",
        &[("file", file)],
    )
}

/// The program at `path`: the file itself when it is named as the game is (`horizon-client`,
/// "horizon-client (1).exe" as a browser saves a second copy), or from a zip or a .tar.gz, its
/// entry named as the game is on this platform (`CLIENT`), in any folder. A GitHub Actions
/// artifact is a zip around the release's own archive: one archive inside is looked into too.
/// The launcher and horizon-ctl carry the mod API mark too: the name tells them apart.
fn read_program(path: &Path, file: &str) -> Result<Vec<u8>, String> {
    let open = || fs::File::open(path).map_err(|e| format!("{file}: {e}"));
    let lower = file.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        return from_tar(open()?, file);
    }
    let zip = match zip::ZipArchive::new(open()?) {
        Ok(zip) => zip,
        // A download cut short, say.
        Err(e) if lower.ends_with(".zip") => return Err(format!("{file}: {e}")),
        Err(_) if !lower.starts_with("horizon-client") => return Err(not_a_game(file)),
        Err(_) => return read_at_most(open()?, file),
    };
    from_zip(zip, file, true)
}

fn holds_no_game(file: &str) -> String {
    trf(
        "{file} holds no {program}.",
        &[("file", file), ("program", CLIENT)],
    )
}

/// The game in `zip`, else (`nested`) in the first zip or .tar.gz it holds.
fn from_zip<R: Read + Seek>(
    mut zip: zip::ZipArchive<R>,
    file: &str,
    nested: bool,
) -> Result<Vec<u8>, String> {
    let mut inner = None;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| format!("{file}: {e}"))?;
        let name = entry
            .enclosed_name()
            .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_default();
        if !entry.is_file() {
            continue;
        }
        if name == CLIENT {
            return read_at_most(entry, file);
        }
        if nested
            && inner.is_none()
            && [".zip", ".tar.gz", ".tgz"]
                .iter()
                .any(|x| name.ends_with(x))
        {
            inner = Some((i, name));
        }
    }
    let Some((i, name)) = inner else {
        return Err(holds_no_game(file));
    };
    let entry = zip.by_index(i).map_err(|e| format!("{file}: {e}"))?;
    let archive = read_at_most(entry, file)?;
    if !name.ends_with(".zip") {
        return from_tar(&archive[..], file);
    }
    let zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| format!("{name}: {e}"))?;
    from_zip(zip, file, false)
}

/// The game in a .tar.gz (the Linux release's archive).
fn from_tar(from: impl Read, file: &str) -> Result<Vec<u8>, String> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(from));
    for entry in tar.entries().map_err(|e| format!("{file}: {e}"))? {
        let entry = entry.map_err(|e| format!("{file}: {e}"))?;
        let named = entry
            .path()
            .is_ok_and(|p| p.file_name() == Some(std::ffi::OsStr::new(CLIENT)));
        if named && entry.header().entry_type().is_file() {
            return read_at_most(entry, file);
        }
    }
    Err(holds_no_game(file))
}

/// All of `from`, refused past [`MAX_PROGRAM`] rather than cut off.
fn read_at_most(from: impl Read, file: &str) -> Result<Vec<u8>, String> {
    let mut program = Vec::new();
    from.take(MAX_PROGRAM + 1)
        .read_to_end(&mut program)
        .map_err(|e| format!("{file}: {e}"))?;
    if program.len() as u64 > MAX_PROGRAM {
        return Err(not_a_game(file));
    }
    Ok(program)
}

/// Whether `program` is a Horizon game for this computer: it starts as this platform's programs
/// do (PE on Windows, Mach-O on macOS, ELF elsewhere: a Linux build picked on Windows would
/// only fail to start) and carries the mod API mark every game since 0.2.69 does.
fn is_game(program: &[u8]) -> bool {
    let magic: &[&[u8]] = if cfg!(windows) {
        &[b"MZ"]
    } else if cfg!(target_os = "macos") {
        // 64-bit Mach-O, and a universal binary.
        &[&[0xcf, 0xfa, 0xed, 0xfe], &[0xca, 0xfe, 0xba, 0xbe]]
    } else {
        &[b"\x7fELF"]
    };
    magic.iter().any(|m| program.starts_with(m))
        && horizon_mods::api_level::read_mark(program).is_some()
}

/// Installs `program` in `versions` as a copy of installed version `base` with it in place of
/// `base`'s game, and returns its tag. Copied beside it and renamed when complete, as an
/// install is: an interrupted import is never installed.
fn install_in(
    versions: &Path,
    base: &str,
    program: &[u8],
    file: &str,
    date: &str,
) -> Result<String, String> {
    install_in_with_pavo(versions, base, program, file, date, None)
}

fn install_in_with_pavo(
    versions: &Path,
    base: &str,
    program: &[u8],
    file: &str,
    date: &str,
    pavo_record: Option<&serde_json::Value>,
) -> Result<String, String> {
    let sha256: String = Sha256::digest(program)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let short = &sha256[..7];
    // The same program imported on another day is the version made then.
    let made = fs::read_dir(versions)
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if !is_imported(&name)
                || !name.ends_with(&format!("-{short}"))
                || !e.path().join(".installed").exists()
            {
                return None;
            }
            let saved = fs::read_to_string(e.path().join(RECORD)).ok()?;
            let saved: serde_json::Value = serde_json::from_str(&saved).ok()?;
            (saved["sha256"].as_str() == Some(sha256.as_str())).then_some(name)
        });
    if let Some(tag) = made {
        return Ok(tag);
    }
    let tag = format!("{PREFIX}{date}-{short}");
    let dir = versions.join(&tag);
    // This call's own, where no version is listed (`backend::installed` reads the folders of
    // `versions` itself): the window and the CLI may import the same program at once.
    static IMPORTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = IMPORTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let partial = versions
        .join(".importing")
        .join(format!("{tag}-{}-{n}", std::process::id()));
    let record = serde_json::json!({ "base": base, "file": file, "sha256": sha256 });
    let made = fs::create_dir_all(&partial)
        .map_err(|e| e.to_string())
        .and_then(|()| native_mods::copy_base(&versions.join(base), &partial, Target::Client))
        .and_then(|()| {
            finish(&partial, &dir, program, &record, pavo_record).map_err(|e| e.to_string())
        });
    let _ = retried(|| fs::remove_dir_all(&partial).or_else(|_| gone(&partial)));
    if let Err(e) = made {
        return Err(trf("Could not import the build: {error}", &[("error", &e)]));
    }
    Ok(tag)
}

/// Puts `program`, its record and the installed mark into the copied folder `partial`, then
/// moves it into place as version `dir` in one step: no other call ever sees it half made, and a
/// version already there (the same program, imported meanwhile) stays.
fn finish(
    partial: &Path,
    dir: &Path,
    program: &[u8],
    record: &serde_json::Value,
    pavo_record: Option<&serde_json::Value>,
) -> std::io::Result<()> {
    fs::write(partial.join(CLIENT), program)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(partial.join(CLIENT), fs::Permissions::from_mode(0o755))?;
    }
    fs::write(partial.join(RECORD), record.to_string())?;
    if let Some(pavo_record) = pavo_record {
        fs::write(partial.join(PAVO_RECORD), pavo_record.to_string())?;
    }
    fs::write(partial.join(".installed"), "")?;
    retried(|| match fs::rename(partial, dir) {
        Err(_) if dir.join(".installed").exists() => {
            // A concurrent import of the same executable is harmless; a seven-digit tag
            // collision is not. Never report success for a different executable in that folder.
            let saved = fs::read_to_string(dir.join(RECORD))?;
            let saved: serde_json::Value = serde_json::from_str(&saved)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
            if saved["sha256"] == record["sha256"] {
                Ok(())
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "an imported version with the same short tag contains a different executable",
                ))
            }
        }
        Err(e) => {
            // No mark: not a version, but what a removal left while its game still ran.
            let _ = fs::remove_dir_all(dir);
            Err(e)
        }
        done => done,
    })
}

/// `step`, tried for a second: Windows refuses to rename or delete a folder while a scan still
/// holds a file just written in it (`backend::remove` waits the same).
fn retried(mut step: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut attempt = 1;
    loop {
        match step() {
            Err(_) if attempt < 5 => std::thread::sleep(std::time::Duration::from_millis(250)),
            done => return done,
        }
        attempt += 1;
    }
}

/// Ok when `path` is gone.
fn gone(path: &Path) -> std::io::Result<()> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(_) => Err(std::io::ErrorKind::DirectoryNotEmpty.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client_release_fixture() -> serde_json::Value {
        serde_json::json!({
            "tag_name": "client@1.0.0",
            "name": "PavoHorizon client@1.0.0",
            "draft": false,
            "prerelease": false,
            "published_at": "2026-12-04T00:20:16Z",
            "assets": [{
                "name": "PavoHorizon-client-windows-x64.zip",
                "browser_download_url": "https://github.com/ale5is/plataforma/releases/download/client%401.0.0/PavoHorizon-client-windows-x64.zip",
                "size": 33_972_057_u64,
                "digest": "sha256:41e3600bb2c4c5695693a0666ad238a2b48325a401a164c5dd3e97e496dd23f6"
            }]
        })
    }

    fn official_nightly_fixture() -> serde_json::Value {
        serde_json::json!({
            "tag_name": "nightly",
            "name": "Nightly 2026-12-13 · 7ec3f5b",
            "draft": false,
            "prerelease": true,
            "published_at": "2026-12-14T01:08:56Z",
            "target_commitish": "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
            "assets": [
                {
                    "name": UPSTREAM_NIGHTLY_ASSET,
                    "browser_download_url": "https://github.com/horizon-rust/horizon/releases/download/nightly/horizon-windows-x64.zip",
                    "size": 90_000_000_u64,
                    "digest": format!("sha256:{}", "a".repeat(64))
                },
                {
                    "name": UPSTREAM_SDK_ASSET,
                    "browser_download_url": "https://github.com/horizon-rust/horizon/releases/download/nightly/sdk.json",
                    "size": 65_000_u64,
                    "digest": format!("sha256:{}", "b".repeat(64))
                }
            ]
        })
    }

    #[test]
    fn official_nightly_requires_the_expected_signed_windows_archive_and_sdk() {
        let nightly = parse_official_nightly(&official_nightly_fixture()).unwrap();
        assert_eq!(nightly.version, "nightly-2026-12-13-7ec3f5b");
        assert_eq!(nightly.commit, "7ec3f5b46c2cd06bff377e8080bffef3e7edff19");
        assert_eq!(nightly.date, "2026-12-13");
        assert_eq!(nightly.time, "01:08");
        assert_eq!(nightly.size, 90_000_000);
        assert_eq!(nightly.sdk_size, 65_000);
        assert!(nightly.url.ends_with("/horizon-windows-x64.zip"));
        assert!(nightly.sdk_url.ends_with("/sdk.json"));
    }

    #[test]
    fn official_nightly_sdk_must_match_the_signed_commit_date_and_minecraft_version() {
        let sdk = serde_json::json!({
            "schema": 1,
            "build": {
                "commit": "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
                "game": horizon_core::version::VERSION_ID,
                "date": "2026-12-13"
            },
            "package_format": 6
        });
        let bytes = serde_json::to_vec(&sdk).unwrap();
        assert!(validate_official_sdk(
            &bytes,
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19"
        )
        .is_ok());

        let mut wrong_game = sdk.clone();
        wrong_game["build"]["game"] = serde_json::json!("26.4");
        assert!(validate_official_sdk(
            &serde_json::to_vec(&wrong_game).unwrap(),
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19"
        )
        .is_err());

        let mut wrong_commit = sdk.clone();
        wrong_commit["build"]["commit"] =
            serde_json::json!("0000000000000000000000000000000000000000");
        assert!(validate_official_sdk(
            &serde_json::to_vec(&wrong_commit).unwrap(),
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19"
        )
        .is_err());

        let mut wrong_date = sdk;
        wrong_date["build"]["date"] = serde_json::json!("2026-12-14");
        assert!(validate_official_sdk(
            &serde_json::to_vec(&wrong_date).unwrap(),
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19"
        )
        .is_err());
    }

    #[test]
    fn official_nightly_install_record_binds_both_signed_assets_to_the_version() {
        let record = serde_json::json!({
            "schema": 1,
            "repository": UPSTREAM_REPO,
            "version": "nightly-2026-12-13-7ec3f5b",
            "commit": "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
            "archive_sha256": "a".repeat(64),
            "sdk_sha256": "b".repeat(64),
            "signature": "SHA256SUMS.v2.sig"
        });
        assert!(official_nightly_record_matches(
            &record,
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
            &"a".repeat(64),
            &"b".repeat(64)
        ));
        assert!(!official_nightly_record_matches(
            &record,
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
            &"c".repeat(64),
            &"b".repeat(64)
        ));
        let mut wrong_signature = record;
        wrong_signature["signature"] = serde_json::json!("SHA256SUMS.sig");
        assert!(!official_nightly_record_matches(
            &wrong_signature,
            "nightly-2026-12-13-7ec3f5b",
            "7ec3f5b46c2cd06bff377e8080bffef3e7edff19",
            &"a".repeat(64),
            &"b".repeat(64)
        ));
    }

    #[test]
    fn official_nightly_rejects_untrusted_or_incomplete_release_metadata() {
        let mut release = official_nightly_fixture();
        release["tag_name"] = serde_json::json!("v0.2.99");
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["draft"] = serde_json::json!(true);
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["prerelease"] = serde_json::json!(false);
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["name"] = serde_json::json!("Nightly latest");
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["target_commitish"] = serde_json::json!("0000000000000000000000000000000000000000");
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["assets"][0]["browser_download_url"] =
            serde_json::json!("https://example.test/horizon-windows-x64.zip");
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["assets"][1]["digest"] = serde_json::json!("sha256:bad");
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        release["assets"][1]["size"] = serde_json::json!(MAX_UPSTREAM_SDK_BYTES + 1);
        assert!(parse_official_nightly(&release).is_err());

        let mut release = official_nightly_fixture();
        let _ = release["assets"].as_array_mut().unwrap().pop();
        assert!(parse_official_nightly(&release).is_err());
    }

    #[test]
    fn automatic_updates_preserve_a_still_installed_older_selection() {
        let installed = vec!["client@1.0.8".to_string(), "client@1.0.9".to_string()];
        assert!(preserve_selected_pavo_version(
            Some("client@1.0.8"),
            &installed,
            true
        ));
        assert!(!preserve_selected_pavo_version(
            Some("client@1.0.8"),
            &installed,
            false
        ));
        assert!(!preserve_selected_pavo_version(
            Some("client@1.0.7"),
            &installed,
            true
        ));
        assert!(!preserve_selected_pavo_version(None, &installed, true));
    }

    #[test]
    fn versioned_client_release_parses_numeric_metadata() {
        let release = parse_remote_release(&client_release_fixture()).unwrap();
        assert_eq!(release.tag, "client@1.0.0");
        assert_eq!(release.name, "PavoHorizon client@1.0.0");
        assert_eq!(release.size, 33_972_057);
        assert_eq!(
            release.sha256,
            "41e3600bb2c4c5695693a0666ad238a2b48325a401a164c5dd3e97e496dd23f6"
        );
    }

    #[test]
    fn versioned_client_releases_are_sorted_newest_first_and_ignore_the_legacy_alias() {
        let mut newest = client_release_fixture();
        newest["tag_name"] = serde_json::json!("client@1.0.3");
        newest["name"] = serde_json::json!("PavoHorizon client@1.0.3");
        newest["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://github.com/ale5is/plataforma/releases/download/client%401.0.3/PavoHorizon-client-windows-x64.zip"
        );
        let mut prerelease = newest.clone();
        prerelease["tag_name"] = serde_json::json!("client@1.0.4-rc.1");
        prerelease["name"] = serde_json::json!("PavoHorizon client@1.0.4-rc.1");
        prerelease["prerelease"] = serde_json::json!(true);
        prerelease["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://github.com/ale5is/plataforma/releases/download/client%401.0.4-rc.1/PavoHorizon-client-windows-x64.zip"
        );
        let mut legacy_alias = client_release_fixture();
        legacy_alias["tag_name"] = serde_json::json!("client");
        legacy_alias["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://github.com/ale5is/plataforma/releases/download/client/PavoHorizon-client-windows-x64.zip"
        );
        let releases = parse_remote_releases(&serde_json::json!([
            legacy_alias.clone(),
            prerelease,
            client_release_fixture(),
            newest
        ]))
        .unwrap();
        assert_eq!(
            releases
                .iter()
                .map(|release| release.tag.as_str())
                .collect::<Vec<_>>(),
            ["client@1.0.4-rc.1", "client@1.0.3", "client@1.0.0"]
        );
        assert!(releases[0].url.contains("/download/client%401.0.4-rc.1/"));
        assert!(releases[1].url.contains("/download/client%401.0.3/"));
        assert!(releases[2].url.contains("/download/client%401.0.0/"));
        assert!(parse_remote_release(&legacy_alias).is_err());
        assert!(parse_remote_releases(&serde_json::json!([legacy_alias])).is_err());
    }

    #[test]
    fn versioned_client_release_rejects_wrong_tag_and_draft_but_ignores_channel_flag() {
        let mut release = client_release_fixture();
        release["tag_name"] = serde_json::json!("client@1.0.1");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["draft"] = serde_json::json!(true);
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["prerelease"] = serde_json::json!(true);
        assert_eq!(parse_remote_release(&release).unwrap().tag, "client@1.0.0");
    }

    #[test]
    fn versioned_client_release_rejects_invalid_title_asset_digest_and_size() {
        let mut release = client_release_fixture();
        release["name"] = serde_json::json!("PavoHorizon client@nightly");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["name"] = serde_json::json!("Other client@1.0.0");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["name"] = serde_json::json!("PavoHorizon client@1000.0.0");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["name"] = serde_json::json!("PavoHorizon-windows-x64.zip");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["browser_download_url"] =
            serde_json::json!("https://example.test/PavoHorizon-client-windows-x64.zip");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["digest"] = serde_json::json!("sha256:bad");
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["size"] = serde_json::json!(0);
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["size"] = serde_json::json!(MAX_PACKAGE_BYTES + 1);
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["assets"][0]["name"] = serde_json::json!(REMOTE_ASSET);
        release["assets"]
            .as_array_mut()
            .unwrap()
            .push(client_release_fixture()["assets"][0].clone());
        assert!(parse_remote_release(&release).is_err());

        let mut release = client_release_fixture();
        release["name"] = serde_json::json!("PavoHorizon client@1.18446744073709551616.0");
        assert!(parse_remote_release(&release).is_err());
    }

    #[test]
    fn imported_versions_list_includes_external_game_releases() {
        assert!(is_visible_imported_version("imported-20261202-abcdef0"));
        assert!(is_visible_imported_version("v0.2.97"));
        assert!(is_visible_imported_version("nightly-2026-12-01-abcdef0"));
        assert!(!is_visible_imported_version("launcher@1.2.3"));
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("horizon-import-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// The entries of `dir`, the copies' own `.importing` left out.
    fn listed(dir: &Path) -> usize {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != ".importing")
            .count()
    }

    /// A program as this platform's are, carrying the mod API mark the game's do.
    fn program(body: &[u8]) -> Vec<u8> {
        let magic: &[u8] = if cfg!(windows) {
            b"MZ"
        } else if cfg!(target_os = "macos") {
            &[0xcf, 0xfa, 0xed, 0xfe]
        } else {
            b"\x7fELF"
        };
        [magic, body, &horizon_mods::api_level::MARK[..]].concat()
    }

    #[test]
    fn imported_versions_exclude_pavohorizon_and_native_builds() {
        let imported = "imported-2026-12-01-abcdef0";
        assert!(visible_imported_version(imported, false, false));
        assert!(!visible_imported_version(imported, true, false));
        assert!(!visible_imported_version(imported, false, true));
        assert!(visible_imported_version("v0.2.97", false, false));
        assert!(visible_imported_version(
            "nightly-2026-12-01-abcdef0",
            false,
            false
        ));
    }

    #[test]
    fn play_picker_includes_official_nightly_and_local_imports() {
        assert!(is_home_picker_version("nightly-2026-12-13-7ec3f5b"));
        assert!(is_home_picker_version("imported-2026-12-01-abcdef0"));
        assert!(!is_home_picker_version("v0.2.97"));
        assert!(!is_home_picker_version("launcher@1.4.5"));
    }

    #[test]
    fn official_pavo_labels_preserve_the_exact_client_release_tag() {
        assert_eq!(
            pavo_label(&serde_json::json!({
                "release_tag": "client@1.0.14",
                "display_version": "1.0.14"
            })),
            "client@1.0.14"
        );
        // Older PavoHorizon folders without a versioned client tag keep their legacy label.
        assert_eq!(
            pavo_label(&serde_json::json!({
                "release_tag": "build-2026-12-01",
                "display_version": "1.0"
            })),
            "PavoHorizon 1.0"
        );
    }

    #[test]
    fn pavo_metadata_is_staged_before_an_imported_version_is_published() {
        let root = dir("pavo-staged");
        let partial = root.join(".importing/partial");
        let installed = root.join("imported-2026-12-01-abcdef0");
        fs::create_dir_all(&partial).unwrap();
        let program = program(b"pavo client");
        let imported = serde_json::json!({
            "base": "v0.2.97",
            "file": REMOTE_ASSET,
            "sha256": "client-hash"
        });
        let pavo = pavo_record(Some("v0.2.97"), "client-hash", "build-2026-12-01");
        finish(&partial, &installed, &program, &imported, Some(&pavo)).unwrap();
        assert!(installed.join(".installed").is_file());
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(installed.join(PAVO_RECORD)).unwrap())
                .unwrap();
        assert_eq!(saved["release_tag"], "build-2026-12-01");
        assert_eq!(fs::read(installed.join(CLIENT)).unwrap(), program);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pavo_base_is_read_from_its_installation_record() {
        let record = serde_json::json!({
            "base": "nightly-2026-11-30-abcdef0",
            "file": REMOTE_ASSET,
            "sha256": "client-hash"
        });
        assert_eq!(
            pavo_base_from_record(&record.to_string()).as_deref(),
            Some("nightly-2026-11-30-abcdef0")
        );
        assert_eq!(pavo_base_from_record("{}"), None);
    }

    #[test]
    fn pavo_metadata_updates_replace_the_complete_record() {
        let root = dir("pavo-record-update");
        let first = pavo_record(Some("v0.2.97"), "old-hash", "build-old");
        let second = pavo_record(Some("v0.2.97"), "new-hash", "build-new");
        write_pavo_record(&root, &first).unwrap();
        write_pavo_record(&root, &second).unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(PAVO_RECORD)).unwrap()).unwrap();
        assert_eq!(saved["release_tag"], "build-new");
        assert_eq!(saved["sha256"], "new-hash");
        assert_eq!(
            fs::read_dir(&root)
                .unwrap()
                .flatten()
                .filter(|entry| entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".pavohorizon-record-"))
                .count(),
            0
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_import_is_its_own_version_on_its_bases_game_files() {
        let versions = dir("install");
        let base = versions.join("nightly-2026-11-01-c9d474d");
        fs::create_dir_all(base.join(".local/horizon-client/26.4.1")).unwrap();
        fs::write(
            base.join(".local/horizon-client/26.4.1/horizon-resources.json"),
            b"{}",
        )
        .unwrap();
        fs::write(base.join("research-lock.json"), b"lock").unwrap();
        fs::write(base.join(CLIENT), b"signed").unwrap();
        fs::write(base.join(".installed"), b"").unwrap();
        fs::create_dir_all(base.join("Horizon.app")).unwrap();
        let built = program(b"fork build");
        let tag = install_in(
            &versions,
            "nightly-2026-11-01-c9d474d",
            &built,
            CLIENT,
            "2026-11-01",
        )
        .unwrap();
        assert!(
            tag.starts_with("imported-2026-11-01-") && tag.len() == 27,
            "{tag}"
        );
        assert!(is_imported(&tag) && !official(&tag));
        assert_eq!(label(&tag).as_deref(), Some("Imported · 2026-11-01"));
        let dir = versions.join(&tag);
        assert_eq!(fs::read(dir.join(CLIENT)).unwrap(), built);
        assert_eq!(fs::read(base.join(CLIENT)).unwrap(), b"signed");
        assert!(dir.join(".installed").is_file());
        assert!(dir
            .join(".local/horizon-client/26.4.1/horizon-resources.json")
            .is_file());
        assert_eq!(fs::read(dir.join("research-lock.json")).unwrap(), b"lock");
        // The macOS app is made again from the imported program (game_app.rs).
        assert!(!dir.join("Horizon.app").exists());
        let record: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join(RECORD)).unwrap()).unwrap();
        assert_eq!(record["base"], "nightly-2026-11-01-c9d474d");
        // The same program again is the same version, left as it is.
        let again = install_in(
            &versions,
            "nightly-2026-11-01-c9d474d",
            &built,
            "x",
            "2026-11-02",
        );
        assert_eq!(again.unwrap(), tag);
        assert_eq!(listed(&versions), 2);
        let _ = fs::remove_dir_all(versions);
    }

    #[test]
    fn import_tag_collision_never_reuses_a_different_executable() {
        let root = dir("import-tag-collision");
        let partial = root.join(".importing/partial");
        let installed = root.join("imported-2026-12-01-abcdef0");
        fs::create_dir_all(&partial).unwrap();
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join(".installed"), "").unwrap();
        fs::write(
            installed.join(RECORD),
            serde_json::json!({ "sha256": "different-executable" }).to_string(),
        )
        .unwrap();
        let program = program(b"new executable");
        let record = serde_json::json!({ "sha256": "new-executable" });
        assert!(finish(&partial, &installed, &program, &record, None).is_err());
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(installed.join(RECORD)).unwrap()).unwrap();
        assert_eq!(saved["sha256"], "different-executable");
        assert!(installed.join(".installed").is_file());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_failed_import_leaves_nothing_behind() {
        let versions = dir("failed");
        // A folder from an import that never finished is not that program's version.
        let built = program(b"build");
        let unfinished = install_in(&versions, "v0.2.95", &built, CLIENT, "2026-10-01");
        assert!(unfinished.is_err(), "no base to copy");
        assert_eq!(listed(&versions), 0);
        assert_eq!(listed(&versions.join(".importing")), 0);
        let short: String = Sha256::digest(&built)[..4]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        fs::create_dir_all(versions.join(format!("imported-2026-10-01-{}", &short[..7]))).unwrap();
        assert!(install_in(&versions, "v0.2.95", &built, CLIENT, "2026-10-02").is_err());
        // What a removal left while its game ran (no mark) gives way to the import.
        fs::create_dir_all(versions.join("v0.2.95")).unwrap();
        fs::write(versions.join("v0.2.95/research-lock.json"), b"lock").unwrap();
        let left = versions.join(format!("imported-2026-10-01-{}", &short[..7]));
        fs::write(left.join(CLIENT), b"old").unwrap();
        let tag = install_in(&versions, "v0.2.95", &built, CLIENT, "2026-10-01").unwrap();
        assert_eq!(versions.join(tag), left);
        assert_eq!(fs::read(left.join(CLIENT)).unwrap(), built);
        assert!(left.join(".installed").is_file());
        let _ = fs::remove_dir_all(versions);
    }

    #[test]
    fn only_a_horizon_game_for_this_computer_is_imported() {
        assert!(is_game(&program(b"")));
        // Another program of this platform, without the game's mark.
        assert!(!is_game(&program(b"")[..program(b"").len() - 27]));
        let other = if cfg!(windows) {
            &b"\x7fELF"[..]
        } else {
            &b"MZ"[..]
        };
        assert!(!is_game(
            &[other, &horizon_mods::api_level::MARK[..]].concat()
        ));
        let d = dir("zip");
        let zip_path = d.join("horizon-client-windows-x86_64.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&zip_path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("README.md", options).unwrap();
        std::io::Write::write_all(&mut zip, b"notes").unwrap();
        zip.start_file(format!("horizon/{CLIENT}"), options)
            .unwrap();
        std::io::Write::write_all(&mut zip, &program(b"zipped")).unwrap();
        zip.finish().unwrap();
        assert_eq!(
            read_program(&zip_path, "a.zip").unwrap(),
            program(b"zipped")
        );
        let name = "horizon-client (1)";
        let plain = d.join(name);
        fs::write(&plain, program(b"plain")).unwrap();
        assert_eq!(read_program(&plain, name).unwrap(), program(b"plain"));
        // The launcher carries the mark too.
        let launcher = d.join("horizon-launcher");
        fs::write(&launcher, program(b"launcher")).unwrap();
        assert!(read_program(&launcher, "horizon-launcher").is_err());
        let empty = d.join("empty.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&empty).unwrap());
        zip.start_file("README.md", options).unwrap();
        zip.finish().unwrap();
        assert!(read_program(&empty, "empty.zip").is_err());
        let _ = fs::remove_dir_all(d);
    }

    /// An Actions artifact: a zip around the release's own archive, a zip (Windows, macOS) or a
    /// .tar.gz (Linux) with the game in its top folder.
    #[test]
    fn the_game_is_found_inside_an_actions_artifact() {
        use std::io::Write;
        let d = dir("artifact");
        let options = zip::write::SimpleFileOptions::default();
        let mut inner = zip::ZipWriter::new(Cursor::new(Vec::new()));
        inner
            .start_file(format!("horizon-windows-x64/{CLIENT}"), options)
            .unwrap();
        inner.write_all(&program(b"inner zip")).unwrap();
        let inner = inner.finish().unwrap().into_inner();
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let game = program(b"inner tar");
        let mut header = tar::Header::new_gnu();
        header.set_size(game.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(
            &mut header,
            format!("horizon-linux-x86_64/{CLIENT}"),
            &game[..],
        )
        .unwrap();
        let tar = tar.into_inner().unwrap().finish().unwrap();
        for (archive, bytes, body) in [
            ("horizon-windows-x64.zip", inner, &b"inner zip"[..]),
            (
                "horizon-linux-x86_64.tar.gz",
                tar.clone(),
                &b"inner tar"[..],
            ),
        ] {
            let artifact = d.join("artifact.zip");
            let mut zip = zip::ZipWriter::new(fs::File::create(&artifact).unwrap());
            zip.start_file(archive, options).unwrap();
            zip.write_all(&bytes).unwrap();
            zip.finish().unwrap();
            assert_eq!(
                read_program(&artifact, "artifact.zip").unwrap(),
                program(body)
            );
        }
        let plain_tar = d.join("horizon-linux-x86_64.tar.gz");
        fs::write(&plain_tar, &tar).unwrap();
        let name = "horizon-linux-x86_64.tar.gz";
        assert_eq!(read_program(&plain_tar, name).unwrap(), game);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn the_base_is_the_selected_release_or_the_newest_one() {
        let installed = [
            "nightly-2026-11-01-c9d474d".to_string(),
            "v0.2.95".to_string(),
            "native-c9d474d-0123456789ab".to_string(),
            "imported-2026-10-31-abcdef0".to_string(),
        ];
        let newest = Ok("nightly-2026-11-01-c9d474d".to_string());
        assert_eq!(
            base_for(&installed, None, Some("v0.2.95")),
            Ok("v0.2.95".to_string())
        );
        for selected in [None, Some("v0.1.0")] {
            assert_eq!(base_for(&installed, None, selected), newest);
        }
        assert_eq!(
            base_for(&installed, None, Some("imported-2026-10-31-abcdef0")),
            Ok("imported-2026-10-31-abcdef0".to_string())
        );
        assert!(base_for(&installed[2..], None, None).is_err());
        // --version: an installed release, external Nightly or explicit import may be a base.
        let asked = |base| base_for(&installed, Some(base), Some("v0.2.95"));
        assert_eq!(asked("nightly-2026-11-01-c9d474d"), newest);
        assert_eq!(
            asked("imported-2026-10-31-abcdef0"),
            Ok("imported-2026-10-31-abcdef0".to_string())
        );
        for base in ["v0.1.0", "native-c9d474d-0123456789ab"] {
            assert!(asked(base).is_err(), "{base}");
        }
    }
    #[test]
    fn externally_installed_nightlies_are_visible_only_in_imported_versions() {
        assert!(is_visible_imported_version("nightly-2026-11-30-1234567"));
        assert!(is_visible_imported_version("v0.2.97"));
        assert!(is_visible_imported_version("imported-2026-11-30-abcdef0"));
        assert!(!is_visible_imported_version("launcher@1.0.0"));
        assert!(!is_visible_imported_version("native-abcdef0-0123456789ab"));
        assert!(!visible_imported_version(
            "nightly-2026-11-30-1234567",
            true,
            false
        ));
        assert!(!visible_imported_version(
            "nightly-2026-11-30-1234567",
            false,
            true
        ));
    }

    #[test]
    fn only_semver_client_tags_are_official() {
        for tag in [
            "client@1.0.0",
            "client@2.3.14",
            "client@1.0.0-rc.1",
            "client@2.3.14+build.5",
        ] {
            assert!(is_versioned_client_tag(tag), "{tag}");
        }
        for tag in [
            "client",
            "client-build-12345",
            "build-2026-12-01",
            "client@1.0",
            "client@01.0.0",
            "client@1.0.0.1",
            "client@999999999999999999999999999999999999.0.0",
            "client@1.0.0-",
        ] {
            assert!(!is_versioned_client_tag(tag), "{tag}");
        }
    }

    #[test]
    fn official_client_release_requires_its_exact_versioned_tag() {
        let release = client_release_fixture();
        let parsed = parse_remote_release(&release).unwrap();
        assert_eq!(parsed.tag, "client@1.0.0");

        let mut versioned_tag = release.clone();
        versioned_tag["tag_name"] = serde_json::json!("client@1.0.1");
        assert!(parse_remote_release(&versioned_tag).is_err());
        let mut legacy_alias = release;
        legacy_alias["tag_name"] = serde_json::json!("client");
        legacy_alias["assets"][0]["browser_download_url"] = serde_json::json!(
            "https://github.com/ale5is/plataforma/releases/download/client/PavoHorizon-client-windows-x64.zip"
        );
        assert!(parse_remote_release(&legacy_alias).is_err());
    }

    #[test]
    fn remote_install_rejects_a_modified_download_before_opening_the_archive() {
        let root = dir("modified-client-download");
        let archive = root.join("pavohorizon-client@1.0.0-123-0.zip");
        fs::write(&archive, b"modified after download").unwrap();
        let error = import_pavo_remote(&archive, &"0".repeat(64)).unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn client_archive_digest_is_checked_again_before_installation() {
        let root = dir("client-archive-digest");
        let archive = root.join(REMOTE_ASSET);
        fs::write(&archive, b"trusted client package").unwrap();
        let expected = Sha256::digest(b"trusted client package")
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert!(verify_archive_sha256(&archive, &expected).is_ok());
        assert!(verify_archive_sha256(&archive, &"0".repeat(64)).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn package_jar_scan_distinguishes_downloaded_runtime_data_from_archive_contents() {
        let root = dir("pavo-package-jar-scan");
        let downloaded = root.join(".local/minecraft");
        fs::create_dir_all(&downloaded).unwrap();
        fs::write(downloaded.join("client.jar"), b"Mojang client").unwrap();

        // Before installation, even a JAR under .local is an archive payload and is rejected.
        assert!(contains_minecraft_jar(&root, false).unwrap());
        // After installation, Mojang's prepared runtime JARs are expected under .local.
        assert!(!contains_minecraft_jar(&root, true).unwrap());

        let mod_jar = root.join("mods/example.jar");
        fs::create_dir_all(mod_jar.parent().unwrap()).unwrap();
        fs::write(&mod_jar, b"external mod").unwrap();
        assert!(contains_minecraft_jar(&root, true).unwrap());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn remote_download_filename_keeps_the_full_release_tag() {
        assert_eq!(
            remote_tag_from_path(Path::new("pavohorizon-client@1.0.0-12345-3.zip")),
            Some("client@1.0.0".to_string())
        );
        assert_eq!(
            remote_tag_from_path(Path::new(
                "pavohorizon-client-build-47095582052-12345-2.zip"
            )),
            None
        );
        assert_eq!(
            remote_tag_from_path(Path::new("pavohorizon-build-2026-11-30-12345-2.zip")),
            None
        );
        assert_eq!(
            remote_tag_from_path(Path::new("pavohorizon-not-a-release-12345-2.zip")),
            None
        );
    }
}
