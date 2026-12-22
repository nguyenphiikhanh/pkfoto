# Standalone Windows x64 installation, R2 pack verification and zero-bloat upgrade QA script.
# Run on a clean Windows x64 test VM or disposable user profile — never against an active user installation.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $InstallerPath,
    [string] $UpgradeInstallerPath = "",
    [string] $ExpectedPackHash = "",
    [string] $InstallDir = (Join-Path $env:TEMP "PK-Foto-QA"),
    [string] $AppIdentifier = "app.pkfoto.desktop"
)
$ErrorActionPreference = 'Stop'

if (!(Test-Path -LiteralPath $InstallerPath)) {
    throw "Installer not found: $InstallerPath"
}
$appData = Join-Path $env:LOCALAPPDATA $AppIdentifier
$packsDir = Join-Path $appData "packs"

if ((Test-Path -LiteralPath $InstallDir) -or (Test-Path -LiteralPath $appData)) {
    throw "Clean test environment required. Remove $InstallDir and $appData first."
}

# 1. Fresh silent installation and online pack download via --prepare-packs hook.
$installerBytes = (Get-Item -LiteralPath $InstallerPath).Length
$proc = Start-Process -FilePath $InstallerPath -ArgumentList "/S /D=$InstallDir" -Wait -PassThru
if ($proc.ExitCode -ne 0) { throw "Initial NSIS install failed with code $($proc.ExitCode)" }

$exe = Join-Path $InstallDir "pk-foto.exe"
if (!(Test-Path -LiteralPath $exe)) { throw "Installed executable missing: $exe" }

$prep = Start-Process -FilePath $exe -ArgumentList "--prepare-packs" -Wait -PassThru
if ($prep.ExitCode -ne 0) { throw "--prepare-packs failed on clean install (check HTTPS CDN connectivity)" }

$installedBytes = (Get-ChildItem -LiteralPath $InstallDir -File -Recurse | Measure-Object Length -Sum).Sum
$packFiles = @(Get-ChildItem -LiteralPath $packsDir -File)
if ($packFiles.Count -ne 1) { throw "Expected exactly 1 verified pack file, found $($packFiles.Count)" }
if ($ExpectedPackHash -and ($packFiles[0].Name -ne $ExpectedPackHash)) {
    throw "Expected pack $ExpectedPackHash but found $($packFiles[0].Name)"
}
$packBytes = $packFiles[0].Length
$activeHash = (Get-FileHash -LiteralPath $packFiles[0].FullName -Algorithm SHA256).Hash.ToLowerInvariant()
if ($activeHash -ne $packFiles[0].Name) { throw "Cached pack SHA-256 mismatch" }

# 2. Corrupt cache recovery + zero-bloat cleanup verification (preserving user state files).
Set-Content -LiteralPath (Join-Path $appData "license.id") -Value "qa-sentinel-license-id" -NoNewline
Set-Content -LiteralPath (Join-Path $appData "photos.json") -Value "{}" -NoNewline
Set-Content -LiteralPath $packFiles[0].FullName -Value "corrupted-pack-data"
Set-Content -LiteralPath (Join-Path $packsDir "stale-old-pack-hash") -Value "obsolete"
New-Item -Path (Join-Path $packsDir "empty-leftover-dir") -ItemType Directory | Out-Null
New-Item -Path (Join-Path $appData "models/obsolete-v0") -ItemType Directory -Force | Out-Null
Set-Content -LiteralPath (Join-Path $appData "models/obsolete-v0/retired.onnx") -Value "old-weights"
New-Item -Path (Join-Path $appData "updates/staging") -ItemType Directory -Force | Out-Null
Set-Content -LiteralPath (Join-Path $appData "updates/staging/old.part") -Value "partial"

$heal = Start-Process -FilePath $exe -ArgumentList "--prepare-packs" -Wait -PassThru
if ($heal.ExitCode -ne 0) { throw "Corrupt cache recovery failed" }

$healedHash = (Get-FileHash -LiteralPath (Join-Path $packsDir $activeHash) -Algorithm SHA256).Hash.ToLowerInvariant()
if ($healedHash -ne $activeHash) { throw "Corrupted pack was not healed to verified digest" }
if (Test-Path -LiteralPath (Join-Path $packsDir "stale-old-pack-hash")) { throw "Stale pack was not removed" }
if (Test-Path -LiteralPath (Join-Path $packsDir "empty-leftover-dir")) { throw "Empty leftover directory was not removed" }
if (Test-Path -LiteralPath (Join-Path $appData "models")) { throw "Obsolete models directory was not removed" }
if (Test-Path -LiteralPath (Join-Path $appData "updates")) { throw "Obsolete updates staging directory was not removed" }
if ((Get-Content -LiteralPath (Join-Path $appData "license.id") -Raw) -ne "qa-sentinel-license-id") {
    throw "User license.id was altered during cleanup"
}
if ((Get-Content -LiteralPath (Join-Path $appData "photos.json") -Raw) -ne "{}") {
    throw "User photos.json was altered during cleanup"
}

# 3. Optional in-place upgrade verification when a second installer is supplied.
if ($UpgradeInstallerPath) {
    if (!(Test-Path -LiteralPath $UpgradeInstallerPath)) {
        throw "Upgrade installer not found: $UpgradeInstallerPath"
    }
    $upg = Start-Process -FilePath $UpgradeInstallerPath -ArgumentList "/S /D=$InstallDir" -Wait -PassThru
    if ($upg.ExitCode -ne 0) { throw "In-place upgrade NSIS install failed with code $($upg.ExitCode)" }
    $postPacks = @(Get-ChildItem -LiteralPath $packsDir -File)
    if ($postPacks.Count -ne 1) { throw "Expected exactly 1 active pack after upgrade, found $($postPacks.Count)" }
    $emptyDirs = @(Get-ChildItem -LiteralPath $packsDir -Directory -Recurse)
    if ($emptyDirs.Count -ne 0) { throw "Leftover directories remained in packs after upgrade" }
}

@"
### PK-Foto Windows x64 QA Verification Summary

| Metric | Value |
| --- | ---: |
| Installer size (bytes) | $installerBytes |
| Installed directory size (bytes) | $installedBytes |
| Verified pack download (bytes) | $packBytes |
| Active pack SHA-256 | $activeHash |
| Corrupt cache recovery | PASS |
| Obsolete cache/dir zero-bloat cleanup | PASS |
| User state preservation (license.id, photos.json) | PASS |
"@
