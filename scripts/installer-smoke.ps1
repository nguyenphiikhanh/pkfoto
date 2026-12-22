# Run only on a disposable Windows runner. Do not use a developer's installation.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:PK_RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Use a fresh GitHub-hosted Windows runner'
}
$setup = @(Get-ChildItem src-tauri/target/release/bundle/nsis -Filter '*-setup.exe')
if ($setup.Count -ne 1) { throw 'Expected one NSIS installer' }
$config = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
$installDir = Join-Path $env:RUNNER_TEMP "PK-Foto smoke"
$cache = Join-Path $env:LOCALAPPDATA "$($config.identifier)/packs"
if ((Test-Path $installDir) -or (Test-Path $cache)) { throw 'Expected a clean runner' }
$hash = (Get-FileHash cdn/dev.json -Algorithm SHA256).Hash.ToLowerInvariant()
New-Item $cache -ItemType Directory | Out-Null
# The new R2 object is not published yet. Test the verified-cache path offline
# and confirm obsolete packs, temp files and empty subdirectories are pruned.
Copy-Item "cdn/$hash.json" (Join-Path $cache $hash)
Set-Content (Join-Path $cache 'obsolete-pack-v0') 'stale'
New-Item (Join-Path $cache 'obsolete-dir') -ItemType Directory | Out-Null
# NSIS expects the unquoted destination as the last argument, even with spaces.
$process = Start-Process -FilePath $setup[0].FullName -ArgumentList "/S /D=$installDir" -Wait -PassThru
if ($process.ExitCode -ne 0) { throw 'NSIS installation failed' }
$app = Join-Path $installDir 'pk-foto.exe'
if (!(Test-Path $app)) { throw 'Missing installed binary' }
$check = Start-Process -FilePath $app -ArgumentList '--prepare-packs' -Wait -PassThru
if ($check.ExitCode -ne 0) { throw 'Color profile validation failed' }
if (Test-Path (Join-Path $cache 'obsolete-pack-v0')) { throw 'Stale color pack was not cleaned up' }
if (Test-Path (Join-Path $cache 'obsolete-dir')) { throw 'Empty obsolete pack directory was not cleaned up' }
$installedBytes = (Get-ChildItem $installDir -File -Recurse | Measure-Object Length -Sum).Sum
$packBytes = (Get-Item "cdn/$hash.json").Length
@"
### PK-Foto Windows x64 installation smoke test

| Component | Bytes |
| --- | ---: |
| NSIS installer | $($setup[0].Length) |
| Installed application directory | $installedBytes |
| Cached color profiles | $packBytes |

The test uses a seeded cache. Network transfers and shared WebView2 files are excluded.
"@ | Out-File -FilePath $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8
