param(
    [string]$RequestPath,
    [switch]$Smoke
)

$ErrorActionPreference = "Stop"

function Write-WorkflowOutput([string]$Name, [string]$Value) {
    if ($env:GITHUB_OUTPUT) {
        Add-Content -LiteralPath $env:GITHUB_OUTPUT -Value "$Name=$Value" -Encoding utf8
    }
}

function Get-PeMachine([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "The client executable has no MZ header." }
        $stream.Position = 0x3C
        $offset = $reader.ReadUInt32()
        if ($offset -gt ($stream.Length - 6)) { throw "The client executable has an invalid PE offset." }
        $stream.Position = $offset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "The client executable has no PE signature." }
        return $reader.ReadUInt16()
    }
    finally {
        $stream.Dispose()
    }
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$launcherHome = Join-Path $env:RUNNER_TEMP "horizon-launcher"
$gameHome = Join-Path $env:RUNNER_TEMP "horizon-game"
New-Item -ItemType Directory -Force -Path $launcherHome, $gameHome | Out-Null
$env:HORIZON_LAUNCHER_HOME = $launcherHome
$env:HORIZON_HOME = $gameHome
$launcher = Join-Path $env:GITHUB_WORKSPACE "horizon-src\launcher\target\release\horizon-launcher.exe"

if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
    throw "The launcher executable was not produced by the preceding Cargo build."
}

$request = $null
$requestId = ""
$releaseTag = ""
$baseVersion = "latest"
$profile = "performance"

if ($Smoke) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $fixture = Join-Path $env:GITHUB_WORKSPACE "builder\horizon-remote-builder\fixtures\noop_mod"
    $smokePackage = Join-Path $env:RUNNER_TEMP "remote_builder_smoke.hnmod"
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $fixture,
        $smokePackage,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $false
    )
    $smokeInput = Join-Path $env:RUNNER_TEMP "smoke-input"
    New-Item -ItemType Directory -Force -Path $smokeInput | Out-Null
    Copy-Item -LiteralPath $smokePackage -Destination (Join-Path $smokeInput "remote_builder_smoke.hnmod")
    $smokeArchive = Join-Path $env:RUNNER_TEMP "smoke-mods.zip"
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $smokeInput,
        $smokeArchive,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $false
    )
    $modsDirectory = Join-Path $env:RUNNER_TEMP "native-mods-input"
    $unpacker = Join-Path $env:GITHUB_WORKSPACE "builder\horizon-remote-builder\scripts\unpack_hnmods.py"
    & py -3 $unpacker $smokeArchive $modsDirectory
    if ($LASTEXITCODE -ne 0) { throw "The smoke .hnmod package was rejected." }
}
else {
    if (-not $RequestPath -or -not (Test-Path -LiteralPath $RequestPath -PathType Leaf)) {
        throw "The remote build request JSON was not found."
    }
    $request = Get-Content -LiteralPath $RequestPath -Raw | ConvertFrom-Json
    $requestId = [string]$request.id
    $releaseTag = [string]$request.release_tag
    $baseVersion = [string]$request.base_version
    $profile = [string]$request.profile

    if ($requestId -notmatch "^[a-f0-9]{32}$") { throw "The request id is invalid." }
    if ($releaseTag -notmatch "^remote-build-[a-f0-9]{32}$" -or $releaseTag -ne "remote-build-$requestId") {
        throw "The temporary input release tag is invalid."
    }
    if ($baseVersion -notmatch "^(latest|nightly|v[0-9A-Za-z._-]+)$") { throw "The requested Horizon base version is invalid." }
    if ($profile -notin @("performance", "dev", "release")) { throw "The requested build profile is invalid." }
    if (-not $request.public_key_b64) { throw "The request has no output-encryption public key." }

    $modsArchive = Join-Path $env:RUNNER_TEMP "mods-upload.zip"
    $headers = @{
        Authorization = "Bearer $env:GITHUB_TOKEN"
        Accept = "application/vnd.github+json"
        "X-GitHub-Api-Version" = "2022-11-28"
    }
    $releaseUri = "https://api.github.com/repos/$env:GITHUB_REPOSITORY/releases/tags/$releaseTag"
    $release = Invoke-RestMethod -Method Get -Uri $releaseUri -Headers $headers
    $asset = @($release.assets | Where-Object { $_.name -eq "mods.zip" }) | Select-Object -First 1
    if (-not $asset) { throw "The private input release has no mods.zip asset." }
    Invoke-WebRequest -Method Get -Uri $asset.url -Headers @{
        Authorization = "Bearer $env:GITHUB_TOKEN"
        Accept = "application/octet-stream"
    } -OutFile $modsArchive

    $modsDirectory = Join-Path $env:RUNNER_TEMP "native-mods-input"
    $unpacker = Join-Path $env:GITHUB_WORKSPACE "builder\horizon-remote-builder\scripts\unpack_hnmods.py"
    & py -3 $unpacker $modsArchive $modsDirectory
    if ($LASTEXITCODE -ne 0) { throw "The uploaded native mod package was rejected." }
}

