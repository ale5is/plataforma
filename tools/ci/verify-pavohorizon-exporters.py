#!/usr/bin/env python3
"""Validate the release-time Java exporter bundle exactly as the launcher does."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

SETTINGS = b"exporters-v1 --release -proc:none -encoding UTF-8"
PARITY = Path("mods/horizon/src/test/java/dev/horizonlab/parity")
COMPILER = Path("crates/horizon-prepare/src/exporters.rs")


def fail(message: str) -> int:
    print(f"ERROR: {message}", file=sys.stderr)
    return 1


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, required=True)
    args = parser.parse_args()
    root = args.root.resolve()
    try:
        compiler = (root / COMPILER).read_bytes().replace(b"\r", b"")
        lock = root / "research-lock.json"
        sources = sorted(
            (path for path in (root / PARITY).rglob("*") if path.is_file() and path.suffix == ".java"),
            key=lambda path: path.relative_to(root).as_posix(),
        )
        if not sources:
            return fail(f"no Java parity sources found under {PARITY}")

        digest = hashlib.sha256()
        digest.update(SETTINGS)
        digest.update(compiler)
        # Rust hashes the sorted Java source list first, then appends research-lock.json.
        for path in sources:
            data = path.read_bytes().replace(b"\r", b"")
            relative = path.relative_to(root).as_posix()
            digest.update(f"{relative}\0{len(data)}\0".encode("utf-8"))
            digest.update(data)
        data = lock.read_bytes().replace(b"\r", b"")
        digest.update(f"research-lock.json\0{len(data)}\0".encode("utf-8"))
        digest.update(data)
        expected_key = digest.hexdigest()

        bundle = root / "exporters"
        manifest = json.loads((bundle / "manifest.json").read_text(encoding="utf-8"))
        if manifest.get("key") != expected_key:
            return fail(
                "exporter source fingerprint mismatch: "
                f"manifest={manifest.get('key')!r}, package={expected_key!r}; "
                f"checked {len(sources)} Java sources"
            )

        actual_classes: dict[str, str] = {}
        for path in sorted(bundle.rglob("*.class")):
            relative = path.relative_to(bundle).as_posix()
            if not (
                relative.startswith("server/dev/horizonlab/parity/")
                or relative.startswith("client/dev/horizonlab/parity/")
            ):
                return fail(f"non-Horizon class in exporter bundle: {relative}")
            actual_classes[relative] = hashlib.sha256(path.read_bytes()).hexdigest()
        if not actual_classes:
            return fail("exporter bundle contains no compiled classes")
        if manifest.get("classes") != actual_classes:
            return fail("exporter class inventory or SHA-256 hashes do not match manifest")

        print(
            f"PASS: verified exporter bundle {expected_key}; "
            f"{len(sources)} Java sources, {len(actual_classes)} classes"
        )
        return 0
    except (OSError, ValueError, KeyError, TypeError) as exc:
        return fail(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
