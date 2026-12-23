$ErrorActionPreference='Stop'
$env:PK_QA_RUN=[guid]::NewGuid().ToString()
$env:PK_MODEL_UI_TEST='1'
$env:PK_RETOUCH_BENCH='1'
$exe=(Resolve-Path "$PSScriptRoot/../src-tauri/target/debug/pk-foto.exe").Path
$log=Join-Path $PSScriptRoot "../artifacts/retouch-$env:PK_QA_RUN.log"
$process=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -RedirectStandardError $log
if(!$process.WaitForExit(150000)){$process.Kill(); throw 'Timeout'}
$out=Get-Content $log -Raw
Write-Host $out
if($process.ExitCode -or $out -notmatch 'PASS retouch'){throw 'Retouch failed'}