if ($baseVersion -eq "nightly") {
    $nightlyHeaders = @{
        Accept = "application/vnd.github+json"
        "X-GitHub-Api-Version" = "2022-11-28"
    }
    if ($env:GITHUB_TOKEN) {
        $nightlyHeaders.Authorization = "Bearer $env:GITHUB_TOKEN"
    }
    $nightlyRelease = Invoke-RestMethod -Method Get -Uri "https://api.github.com/repos/gerdaroot/Horizon-Offline-Launcher/releases/tags/nightly" -Headers $nightlyHeaders
    $assetNames = @($nightlyRelease.assets | ForEach-Object { $_.name })
    if ($assetNames -notcontains "horizon-windows-x64.zip") {
        throw "The current Nightly has no Windows x64 game asset."
    }
    if ([string]$nightlyRelease.name -notmatch '^Nightly\s+(\d{4}-\d{2}-\d{2})(?:\s+·\s+([0-9A-Fa-f]+))? = Join-Path $env:RUNNER_TEMP "install.stdout"
$installStderr = Join-Path $env:RUNNER_TEMP "install.stderr"
& $launcher --json install $baseVersion 1> $installStdout 2> $installStderr
if ($LASTEXITCODE -ne 0) {
    Get-Content -LiteralPath $installStderr -Tail 30 | ForEach-Object { Write-Host $_ }
    throw "Horizon base installation failed."
}
$installed = Get-Content -LiteralPath $installStdout -Raw | ConvertFrom-Json
$baseTag = [string]$installed.installed
if (-not $baseTag) { throw "The launcher did not report the installed base version." }
Write-Host "Installed base version: $baseTag"

$prepareLog = Join-Path $env:RUNNER_TEMP "prepare.log"
& $launcher prepare --version $baseTag --download *> $prepareLog
if ($LASTEXITCODE -ne 0) {
    Get-Content -LiteralPath $prepareLog -Tail 35 | ForEach-Object {
        if ($_ -notmatch "^[0-9]+\s+\|") { Write-Host $_ }
    }
    throw "Horizon resource preparation failed."
}
Write-Host "Prepared the base version from Mojang's public game-file endpoints."

Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_RUNTIME_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_ID_TOKEN_REQUEST_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_ID_TOKEN_REQUEST_URL -ErrorAction SilentlyContinue
Get-ChildItem Env: | Where-Object { $_.Name -match "TOKEN|SECRET|PASSWORD" } | ForEach-Object {
    Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue
}

$buildDrive = [IO.Path]::GetPathRoot($launcherHome).Substring(0, 1)
$diskBefore = Get-PSDrive -Name $buildDrive
Write-Host "Free disk before native compile on $($buildDrive): $([math]::Round($diskBefore.Free / 1GB, 2)) GiB"
$buildLog = Join-Path $env:RUNNER_TEMP "native-build.log"
& $launcher native-build $modsDirectory --version $baseTag --trust-native-code --profile $profile *> $buildLog
$buildExit = $LASTEXITCODE
$diskAfter = Get-PSDrive -Name $buildDrive
Write-Host "Free disk after native compile on $($buildDrive): $([math]::Round($diskAfter.Free / 1GB, 2)) GiB"
Get-Content -LiteralPath $buildLog | Where-Object {
    $_ -match "^\[\s*\d+:" -or $_ -match "^Built in " -or $_ -match "^Horizon:"
} | ForEach-Object { Write-Host $_ }

if ($buildExit -ne 0) {
    $safeErrors = Get-Content -LiteralPath $buildLog | Where-Object {
        $_ -match "^\s*error(\[E\d+\])?:" -or $_ -match "E_[A-Z_]+:"
    } | Select-Object -First 20
    if ($safeErrors) {
        $safeErrors | ForEach-Object { Write-Host ($_ -replace "[A-Z]:\\[^:]+", "<source-path>") }
    }
    throw "The native client build failed (exit code $buildExit). Source excerpts and full compiler logs were not published."
}

$instancesPath = Join-Path $launcherHome "instances.json"
$buildTag = $null
if (Test-Path -LiteralPath $instancesPath) {
    $store = Get-Content -LiteralPath $instancesPath -Raw | ConvertFrom-Json
    $buildTag = [string]$store.instances.horizon.version
}
$versionsDirectory = Join-Path $launcherHome "versions"
if (-not $buildTag -or -not (Test-Path (Join-Path $versionsDirectory "$buildTag\.installed"))) {
    $latestNative = Get-ChildItem -LiteralPath $versionsDirectory -Directory |
        Where-Object { $_.Name -like "native-*" -and (Test-Path (Join-Path $_.FullName ".installed")) } |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    if ($latestNative) { $buildTag = $latestNative.Name }
}
if (-not $buildTag -or $buildTag -notmatch "^native-[A-Za-z0-9._-]+$") {
    throw "The launcher did not install a native client build."
}

$versionDirectory = Join-Path $versionsDirectory $buildTag
$client = Join-Path $versionDirectory "horizon-client.exe"
$metadata = Join-Path $versionDirectory "native-mods.json"
if (-not (Test-Path -LiteralPath $client -PathType Leaf) -or -not (Test-Path -LiteralPath $metadata -PathType Leaf)) {
    throw "The native build is missing horizon-client.exe or native-mods.json."
}
if ((Get-PeMachine $client) -ne 0x8664) { throw "The remote build did not produce a Windows x64 client." }

$about = Get-Content -LiteralPath $metadata -Raw | ConvertFrom-Json
if ($about.target -ne "client" -or $about.base -ne $baseTag) {
    throw "The native build metadata does not match the requested Windows client base."
}

$payload = Join-Path $env:RUNNER_TEMP "remote-native-payload"
New-Item -ItemType Directory -Force -Path $payload | Out-Null
Copy-Item -LiteralPath $client -Destination (Join-Path $payload "horizon-client.exe")
Copy-Item -LiteralPath $metadata -Destination (Join-Path $payload "native-mods.json")
$nativeData = Join-Path $versionDirectory "native-data"
if (Test-Path -LiteralPath $nativeData -PathType Container) {
    if (Get-ChildItem -LiteralPath $nativeData -Force -Recurse | Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint }) {
        throw "Native build output contains a reparse point; refusing to export it."
    }
    Copy-Item -LiteralPath $nativeData -Destination (Join-Path $payload "native-data") -Recurse
}

$dataFiles = @()
$payloadData = Join-Path $payload "native-data"
if (Test-Path -LiteralPath $payloadData -PathType Container) {
    if (Get-ChildItem -LiteralPath $payloadData -Force -Recurse | Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint }) {
        throw "Native build output contains a reparse point; refusing to export it."
    }
    $dataFiles = @(Get-ChildItem -LiteralPath $payloadData -File -Recurse | ForEach-Object {
        [ordered]@{
            path = $_.FullName.Substring($payloadData.Length).TrimStart("\").Replace("\", "/")
            size = $_.Length
            sha256 = Get-Sha256 $_.FullName
        }
    })
}

$manifest = [ordered]@{
    format = 1
    base_version = $baseTag
    build_version = $buildTag
    horizon_commit = [string]$about.horizon
    horizon_mixins = [string]$about.horizon_mixins
    profile = [string]$about.profile
    rust = [string]$about.rust
    target = [string]$about.target
    rust_target = [string]$about.rust_target
    mods = @($about.mods)
    client_sha256 = Get-Sha256 $client
    metadata_sha256 = Get-Sha256 $metadata
    native_data = $dataFiles
    source_repository = $env:GITHUB_REPOSITORY
    source_commit = (git -C (Join-Path $env:GITHUB_WORKSPACE "horizon-src") rev-parse HEAD).Trim()
    builder_commit = $env:GITHUB_SHA
    smoke_test = [bool]$Smoke
}
$manifest | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath (Join-Path $payload "build-manifest.json") -Encoding utf8

$summary = @(
    "## Remote native build verified",
    "",
    "- Base: $baseTag",
    "- Build: $buildTag",
    "- Horizon commit: $($about.horizon)",
    "- Profile: $($about.profile)",
    "- Target: Windows x64",
    "- Client SHA-256: $(Get-Sha256 $client)",
    "- Smoke test: $Smoke"
) -join "\`n"
if ($env:GITHUB_STEP_SUMMARY) {
    Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value $summary -Encoding utf8
}

if ($Smoke) {
    Write-Host "Smoke test passed. The compiled client and metadata were verified."
    Write-WorkflowOutput "build_version" $buildTag
    exit 0
}

$payloadZip = Join-Path $env:RUNNER_TEMP "remote-native-payload.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $payload,
    $payloadZip,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $false
)

