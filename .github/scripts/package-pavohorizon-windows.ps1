param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Commit,
    [Parameter(Mandatory = $true)][string]$BaseArchive
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
if ($Version -notmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$') {
    throw "Expected a stable MAJOR.MINOR.PATCH client version, got: $Version"
}
if ($Commit -notmatch '^[0-9a-f]{40}$') {
    throw "Expected the full 40-character Git commit SHA, got: $Commit"
}
if (-not (Test-Path -LiteralPath $BaseArchive -PathType Leaf)) {
    throw "The verified complete reference client archive is missing: $BaseArchive"
}
$displayVersion = $Version
$stage = Join-Path $env:RUNNER_TEMP "pavohorizon-package"
$baseExtract = Join-Path $env:RUNNER_TEMP "pavohorizon-reference-client"
$dist = Join-Path $root "dist"
$archive = Join-Path $dist "PavoHorizon-client-windows-x64.zip"

Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $baseExtract -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage, $baseExtract, $dist | Out-Null

# Follow the reference client's distribution model: start from its complete game-files
# archive, retain its runtime layout and support files, then replace the game binaries with
# the binaries built from this repository. The reference archive is a build-time input only;
# the installed PavoHorizon package contains the files themselves and has no runtime dependency
# on the reference launcher or its Nightly channel.
Expand-Archive -LiteralPath $BaseArchive -DestinationPath $baseExtract
$baseClients = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Filter "horizon-client.exe" -Force)
if ($baseClients.Count -ne 1) {
    throw "Expected exactly one horizon-client.exe in the complete reference archive; found $($baseClients.Count)."
}
$clientRelative = $baseClients[0].FullName.Substring($baseExtract.Length).TrimStart([char[]]@('\', '/'))
$clientSegments = $clientRelative -split '[\\/]'
$baseRoot = if ($clientSegments.Count -eq 1) { $baseExtract } else { Join-Path $baseExtract $clientSegments[0] }
if ($baseClients[0].Directory.FullName -ne $baseRoot) {
    throw "The reference client executable is not at the top level of its game distribution root: $clientRelative"
}
$baseFiles = @(Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Force | ForEach-Object {
    [pscustomobject]@{
        Path = $_.FullName.Substring($baseRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
        Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Length = $_.Length
    }
})
$baseBytes = ($baseFiles | Measure-Object -Property Length -Sum).Sum
if ($baseFiles.Count -lt 10 -or $baseBytes -lt 10MB) {
    throw "The reference archive is not a complete game distribution: $($baseFiles.Count) files, $baseBytes bytes."
}
if (Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Filter "*.jar" -Force) {
    throw "The reference distribution unexpectedly contains Minecraft JAR files."
}
$outsideFiles = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Force | Where-Object {
    -not $_.FullName.StartsWith($baseRoot + [System.IO.Path]::DirectorySeparatorChar, [System.StringComparison]::OrdinalIgnoreCase)
})
if ($outsideFiles.Count -gt 0) {
    throw "The reference archive has files outside the game distribution root; refusing to drop them."
}
Get-ChildItem -LiteralPath $baseRoot -Force | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $stage -Recurse -Force
}

# Replace only the game client and the Pavo-specific preparation components. All other
# reference distribution files are retained byte-for-byte and checked again after ZIP creation.
Copy-Item -LiteralPath "target/release/horizon-client.exe" -Destination (Join-Path $stage "horizon-client.exe") -Force
Copy-Item -LiteralPath "target/release/horizon-prepare.exe" -Destination $stage -Force
Copy-Item -LiteralPath "research-lock.json" -Destination $stage -Force
Copy-Item -LiteralPath "LICENSE" -Destination $stage -Force
Copy-Item -LiteralPath "THIRD_PARTY_NOTICES.md" -Destination $stage -Force
$tools = Join-Path $stage "tools"
New-Item -ItemType Directory -Force -Path $tools | Out-Null
Copy-Item -LiteralPath "tools/prepare_native_client.py" -Destination $tools -Force
$crates = Join-Path $stage "crates"
New-Item -ItemType Directory -Force -Path $crates | Out-Null
Remove-Item -LiteralPath (Join-Path $crates "horizon-prepare") -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item -LiteralPath "crates/horizon-prepare" -Destination $crates -Recurse -Force
$testSources = Join-Path $stage "mods/horizon/src/test"
New-Item -ItemType Directory -Force -Path $testSources | Out-Null
# Merge Pavo's matching sources into the reference tree instead of deleting the whole
# directory: the reference distribution has additional source files that Pavo does not
# carry, and those unrelated support files must remain in the final package.
Copy-Item -LiteralPath "mods/horizon/src/test/java" -Destination $testSources -Recurse -Force
$pavoTestSourceRoot = (Resolve-Path -LiteralPath "mods/horizon/src/test/java").Path
$pavoTestSourcePaths = @(Get-ChildItem -LiteralPath $pavoTestSourceRoot -Recurse -File | ForEach-Object {
    "mods/horizon/src/test/java/" + $_.FullName.Substring($pavoTestSourceRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
})

# Use the freshly compiled, hash-checked exporter bundle produced from this repository.
# This avoids silently shipping the reference build's exporter bytecode with Pavo's preparer.
$bundleRoot = Join-Path $root ".local/exporters"
$bundles = @(Get-ChildItem -LiteralPath $bundleRoot -Directory -ErrorAction SilentlyContinue | Where-Object {
    Test-Path -LiteralPath (Join-Path $_.FullName "manifest.json") -PathType Leaf
})
if ($bundles.Count -ne 1) {
    throw "Expected exactly one freshly compiled exporter bundle in .local/exporters; found $($bundles.Count)."
}
$bundleManifest = Get-Content -Raw -LiteralPath (Join-Path $bundles[0].FullName "manifest.json") | ConvertFrom-Json
if (-not $bundleManifest.key -or -not $bundleManifest.classes -or $bundleManifest.classes.PSObject.Properties.Count -eq 0) {
    throw "The compiled exporter bundle has no valid key or class manifest."
}
$exporters = Join-Path $stage "exporters"
Remove-Item -LiteralPath $exporters -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $exporters | Out-Null
Copy-Item -Path (Join-Path $bundles[0].FullName "*") -Destination $exporters -Recurse -Force
foreach ($class in $bundleManifest.classes.PSObject.Properties) {
    $classPath = Join-Path $exporters ($class.Name -replace '/', [System.IO.Path]::DirectorySeparatorChar)
    if (-not (Test-Path -LiteralPath $classPath -PathType Leaf)) {
        throw "Exporter bundle is missing compiled class: $($class.Name)"
    }
    $actual = (Get-FileHash -LiteralPath $classPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne [string]$class.Value) {
        throw "Exporter class checksum mismatch: $($class.Name)"
    }
}

$metadata = [ordered]@{
    product = "PavoHorizon"
    version = $displayVersion
    platform = "windows"
    architecture = "x86_64"
    commit = $Commit
    minecraft_version = "26.3"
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
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "tools/prepare_native_client.py",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $stage $required) -PathType Leaf)) {
        throw "The full PavoHorizon package is missing required runtime/preparer content: $required"
    }
}
if (Get-ChildItem -LiteralPath $stage -Recurse -File -Filter "*.jar" -Force) {
    throw "Minecraft JARs must never be bundled in the PavoHorizon package."
}

