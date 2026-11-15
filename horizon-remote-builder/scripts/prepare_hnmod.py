#!/usr/bin/env python3
from pathlib import Path, PurePosixPath
import shutil
import stat
import sys
import zipfile

MAX_FILES = 512
MAX_UNPACKED = 64 * 1024 * 1024
MAX_FILE = 32 * 1024 * 1024
ARCHIVES = {".hnmod", ".hmod"}

def has_manifest(path: Path) -> bool:
    return (
        (path / "horizon-native.json").is_file()
        and (path / "mixins").is_dir()
    ) or (path / "horizon-mixin.toml").is_file()

def safe_extract(archive: Path, destination: Path) -> None:
    if not zipfile.is_zipfile(archive):
        raise ValueError(f"{archive.name} is not a ZIP mod package")
    destination.mkdir(parents=True, exist_ok=False)
    with zipfile.ZipFile(archive) as zf:
        entries = [item for item in zf.infolist() if not item.is_dir()]
        if len(entries) == 0 or len(entries) > MAX_FILES:
            raise ValueError(f"{archive.name}: invalid file count ({len(entries)})")
        total = sum(item.file_size for item in entries)
        if total > MAX_UNPACKED:
            raise ValueError(f"{archive.name}: uncompressed size exceeds 64 MiB")
        seen = set()
        for item in zf.infolist():
            raw = item.filename
            if not raw or "\\" in raw or raw.startswith("/"):
                raise ValueError(f"{archive.name}: unsafe path {raw!r}")
            rel = PurePosixPath(raw)
            if rel.is_absolute() or any(part in ("", ".", "..") for part in rel.parts):
                raise ValueError(f"{archive.name}: unsafe path {raw!r}")
            if any(":" in part for part in rel.parts):
                raise ValueError(f"{archive.name}: drive-qualified path {raw!r}")
            key = str(rel).casefold()
            if key in seen:
                raise ValueError(f"{archive.name}: duplicate path {raw!r}")
            seen.add(key)
            mode = (item.external_attr >> 16) & 0o170000
            if mode and mode != stat.S_IFREG and mode != stat.S_IFDIR:
                raise ValueError(f"{archive.name}: special file is not allowed: {raw!r}")
            if item.file_size > MAX_FILE:
                raise ValueError(f"{archive.name}: file too large: {raw!r}")
            target = destination.joinpath(*rel.parts)
            if item.is_dir():
                target.mkdir(parents=True, exist_ok=True)
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            with zf.open(item, "r") as source, target.open("xb") as output:
                shutil.copyfileobj(source, output)
    if not has_bundle_at_one_level(destination):
        shutil.rmtree(destination, ignore_errors=True)
        raise ValueError(
            f"{archive.name}: no native manifest found; content-only .hmod packages cannot be compiled"
        )

def has_bundle_at_one_level(root: Path) -> bool:
    if has_manifest(root):
        return True
    return any(child.is_dir() and has_manifest(child) for child in root.iterdir())

def copy_tree_safe(source: Path, destination: Path) -> None:
    if destination.exists():
        raise ValueError(f"destination already exists: {destination}")
    for item in source.rglob("*"):
        if item.is_symlink():
            raise ValueError(f"symbolic links are not allowed: {item}")
    shutil.copytree(source, destination)

def prepare(source: Path, destination: Path) -> None:
    if destination.exists():
        raise ValueError(f"destination already exists: {destination}")
    if source.is_file():
        if source.suffix.lower() not in ARCHIVES:
            raise ValueError("expected a .hnmod or .hmod package")
        safe_extract(source, destination)
        return
    if not source.is_dir():
        raise ValueError(f"mod input does not exist: {source}")

    if has_manifest(source):
        copy_tree_safe(source, destination)
        return

    archives = sorted(
        item for item in source.iterdir()
        if item.is_file() and item.suffix.lower() in ARCHIVES
    )
    bundles = sorted(
        item for item in source.iterdir()
        if item.is_dir() and has_manifest(item)
    )
    if archives or bundles:
        destination.mkdir(parents=True)
        for archive in archives:
            safe_extract(archive, destination / archive.stem)
        for bundle in bundles:
            copy_tree_safe(bundle, destination / bundle.name)
        return

    if (source / "compatibility.json").is_file() and (source / "mixins").is_dir():
        raise ValueError(
            "registry source folder detected; package it with the repository's native/tools/native.py first"
        )
    raise ValueError(
        "no native bundle found; expected horizon-native.json plus mixins/, "
        "horizon-mixin.toml, or .hnmod/.hmod archives"
    )

def main() -> int:
    if len(sys.argv) != 3:
        raise SystemExit("usage: prepare_hnmod.py <mod-file-or-folder> <destination>")
    source = Path(sys.argv[1]).resolve()
    destination = Path(sys.argv[2]).resolve()
    prepare(source, destination)
    print(f"Prepared native mod input: {destination}")
    return 0

if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        raise SystemExit(1)