$publicPem = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([string]$request.public_key_b64))
$rsa = [System.Security.Cryptography.RSA]::Create()
$rsa.ImportFromPem($publicPem)
$aesKey = New-Object byte[] 32
$nonce = New-Object byte[] 12
$tag = New-Object byte[] 16
[System.Security.Cryptography.RandomNumberGenerator]::Fill($aesKey)
[System.Security.Cryptography.RandomNumberGenerator]::Fill($nonce)
$plain = [System.IO.File]::ReadAllBytes($payloadZip)
$cipher = New-Object byte[] $plain.Length
$aes = [System.Security.Cryptography.AesGcm]::new($aesKey, 16)
$aes.Encrypt($nonce, $plain, $cipher, $tag)
$wrappedKey = $rsa.Encrypt($aesKey, [System.Security.Cryptography.RSAEncryptionPadding]::OaepSHA256)
$encryptedPath = Join-Path $env:GITHUB_WORKSPACE "remote-build.hbr"
$stream = [System.IO.File]::Open($encryptedPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write)
try {
    $magic = [byte[]](0x48, 0x42, 0x52, 0x31)
    $length = [BitConverter]::GetBytes([UInt16]$wrappedKey.Length)
    $stream.Write($magic, 0, $magic.Length)
    $stream.Write($length, 0, $length.Length)
    $stream.Write($wrappedKey, 0, $wrappedKey.Length)
    $stream.Write($nonce, 0, $nonce.Length)
    $stream.Write($tag, 0, $tag.Length)
    $stream.Write($cipher, 0, $cipher.Length)
}
finally {
    $stream.Dispose()
    $aes.Dispose()
    $rsa.Dispose()
    [Array]::Clear($aesKey, 0, $aesKey.Length)
}