# These paths are deliberately replaced by Pavo's own binaries, lock, sources and exporter bundle.
$overriddenExact = @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "PavoHorizon-BUILD.json",
    "tools/prepare_native_client.py"
)
$overriddenPrefixes = @("crates/horizon-prepare/", "exporters/")
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $stage ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "A file from the complete reference distribution was dropped: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "A reference runtime file changed unexpectedly: $($entry.Path)"
    }
}

# Use 7-Zip, as the reference build does, so hidden files and the full directory tree are retained.
$sevenZip = Get-Command "7z" -ErrorAction Stop
Push-Location $stage
try {
    & $sevenZip.Source a -tzip $archive ".\*" -mx=7 | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "7-Zip failed to create the complete PavoHorizon archive (exit $LASTEXITCODE)." }
} finally {
    Pop-Location
}

$inspection = Join-Path $env:RUNNER_TEMP "pavohorizon-package-inspection"
Remove-Item -LiteralPath $inspection -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $archive -DestinationPath $inspection
foreach ($required in @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "PavoHorizon-BUILD.json",
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $inspection $required) -PathType Leaf)) {
        throw "Packaged archive failed its extraction check: $required"
    }
}
Assert-WindowsX64 (Join-Path $inspection "horizon-client.exe")
Assert-WindowsX64 (Join-Path $inspection "horizon-prepare.exe")
$expectedClientHash = (Get-FileHash -LiteralPath "target/release/horizon-client.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedClientHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-client.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedClientHash -ne $expectedClientHash) {
    throw "The packaged game executable is not the PavoHorizon client built by this workflow."
}
$expectedPreparerHash = (Get-FileHash -LiteralPath "target/release/horizon-prepare.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedPreparerHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-prepare.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedPreparerHash -ne $expectedPreparerHash) {
    throw "The packaged resource preparer is not the PavoHorizon preparer built by this workflow."
}
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $inspection ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "The final ZIP is missing a reference runtime file: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "The final ZIP changed a reference runtime file: $($entry.Path)"
    }
}
$packagedMetadata = Get-Content -Raw -LiteralPath (Join-Path $inspection "PavoHorizon-BUILD.json") | ConvertFrom-Json
if ($packagedMetadata.product -ne "PavoHorizon" -or $packagedMetadata.version -ne $displayVersion -or $packagedMetadata.platform -ne "windows" -or $packagedMetadata.architecture -ne "x86_64") {
    throw "Packaged metadata does not describe this PavoHorizon Windows x64 release."
}
if (Get-ChildItem -LiteralPath $inspection -Recurse -File -Filter "*.jar" -Force) {
    throw "The final archive unexpectedly contains a Minecraft JAR."
}
Get-Item -LiteralPath $archive | Select-Object Name, Length | Format-Table -AutoSize
) {
    throw "Expected a stable MAJOR.MINOR.PATCH client version, got: $Version"
}
if ($Commit -notmatch '^[0-9a-f]{40}
if (-not (Test-Path -LiteralPath $BaseArchive -PathType Leaf)) {
    throw "The verified complete reference client archive is missing: $BaseArchive"
}
$displayVersion = $Version
$stage = Join-Path $env:RUNNER_TEMP "pavohorizon-package"
$baseExtract = Join-Path $env:RUNNER_TEMP "pavohorizon-reference-client"
$dist = Join-Path $root "dist"
$archive = Join-Path $dist "PavoHorizon-client-windows-x64.zip"

Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $baseExtract -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage, $baseExtract, $dist | Out-Null

# Follow the reference client's distribution model: start from its complete game-files
# archive, retain its runtime layout and support files, then replace the game binaries with
# the binaries built from this repository. The reference archive is a build-time input only;
# the installed PavoHorizon package contains the files themselves and has no runtime dependency
# on the reference launcher or its Nightly channel.
Expand-Archive -LiteralPath $BaseArchive -DestinationPath $baseExtract
$baseClients = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Filter "horizon-client.exe" -Force)
if ($baseClients.Count -ne 1) {
    throw "Expected exactly one horizon-client.exe in the complete reference archive; found $($baseClients.Count)."
}
$clientRelative = $baseClients[0].FullName.Substring($baseExtract.Length).TrimStart([char[]]@('\', '/'))
$clientSegments = $clientRelative -split '[\\/]'
$baseRoot = if ($clientSegments.Count -eq 1) { $baseExtract } else { Join-Path $baseExtract $clientSegments[0] }
if ($baseClients[0].Directory.FullName -ne $baseRoot) {
    throw "The reference client executable is not at the top level of its game distribution root: $clientRelative"
}
$baseFiles = @(Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Force | ForEach-Object {
    [pscustomobject]@{
        Path = $_.FullName.Substring($baseRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
        Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Length = $_.Length
    }
})
$baseBytes = ($baseFiles | Measure-Object -Property Length -Sum).Sum
if ($baseFiles.Count -lt 10 -or $baseBytes -lt 10MB) {
    throw "The reference archive is not a complete game distribution: $($baseFiles.Count) files, $baseBytes bytes."
}
if (Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Filter "*.jar" -Force) {
    throw "The reference distribution unexpectedly contains Minecraft JAR files."
}
$outsideFiles = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Force | Where-Object {
    -not $_.FullName.StartsWith($baseRoot + [System.IO.Path]::DirectorySeparatorChar, [System.StringComparison]::OrdinalIgnoreCase)
})
if ($outsideFiles.Count -gt 0) {
    throw "The reference archive has files outside the game distribution root; refusing to drop them."
}
Get-ChildItem -LiteralPath $baseRoot -Force | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $stage -Recurse -Force
}

# Replace only the game client and the Pavo-specific preparation components. All other
# reference distribution files are retained byte-for-byte and checked again after ZIP creation.
Copy-Item -LiteralPath "target/release/horizon-client.exe" -Destination (Join-Path $stage "horizon-client.exe") -Force
Copy-Item -LiteralPath "target/release/horizon-prepare.exe" -Destination $stage -Force
Copy-Item -LiteralPath "research-lock.json" -Destination $stage -Force
Copy-Item -LiteralPath "LICENSE" -Destination $stage -Force
Copy-Item -LiteralPath "THIRD_PARTY_NOTICES.md" -Destination $stage -Force
$tools = Join-Path $stage "tools"
New-Item -ItemType Directory -Force -Path $tools | Out-Null
Copy-Item -LiteralPath "tools/prepare_native_client.py" -Destination $tools -Force
$crates = Join-Path $stage "crates"
New-Item -ItemType Directory -Force -Path $crates | Out-Null
Remove-Item -LiteralPath (Join-Path $crates "horizon-prepare") -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item -LiteralPath "crates/horizon-prepare" -Destination $crates -Recurse -Force
$testSources = Join-Path $stage "mods/horizon/src/test"
New-Item -ItemType Directory -Force -Path $testSources | Out-Null
# Merge Pavo's matching sources into the reference tree instead of deleting the whole
# directory: the reference distribution has additional source files that Pavo does not
# carry, and those unrelated support files must remain in the final package.
Copy-Item -LiteralPath "mods/horizon/src/test/java" -Destination $testSources -Recurse -Force
$pavoTestSourceRoot = (Resolve-Path -LiteralPath "mods/horizon/src/test/java").Path
$pavoTestSourcePaths = @(Get-ChildItem -LiteralPath $pavoTestSourceRoot -Recurse -File | ForEach-Object {
    "mods/horizon/src/test/java/" + $_.FullName.Substring($pavoTestSourceRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
})

# Use the freshly compiled, hash-checked exporter bundle produced from this repository.
# This avoids silently shipping the reference build's exporter bytecode with Pavo's preparer.
$bundleRoot = Join-Path $root ".local/exporters"
$bundles = @(Get-ChildItem -LiteralPath $bundleRoot -Directory -ErrorAction SilentlyContinue | Where-Object {
    Test-Path -LiteralPath (Join-Path $_.FullName "manifest.json") -PathType Leaf
})
if ($bundles.Count -ne 1) {
    throw "Expected exactly one freshly compiled exporter bundle in .local/exporters; found $($bundles.Count)."
}
$bundleManifest = Get-Content -Raw -LiteralPath (Join-Path $bundles[0].FullName "manifest.json") | ConvertFrom-Json
if (-not $bundleManifest.key -or -not $bundleManifest.classes -or $bundleManifest.classes.PSObject.Properties.Count -eq 0) {
    throw "The compiled exporter bundle has no valid key or class manifest."
}
$exporters = Join-Path $stage "exporters"
Remove-Item -LiteralPath $exporters -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $exporters | Out-Null
Copy-Item -Path (Join-Path $bundles[0].FullName "*") -Destination $exporters -Recurse -Force
foreach ($class in $bundleManifest.classes.PSObject.Properties) {
    $classPath = Join-Path $exporters ($class.Name -replace '/', [System.IO.Path]::DirectorySeparatorChar)
    if (-not (Test-Path -LiteralPath $classPath -PathType Leaf)) {
        throw "Exporter bundle is missing compiled class: $($class.Name)"
    }
    $actual = (Get-FileHash -LiteralPath $classPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne [string]$class.Value) {
        throw "Exporter class checksum mismatch: $($class.Name)"
    }
}

$metadata = [ordered]@{
    product = "PavoHorizon"
    version = $displayVersion
    platform = "windows"
    architecture = "x86_64"
    commit = $Commit
    minecraft_version = "26.3"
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
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "tools/prepare_native_client.py",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $stage $required) -PathType Leaf)) {
        throw "The full PavoHorizon package is missing required runtime/preparer content: $required"
    }
}
if (Get-ChildItem -LiteralPath $stage -Recurse -File -Filter "*.jar" -Force) {
    throw "Minecraft JARs must never be bundled in the PavoHorizon package."
}

