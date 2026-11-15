#!/usr/bin/env python3
import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import shutil
import zipfile

LAUNCHER_COMMIT = "8a1bf01e88d2d603ae565fe4d56ce4c6574cff5f"

def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()

def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("client_export", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--mod-repository", required=True)
    parser.add_argument("--mod-ref", required=True)
    parser.add_argument("--mod-path", required=True)
    args = parser.parse_args()

    source = args.client_export.resolve()
    destination = args.destination.resolve()
    metadata_path = source / "remote-build.json"
    client = source / "horizon-client.exe"
    if not metadata_path.is_file() or not client.is_file():
        raise SystemExit("client export is incomplete: remote-build.json or horizon-client.exe is missing")

    metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
    if metadata.get("target") != "client":
        raise SystemExit("export target is not client")
    if metadata.get("os") != "windows" or metadata.get("architecture") != "x86_64":
        raise SystemExit("export is not a Windows x64 client build")
    version = metadata.get("version")
    if not isinstance(version, str) or not version or any(c in version for c in r'\/:*?"<>|'):
        raise SystemExit("invalid version tag in remote-build.json")

    metadata.update({
        "launcher_repository": "ale5is/plataforma",
        "launcher_commit": LAUNCHER_COMMIT,
        "mod_repository": args.mod_repository,
        "mod_ref": args.mod_ref,
        "mod_path": args.mod_path,
        "created_utc": datetime.now(timezone.utc).isoformat(),
        "artifact_format": 1,
    })
    metadata_path.write_text(
        json.dumps(metadata, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )

    destination.mkdir(parents=True, exist_ok=True)
    build_dir = destination / version
    if build_dir.exists():
        raise SystemExit(f"destination already contains {version}")
    for item in source.rglob("*"):
        if item.is_symlink():
            raise SystemExit(f"symlink in client export is not allowed: {item}")
    shutil.copytree(source, build_dir)

    sums = []
    for item in sorted(p for p in build_dir.rglob("*") if p.is_file()):
        relative = item.relative_to(build_dir).as_posix()
        sums.append(f"{digest(item)}  {relative}")
    (build_dir / "SHA256SUMS").write_text("\n".join(sums) + "\n", encoding="utf-8")

    readme = destination / "README-install.txt"
    readme.write_text(
        "Horizon native client build (Windows x64)\n\n"
        "1. Extract this ZIP.\n"
        "2. Open PowerShell in the extracted folder.\n"
        "3. Run: .\\install-remote-build.ps1\n"
        "4. Open Horizon Launcher. The new version is listed; select it in your instance.\n\n"
        "The package contains the complete client runtime and its prepared resources.\n"
        "The installer verifies SHA-256 and refuses to overwrite an existing version.\n",
        encoding="utf-8",
    )

    installer_source = Path(__file__).with_name("install-remote-build.ps1")
    shutil.copy2(installer_source, destination / installer_source.name)

    archive = destination / f"Horizon-Native-Client-{version}-windows-x64.zip"
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for item in sorted(p for p in destination.rglob("*") if p.is_file() and p != archive):
            zf.write(item, item.relative_to(destination).as_posix())

    print(json.dumps({
        "version": version,
        "archive": str(archive),
        "archive_bytes": archive.stat().st_size,
        "files": len(sums),
    }, indent=2))
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
