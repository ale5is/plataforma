#!/usr/bin/env bash
# Download and authenticate the complete Windows x64 reference distribution used as the
# packaging base by both CI validation and stable client publication.
set -euo pipefail

to_posix_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -u "$1"
    else
        printf '%s\n' "$1"
    fi
}
runner_temp="$(to_posix_path "${RUNNER_TEMP:?RUNNER_TEMP is required}")"
base_dir="$runner_temp/pavohorizon-reference-download"
github_env="$(to_posix_path "${GITHUB_ENV:?GITHUB_ENV is required}")"
mkdir -p "$base_dir"

gh api repos/gerdaroot/Horizon-Offline-Launcher/releases/tags/nightly > "$base_dir/release.json"
python3 - "$base_dir/release.json" > "$base_dir/release.env" <<'PY'
import json, re, sys
with open(sys.argv[1], encoding="utf-8") as f:
    release = json.load(f)
if release.get("tag_name") != "nightly" or release.get("draft") or not release.get("prerelease"):
    raise SystemExit("The reference release is not the expected published Nightly channel.")
match = re.fullmatch(r"Nightly (\d{4}-\d{2}-\d{2}) · ([0-9a-f]{7})", release.get("name") or "")
if not match or not (release.get("target_commitish") or "").startswith(match.group(2)):
    raise SystemExit(f"Unexpected reference release title or commit: {release.get('name')!r}")
assets = [a for a in release.get("assets", []) if a.get("name") == "horizon-windows-x64.zip"]
digest = assets[0].get("digest") if len(assets) == 1 else None
if not isinstance(digest, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
    raise SystemExit("The reference release has no uniquely identified SHA-256 Windows x64 archive.")
print(f"REFERENCE_VERSION_TAG=nightly-{match.group(1)}-{match.group(2)}")
print(f"REFERENCE_ASSET_DIGEST={assets[0]['digest']}")
PY
# release.env is generated from strictly validated values, not arbitrary user input.
source "$base_dir/release.env"

gh release download nightly -R gerdaroot/Horizon-Offline-Launcher \
    -p horizon-windows-x64.zip -p SHA256SUMS -p SHA256SUMS.sig -p SHA256SUMS.v2.sig \
    -D "$base_dir"

archive="$base_dir/horizon-windows-x64.zip"
sums="$base_dir/SHA256SUMS"
actual_digest="sha256:$(sha256sum "$archive" | awk '{print $1}')"
[[ "$actual_digest" == "$REFERENCE_ASSET_DIGEST" ]] || {
    echo "::error::The reference Windows archive does not match the digest reported by GitHub."
    exit 1
}

archive_line="$(grep -E '^[0-9a-f]{64} [ *]horizon-windows-x64[.]zip$' "$sums")"
[[ "$(printf '%s\n' "$archive_line" | wc -l | tr -d ' ')" == "1" ]] || {
    echo "::error::The reference SHA256SUMS does not contain exactly one Windows x64 archive entry."
    exit 1
}
(cd "$base_dir" && printf '%s\n' "$archive_line" | sha256sum --check --strict)

public_key="$(grep -E '^[A-Za-z0-9+/=]{40,}$' tools/ci/reference-client-release-key.txt | head -n1)"
[[ -n "$public_key" ]] || { echo "::error::Missing pinned reference release public key."; exit 1; }
key_der="$base_dir/reference-public.der"
key_pem="$base_dir/reference-public.pem"
printf '\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00' > "$key_der"
printf '%s' "$public_key" | base64 --decode >> "$key_der"
openssl pkey -inform DER -pubin -in "$key_der" -out "$key_pem"

verify_signature() {
    local tag="$1"
    local signature_file="$2"
    local message="$base_dir/signature-message"
    local signature="$base_dir/signature.bin"
    printf 'horizon release %s\n' "$tag" > "$message"
    cat "$sums" >> "$message"
    sed -n '1p' "$signature_file" | base64 --decode > "$signature"
    openssl pkeyutl -verify -rawin -pubin -inkey "$key_pem" \
        -in "$message" -sigfile "$signature"
}
verify_signature "nightly" "$base_dir/SHA256SUMS.sig"
verify_signature "$REFERENCE_VERSION_TAG" "$base_dir/SHA256SUMS.v2.sig"

archive_windows="$(cygpath -w "$archive")"
echo "PAVOHORIZON_BASE_ARCHIVE=$archive_windows" >> "$github_env"
echo "::notice::Authenticated complete reference distribution ($REFERENCE_VERSION_TAG); PavoHorizon binaries will replace its client components."