# These paths are deliberately replaced by Pavo's own binaries, lock, sources and exporter bundle.
$overriddenExact = @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "PavoHorizon-BUILD.json",
    "tools/prepare_native_client.py"
)
$overriddenPrefixes = @("crates/horizon-prepare/", "exporters/")
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $stage ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "A file from the complete reference distribution was dropped: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "A reference runtime file changed unexpectedly: $($entry.Path)"
    }
}

# Use 7-Zip, as the reference build does, so hidden files and the full directory tree are retained.
$sevenZip = Get-Command "7z" -ErrorAction Stop
Push-Location $stage
try {
    & $sevenZip.Source a -tzip $archive ".\*" -mx=7 | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "7-Zip failed to create the complete PavoHorizon archive (exit $LASTEXITCODE)." }
} finally {
    Pop-Location
}

$inspection = Join-Path $env:RUNNER_TEMP "pavohorizon-package-inspection"
Remove-Item -LiteralPath $inspection -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $archive -DestinationPath $inspection
foreach ($required in @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "PavoHorizon-BUILD.json",
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $inspection $required) -PathType Leaf)) {
        throw "Packaged archive failed its extraction check: $required"
    }
}
Assert-WindowsX64 (Join-Path $inspection "horizon-client.exe")
Assert-WindowsX64 (Join-Path $inspection "horizon-prepare.exe")
$expectedClientHash = (Get-FileHash -LiteralPath "target/release/horizon-client.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedClientHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-client.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedClientHash -ne $expectedClientHash) {
    throw "The packaged game executable is not the PavoHorizon client built by this workflow."
}
$expectedPreparerHash = (Get-FileHash -LiteralPath "target/release/horizon-prepare.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedPreparerHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-prepare.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedPreparerHash -ne $expectedPreparerHash) {
    throw "The packaged resource preparer is not the PavoHorizon preparer built by this workflow."
}
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $inspection ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "The final ZIP is missing a reference runtime file: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "The final ZIP changed a reference runtime file: $($entry.Path)"
    }
}
$packagedMetadata = Get-Content -Raw -LiteralPath (Join-Path $inspection "PavoHorizon-BUILD.json") | ConvertFrom-Json
if ($packagedMetadata.product -ne "PavoHorizon" -or $packagedMetadata.version -ne $displayVersion -or $packagedMetadata.platform -ne "windows" -or $packagedMetadata.architecture -ne "x86_64") {
    throw "Packaged metadata does not describe this PavoHorizon Windows x64 release."
}
if (Get-ChildItem -LiteralPath $inspection -Recurse -File -Filter "*.jar" -Force) {
    throw "The final archive unexpectedly contains a Minecraft JAR."
}
Get-Item -LiteralPath $archive | Select-Object Name, Length | Format-Table -AutoSize
) {
    throw "Expected the full 40-character Git commit SHA, got: $Commit"
}
if (-not (Test-Path -LiteralPath $BaseArchive -PathType Leaf)) {
    throw "The verified complete reference client archive is missing: $BaseArchive"
}
$displayVersion = $Version
$stage = Join-Path $env:RUNNER_TEMP "pavohorizon-package"
$baseExtract = Join-Path $env:RUNNER_TEMP "pavohorizon-reference-client"
$dist = Join-Path $root "dist"
$archive = Join-Path $dist "PavoHorizon-client-windows-x64.zip"

Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $baseExtract -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $stage, $baseExtract, $dist | Out-Null

