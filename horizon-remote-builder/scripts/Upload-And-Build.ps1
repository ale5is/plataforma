param(
    [Parameter(Mandatory = $true)]
    [string[]]$Mods,
    [ValidateSet("performance", "dev", "release")]
    [string]$Profile = "performance",
    [string]$BaseVersion = "latest",
    [string]$Instance = "horizon",
    [string]$LauncherHome = "",
    [string]$LauncherExe,
    [string]$OutputDirectory = (Join-Path $PWD "remote-native-build")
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
$repository = "ale5is/plataforma"
$branch = "horizon-remote-builder"

function Get-PlainText([System.Security.SecureString]$Value) {
    $pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($Value)
    try {
        return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer)
    }
    finally {
        [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer)
    }
}

function Invoke-GitHub([string]$Method, [string]$Uri, $Body = $null, [string]$Accept = "application/vnd.github+json") {
    $headers = @{
        Authorization = "Bearer $script:token"
        Accept = $Accept
        "X-GitHub-Api-Version" = "2022-11-28"
    }
    if ($null -eq $Body) {
        return Invoke-RestMethod -Method $Method -Uri $Uri -Headers $headers
    }
    return Invoke-RestMethod -Method $Method -Uri $Uri -Headers $headers -ContentType "application/json" -Body ($Body | ConvertTo-Json -Depth 20 -Compress)
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$excludedBuildDirectories = @(
    ".git", ".hg", ".svn", ".vs", ".idea",
    "target", "bin", "obj", "node_modules", "__pycache__"
)

function Copy-ModTree {
    param(
        [Parameter(Mandatory = $true)][string]$SourcePath,
        [Parameter(Mandatory = $true)][string]$DestinationPath
    )
    New-Item -ItemType Directory -Force -Path $DestinationPath | Out-Null
    foreach ($entry in Get-ChildItem -LiteralPath $SourcePath -Force) {
        if ($entry.PSIsContainer -and $excludedBuildDirectories -contains $entry.Name.ToLowerInvariant()) {
            continue
        }
        $target = Join-Path $DestinationPath $entry.Name
        if ($entry.PSIsContainer) {
            Copy-ModTree -SourcePath $entry.FullName -DestinationPath $target
        }
        else {
            Copy-Item -LiteralPath $entry.FullName -Destination $target
        }
    }
}

function Decrypt-RemoteBuild([string]$EncryptedPath, [string]$OutputPath, [System.Security.Cryptography.RSA]$Rsa) {
    $bytes = [System.IO.File]::ReadAllBytes($EncryptedPath)
    if ($bytes.Length -lt 6 -or $bytes[0] -ne 0x48 -or $bytes[1] -ne 0x42 -or $bytes[2] -ne 0x52 -or $bytes[3] -ne 0x31) {
        throw "The remote build has an unknown encrypted-file format."
    }
    $keyLength = [BitConverter]::ToUInt16($bytes, 4)
    $offset = 6
    if ($keyLength -lt 256 -or $keyLength -gt 1024 -or $bytes.Length -lt ($offset + $keyLength + 28)) {
        throw "The encrypted build header is invalid."
    }
    $wrappedKey = New-Object byte[] $keyLength
    [Array]::Copy($bytes, $offset, $wrappedKey, 0, $keyLength)
    $offset += $keyLength
    $nonce = New-Object byte[] 12
    [Array]::Copy($bytes, $offset, $nonce, 0, 12)
    $offset += 12
    $authTag = New-Object byte[] 16
    [Array]::Copy($bytes, $offset, $authTag, 0, 16)
    $offset += 16
    $cipherLength = $bytes.Length - $offset
    $cipher = New-Object byte[] $cipherLength
    [Array]::Copy($bytes, $offset, $cipher, 0, $cipherLength)

    $aesKey = $Rsa.Decrypt($wrappedKey, [System.Security.Cryptography.RSAEncryptionPadding]::OaepSHA256)
    $plain = New-Object byte[] $cipherLength
    $aes = [System.Security.Cryptography.AesGcm]::new($aesKey, 16)
    try {
        $aes.Decrypt($nonce, $cipher, $authTag, $plain)
        [System.IO.File]::WriteAllBytes($OutputPath, $plain)
    }
    finally {
        $aes.Dispose()
        [Array]::Clear($aesKey, 0, $aesKey.Length)
    }
}

if ($env:GH_TOKEN) {
    $token = $env:GH_TOKEN
}
else {
    $secureToken = Read-Host "GitHub fine-grained token (Contents read/write, Actions read)" -AsSecureString
    $token = Get-PlainText $secureToken
}
if (-not $token) { throw "A GitHub token is required." }

if ($BaseVersion -notmatch "^(latest|nightly|v[0-9A-Za-z._-]+)$") {
    throw "BaseVersion must be latest, nightly, or an exact Horizon release tag."
}
if (-not $Instance -or $Instance -match "[\\/:]") {
    throw "Instance must be an instance id, such as horizon."
}

$temp = Join-Path $env:TEMP ("horizon-remote-upload-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $temp | Out-Null
$staging = Join-Path $temp "mods"
New-Item -ItemType Directory -Path $staging | Out-Null
$zipPath = Join-Path $temp "mods.zip"
$releaseTag = $null
$releaseId = $null
$requestPath = $null
$requestSha = $null
$rsa = [System.Security.Cryptography.RSA]::Create()
$rsa.KeySize = 3072

try {
    foreach ($inputPath in $Mods) {
        $resolved = (Resolve-Path -LiteralPath $inputPath).Path
        if (Test-Path -LiteralPath $resolved -PathType Leaf) {
            $extension = [System.IO.Path]::GetExtension($resolved).ToLowerInvariant()
            if ($extension -notin @(".hnmod", ".hmod")) {
                throw "A file input must be a .hnmod or .hmod package. A .hmod must contain native code."
            }
            $item = Get-Item -LiteralPath $resolved -Force
            if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                throw "Symbolic links and reparse points are not accepted: $resolved"
            }
            $target = Join-Path $staging ([System.IO.Path]::GetFileName($resolved))
            if (Test-Path -LiteralPath $target) { throw "Duplicate input file name: $target" }
            Copy-Item -LiteralPath $resolved -Destination $target
            continue
        }

        if (-not (Test-Path -LiteralPath $resolved -PathType Container)) {
            throw "Mod input is not a file or folder: $resolved"
        }
        $links = Get-ChildItem -LiteralPath $resolved -Force -Recurse |
            Where-Object { $_.Attributes -band [System.IO.FileAttributes]::ReparsePoint }
        if ($links) {
            throw "The selected folder contains symbolic links or reparse points. Remove them before uploading."
        }
        $children = Get-ChildItem -LiteralPath $resolved -Force
        foreach ($child in $children) {
            if ($child.PSIsContainer -and $excludedBuildDirectories -contains $child.Name.ToLowerInvariant()) {
                continue
            }
            $target = Join-Path $staging $child.Name
            if (Test-Path -LiteralPath $target) { throw "Two inputs contain the same top-level name: $($child.Name)" }
            if ($child.PSIsContainer) {
                Copy-ModTree -SourcePath $child.FullName -DestinationPath $target
            }
            else {
                Copy-Item -LiteralPath $child.FullName -Destination $target
            }
        }
    }

    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $staging,
        $zipPath,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $false
    )
    if ((Get-Item -LiteralPath $zipPath).Length -gt 32MB) {
        throw "The mod upload exceeds the 32 MiB input limit."
    }

    $id = [guid]::NewGuid().ToString("N")
    $releaseTag = "remote-build-$id"
    $publicPem = $rsa.ExportSubjectPublicKeyInfoPem()
    $publicKey = [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($publicPem))

    $release = Invoke-GitHub "POST" "https://api.github.com/repos/$repository/releases" @{
        tag_name = $releaseTag
        name = "Temporary private remote build $id"
        body = "Temporary private native-mod input and encrypted output. Delete after download."
        draft = $true
        prerelease = $true
    }
    $releaseId = $release.id
    $uploadUrl = $release.upload_url -replace "\{\?name,label\}", "?name=mods.zip"
    Invoke-WebRequest -Method Post -Uri $uploadUrl -Headers @{
        Authorization = "Bearer $token"
        Accept = "application/vnd.github+json"
    } -ContentType "application/zip" -InFile $zipPath | Out-Null

    $request = @{
        id = $id
        release_tag = $releaseTag
        base_version = $BaseVersion
        profile = $Profile
        public_key_b64 = $publicKey
    }
    $requestBytes = [System.Text.Encoding]::UTF8.GetBytes(($request | ConvertTo-Json -Depth 20 -Compress))
    $requestBody = @{
        message = "Queue remote native build $id"
        content = [Convert]::ToBase64String($requestBytes)
        branch = $branch
    }
    $requestPath = "horizon-remote-builder/requests/$id.json"
    $requestUri = "https://api.github.com/repos/$repository/contents/$requestPath"
    $created = Invoke-GitHub "PUT" $requestUri $requestBody
    $requestSha = [string]$created.content.sha
    $commitSha = [string]$created.commit.sha
    $run = $null

    for ($attempt = 0; $attempt -lt 60 -and -not $run; $attempt++) {
        $runs = Invoke-GitHub "GET" "https://api.github.com/repos/$repository/actions/runs?branch=$branch&per_page=50"
        $run = @($runs.workflow_runs | Where-Object { $_.head_sha -eq $commitSha -and $_.event -eq "push" }) |
            Sort-Object created_at -Descending |
            Select-Object -First 1
        if (-not $run) { Start-Sleep -Seconds 5 }
    }
    if (-not $run) {
        throw "GitHub did not start the remote build workflow. The temporary release tag is $releaseTag."
    }

    Write-Host "Remote build queued: $($run.html_url)"
    $runUri = "https://api.github.com/repos/$repository/actions/runs/$($run.id)"
    for ($attempt = 0; $attempt -lt 480; $attempt++) {
        $run = Invoke-GitHub "GET" $runUri
        Write-Host "Workflow status: $($run.status); conclusion: $($run.conclusion)"
        if ($run.status -eq "completed") { break }
        Start-Sleep -Seconds 15
    }
    if ($run.status -ne "completed") {
        throw "The remote build exceeded the two-hour wait limit. Check $($run.html_url)."
    }
    if ($run.conclusion -ne "success") {
        throw "The remote build failed. Check the sanitized logs: $($run.html_url)"
    }

    $release = Invoke-GitHub "GET" "https://api.github.com/repos/$repository/releases/tags/$releaseTag"
    $asset = @($release.assets | Where-Object { $_.name -eq "remote-build.hbr" }) | Select-Object -First 1
    if (-not $asset) {
        throw "The workflow succeeded but did not publish the encrypted build asset."
    }

    New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
    $encryptedPath = Join-Path $temp "remote-build.hbr"
    Invoke-WebRequest -Method Get -Uri $asset.url -Headers @{
        Authorization = "Bearer $token"
        Accept = "application/octet-stream"
    } -OutFile $encryptedPath

    $payloadZip = Join-Path $OutputDirectory "remote-native-build-$id.zip"
    Decrypt-RemoteBuild $encryptedPath $payloadZip $rsa
    $importScript = Join-Path $PSScriptRoot "Install-RemoteNativeBuild.ps1"
    & $importScript -ArtifactZip $payloadZip -LauncherHome $LauncherHome -Instance $Instance -LauncherExe $LauncherExe

    Invoke-GitHub "DELETE" "https://api.github.com/repos/$repository/releases/$releaseId" | Out-Null
    try {
        Invoke-GitHub "DELETE" "https://api.github.com/repos/$repository/git/refs/tags/$releaseTag" | Out-Null
    }
    catch {
    }

    Write-Host "Remote compile and local import completed."
    Write-Host "Build workflow: $($run.html_url)"
    Write-Host "Imported build archive: $payloadZip"
}
catch {
    if ($requestPath -and $requestSha) {
        try {
            Invoke-GitHub "DELETE" "https://api.github.com/repos/$repository/contents/$requestPath" @{
                message = "Remove failed remote native build request"
                sha = $requestSha
                branch = $branch
            } | Out-Null
        }
        catch {
        }
    }
    if ($releaseId) {
        try {
            Invoke-GitHub "DELETE" "https://api.github.com/repos/$repository/releases/$releaseId" | Out-Null
        }
        catch {
        }
    }
    if ($releaseTag) {
        try {
            Invoke-GitHub "DELETE" "https://api.github.com/repos/$repository/git/refs/tags/$releaseTag" | Out-Null
        }
        catch {
        }
    }
    throw
}
finally {
    $rsa.Dispose()
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Variable token -ErrorAction SilentlyContinue
}
