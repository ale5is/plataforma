//! Content files that ship beside a native bundle, kept in the exact build that uses them.
use super::*;

fn bundle_root(bundle: &Bundle) -> &Path {
    bundle
        .dir
        .parent()
        .and_then(Path::parent)
        .filter(|root| {
            root.join(NATIVE_MANIFEST).is_file()
                && bundle.dir == root.join("mixins").join(&bundle.id)
        })
        .unwrap_or(&bundle.dir)
}

pub(super) fn content_files(bundle: &Bundle) -> Result<Vec<(String, PathBuf)>, String> {
    let root = bundle_root(bundle);
    if !root.join(horizon_mods::manifest::MANIFEST).is_file() {
        return Ok(Vec::new());
    }
    let package = horizon_mods::Package::read(root)?;
    if package.manifest.id != bundle.id {
        return Err(tr("Native and content mod ids differ.").into());
    }
    let content = horizon_mods::Content::read(root, &package.manifest)?;
    Ok(std::iter::once(horizon_mods::manifest::MANIFEST.to_owned())
        .chain(content.files)
        .map(|name| {
            let path = root.join(&name);
            (name, path)
        })
        .collect())
}

pub(super) fn build_files(bundle: &Bundle) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = bundle_files(bundle)?;
    files.extend(content_files(bundle)?);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Content is copied into this exact build, never read from a later installed mod update.
pub(super) fn install_content(mods: &[Bundle], version: &Path) -> Result<(), String> {
    for bundle in mods {
        for (name, path) in content_files(bundle)? {
            let to = version.join("native-content").join(&bundle.id).join(name);
            fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::copy(path, to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub(super) fn mod_hash(bundle: &Bundle) -> Result<String, String> {
    let mut hash = Sha256::new();
    for (name, path) in build_files(bundle)? {
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        hash.update(name.as_bytes());
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    Ok(hash.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