# Follow the reference client's distribution model: start from its complete game-files
# archive, retain its runtime layout and support files, then replace the game binaries with
# the binaries built from this repository. The reference archive is a build-time input only;
# the installed PavoHorizon package contains the files themselves and has no runtime dependency
# on the reference launcher or its Nightly channel.
Expand-Archive -LiteralPath $BaseArchive -DestinationPath $baseExtract
$baseClients = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Filter "horizon-client.exe" -Force)
if ($baseClients.Count -ne 1) {
    throw "Expected exactly one horizon-client.exe in the complete reference archive; found $($baseClients.Count)."
}
$clientRelative = $baseClients[0].FullName.Substring($baseExtract.Length).TrimStart([char[]]@('\', '/'))
$clientSegments = $clientRelative -split '[\\/]'
$baseRoot = if ($clientSegments.Count -eq 1) { $baseExtract } else { Join-Path $baseExtract $clientSegments[0] }
if ($baseClients[0].Directory.FullName -ne $baseRoot) {
    throw "The reference client executable is not at the top level of its game distribution root: $clientRelative"
}
$baseFiles = @(Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Force | ForEach-Object {
    [pscustomobject]@{
        Path = $_.FullName.Substring($baseRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
        Hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        Length = $_.Length
    }
})
$baseBytes = ($baseFiles | Measure-Object -Property Length -Sum).Sum
if ($baseFiles.Count -lt 10 -or $baseBytes -lt 10MB) {
    throw "The reference archive is not a complete game distribution: $($baseFiles.Count) files, $baseBytes bytes."
}
if (Get-ChildItem -LiteralPath $baseRoot -Recurse -File -Filter "*.jar" -Force) {
    throw "The reference distribution unexpectedly contains Minecraft JAR files."
}
$outsideFiles = @(Get-ChildItem -LiteralPath $baseExtract -Recurse -File -Force | Where-Object {
    -not $_.FullName.StartsWith($baseRoot + [System.IO.Path]::DirectorySeparatorChar, [System.StringComparison]::OrdinalIgnoreCase)
})
if ($outsideFiles.Count -gt 0) {
    throw "The reference archive has files outside the game distribution root; refusing to drop them."
}
Get-ChildItem -LiteralPath $baseRoot -Force | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $stage -Recurse -Force
}

# Replace only the game client and the Pavo-specific preparation components. All other
# reference distribution files are retained byte-for-byte and checked again after ZIP creation.
Copy-Item -LiteralPath "target/release/horizon-client.exe" -Destination (Join-Path $stage "horizon-client.exe") -Force
Copy-Item -LiteralPath "target/release/horizon-prepare.exe" -Destination $stage -Force
Copy-Item -LiteralPath "research-lock.json" -Destination $stage -Force
Copy-Item -LiteralPath "LICENSE" -Destination $stage -Force
Copy-Item -LiteralPath "THIRD_PARTY_NOTICES.md" -Destination $stage -Force
$tools = Join-Path $stage "tools"
New-Item -ItemType Directory -Force -Path $tools | Out-Null
Copy-Item -LiteralPath "tools/prepare_native_client.py" -Destination $tools -Force
$crates = Join-Path $stage "crates"
New-Item -ItemType Directory -Force -Path $crates | Out-Null
Remove-Item -LiteralPath (Join-Path $crates "horizon-prepare") -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item -LiteralPath "crates/horizon-prepare" -Destination $crates -Recurse -Force
$testSources = Join-Path $stage "mods/horizon/src/test"
New-Item -ItemType Directory -Force -Path $testSources | Out-Null
# Merge Pavo's matching sources into the reference tree instead of deleting the whole
# directory: the reference distribution has additional source files that Pavo does not
# carry, and those unrelated support files must remain in the final package.
Copy-Item -LiteralPath "mods/horizon/src/test/java" -Destination $testSources -Recurse -Force
$pavoTestSourceRoot = (Resolve-Path -LiteralPath "mods/horizon/src/test/java").Path
$pavoTestSourcePaths = @(Get-ChildItem -LiteralPath $pavoTestSourceRoot -Recurse -File | ForEach-Object {
    "mods/horizon/src/test/java/" + $_.FullName.Substring($pavoTestSourceRoot.Length).TrimStart([char[]]@('\', '/')).Replace('\', '/')
})

# Use the freshly compiled, hash-checked exporter bundle produced from this repository.
# This avoids silently shipping the reference build's exporter bytecode with Pavo's preparer.
$bundleRoot = Join-Path $root ".local/exporters"
$bundles = @(Get-ChildItem -LiteralPath $bundleRoot -Directory -ErrorAction SilentlyContinue | Where-Object {
    Test-Path -LiteralPath (Join-Path $_.FullName "manifest.json") -PathType Leaf
})
if ($bundles.Count -ne 1) {
    throw "Expected exactly one freshly compiled exporter bundle in .local/exporters; found $($bundles.Count)."
}
$bundleManifest = Get-Content -Raw -LiteralPath (Join-Path $bundles[0].FullName "manifest.json") | ConvertFrom-Json
if (-not $bundleManifest.key -or -not $bundleManifest.classes -or $bundleManifest.classes.PSObject.Properties.Count -eq 0) {
    throw "The compiled exporter bundle has no valid key or class manifest."
}
$exporters = Join-Path $stage "exporters"
Remove-Item -LiteralPath $exporters -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $exporters | Out-Null
Copy-Item -Path (Join-Path $bundles[0].FullName "*") -Destination $exporters -Recurse -Force
foreach ($class in $bundleManifest.classes.PSObject.Properties) {
    $classPath = Join-Path $exporters ($class.Name -replace '/', [System.IO.Path]::DirectorySeparatorChar)
    if (-not (Test-Path -LiteralPath $classPath -PathType Leaf)) {
        throw "Exporter bundle is missing compiled class: $($class.Name)"
    }
    $actual = (Get-FileHash -LiteralPath $classPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne [string]$class.Value) {
        throw "Exporter class checksum mismatch: $($class.Name)"
    }
}

$metadata = [ordered]@{
    product = "PavoHorizon"
    version = $displayVersion
    platform = "windows"
    architecture = "x86_64"
    commit = $Commit
    minecraft_version = "26.3"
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
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "tools/prepare_native_client.py",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $stage $required) -PathType Leaf)) {
        throw "The full PavoHorizon package is missing required runtime/preparer content: $required"
    }
}
if (Get-ChildItem -LiteralPath $stage -Recurse -File -Filter "*.jar" -Force) {
    throw "Minecraft JARs must never be bundled in the PavoHorizon package."
}

# These paths are deliberately replaced by Pavo's own binaries, lock, sources and exporter bundle.
$overriddenExact = @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "PavoHorizon-BUILD.json",
    "tools/prepare_native_client.py"
)
$overriddenPrefixes = @("crates/horizon-prepare/", "exporters/")
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $stage ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "A file from the complete reference distribution was dropped: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "A reference runtime file changed unexpectedly: $($entry.Path)"
    }
}

