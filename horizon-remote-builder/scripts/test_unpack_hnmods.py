#!/usr/bin/env python3
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

UNPACKER = Path(__file__).with_name("unpack_hnmods.py")

def write_zip(path: Path, files: dict[str, bytes]) -> None:
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)

def run_unpacker(outer: Path, output: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(UNPACKER), str(outer), str(output)],
        text=True,
        capture_output=True,
        check=False,
    )

def main() -> int:
    with tempfile.TemporaryDirectory(prefix="horizon-unpack-test-") as temp:
        root = Path(temp)
        hnmod = root / "legacy.hnmod"
        hmod = root / "mixed.hmod"
        outer = root / "mods.zip"
        output = root / "prepared"
        write_zip(hnmod, {
            "horizon-mixin.toml": b'[mod]\nid = "legacy_test"\nversion = "1.0.0"\n',
        })
        write_zip(hmod, {
            "horizon-mod.toml": b'[mod]\nid = "mixed_test"\nversion = "1.0.0"\n',
            "horizon-native.json": json.dumps({"id": "mixed_test", "version": "1.0.0"}).encode(),
            "mixins/mixed_test/horizon-mixin.toml": b'[mod]\nid = "mixed_test"\nversion = "1.0.0"\n',
            "mixins/mixed_test/data/example.txt": b"native mod data",
            "assets/mixed_test/example.txt": b"content plus native code",
        })
        with zipfile.ZipFile(outer, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            archive.write(hnmod, "legacy.hnmod")
            archive.write(hmod, "mixed.hmod")
        result = run_unpacker(outer, output)
        if result.returncode != 0:
            raise SystemExit(f"valid .hnmod/.hmod packages were rejected:\n{result.stdout}\n{result.stderr}")
        if not (output / "legacy_test" / "horizon-mixin.toml").is_file():
            raise SystemExit("legacy .hnmod manifest was not extracted")
        if not (output / "mixed_test" / "horizon-native.json").is_file():
            raise SystemExit("native .hmod manifest was not extracted")
        if not (output / "mixed_test" / "mixins" / "mixed_test" / "horizon-mixin.toml").is_file():
            raise SystemExit("native .hmod mixin sources were not extracted")
        if not (output / "mixed_test" / "mixins" / "mixed_test" / "data" / "example.txt").is_file():
            raise SystemExit("native .hmod data files were not extracted")

        content_only = root / "content-only.hmod"
        content_outer = root / "content-only.zip"
        content_output = root / "content-output"
        write_zip(content_only, {
            "horizon-mod.toml": b'[mod]\nid = "content_only"\nversion = "1.0.0"\n',
            "assets/content_only/example.txt": b"content only",
        })
        with zipfile.ZipFile(content_outer, "w", compression=zipfile.ZIP_DEFLATED) as archive:
            archive.write(content_only, "content-only.hmod")
        rejected = run_unpacker(content_outer, content_output)
        if rejected.returncode == 0:
            raise SystemExit("content-only .hmod was incorrectly accepted for native compilation")
        if "native" not in (rejected.stdout + rejected.stderr).lower():
            raise SystemExit("content-only .hmod failed without a native-manifest diagnostic")

    print("PASS: .hnmod accepted, native .hmod accepted, content-only .hmod rejected.")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
