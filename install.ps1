<#
.SYNOPSIS
  Installs PavoHorizon on Windows: the launcher, a Start menu shortcut and a desktop
  shortcut. No administrator rights needed.

.DESCRIPTION
  One line, in PowerShell:
  With a launcher you built yourself (build.ps1 does this for you):
    .\install.ps1 -Exe launcher\target\release\horizon-launcher.exe
#>
param(
    # The local PavoHorizon launcher executable to install.
    [string]$Exe = "",
    # Don't start the launcher when it is installed.
    [switch]$NoStart
)

$ErrorActionPreference = "Stop"
$Name = "PavoHorizon"
$Dir = Join-Path $env:LOCALAPPDATA "Programs\HorizonOfflineLauncher"
$Target = Join-Path $Dir "horizon-launcher.exe"

function Say($text) { Write-Host "  $text" }

Write-Host ""
Write-Host "$Name" -ForegroundColor Magenta
Write-Host ""

# A running copy keeps its file locked.
Get-Process | Where-Object { $_.Path -eq $Target } | ForEach-Object {
    Say "Closing the running launcher"
    $_ | Stop-Process -Force
    Start-Sleep -Milliseconds 500
}

New-Item -ItemType Directory -Force -Path $Dir | Out-Null

if (-not $Exe) {
    throw "No public release installer is configured here. Download PavoHorizon-Setup.exe from this repository's Windows Actions build, or pass -Exe with a locally built horizon-launcher.exe."
}
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "No file at $Exe" }
Say "Installing $Exe"
Copy-Item -LiteralPath $Exe -Destination $Target -Force

# Downloaded files carry a "from the internet" mark that makes Windows ask before each start.
Unblock-File $Target -ErrorAction SilentlyContinue

$shell = New-Object -ComObject WScript.Shell
$places = @(
    (Join-Path ([Environment]::GetFolderPath("Programs")) "$Name.lnk"),
    (Join-Path ([Environment]::GetFolderPath("Desktop")) "$Name.lnk")
)
foreach ($lnk in $places) {
    $s = $shell.CreateShortcut($lnk)
    $s.TargetPath = $Target
    $s.WorkingDirectory = $Dir
    $s.IconLocation = "$Target,0"
    $s.Description = "Play Horizon (Minecraft 26.3 in Rust) without a Microsoft account"
    $s.Save()
}
Say "Shortcuts: Start menu and desktop"
Say "Installed in $Dir"
Write-Host ""
Write-Host "  Next: open the launcher, press Prepare (it uses your Minecraft 26.3), then Play." -ForegroundColor Green
Write-Host ""

if (-not $NoStart) { Start-Process $Target }