# Use 7-Zip, as the reference build does, so hidden files and the full directory tree are retained.
$sevenZip = Get-Command "7z" -ErrorAction Stop
Push-Location $stage
try {
    & $sevenZip.Source a -tzip $archive ".\*" -mx=7 | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "7-Zip failed to create the complete PavoHorizon archive (exit $LASTEXITCODE)." }
} finally {
    Pop-Location
}

$inspection = Join-Path $env:RUNNER_TEMP "pavohorizon-package-inspection"
Remove-Item -LiteralPath $inspection -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive -LiteralPath $archive -DestinationPath $inspection
foreach ($required in @(
    "horizon-client.exe",
    "horizon-prepare.exe",
    "research-lock.json",
    "PavoHorizon-BUILD.json",
    "exporters/manifest.json",
    "exporters/server/dev/horizonlab/parity/VanillaHeightmapOracle.class",
    "exporters/client/dev/horizonlab/parity/VanillaBlockStateBindingOracle.class",
    "crates/horizon-prepare/src/lib.rs",
    "mods/horizon/src/test/java/dev/horizonlab/parity/VanillaHeightmapOracle.java"
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $inspection $required) -PathType Leaf)) {
        throw "Packaged archive failed its extraction check: $required"
    }
}
Assert-WindowsX64 (Join-Path $inspection "horizon-client.exe")
Assert-WindowsX64 (Join-Path $inspection "horizon-prepare.exe")
$expectedClientHash = (Get-FileHash -LiteralPath "target/release/horizon-client.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedClientHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-client.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedClientHash -ne $expectedClientHash) {
    throw "The packaged game executable is not the PavoHorizon client built by this workflow."
}
$expectedPreparerHash = (Get-FileHash -LiteralPath "target/release/horizon-prepare.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
$packagedPreparerHash = (Get-FileHash -LiteralPath (Join-Path $inspection "horizon-prepare.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
if ($packagedPreparerHash -ne $expectedPreparerHash) {
    throw "The packaged resource preparer is not the PavoHorizon preparer built by this workflow."
}
foreach ($entry in $baseFiles) {
    $isOverride = ($overriddenExact -contains $entry.Path) -or
        ($pavoTestSourcePaths -contains $entry.Path) -or
        (@($overriddenPrefixes | Where-Object { $entry.Path.StartsWith($_, [System.StringComparison]::OrdinalIgnoreCase) }).Count -gt 0)
    if ($isOverride) { continue }
    $preservedPath = Join-Path $inspection ($entry.Path.Replace('/', [System.IO.Path]::DirectorySeparatorChar))
    if (-not (Test-Path -LiteralPath $preservedPath -PathType Leaf)) {
        throw "The final ZIP is missing a reference runtime file: $($entry.Path)"
    }
    $preservedHash = (Get-FileHash -LiteralPath $preservedPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($preservedHash -ne $entry.Hash) {
        throw "The final ZIP changed a reference runtime file: $($entry.Path)"
    }
}
$packagedMetadata = Get-Content -Raw -LiteralPath (Join-Path $inspection "PavoHorizon-BUILD.json") | ConvertFrom-Json
if ($packagedMetadata.product -ne "PavoHorizon" -or $packagedMetadata.version -ne $displayVersion -or $packagedMetadata.platform -ne "windows" -or $packagedMetadata.architecture -ne "x86_64") {
    throw "Packaged metadata does not describe this PavoHorizon Windows x64 release."
}
if (Get-ChildItem -LiteralPath $inspection -Recurse -File -Filter "*.jar" -Force) {
    throw "The final archive unexpectedly contains a Minecraft JAR."
}
Get-Item -LiteralPath $archive | Select-Object Name, Length | Format-Table -AutoSize
