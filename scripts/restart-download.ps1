# Launch only the dedicated test processes. Keep their isolated logs for inspection.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path "$PSScriptRoot/../src-tauri/target/debug/pk-foto.exe").Path
$manifest = Get-Content "$PSScriptRoot/../worker/manifest.json" -Raw | ConvertFrom-Json
$id = [guid]::NewGuid().ToString()
$root = Join-Path ([IO.Path]::GetTempPath()) "pkfoto-qa-$id"
$cache = Join-Path $root 'staging-packs'
$zip = Join-Path $cache $manifest.runtime.sha256
$part = "$zip.part"
$oldHash = 'a'*64
$old = Join-Path $root "runtime-$oldHash"
New-Item -ItemType Directory -Path $root,$cache,$old | Out-Null
Set-Content "$old/DirectML.dll" 'retired fixture'
Set-Content "$cache/$oldHash.part" 'retired fixture'
Set-Content "$root/photos.json" 'sentinel'
$previous = $env:PK_QA_RUN
$env:PK_QA_RUN = $id
Write-Host $root
try {
    foreach ($phase in 1,2) {
        $log = Join-Path $root "run-$phase.log"
        $app = Start-Process -FilePath $exe -PassThru -RedirectStandardError $log
        try {
            $timer = [Diagnostics.Stopwatch]::StartNew()
            while ($timer.Elapsed.TotalSeconds -lt 110 -and !$app.HasExited) {
                $app.Refresh()
                if ($phase -eq 1 -and $app.MainWindowHandle -and [IO.File]::Exists($part) -and ([IO.FileInfo]$part).Length -gt 1MB) {break}
                if ($phase -eq 2 -and (Test-Path $zip) -and !(Test-Path $old)) {break}
                Start-Sleep -Milliseconds 20
            }
        } finally {
            if (!$app.HasExited) {
                if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000)) {throw "Close failed for test process $($app.Id)"}
            }
        }
        Get-Content $log | Select-String 'R2 |cache |runtime:|cleanup'
        if ($phase -eq 1) {
            $offset = (Get-Item $part).Length
            if ($offset -le 0 -or $offset -ge $manifest.runtime.bytes -or !(Test-Path $old)) {throw 'Expected partial file and retained old runtime'}
            Write-Host "Closed at $offset bytes"
        } else {
            if (!(Select-String -LiteralPath $log -SimpleMatch "R2 zip offset=$offset ")) {throw 'No resume evidence'}
            if ((Get-FileHash $zip).Hash -ne $manifest.runtime.sha256 -or (Test-Path $part) -or (Test-Path $old) -or (Test-Path "$cache/$oldHash.part") -or (Get-Content "$root/photos.json") -ne 'sentinel') {throw 'Verification failed'}
            Write-Host 'PASS restart, SHA-256, stale cache cleanup and preserved sentinel'
        }
    }
} finally { $env:PK_QA_RUN = $previous }
