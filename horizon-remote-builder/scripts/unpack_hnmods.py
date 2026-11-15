#!/usr/bin/env python3
"""Safely unpack an outer upload ZIP and its nested native .hnmod/.hmod packages."""

from __future__ import annotations

import argparse
import json
import re
import shutil
import stat
import sys
import zipfile
from pathlib import Path, PurePosixPath
from tempfile import TemporaryDirectory
from typing import Iterable

MAX_OUTER_BYTES = 32 * 1024 * 1024
MAX_EXPANDED_BYTES = 160 * 1024 * 1024
MAX_NESTED_TOTAL_BYTES = 512 * 1024 * 1024
MAX_NESTED_TOTAL_ENTRIES = 8192
MAX_ENTRIES = 4096
MAX_MODS = 32
VALID_ID = re.compile(r"^[a-z0-9_]{1,64}$")


def safe_parts(name: str) -> tuple[str, ...]:
    if not name or "\x00" in name or "\\" in name or ":" in name:
        raise ValueError(f"unsafe archive path: {name!r}")
    path = PurePosixPath(name)
    if path.is_absolute() or any(part in ("", ".", "..") for part in path.parts):
        raise ValueError(f"unsafe archive path: {name!r}")
    return path.parts


def is_link(info: zipfile.ZipInfo) -> bool:
    mode = (info.external_attr >> 16) & 0xFFFF
    return stat.S_ISLNK(mode)


def checked_entries(archive: zipfile.ZipFile, expanded_limit: int) -> list[zipfile.ZipInfo]:
    entries = archive.infolist()
    if len(entries) > MAX_ENTRIES:
        raise ValueError("archive has too many entries")
    total = 0
    for info in entries:
        if info.is_dir():
            safe_parts(info.filename.rstrip("/"))
            continue
        safe_parts(info.filename)
        if is_link(info):
            raise ValueError(f"symbolic links are not accepted: {info.filename}")
        total += info.file_size
        if total > expanded_limit:
            raise ValueError("archive expands beyond the allowed size")
    return entries


def manifest_id(archive: zipfile.ZipFile, entries: list[zipfile.ZipInfo]) -> str:
    names = {info.filename.rstrip("/") for info in entries if not info.is_dir()}
    if "horizon-native.json" in names:
        try:
            value = json.loads(archive.read("horizon-native.json"))
            mod_id = value.get("id")
        except Exception as exc:
            raise ValueError(f"invalid horizon-native.json: {exc}") from exc
    elif "horizon-mixin.toml" in names:
        try:
            import tomllib
            value = tomllib.loads(archive.read("horizon-mixin.toml").decode("utf-8"))
            mod_id = value.get("mod", {}).get("id")
        except Exception as exc:
            raise ValueError(f"invalid horizon-mixin.toml: {exc}") from exc
    else:
        raise ValueError("a native .hnmod/.hmod package must contain horizon-native.json or horizon-mixin.toml")
    if not isinstance(mod_id, str) or not VALID_ID.fullmatch(mod_id):
        raise ValueError(f"invalid native mod id: {mod_id!r}")
    if "horizon-native.json" in names and f"mixins/{mod_id}/horizon-mixin.toml" not in names:
        raise ValueError(f"native package is missing mixins/{mod_id}/horizon-mixin.toml")
    return mod_id


def extract_checked(archive: zipfile.ZipFile, entries: Iterable[zipfile.ZipInfo], destination: Path) -> None:
    destination.mkdir(parents=True, exist_ok=True)
    root = destination.resolve()
    for info in entries:
        parts = safe_parts(info.filename.rstrip("/") if info.is_dir() else info.filename)
        target = destination.joinpath(*parts)
        resolved_parent = target.parent.resolve()
        if root != resolved_parent and root not in resolved_parent.parents:
            raise ValueError(f"archive path escapes destination: {info.filename}")
        if info.is_dir():
            target.mkdir(parents=True, exist_ok=True)
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        with archive.open(info) as source, target.open("xb") as output:
            shutil.copyfileobj(source, output)


