param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Commit
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if ($Version -notmatch '^client@(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)
$dist = Join-Path $root "dist"
$archive = Join-Path $dist "PavoHorizon-windows-x64.zip"

Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage, $dist | Out-Null

# The game and preparer are both built from this repository. No upstream game archive is used.
Copy-Item -LiteralPath "target/release/horizon-client.exe" -Destination $stage
Copy-Item -LiteralPath "target/release/horizon-prepare.exe" -Destination $stage
Copy-Item -LiteralPath "research-lock.json" -Destination $stage
Copy-Item -LiteralPath "LICENSE" -Destination $stage
Copy-Item -LiteralPath "THIRD_PARTY_NOTICES.md" -Destination $stage
Copy-Item -LiteralPath "tools/prepare_native_client.py" -Destination (New-Item -ItemType Directory -Force (Join-Path $stage "tools"))
Copy-Item -LiteralPath "crates/horizon-prepare" -Destination (New-Item -ItemType Directory -Force (Join-Path $stage "crates")) -Recurse
$testSources = Join-Path $stage "mods/horizon/src/test"
New-Item -ItemType Directory -Force -Path $testSources | Out-Null
Copy-Item -LiteralPath "mods/horizon/src/test/java" -Destination $testSources -Recurse -Force

$metadata = [ordered]@{
    product = "PavoHorizon"
    version = $displayVersion
    platform = "windows"
    architecture = "x86_64"
    commit = $Commit
    minecraft_version = "26.3"
    includes_minecraft_files = $false
    components = @("horizon-client.exe", "horizon-prepare.exe", "research-lock.json", "crates/horizon-prepare", "mods/horizon/src/test/java/dev/horizonlab/parity")
}
$metadata | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $stage "PavoHorizon-BUILD.json") -Encoding utf8

function Assert-WindowsX64([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing required executable: $Path" }
    $stream = [System.IO.File]::OpenRead((Resolve-Path -LiteralPath $Path).Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "$Path is not a PE executable" }
        $stream.Position = 0x3c
        $peOffset = $reader.ReadInt32()
        if ($peOffset -lt 64 -or $peOffset -gt ($stream.Length - 6)) { throw "$Path has an invalid PE header offset" }
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "$Path has no PE signature" }
        $machine = $reader.ReadUInt16()
        if ($machine -ne 0x8664) { throw ("Expected x64 PE (0x8664) for {0}, found 0x{1:X4}" -f $Path, $machine) }
    } finally {
        $stream.Dispose()
    }
}

Assert-WindowsX64 (Join-Path $stage "horizon-client.exe")
Assert-WindowsX64 (Join-Path $stage "horizon-prepare.exe")
foreach ($required in @(
    "research-lock.json",
    "PavoHorizon-BUILD.json",
    "crates/horizon-prepare/src/lib.rs",
    "tools/prepare_native_client.py",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $stage $required) -PathType Leaf)) {
        throw "The full PavoHorizon package is missing required runtime/preparer content: $required"
    }
}
if (Get-ChildItem -LiteralPath $stage -Recurse -File -Filter "*.jar") {
    throw "Minecraft JARs must never be bundled in the PavoHorizon package."
}

Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archive -CompressionLevel Optimal
$inspection = Join-Path $env:RUNNER_TEMP "pavohorizon-package-inspection"
Remove-Item -LiteralPath $inspection -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $archive -DestinationPath $inspection
foreach ($required in @("horizon-client.exe", "horizon-prepare.exe", "research-lock.json", "PavoHorizon-BUILD.json", "crates/horizon-prepare/src/lib.rs", "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java")) {
    if (-not (Test-Path -LiteralPath (Join-Path $inspection $required) -PathType Leaf)) {
        throw "Packaged archive failed its extraction check: $required"
    }
}
Assert-WindowsX64 (Join-Path $inspection "horizon-client.exe")
Assert-WindowsX64 (Join-Path $inspection "horizon-prepare.exe")
$packagedMetadata = Get-Content -Raw -LiteralPath (Join-Path $inspection "PavoHorizon-BUILD.json") | ConvertFrom-Json
if ($packagedMetadata.product -ne "PavoHorizon" -or $packagedMetadata.version -ne $displayVersion -or $packagedMetadata.architecture -ne "x86_64" -or $packagedMetadata.includes_minecraft_files -ne $false) {
    throw "Packaged metadata does not describe this PavoHorizon Windows x64 release."
}
if (Get-ChildItem -LiteralPath $inspection -Recurse -File -Filter "*.jar") {
    throw "The archive unexpectedly contains a Minecraft JAR."
}
Get-Item -LiteralPath $archive | Select-Object Name, Length | Format-Table -AutoSize
) {
    throw "Expected a stable client@MAJOR.MINOR.PATCH release tag, got: $Version"
}
$displayVersion = $Version.Substring("client@".Length)
$stage = Join-Path $env:RUNNER_TEMP "pavohorizon-package"
$dist = Join-Path $root "dist"
$archive = Join-Path $dist "PavoHorizon-windows-x64.zip"

Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage, $dist | Out-Null