Write-WorkflowOutput "build_version" $buildTag
Write-Host "Encrypted the native build for its owner. No Minecraft assets or source files were included."
) {
        throw "Could not resolve the current Nightly version from its signed release name."
    }
    $baseVersion = "nightly-$($Matches[1])"
    if ($Matches[2]) { $baseVersion += "-$($Matches[2])" }
    Write-Host "Resolved current Nightly to $baseVersion"
}

Write-WorkflowOutput "request_id" $requestId
Write-WorkflowOutput "release_tag" $releaseTag
Write-WorkflowOutput "smoke" ([string]$Smoke)

$installStdout = Join-Path $env:RUNNER_TEMP "install.stdout"
$installStderr = Join-Path $env:RUNNER_TEMP "install.stderr"
& $launcher --json install $baseVersion 1> $installStdout 2> $installStderr
if ($LASTEXITCODE -ne 0) {
    Get-Content -LiteralPath $installStderr -Tail 30 | ForEach-Object { Write-Host $_ }
    throw "Horizon base installation failed."
}
$installed = Get-Content -LiteralPath $installStdout -Raw | ConvertFrom-Json
$baseTag = [string]$installed.installed
if (-not $baseTag) { throw "The launcher did not report the installed base version." }
Write-Host "Installed base version: $baseTag"

$prepareLog = Join-Path $env:RUNNER_TEMP "prepare.log"
& $launcher prepare --version $baseTag --download *> $prepareLog
if ($LASTEXITCODE -ne 0) {
    Get-Content -LiteralPath $prepareLog -Tail 35 | ForEach-Object {
        if ($_ -notmatch "^[0-9]+\s+\|") { Write-Host $_ }
    }
    throw "Horizon resource preparation failed."
}
Write-Host "Prepared the base version from Mojang's public game-file endpoints."

Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_RUNTIME_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_ID_TOKEN_REQUEST_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:ACTIONS_ID_TOKEN_REQUEST_URL -ErrorAction SilentlyContinue
Get-ChildItem Env: | Where-Object { $_.Name -match "TOKEN|SECRET|PASSWORD" } | ForEach-Object {
    Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue
}

