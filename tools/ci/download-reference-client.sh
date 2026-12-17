#!/usr/bin/env bash
# Download and authenticate the exact official Horizon Nightly used as the
# Windows package base. PavoHorizon binaries replace only their matching files.
set -euo pipefail

readonly UPSTREAM_REPO="horizon-rust/horizon"
readonly NIGHTLY_TAG="nightly"
readonly NIGHTLY_VERSION="nightly-2026-12-13-7ec3f5b"
readonly NIGHTLY_COMMIT="7ec3f5b46c2cd06bff377e8080bffef3e7edff19"
readonly NIGHTLY_DATE="2026-12-13"
readonly ARCHIVE_NAME="horizon-windows-x64.zip"
readonly SDK_NAME="sdk.json"
readonly KEYS_FILE="crates/horizon-release-sign/upstream-release-keys.txt"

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

gh api "repos/$UPSTREAM_REPO/releases/tags/$NIGHTLY_TAG" > "$base_dir/release.json"
python - "$base_dir/release.json" "$UPSTREAM_REPO" "$NIGHTLY_VERSION" "$NIGHTLY_COMMIT" "$ARCHIVE_NAME" "$SDK_NAME" > "$base_dir/release.env" <<'PY'
import json, re, sys

path, repo, expected_version, expected_commit, archive_name, sdk_name = sys.argv[1:]
with open(path, encoding="utf-8") as f:
    release = json.load(f)

if (release.get("tag_name") != "nightly" or release.get("draft")
        or not release.get("prerelease")):
    raise SystemExit("The official Horizon Nightly is not a published pre-release.")

match = re.fullmatch(r"Nightly (\d{4}-\d{2}-\d{2}) · ([0-9a-f]{7,40})", release.get("name") or "")
if not match:
    raise SystemExit(f"Unexpected official Nightly title: {release.get('name')!r}")
version = f"nightly-{match.group(1)}-{match.group(2)}"
commit = release.get("target_commitish") or ""
if version != expected_version or commit != expected_commit or not commit.startswith(match.group(2)):
    raise SystemExit(
        f"The official Nightly moved: expected {expected_version} ({expected_commit}), "
        f"got {version} ({commit!r}). Update the pinned reference deliberately before publishing."
    )

assets = release.get("assets") or []
def asset(name):
    matches = [item for item in assets if item.get("name") == name]
    if len(matches) != 1:
        raise SystemExit(f"Expected exactly one official Nightly asset {name!r}.")
    item = matches[0]
    expected_url = f"https://github.com/{repo}/releases/download/nightly/{name}"
    digest = item.get("digest") or ""
    size = item.get("size")
    if item.get("browser_download_url") != expected_url:
        raise SystemExit(f"Unexpected URL for official Nightly asset {name!r}.")
    if not isinstance(size, int) or size <= 0:
        raise SystemExit(f"Invalid size for official Nightly asset {name!r}.")
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise SystemExit(f"GitHub did not provide a valid SHA-256 digest for {name!r}.")
    return item

archive = asset(archive_name)
sdk = asset(sdk_name)
print(f"REFERENCE_VERSION_TAG={version}")
print(f"REFERENCE_COMMIT={commit}")
print(f"REFERENCE_ARCHIVE_DIGEST={archive['digest']}")
print(f"REFERENCE_ARCHIVE_SIZE={archive['size']}")
print(f"REFERENCE_SDK_DIGEST={sdk['digest']}")
print(f"REFERENCE_SDK_SIZE={sdk['size']}")
PY
# release.env contains only fields produced by the strict parser above.
source "$base_dir/release.env"

gh release download "$NIGHTLY_TAG" -R "$UPSTREAM_REPO" \
    -p "$ARCHIVE_NAME" -p "$SDK_NAME" -p SHA256SUMS -p SHA256SUMS.sig -p SHA256SUMS.v2.sig \
    -D "$base_dir"

archive="$base_dir/$ARCHIVE_NAME"
sdk="$base_dir/$SDK_NAME"
sums="$base_dir/SHA256SUMS"
for file in "$archive" "$sdk" "$sums" "$base_dir/SHA256SUMS.sig" "$base_dir/SHA256SUMS.v2.sig"; do
    [[ -s "$file" ]] || { echo "::error::Missing or empty official Nightly file: $file"; exit 1; }
done

verify_github_digest() {
    local file="$1" expected="$2" actual
    actual="sha256:$(sha256sum "$file" | awk '{print $1}')"
    [[ "$actual" == "$expected" ]] || {
        echo "::error::$(basename "$file") does not match GitHub's recorded SHA-256 digest."
        return 1
    }
}
verify_github_digest "$archive" "$REFERENCE_ARCHIVE_DIGEST"
verify_github_digest "$sdk" "$REFERENCE_SDK_DIGEST"
[[ "$(wc -c < "$archive" | tr -d ' ')" == "$REFERENCE_ARCHIVE_SIZE" ]] || {
    echo "::error::The official Nightly archive size differs from GitHub's release metadata."
    exit 1
}
[[ "$(wc -c < "$sdk" | tr -d ' ')" == "$REFERENCE_SDK_SIZE" ]] || {
    echo "::error::The official Nightly SDK size differs from GitHub's release metadata."
    exit 1
}