def unpack_nested_packages(staging: Path) -> int:
    packages = sorted(
        path for path in staging.rglob("*")
        if path.is_file() and path.suffix.lower() in {".hnmod", ".hmod"}
    )
    if len(packages) > MAX_MODS:
        raise ValueError(f"too many native packages (maximum {MAX_MODS})")
    used_ids: set[str] = set()
    expanded_total = 0
    entry_total = 0
    for package in packages:
        if package.stat().st_size > MAX_OUTER_BYTES:
            raise ValueError(f"{package.name} is larger than the upload limit")
        try:
            with zipfile.ZipFile(package) as archive:
                entries = checked_entries(archive, MAX_EXPANDED_BYTES)
                expanded_total += sum(info.file_size for info in entries if not info.is_dir())
                entry_total += len(entries)
                if expanded_total > MAX_NESTED_TOTAL_BYTES:
                    raise ValueError("native packages expand beyond the aggregate 512 MiB limit")
                if entry_total > MAX_NESTED_TOTAL_ENTRIES:
                    raise ValueError("native packages contain too many aggregate entries")
                mod_id = manifest_id(archive, entries)
                if mod_id in used_ids or (staging / mod_id).exists():
                    raise ValueError(f"duplicate native mod id: {mod_id}")
                used_ids.add(mod_id)
                extract_checked(archive, entries, staging / mod_id)
        except zipfile.BadZipFile as exc:
            raise ValueError(f"{package.name} is not a valid native mod ZIP") from exc
        package.unlink()
    return len(packages)


def flatten_single_wrapper(staging: Path) -> Path:
    children = list(staging.iterdir())
    if len(children) != 1 or not children[0].is_dir():
        return staging
    candidate = children[0]
    if (candidate / "horizon-mixin.toml").is_file() or (candidate / "horizon-native.json").is_file():
        return candidate
    if any(
        (child / "horizon-mixin.toml").is_file() or (child / "horizon-native.json").is_file()
        for child in candidate.iterdir() if child.is_dir()
    ):
        return candidate
    return staging


def has_bundle(folder: Path) -> bool:
    if (folder / "horizon-mixin.toml").is_file() or (folder / "horizon-native.json").is_file():
        return True
    return any(
        (child / "horizon-mixin.toml").is_file() or (child / "horizon-native.json").is_file()
        for child in folder.iterdir() if child.is_dir()
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()

    if not args.archive.is_file():
        raise SystemExit(f"input archive not found: {args.archive}")
    if args.archive.stat().st_size > MAX_OUTER_BYTES:
        raise SystemExit("upload ZIP is larger than 32 MiB")
    if args.output.exists():
        raise SystemExit(f"output already exists: {args.output}")

    args.output.mkdir(parents=True)
    try:
        with TemporaryDirectory(prefix="horizon-mod-upload-") as temporary:
            staging = Path(temporary) / "input"
            staging.mkdir()
            try:
                with zipfile.ZipFile(args.archive) as archive:
                    entries = checked_entries(archive, MAX_EXPANDED_BYTES)
                    extract_checked(archive, entries, staging)
            except zipfile.BadZipFile as exc:
                raise ValueError("the uploaded file is not a valid ZIP") from exc

            package_count = unpack_nested_packages(staging)
            source = flatten_single_wrapper(staging)
            root_bundle = (source / "horizon-native.json").is_file() or (source / "horizon-mixin.toml").is_file()
            nested_bundles = [
                child for child in source.iterdir()
                if child.is_dir() and ((child / "horizon-native.json").is_file() or (child / "horizon-mixin.toml").is_file())
            ]
            if root_bundle and nested_bundles:
                raise ValueError("do not mix a root-level native bundle with nested bundles in one upload")
            if not has_bundle(source):
                raise ValueError(
                    "no native mod found; provide .hnmod/.hmod packages with native manifests "
                    "or folders containing horizon-mixin.toml / horizon-native.json. Content-only .hmod packages are not compiled."
                )
            shutil.copytree(source, args.output, dirs_exist_ok=True)

        print(f"Prepared native mod input ({package_count} native package(s)).")
        return 0
    except Exception as exc:
        shutil.rmtree(args.output, ignore_errors=True)
        print(f"Input rejected: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
