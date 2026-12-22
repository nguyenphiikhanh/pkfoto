# Smoke test a unique private R2 object without publishing update metadata.
[CmdletBinding()]
param([string]$Bucket = 'pkfoto-staging', [switch]$Benchmark)
$ErrorActionPreference = 'Stop'
if ($Bucket -notmatch '^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$') { throw 'Invalid bucket' }
Push-Location (Join-Path $PSScriptRoot '..')
try {
    node scripts/pack.mjs
    if ($LASTEXITCODE) { throw 'Pack failed' }
    $hash = (Get-FileHash cdn/dev.json -Algorithm SHA256).Hash.ToLowerInvariant()
    $source = "cdn/$hash.json"
    if ((Get-FileHash $source).Hash -ne $hash) { throw 'Invalid source' }
    $id = [guid]::NewGuid().ToString('N')
    $ext = "json"
    if ($Benchmark) {
        $ext = "bin"
        New-Item -ItemType Directory -Force artifacts | Out-Null
        $source = "artifacts/r2-source-$id.bin"
        $bytes = [byte[]]::new(16MB)
        [Security.Cryptography.RandomNumberGenerator]::Fill($bytes)
        [IO.File]::WriteAllBytes((Join-Path $PWD $source), $bytes)
        $hash = (Get-FileHash $source).Hash.ToLowerInvariant()
    }
    $key = "$Bucket/smoke/$id/$hash.$ext"
    New-Item -ItemType Directory -Force artifacts | Out-Null
    $dest = "artifacts/r2-$id.$ext"
    Write-Host "Testing $key"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    npx.cmd wrangler r2 object put $key --file $source --remote
    if ($LASTEXITCODE) { throw 'R2 upload failed' }
    try {
        Write-Host "PUT including CLI startup $($timer.ElapsedMilliseconds) ms"
        $timer.Restart()
        npx.cmd wrangler r2 object get $key --file $dest --remote
        if ($LASTEXITCODE) { throw 'R2 download failed' }
        Write-Host "GET including CLI startup $($timer.ElapsedMilliseconds) ms"
        if ((Get-FileHash $dest).Hash -ne $hash) { throw 'R2 SHA-256 mismatch' }
        Write-Host "PASS SHA-256 $hash"
    } finally {
        if ($Benchmark) { Remove-Item -LiteralPath $source, $dest -ErrorAction SilentlyContinue }
        npx.cmd wrangler r2 object delete $key --remote
        if ($LASTEXITCODE) { throw "Cleanup failed for $key" }
    }
} finally { Pop-Location }
