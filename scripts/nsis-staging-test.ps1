# Only install on a new, disposable GitHub-hosted runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Expected hosted runner' }
$dir = Join-Path $env:RUNNER_TEMP 'PK-Foto Staging'
$root = Join-Path $env:LOCALAPPDATA 'app.pkfoto.staging'
if ((Test-Path $dir) -or (Test-Path $root)) { throw 'Expected clean installation' }
$setup = @(Get-ChildItem src-tauri/target/debug/bundle/nsis -Filter '*-setup.exe')
if ($setup.Count -ne 1) { throw 'Expected one installer' }
$manifest = Get-Content worker/manifest.json -Raw | ConvertFrom-Json
$timer = [Diagnostics.Stopwatch]::StartNew()
$process = Start-Process -FilePath $setup[0].FullName -ArgumentList "/S /D=$dir" -PassThru -Wait
if ($process.ExitCode -ne 0) { throw "Installer exit $($process.ExitCode)" }
Write-Host "NSIS $($setup[0].Length) bytes, install $($timer.ElapsedMilliseconds) ms"
$app = Join-Path $dir 'pk-foto-staging.exe'
if (!(Test-Path $app)) { throw 'Missing app' }
$stamps = @{}
foreach ($pack in $manifest.colors,$manifest.runtime) {
    $file = Join-Path $root "staging-packs/$($pack.sha256)"
    if ((Get-FileHash $file).Hash -ne $pack.sha256 -or (Get-Item $file).Length -ne $pack.bytes) { throw 'Invalid cache' }
    $stamps[$file] = (Get-Item $file).LastWriteTimeUtc
    Write-Host "Verified $($pack.bytes) bytes from install hook"
}
foreach ($dll in 'DirectML.dll','onnxruntime.dll','onnxruntime_providers_shared.dll') {
    $file = Join-Path $root "runtime-$($manifest.runtime.sha256)/$dll"
    $stamps[$file] = (Get-Item $file).LastWriteTimeUtc
}
$check = Start-Process -FilePath $app -ArgumentList '--prepare-packs' -PassThru -Wait
if ($check.ExitCode -ne 0) { throw "Second pass failed $($check.ExitCode)" }
foreach ($file in $stamps.Keys) {
    if ((Get-Item $file).LastWriteTimeUtc -ne $stamps[$file]) { throw "Cache rewritten $file" }
}
Write-Host 'PASS fresh NSIS, verified R2 packs, runtime and cache reuse'
