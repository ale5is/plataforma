# Signing PavoHorizon game builds

PavoHorizon publishes its own Windows x64 Nightly in `ale5is/plataforma`. The game archive is built by replacing
the upstream `horizon-client.exe` in the selected Horizon Nightly bundle with the client compiled from this fork.
The launcher verifies both the channel signature and the exact Nightly-version signature before installing it.

## One-time key setup

Do this once from a checkout of `port/horizon-nightly-2026-11-22`, with Rust and GitHub CLI installed.
The GitHub CLI must be authenticated with permission to administer Actions secrets in `ale5is/plataforma`.

The current `release-keys.txt` contains the public key used by `gerdaroot/Horizon-Offline-Launcher`. Its private key
is not available to this repository. **Do not try to publish PavoHorizon builds with that key.** Generate a separate
key for this repository:

PowerShell, from the repository root:

```powershell
cargo run --locked -p horizon-release-sign -- keygen --public-out "$env:TEMP\pavo-release-key.pub" |
  gh secret set RELEASE_SIGNING_KEY --repo ale5is/plataforma

Get-Content "$env:TEMP\pavo-release-key.pub" |
  Add-Content "crates/horizon-release-sign/release-keys.txt"
```

The private key goes directly to GitHub as the `RELEASE_SIGNING_KEY` Actions secret; it is never printed to the
terminal. The public key is appended to `release-keys.txt`. Commit only that public-key file. Never commit or
share the private key.

## Build

After the public-key change is pushed, open the repository's **Actions → Build PavoHorizon from a Horizon Nightly**
workflow and run it with:

```text
upstream = nightly-2026-11-22
```

The workflow:
1. Downloads Horizon's Windows x64 bundle for that exact upstream release.
2. Builds this fork's `horizon-client.exe` on Windows x64.
3. Replaces only the game client inside the upstream bundle; Horizon's other platform files are not changed.
4. Signs `horizon-windows-x64.zip` for both `nightly` and the build's exact `nightly-<date>-<commit>` version.
5. Verifies both signatures with the same verifier used by PavoHorizon, then publishes the `nightly` release in this repository.

The PavoHorizon launcher reads game releases from this repository. Its self-update remains disabled, so it will not
replace the PavoHorizon launcher with another project's launcher.