signed_sum_for() {
    local name="$1"
    python - "$sums" "$name" <<'PY'
import re, sys
path, name = sys.argv[1:]
matches = []
with open(path, encoding="ascii") as f:
    for line in f:
        match = re.fullmatch(r"([0-9a-fA-F]{64}) [ *]" + re.escape(name) + r"\s*", line.rstrip("\n\r"))
        if match:
            matches.append(match.group(1).lower())
if len(matches) != 1:
    raise SystemExit(f"SHA256SUMS must contain exactly one entry for {name!r}; found {len(matches)}.")
print(matches[0])
PY
}
for name in "$ARCHIVE_NAME" "$SDK_NAME"; do
    file="$base_dir/$name"
    expected="$(signed_sum_for "$name")"
    actual="$(sha256sum "$file" | awk '{print $1}')"
    [[ "$actual" == "$expected" ]] || {
        echo "::error::$name does not match the official Nightly's signed SHA256SUMS entry."
        exit 1
    }
done

verify_signature() {
    local tag="$1" signature_file="$2" key_b64 signature_b64 valid=0
    local message="$base_dir/signature-message" signature="$base_dir/signature.bin"
    printf 'horizon release %s\n' "$tag" > "$message"
    cat "$sums" >> "$message"

    while IFS= read -r key_b64; do
        key_b64="$(printf '%s' "$key_b64" | tr -d '[:space:]')"
        [[ -n "$key_b64" ]] || continue
        local key_der="$base_dir/upstream-public-$RANDOM.der"
        local key_pem="$base_dir/upstream-public-$RANDOM.pem"
        printf '\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00' > "$key_der"
        printf '%s' "$key_b64" | base64 --decode >> "$key_der"
        openssl pkey -inform DER -pubin -in "$key_der" -out "$key_pem" >/dev/null 2>&1 || continue

        while IFS= read -r signature_b64; do
            signature_b64="$(printf '%s' "$signature_b64" | tr -d '[:space:]')"
            [[ -n "$signature_b64" ]] || continue
            if ! printf '%s' "$signature_b64" | base64 --decode > "$signature" 2>/dev/null; then
                continue
            fi
            [[ "$(wc -c < "$signature" | tr -d ' ')" == "64" ]] || continue
            if openssl pkeyutl -verify -rawin -pubin -inkey "$key_pem" \
                -in "$message" -sigfile "$signature" >/dev/null 2>&1; then
                valid=1
                break 2
            fi
        done < "$signature_file"
    done < <(grep -E '^[A-Za-z0-9+/=]{40,}$' "$KEYS_FILE")

    [[ "$valid" == "1" ]] || {
        echo "::error::No pinned horizon-rust/horizon release key verified $signature_file for $tag."
        return 1
    }
    echo "Verified official Horizon signature for $tag ($(basename "$signature_file"))."
}

[[ -s "$KEYS_FILE" ]] || { echo "::error::Missing official upstream release trust keys: $KEYS_FILE"; exit 1; }
verify_signature "$NIGHTLY_TAG" "$base_dir/SHA256SUMS.sig"
verify_signature "$REFERENCE_VERSION_TAG" "$base_dir/SHA256SUMS.v2.sig"

python - "$sdk" "$REFERENCE_VERSION_TAG" "$REFERENCE_COMMIT" "$NIGHTLY_DATE" <<'PY'
import json, sys
path, version, commit, date = sys.argv[1:]
with open(path, encoding="utf-8") as f:
    sdk = json.load(f)
build = sdk.get("build") or {}
package_format = sdk.get("package_format")
if (sdk.get("schema") != 1 or build.get("game") != "26.3"
        or not isinstance(package_format, int) or isinstance(package_format, bool) or package_format <= 0
        or build.get("commit") != commit or build.get("date") != date):
    raise SystemExit(f"The signed sdk.json does not match {version} ({commit}, {date}, Minecraft 26.3).")
PY

archive_windows="$(cygpath -w "$archive")"
echo "PAVOHORIZON_BASE_ARCHIVE=$archive_windows" >> "$github_env"
echo "PAVOHORIZON_BASE_NIGHTLY_VERSION=$REFERENCE_VERSION_TAG" >> "$github_env"
echo "PAVOHORIZON_BASE_COMMIT=$REFERENCE_COMMIT" >> "$github_env"
echo "PAVOHORIZON_BASE_ARCHIVE_SHA256=${REFERENCE_ARCHIVE_DIGEST#sha256:}" >> "$github_env"
echo "PAVOHORIZON_BASE_SDK_SHA256=${REFERENCE_SDK_DIGEST#sha256:}" >> "$github_env"
echo "::notice::Authenticated official $UPSTREAM_REPO $REFERENCE_VERSION_TAG; PavoHorizon binaries will replace only their client/preparer components."
