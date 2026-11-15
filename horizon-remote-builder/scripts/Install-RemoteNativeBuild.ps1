param(
    [Parameter(Mandatory = $true)]
    [string]$ArtifactZip,
    [string]$LauncherHome = "",
    [string]$Instance = "horizon",
    [string]$LauncherExe
)

$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($LauncherHome)) {
    if (-not [string]::IsNullOrWhiteSpace($env:HORIZON_LAUNCHER_HOME)) {
        $LauncherHome = $env:HORIZON_LAUNCHER_HOME
    }
    else {
        $locationFile = $env:HORIZON_LAUNCHER_LOCATION_FILE
        if ([string]::IsNullOrWhiteSpace($locationFile)) {
            $locationFile = Join-Path $env:APPDATA "horizon-launcher-location\location.json"
        }
        if (Test-Path -LiteralPath $locationFile -PathType Leaf) {
            try {
                $location = Get-Content -LiteralPath $locationFile -Raw | ConvertFrom-Json
                $configured = [string]$location.roots.launcher
                if ($location.version -eq 1 -and -not [string]::IsNullOrWhiteSpace($configured) -and
                    (Test-Path -LiteralPath $configured -PathType Container)) {
                    $LauncherHome = $configured
                }
            }
            catch {
                Write-Warning "Could not read the configured launcher location; using the default data folder."
            }
        }
        if ([string]::IsNullOrWhiteSpace($LauncherHome)) {
            $LauncherHome = Join-Path $env:APPDATA "horizon-launcher"
        }
    }
}
$LauncherHome = [System.IO.Path]::GetFullPath($LauncherHome)

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-PeMachine([string]$Path) {
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $reader = [System.IO.BinaryReader]::new($stream)
        if ($reader.ReadUInt16() -ne 0x5A4D) { throw "The executable has no MZ header." }
        $stream.Position = 0x3C
        $offset = $reader.ReadUInt32()
        if ($offset -gt ($stream.Length - 6)) { throw "The executable has an invalid PE offset." }
        $stream.Position = $offset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "The executable has no PE signature." }
        return $reader.ReadUInt16()
    }
    finally {
        $stream.Dispose()
    }
}