$buildDrive = [IO.Path]::GetPathRoot($launcherHome).Substring(0, 1)
$diskBefore = Get-PSDrive -Name $buildDrive
Write-Host "Free disk before native compile on $($buildDrive): $([math]::Round($diskBefore.Free / 1GB, 2)) GiB"
$buildLog = Join-Path $env:RUNNER_TEMP "native-build.log"
& $launcher native-build $modsDirectory --version $baseTag --trust-native-code --profile $profile *> $buildLog
$buildExit = $LASTEXITCODE
$diskAfter = Get-PSDrive -Name $buildDrive
Write-Host "Free disk after native compile on $($buildDrive): $([math]::Round($diskAfter.Free / 1GB, 2)) GiB"
Get-Content -LiteralPath $buildLog | Where-Object {
    $_ -match "^\[\s*\d+:" -or $_ -match "^Built in " -or $_ -match "^Horizon:"
} | ForEach-Object { Write-Host $_ }

if ($buildExit -ne 0) {
    $safeErrors = Get-Content -LiteralPath $buildLog | Where-Object {
        $_ -match "^\s*error(\[E\d+\])?:" -or $_ -match "E_[A-Z_]+:"
    } | Select-Object -First 20
    if ($safeErrors) {
        $safeErrors | ForEach-Object { Write-Host ($_ -replace "[A-Z]:\\[^:]+", "<source-path>") }
    }
    throw "The native client build failed (exit code $buildExit). Source excerpts and full compiler logs were not published."
}

$instancesPath = Join-Path $launcherHome "instances.json"
$buildTag = $null
if (Test-Path -LiteralPath $instancesPath) {
    $store = Get-Content -LiteralPath $instancesPath -Raw | ConvertFrom-Json
    $buildTag = [string]$store.instances.horizon.version
}
$versionsDirectory = Join-Path $launcherHome "versions"
if (-not $buildTag -or -not (Test-Path (Join-Path $versionsDirectory "$buildTag\.installed"))) {
    $latestNative = Get-ChildItem -LiteralPath $versionsDirectory -Directory |
        Where-Object { $_.Name -like "native-*" -and (Test-Path (Join-Path $_.FullName ".installed")) } |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1
    if ($latestNative) { $buildTag = $latestNative.Name }
}
if (-not $buildTag -or $buildTag -notmatch "^native-[A-Za-z0-9._-]+$") {
    throw "The launcher did not install a native client build."
}

$versionDirectory = Join-Path $versionsDirectory $buildTag
$client = Join-Path $versionDirectory "horizon-client.exe"
$metadata = Join-Path $versionDirectory "native-mods.json"
if (-not (Test-Path -LiteralPath $client -PathType Leaf) -or -not (Test-Path -LiteralPath $metadata -PathType Leaf)) {
    throw "The native build is missing horizon-client.exe or native-mods.json."
}
if ((Get-PeMachine $client) -ne 0x8664) { throw "The remote build did not produce a Windows x64 client." }

$about = Get-Content -LiteralPath $metadata -Raw | ConvertFrom-Json
if ($about.target -ne "client" -or $about.base -ne $baseTag) {
    throw "The native build metadata does not match the requested Windows client base."
}

$payload = Join-Path $env:RUNNER_TEMP "remote-native-payload"
New-Item -ItemType Directory -Force -Path $payload | Out-Null
Copy-Item -LiteralPath $client -Destination (Join-Path $payload "horizon-client.exe")
Copy-Item -LiteralPath $metadata -Destination (Join-Path $payload "native-mods.json")
$nativeData = Join-Path $versionDirectory "native-data"
if (Test-Path -LiteralPath $nativeData -PathType Container) {
    if (Get-ChildItem -LiteralPath $nativeData -Force -Recurse | Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint }) {
        throw "Native build output contains a reparse point; refusing to export it."
    }
    Copy-Item -LiteralPath $nativeData -Destination (Join-Path $payload "native-data") -Recurse
}

