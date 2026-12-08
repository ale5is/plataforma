#!/usr/bin/env python3
"""Build and validate the source-only Pavo Chat .hnmod bundle."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import tomllib
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "native" / "pavo-chat"
MIXINS_REVISION = "e8cd0aa38cffef49cb2e088ef716baa107148c02"
GAME_VERSION = "26.3"
HOOKS_API = 412
MOD_ID = "pavo_chat"
MOD_VERSION = "0.1.0"


def fail(message: str) -> "NoReturn":
    raise SystemExit(f"package-pavo-chat: {message}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "dist" / "pavo-chat-0.1.0.hnmod")
    args = parser.parse_args()

    mixin_path = MOD / "horizon-mixin.toml"
    api_manifest = MOD / "api" / "Cargo.toml"
    mixin_bytes = mixin_path.read_bytes()
    mixin = tomllib.loads(mixin_bytes.decode("utf-8"))
    api = tomllib.loads(api_manifest.read_text(encoding="utf-8"))
    compatibility = mixin.get("compatibility", {})
    horizon_revision = compatibility.get("horizon_revision")
    if mixin.get("mod", {}).get("id") != MOD_ID:
        fail("horizon-mixin.toml has the wrong mod id")
    if mixin.get("mod", {}).get("version") != MOD_VERSION:
        fail("horizon-mixin.toml has the wrong mod version")
    if not isinstance(horizon_revision, str) or len(horizon_revision) != 40 or any(c not in "0123456789abcdef" for c in horizon_revision):
        fail("horizon_revision must be a pinned 40-character lowercase commit")
    dependency = api.get("dependencies", {}).get("horizon-client", {})
    if dependency.get("rev") != horizon_revision:
        fail("api/Cargo.toml horizon-client revision does not match horizon-mixin.toml")

    manifest = {
        "schema": 1,
        "id": MOD_ID,
        "version": MOD_VERSION,
        "game": GAME_VERSION,
        "horizon": horizon_revision,
        "mixins": MIXINS_REVISION,
        "hooks": HOOKS_API,
    }
    entries: dict[str, bytes] = {
        "horizon-native.json": (json.dumps(manifest, indent=2, sort_keys=True) + "\\n").encode(),
        f"mixins/{MOD_ID}/horizon-mixin.toml": mixin_bytes,
        f"mixins/{MOD_ID}/api/Cargo.toml": api_manifest.read_bytes(),
        f"mixins/{MOD_ID}/README.md": (MOD / "README.md").read_bytes(),
    }
    for source in sorted((MOD / "api" / "src").rglob("*.rs")):
        relative = source.relative_to(MOD / "api").as_posix()
        entries[f"mixins/{MOD_ID}/api/{relative}"] = source.read_bytes()

    for name in entries:
        path = PurePosixPath(name)
        if path.is_absolute() or any(part in ("", ".", "..") for part in path.parts) or "\\\\" in name or ":" in name:
            fail(f"unsafe archive path: {name}")
    if len(entries) > 512 or sum(map(len, entries.values())) > 64 * 1024 * 1024:
        fail("bundle exceeds Horizon's native source limits")

    output = args.output.resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = output.with_suffix(output.suffix + ".partial")
    with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, data in sorted(entries.items()):
            info = zipfile.ZipInfo(name)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data)
    temporary.replace(output)

    with zipfile.ZipFile(output, "r") as archive:
        names = set(archive.namelist())
        if names != set(entries):
            fail("archive contents differ from the validated source list")
        stored_manifest = json.loads(archive.read("horizon-native.json"))
        if stored_manifest != manifest:
            fail("native manifest round-trip mismatch")
        if archive.testzip() is not None:
            fail("ZIP CRC validation failed")

    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    sums = output.parent / "SHA256SUMS"
    sums.write_text(f"{digest}  {output.name}\\n", encoding="ascii")
    print(f"Created {output}")
    print(f"SHA256 {digest}")


if __name__ == "__main__":
    main()