function Expand-SafeZip([string]$ZipPath, [string]$Destination) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $root = [System.IO.Path]::GetFullPath($Destination).TrimEnd("\") + "\"
    $archive = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        if ($archive.Entries.Count -gt 4096) { throw "The build archive has too many entries." }
        $total = [int64]0
        foreach ($entry in $archive.Entries) {
            $name = $entry.FullName
            if (-not $name -or $name.Contains("\") -or $name.Contains(":") -or $name.Contains([char]0)) {
                throw "The build archive contains an unsafe path."
            }
            $relative = $name.Replace("/", "\").TrimEnd("\")
            if (-not $relative -or $relative.Split("\") -contains ".." -or $relative.StartsWith("\")) {
                throw "The build archive contains an unsafe path."
            }
            $mode = ($entry.ExternalAttributes -shr 16) -band 0xF000
            if ($mode -eq 0xA000) { throw "The build archive contains a symbolic link." }
            $target = [System.IO.Path]::GetFullPath((Join-Path $Destination $relative))
            if (-not $target.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase)) {
                throw "The build archive path escapes its destination."
            }
            if ($name.EndsWith("/")) {
                [System.IO.Directory]::CreateDirectory($target) | Out-Null
                continue
            }
            $total += $entry.Length
            if ($total -gt 536870912) { throw "The build archive expands beyond 512 MiB." }
            [System.IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($target)) | Out-Null
            $input = $entry.Open()
            $output = [System.IO.File]::Open($target, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write)
            try {
                $input.CopyTo($output)
            }
            finally {
                $output.Dispose()
                $input.Dispose()
            }
        }
    }
    finally {
        $archive.Dispose()
    }
}

if (-not (Test-Path -LiteralPath $ArtifactZip -PathType Leaf)) {
    throw "Build archive not found: $ArtifactZip"
}
if (-not $Instance -or $Instance -match "[\\/:]") {
    throw "Instance must be its Horizon instance id, such as horizon."
}
if (Get-Process -Name "horizon-launcher", "horizon-client" -ErrorAction SilentlyContinue) {
    throw "Close Horizon and the game before importing a remote build."
}

$temp = Join-Path $env:TEMP ("horizon-remote-import-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $temp | Out-Null
$destination = $null

try {
    Expand-SafeZip $ArtifactZip $temp
    $manifestPath = Join-Path $temp "build-manifest.json"
    $clientPath = Join-Path $temp "horizon-client.exe"
    $metadataPath = Join-Path $temp "native-mods.json"
    foreach ($required in @($manifestPath, $clientPath, $metadataPath)) {
        if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
            throw "The build archive is missing $([System.IO.Path]::GetFileName($required))."
        }
    }

    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $about = Get-Content -LiteralPath $metadataPath -Raw | ConvertFrom-Json
    if ($manifest.format -ne 1 -or $manifest.smoke_test -eq $true) {
        throw "This is not an importable native client build."
    }
    $baseVersion = [string]$manifest.base_version
    $buildVersion = [string]$manifest.build_version
    if ($baseVersion -notmatch "^[A-Za-z0-9._-]+$" -or $buildVersion -notmatch "^native-[A-Za-z0-9._-]+$") {
        throw "The build manifest contains an invalid version tag."
    }
    if ($manifest.target -ne "client" -or $about.target -ne "client" -or $about.base -ne $baseVersion) {
        throw "The build metadata does not describe this client/base combination."
    }
    if ([string]$about.horizon -ne [string]$manifest.horizon_commit -or
        [string]$about.horizon_mixins -ne [string]$manifest.horizon_mixins -or
        [string]$about.profile -ne [string]$manifest.profile -or
        [string]$about.rust_target -ne [string]$manifest.rust_target) {
        throw "The build manifest does not match native-mods.json."
    }
    if ((Get-Sha256 $clientPath) -ne [string]$manifest.client_sha256) {
        throw "The compiled client failed its SHA-256 check."
    }
    if ((Get-Sha256 $metadataPath) -ne [string]$manifest.metadata_sha256) {
        throw "The native mod metadata failed its SHA-256 check."
    }
    if ((Get-PeMachine $clientPath) -ne 0x8664) {
        throw "This artifact is not a Windows x64 client."
    }

    $payloadData = Join-Path $temp "native-data"
    foreach ($item in @($manifest.native_data)) {
        $relative = [string]$item.path
        if (-not $relative -or $relative.Contains("\") -or $relative.Contains(":") -or $relative.StartsWith("/") -or
            $relative.Split("/") -contains ".." -or $relative.Split("/") -contains ".") {
            throw "The manifest contains an unsafe native-data path."
        }
        $file = Join-Path $payloadData ($relative.Replace("/", "\"))
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
            throw "A native-data file is missing: $relative"
        }
        if ((Get-Item -LiteralPath $file).Length -ne [int64]$item.size -or (Get-Sha256 $file) -ne [string]$item.sha256) {
            throw "A native-data file failed its integrity check: $relative"
        }
    }

    $versionsDirectory = Join-Path $LauncherHome "versions"
    $baseDirectory = Join-Path $versionsDirectory $baseVersion
    $baseInstalled = Test-Path -LiteralPath (Join-Path $baseDirectory ".installed") -PathType Leaf
    $resourceRoot = Join-Path $baseDirectory ".local\horizon-client"
    $preparedManifest = if (Test-Path -LiteralPath $resourceRoot -PathType Container) {
        Get-ChildItem -LiteralPath $resourceRoot -Filter "horizon-resources.json" -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    else {
        $null
    }

    if (-not $baseInstalled -or -not $preparedManifest) {
        if (-not $LauncherExe -or -not (Test-Path -LiteralPath $LauncherExe -PathType Leaf)) {
            throw "Base version $baseVersion must be installed and prepared. Pass -LauncherExe to install and prepare it automatically."
        }
        $env:HORIZON_LAUNCHER_HOME = $LauncherHome
        if (-not $baseInstalled) {
            & $LauncherExe install $baseVersion
            if ($LASTEXITCODE -ne 0) { throw "Could not install base version $baseVersion." }
        }
        & $LauncherExe prepare --version $baseVersion --download
        if ($LASTEXITCODE -ne 0) { throw "Could not prepare base version $baseVersion from Mojang." }
        $preparedManifest = Get-ChildItem -LiteralPath $resourceRoot -Filter "horizon-resources.json" -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $preparedManifest) { throw "Horizon did not create its prepared-resource manifest." }
    }

    $baseClient = Join-Path $baseDirectory "horizon-client.exe"
    if (-not (Test-Path -LiteralPath $baseClient -PathType Leaf) -or (Get-PeMachine $baseClient) -ne 0x8664) {
        throw "The installed base version is not a prepared Windows x64 client."
    }

    $destination = Join-Path $versionsDirectory $buildVersion
    if (Test-Path -LiteralPath $destination) {
        $existingMetadata = Join-Path $destination "native-mods.json"
        $existingClient = Join-Path $destination "horizon-client.exe"
        $existingMarker = Join-Path $destination ".installed"
        $existingResourceRoot = Join-Path $destination ".local\horizon-client"
        $existingResources = if (Test-Path -LiteralPath $existingResourceRoot -PathType Container) {
            Get-ChildItem -LiteralPath $existingResourceRoot -Filter "horizon-resources.json" -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        }
        else {
            $null
        }
        $expectedNativeData = @()
        if ($manifest.native_data) { $expectedNativeData = @($manifest.native_data) }
        $existingDataRoot = Join-Path $destination "native-data"
        $existingDataFiles = @()
        if (Test-Path -LiteralPath $existingDataRoot -PathType Container) {
            $existingDataFiles = @(Get-ChildItem -LiteralPath $existingDataRoot -File -Recurse)
        }
        $existingDataMatches = $existingDataFiles.Count -eq $expectedNativeData.Count
        if (Test-Path -LiteralPath $existingDataRoot -PathType Leaf) {
            $existingDataMatches = $false
        }
        if ($existingDataMatches) {
            foreach ($item in $expectedNativeData) {
                $relative = [string]$item.path
                $existingFile = Join-Path $existingDataRoot ($relative.Replace("/", "\"))
                if (-not (Test-Path -LiteralPath $existingFile -PathType Leaf) -or
                    (Get-Item -LiteralPath $existingFile).Length -ne [int64]$item.size -or
                    (Get-Sha256 $existingFile) -ne [string]$item.sha256) {
                    $existingDataMatches = $false
                    break
                }
            }
        }
        if ((Test-Path -LiteralPath $existingMetadata) -and (Test-Path -LiteralPath $existingClient) -and
            (Test-Path -LiteralPath $existingMarker) -and ($null -ne $existingResources) -and
            (Get-Sha256 $existingMetadata) -eq [string]$manifest.metadata_sha256 -and
            (Get-Sha256 $existingClient) -eq [string]$manifest.client_sha256 -and
            $existingDataMatches) {
            Write-Host "This exact native build is already installed."
        }
        else {
            throw "Version folder already exists with different or incomplete contents: $buildVersion"
        }
    }
    else {
        New-Item -ItemType Directory -Force -Path $versionsDirectory | Out-Null
        New-Item -ItemType Directory -Path $destination | Out-Null
        & robocopy $baseDirectory $destination /E /COPY:DAT /DCOPY:DAT /R:1 /W:1 /NFL /NDL /NJH /NJS /NP
        $copyCode = $LASTEXITCODE
        if ($copyCode -ge 8) { throw "Could not copy the local base version (robocopy exit $copyCode)." }

        foreach ($name in @("horizon-client.exe", "native-mods.json", ".installed")) {
            Remove-Item -LiteralPath (Join-Path $destination $name) -Force -ErrorAction SilentlyContinue
        }
        Remove-Item -LiteralPath (Join-Path $destination "native-data") -Recurse -Force -ErrorAction SilentlyContinue

        Copy-Item -LiteralPath $clientPath -Destination (Join-Path $destination "horizon-client.exe")
        Copy-Item -LiteralPath $metadataPath -Destination (Join-Path $destination "native-mods.json")
        if (Test-Path -LiteralPath $payloadData -PathType Container) {
            Copy-Item -LiteralPath $payloadData -Destination (Join-Path $destination "native-data") -Recurse
        }
        New-Item -ItemType File -Path (Join-Path $destination ".installed") | Out-Null
    }

    $instancesPath = Join-Path $LauncherHome "instances.json"
    if (Test-Path -LiteralPath $instancesPath) {
        $store = Get-Content -LiteralPath $instancesPath -Raw | ConvertFrom-Json -AsHashtable
    }
    else {
        $store = [ordered]@{ instances = [ordered]@{} }
    }
    if (-not $store.Contains("instances")) { $store["instances"] = [ordered]@{} }
    if (-not $store["instances"].Contains($Instance)) { $store["instances"][$Instance] = [ordered]@{} }
    $store["instances"][$Instance]["version"] = $buildVersion
    $temporaryStore = "$instancesPath.remote.tmp"
    $json = ConvertTo-Json -InputObject $store -Depth 100
    [System.IO.File]::WriteAllText($temporaryStore, $json, [System.Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $temporaryStore -Destination $instancesPath -Force

    Write-Host "Installed remote native build $buildVersion."
    Write-Host "Instance id $Instance now uses this build."
    Write-Host "Minecraft assets and libraries remained local; only the compiled client and native-data were imported."
}
catch {
    if ($destination -and (Test-Path -LiteralPath $destination) -and -not (Test-Path -LiteralPath (Join-Path $destination ".installed"))) {
        Remove-Item -LiteralPath $destination -Recurse -Force -ErrorAction SilentlyContinue
    }
    throw
}
finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}