# The game and preparer are both built from this repository. No upstream game archive is used.
Copy-Item -LiteralPath "target/release/horizon-client.exe" -Destination $stage
Copy-Item -LiteralPath "target/release/horizon-prepare.exe" -Destination $stage
Copy-Item -LiteralPath "research-lock.json" -Destination $stage
Copy-Item -LiteralPath "LICENSE" -Destination $stage
Copy-Item -LiteralPath "THIRD_PARTY_NOTICES.md" -Destination $stage
Copy-Item -LiteralPath "tools/prepare_native_client.py" -Destination (New-Item -ItemType Directory -Force (Join-Path $stage "tools"))
Copy-Item -LiteralPath "crates/horizon-prepare" -Destination (New-Item -ItemType Directory -Force (Join-Path $stage "crates")) -Recurse
$testSources = Join-Path $stage "mods/horizon/src/test"
New-Item -ItemType Directory -Force -Path $testSources | Out-Null
Copy-Item -LiteralPath "mods/horizon/src/test/java" -Destination $testSources -Recurse -Force

$metadata = [ordered]@{
    product = "PavoHorizon"
    version = $Version
    platform = "windows"
    architecture = "x86_64"
    commit = $Commit
    minecraft_version = "26.3"
    includes_minecraft_files = $false
    components = @("horizon-client.exe", "horizon-prepare.exe", "research-lock.json", "crates/horizon-prepare", "mods/horizon/src/test/java/dev/horizonlab/parity")
}
$metadata | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $stage "PavoHorizon-BUILD.json") -Encoding utf8

function Assert-WindowsX64([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Missing required executable: $Path" }
    $stream = [System.IO.File]::OpenRead((Resolve-Path -LiteralPath $Path).Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "$Path is not a PE executable" }
        $stream.Position = 0x3c
        $peOffset = $reader.ReadInt32()
        if ($peOffset -lt 64 -or $peOffset -gt ($stream.Length - 6)) { throw "$Path has an invalid PE header offset" }
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "$Path has no PE signature" }
        $machine = $reader.ReadUInt16()
        if ($machine -ne 0x8664) { throw ("Expected x64 PE (0x8664) for {0}, found 0x{1:X4}" -f $Path, $machine) }
    } finally {
        $stream.Dispose()
    }
}

Assert-WindowsX64 (Join-Path $stage "horizon-client.exe")
Assert-WindowsX64 (Join-Path $stage "horizon-prepare.exe")
foreach ($required in @(
    "research-lock.json",
    "PavoHorizon-BUILD.json",
    "crates/horizon-prepare/src/lib.rs",
    "tools/prepare_native_client.py",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $stage $required) -PathType Leaf)) {
        throw "The full PavoHorizon package is missing required runtime/preparer content: $required"
    }
}
if (Get-ChildItem -LiteralPath $stage -Recurse -File -Filter "*.jar") {
    throw "Minecraft JARs must never be bundled in the PavoHorizon package."
}

Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $archive -CompressionLevel Optimal
$inspection = Join-Path $env:RUNNER_TEMP "pavohorizon-package-inspection"
Remove-Item -LiteralPath $inspection -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $archive -DestinationPath $inspection
foreach ($required in @("horizon-client.exe", "horizon-prepare.exe", "research-lock.json", "PavoHorizon-BUILD.json", "crates/horizon-prepare/src/lib.rs", "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java")) {
    if (-not (Test-Path -LiteralPath (Join-Path $inspection $required) -PathType Leaf)) {
        throw "Packaged archive failed its extraction check: $required"
    }
}
Assert-WindowsX64 (Join-Path $inspection "horizon-client.exe")
Assert-WindowsX64 (Join-Path $inspection "horizon-prepare.exe")
$packagedMetadata = Get-Content -Raw -LiteralPath (Join-Path $inspection "PavoHorizon-BUILD.json") | ConvertFrom-Json
if ($packagedMetadata.product -ne "PavoHorizon" -or $packagedMetadata.version -ne $Version -or $packagedMetadata.architecture -ne "x86_64" -or $packagedMetadata.includes_minecraft_files -ne $false) {
    throw "Packaged metadata does not describe this PavoHorizon Windows x64 release."
}
if (Get-ChildItem -LiteralPath $inspection -Recurse -File -Filter "*.jar") {
    throw "The archive unexpectedly contains a Minecraft JAR."
}
Get-Item -LiteralPath $archive | Select-Object Name, Length | Format-Table -AutoSize