$dataFiles = @()
$payloadData = Join-Path $payload "native-data"
if (Test-Path -LiteralPath $payloadData -PathType Container) {
    if (Get-ChildItem -LiteralPath $payloadData -Force -Recurse | Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint }) {
        throw "Native build output contains a reparse point; refusing to export it."
    }
    $dataFiles = @(Get-ChildItem -LiteralPath $payloadData -File -Recurse | ForEach-Object {
        [ordered]@{
            path = $_.FullName.Substring($payloadData.Length).TrimStart("\").Replace("\", "/")
            size = $_.Length
            sha256 = Get-Sha256 $_.FullName
        }
    })
}

$manifest = [ordered]@{
    format = 1
    base_version = $baseTag
    build_version = $buildTag
    horizon_commit = [string]$about.horizon
    horizon_mixins = [string]$about.horizon_mixins
    profile = [string]$about.profile
    rust = [string]$about.rust
    target = [string]$about.target
    rust_target = [string]$about.rust_target
    mods = @($about.mods)
    client_sha256 = Get-Sha256 $client
    metadata_sha256 = Get-Sha256 $metadata
    native_data = $dataFiles
    source_repository = $env:GITHUB_REPOSITORY
    source_commit = (git -C (Join-Path $env:GITHUB_WORKSPACE "horizon-src") rev-parse HEAD).Trim()
    builder_commit = $env:GITHUB_SHA
    smoke_test = [bool]$Smoke
}
$manifest | ConvertTo-Json -Depth 100 | Set-Content -LiteralPath (Join-Path $payload "build-manifest.json") -Encoding utf8

$summary = @(
    "## Remote native build verified",
    "",
    "- Base: $baseTag",
    "- Build: $buildTag",
    "- Horizon commit: $($about.horizon)",
    "- Profile: $($about.profile)",
    "- Target: Windows x64",
    "- Client SHA-256: $(Get-Sha256 $client)",
    "- Smoke test: $Smoke"
) -join "\`n"
if ($env:GITHUB_STEP_SUMMARY) {
    Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value $summary -Encoding utf8
}

if ($Smoke) {
    Write-Host "Smoke test passed. The compiled client and metadata were verified."
    Write-WorkflowOutput "build_version" $buildTag
    exit 0
}

$payloadZip = Join-Path $env:RUNNER_TEMP "remote-native-payload.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory(
    $payload,
    $payloadZip,
    [System.IO.Compression.CompressionLevel]::Optimal,
    $false
)

$publicPem = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String([string]$request.public_key_b64))
$rsa = [System.Security.Cryptography.RSA]::Create()
$rsa.ImportFromPem($publicPem)
$aesKey = New-Object byte[] 32
$nonce = New-Object byte[] 12
$tag = New-Object byte[] 16
[System.Security.Cryptography.RandomNumberGenerator]::Fill($aesKey)
[System.Security.Cryptography.RandomNumberGenerator]::Fill($nonce)
$plain = [System.IO.File]::ReadAllBytes($payloadZip)
$cipher = New-Object byte[] $plain.Length
$aes = [System.Security.Cryptography.AesGcm]::new($aesKey, 16)
$aes.Encrypt($nonce, $plain, $cipher, $tag)
$wrappedKey = $rsa.Encrypt($aesKey, [System.Security.Cryptography.RSAEncryptionPadding]::OaepSHA256)
$encryptedPath = Join-Path $env:GITHUB_WORKSPACE "remote-build.hbr"
$stream = [System.IO.File]::Open($encryptedPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write)
try {
    $magic = [byte[]](0x48, 0x42, 0x52, 0x31)
    $length = [BitConverter]::GetBytes([UInt16]$wrappedKey.Length)
    $stream.Write($magic, 0, $magic.Length)
    $stream.Write($length, 0, $length.Length)
    $stream.Write($wrappedKey, 0, $wrappedKey.Length)
    $stream.Write($nonce, 0, $nonce.Length)
    $stream.Write($tag, 0, $tag.Length)
    $stream.Write($cipher, 0, $cipher.Length)
}
finally {
    $stream.Dispose()
    $aes.Dispose()
    $rsa.Dispose()
    [Array]::Clear($aesKey, 0, $aesKey.Length)
}

Write-WorkflowOutput "build_version" $buildTag
Write-Host "Encrypted the native build for its owner. No Minecraft assets or source files were included."
