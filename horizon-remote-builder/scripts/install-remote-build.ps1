param(
    [string]$LauncherHome = $env:HORIZON_LAUNCHER_HOME
)

$ErrorActionPreference = "Stop"
$packageRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$buildDirs = @(Get-ChildItem -LiteralPath $packageRoot -Directory | Where-Object {
    Test-Path -LiteralPath (Join-Path $_.FullName "remote-build.json")
})
if ($buildDirs.Count -ne 1) {
    throw "Expected exactly one client build folder beside this script."
}

$buildDir = $buildDirs[0].FullName
$metadata = Get-Content -LiteralPath (Join-Path $buildDir "remote-build.json") -Raw | ConvertFrom-Json
if ($metadata.target -ne "client" -or $metadata.os -ne "windows" -or $metadata.architecture -ne "x86_64") {
    throw "This package is not a Windows x64 Horizon client build."
}
if (-not $metadata.version) {
    throw "remote-build.json does not contain a version tag."
}
if (-not (Test-Path -LiteralPath (Join-Path $buildDir "horizon-client.exe"))) {
    throw "horizon-client.exe is missing."
}

$sumFile = Join-Path $buildDir "SHA256SUMS"
if (-not (Test-Path -LiteralPath $sumFile)) {
    throw "SHA256SUMS is missing."
}
foreach ($line in Get-Content -LiteralPath $sumFile) {
    if ($line -notmatch '^([0-9a-fA-F]{64})  (.+)$') {
        throw "Invalid SHA256SUMS entry."
    }
    $expected = $Matches[1].ToLowerInvariant()
    $relative = $Matches[2].Replace("/", "\")
    if ([IO.Path]::IsPathRooted($relative) -or $relative -match '(^|\\)\.\.(\\|$)') {
        throw "Unsafe path in SHA256SUMS."
    }
    $file = Join-Path $buildDir $relative
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
        throw "Missing file listed in SHA256SUMS: $relative"
    }
    $actual = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch: $relative"
    }
}

if (-not $LauncherHome) {
    if (-not $env:APPDATA) {
        throw "APPDATA is not set. Pass -LauncherHome with your Horizon launcher data folder."
    }
    $LauncherHome = Join-Path $env:APPDATA "horizon-launcher"
}
$versions = Join-Path $LauncherHome "versions"
$target = Join-Path $versions $metadata.version
if (Test-Path -LiteralPath $target) {
    throw "Version already exists; it will not be overwritten: $target"
}
New-Item -ItemType Directory -Force -Path $versions | Out-Null
& robocopy $buildDir $target /E /COPY:DAT /DCOPY:DAT /R:1 /W:1 /NFL /NDL /NP
if ($LASTEXITCODE -ge 8) {
    throw "Robocopy failed with exit code $LASTEXITCODE."
}
Write-Host "Installed Horizon client build $($metadata.version) to $target"
Write-Host "Open Horizon Launcher and select this version in your instance."
