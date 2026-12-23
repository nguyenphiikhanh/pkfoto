param([switch]$Prepare)
$ErrorActionPreference='Stop'
$debug=Join-Path $PSScriptRoot '../src-tauri/target/debug'
$exe=(Get-Item "$debug/pk-foto.exe","$debug/pk-foto-staging.exe" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
if(!$exe){throw 'Build debug first'}
$env:PK_QA_RUN=[guid]::NewGuid().ToString()
$root=Join-Path ([IO.Path]::GetTempPath()) "pkfoto-qa-$env:PK_QA_RUN"
New-Item -ItemType Directory -Path $root | Out-Null
Write-Host $root
$env:PK_MODEL_UI_TEST='1'
$secret=Get-Content "$PSScriptRoot/../artifacts/private/models.dpapi" | ConvertTo-SecureString
$env:PK_MODEL_TOKEN=[Net.NetworkCredential]::new('', $secret).Password
$stamps=@{}
foreach($phase in 'cold','warm') {
    $log=Join-Path $root "$phase.log"
    $opts=@{FilePath=$exe;PassThru=$true;RedirectStandardError=$log;WindowStyle='Hidden'}
    if($Prepare){$opts.ArgumentList='--prepare-packs'}
    $app=Start-Process @opts
    if(!$app.WaitForExit(135000)) { $app.Kill(); throw "Timed out $log" }
    $out=Get-Content $log -Raw
    Write-Host $out
    if($app.ExitCode -ne 0 -or (!$Prepare -and $out -notmatch "PASS $phase")) {throw "Failed $phase"}
    foreach($model in (Get-Content "$PSScriptRoot/../artifacts/private/inventory.json" -Raw | ConvertFrom-Json).models) {
        $path=Join-Path $root "staging-packs/$($model.sha256)"
        if((Get-FileHash $path).Hash -ne $model.sha256){throw 'Model mismatch'}
        $stamp=(Get-Item $path).LastWriteTimeUtc
        if($phase -eq 'warm' -and $stamp -ne $stamps[$path]){throw 'Cache rewritten'}
        $stamps[$path]=$stamp
    }
}
