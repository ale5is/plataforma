#!/usr/bin/env python3
"""Download the pinned Mojang inputs and precompile PavoHorizon's original Java exporters.

The release ZIP ships these verified classes, so players need only Mojang's normal Java runtime;
they do not need a JDK or javac installed on their computer.
"""
from __future__ import annotations

import concurrent.futures
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import subprocess
import sys
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
VERSION = "26.3"
USER_AGENT = "PavoHorizon-release-builder/1.0"


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=90) as response:
        return response.read()


def checked_download(url: str, expected_sha1: str, destination: Path) -> None:
    if destination.is_file():
        digest = hashlib.sha1(destination.read_bytes()).hexdigest()
        if digest == expected_sha1:
            return
    data = fetch(url)
    actual = hashlib.sha1(data).hexdigest()
    if actual != expected_sha1:
        raise RuntimeError(f"SHA-1 mismatch for {url}: expected {expected_sha1}, got {actual}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_suffix(destination.suffix + ".partial")
    temporary.write_bytes(data)
    temporary.replace(destination)


def safe_relative(value: str) -> Path:
    relative = PurePosixPath(value)
    if relative.is_absolute() or not relative.parts or any(part in ("", ".", "..") for part in relative.parts):
        raise RuntimeError(f"Unsafe Mojang library path: {value}")
    return Path(*relative.parts)


def main() -> int:
    lock = json.loads((ROOT / "research-lock.json").read_text(encoding="utf-8"))
    pins = lock["minecraft"]
    if pins["version"] != VERSION:
        raise RuntimeError(f"Expected pinned Minecraft {VERSION}, found {pins['version']}")

    print("Fetching Mojang's version manifest…", flush=True)
    manifest = json.loads(fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"))
    entry = next((item for item in manifest["versions"] if item["id"] == VERSION), None)
    if entry is None:
        raise RuntimeError(f"Mojang no longer lists Minecraft {VERSION}")
    version_json_bytes = fetch(entry["url"])
    version_json_sha1 = hashlib.sha1(version_json_bytes).hexdigest()
    accepted = {pins["manifest_sha1"], *pins.get("accepted_manifest_sha1", [])}
    if version_json_sha1 not in accepted:
        raise RuntimeError(
            f"Mojang's {VERSION} version JSON is not accepted by research-lock.json: {version_json_sha1}"
        )
    version_json = json.loads(version_json_bytes)
    downloads = version_json["downloads"]
    if downloads["client"]["sha1"] != pins["client_sha1"]:
        raise RuntimeError("Mojang's client JAR does not match research-lock.json")
    if downloads["server"]["sha1"] != pins["server_sha1"]:
        raise RuntimeError("Mojang's server JAR does not match research-lock.json")

    work = Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir())) / "pavohorizon-exporter-inputs"
    minecraft = work / "minecraft"
    version_dir = minecraft / "versions" / VERSION
    libraries = minecraft / "libraries"
    server_jar = work / "server.jar"
    version_dir.mkdir(parents=True, exist_ok=True)
    (version_dir / f"{VERSION}.json").write_bytes(version_json_bytes)

    tasks: list[tuple[str, str, Path]] = [
        (downloads["client"]["url"], downloads["client"]["sha1"], version_dir / f"{VERSION}.jar"),
        (downloads["server"]["url"], downloads["server"]["sha1"], server_jar),
    ]
    for library in version_json.get("libraries", []):
        artifact = library.get("downloads", {}).get("artifact")
        if not artifact:
            continue
        relative = safe_relative(artifact["path"])
        tasks.append((artifact["url"], artifact["sha1"], libraries / relative))

    print(f"Downloading and verifying {len(tasks)} pinned Mojang artifacts…", flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
        futures = [
            pool.submit(checked_download, url, sha1, destination)
            for url, sha1, destination in tasks
        ]
        for future in concurrent.futures.as_completed(futures):
            future.result()

    preparer = ROOT / "target" / "release" / "horizon-prepare.exe"
    if not preparer.is_file():
        raise RuntimeError(f"Missing built preparer: {preparer}")
    command = [
        str(preparer),
        "compile-exporters",
        "--prepare",
        "--root",
        str(ROOT),
        "--minecraft-dir",
        str(minecraft),
        "--server-jar",
        str(server_jar),
    ]
    print("Compiling and validating the bundled Horizon exporter classes…", flush=True)
    subprocess.run(command, cwd=ROOT, check=True)
    bundles = ROOT / ".local" / "exporters"
    if not bundles.is_dir():
        raise RuntimeError("horizon-prepare did not create .local/exporters")
    candidates = [path for path in bundles.iterdir() if path.is_dir() and (path / "manifest.json").is_file()]
    if len(candidates) != 1:
        raise RuntimeError(f"Expected exactly one verified exporter bundle, found {len(candidates)}")
    manifest = json.loads((candidates[0] / "manifest.json").read_text(encoding="utf-8"))
    classes = manifest.get("classes", {})
    if not classes or not any((candidates[0] / name).is_file() for name in classes):
        raise RuntimeError("The compiled exporter bundle has no usable class files")
    print(f"Verified exporter bundle {manifest.get('key')} with {len(classes)} classes.", flush=True)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as error:
        print(f"::error::{error}", file=sys.stderr)
        raise
