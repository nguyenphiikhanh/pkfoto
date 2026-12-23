# Execute only in a separate pwsh process with an unused staging identity.
$ErrorActionPreference='Stop'
$setup=@(Get-ChildItem "$PSScriptRoot/../src-tauri/target/debug/bundle/nsis" -Filter 'PK-Foto Staging_*_x64-setup.exe')
if($setup.Count -ne 1){throw 'Expected one staging installer'}
$reg='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PK-Foto Staging'
if((Test-Path $reg) -or (Get-Process pk-foto-staging -ErrorAction SilentlyContinue)){throw 'Staging already in use'}
$product='Software\pkfoto\PK-Foto Staging'
$oldDir=[Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\$product",'',$null)
$env:PK_QA_RUN=[guid]::NewGuid().ToString()
$root=Join-Path ([IO.Path]::GetTempPath()) "pkfoto-qa-$env:PK_QA_RUN"
$dir=Join-Path $root 'install'
New-Item -ItemType Directory -Path $root | Out-Null
Write-Host $root
$secret=Get-Content "$PSScriptRoot/../artifacts/private/models.dpapi" | ConvertTo-SecureString
$env:PK_MODEL_TOKEN=[Net.NetworkCredential]::new('', $secret).Password
$timer=[Diagnostics.Stopwatch]::StartNew()
$process=Start-Process -WindowStyle Hidden -FilePath $setup[0].FullName -ArgumentList "/S /NS /D=$dir" -PassThru -Wait
if($process.ExitCode -ne 0){throw "Installer exit $($process.ExitCode)"}
Write-Host "Install $($timer.ElapsedMilliseconds) ms"
if((Get-ItemProperty $reg).InstallLocation.Trim('"') -ne $dir){throw 'Staging location mismatch'}
$app=Join-Path $dir 'pk-foto-staging.exe'
$built=Join-Path $PSScriptRoot '../src-tauri/target/debug/pk-foto-staging.exe'
# Tauri changes the three-byte bundle marker before NSIS packaging.
node -e "const fs=require('node:fs'),a=fs.readFileSync(process.argv[1]),b=fs.readFileSync(process.argv[2]);let i=0;while(i<a.length&&a[i]===b[i])i++;if(i<a.length&&a.toString('latin1',i,i+3)==='NSS'&&b.toString('latin1',i,i+3)==='UNK')b.write('NSS',i);if(!a.equals(b))process.exit(1)" $app $built
if($LASTEXITCODE){throw 'Unexpected app'}
try {
    $manifest=Get-Content "$PSScriptRoot/../worker/manifest.json" -Raw | ConvertFrom-Json
    $models=(Get-Content "$PSScriptRoot/../artifacts/private/inventory.json" -Raw | ConvertFrom-Json).models
    if($models.Count -ne 2){throw 'Expected 2 models'}
    $stamps=@{}
    foreach($item in @($manifest.colors,$manifest.runtime)+$models){
        $file=Join-Path $root "staging-packs/$($item.sha256)"
        if((Get-FileHash $file).Hash -ne $item.sha256){throw 'Bad hash'}
        $stamps[$file]=(Get-Item $file).LastWriteTimeUtc
        Write-Host "Verified $((Get-Item $file).Length) bytes"
    }
    $pass=Start-Process -WindowStyle Hidden -FilePath $app -ArgumentList '--prepare-packs' -PassThru -Wait
    if($pass.ExitCode -ne 0){throw 'Prepare failed'}
    foreach($file in $stamps.Keys){if((Get-Item $file).LastWriteTimeUtc -ne $stamps[$file]){throw 'Cache rewritten'}}
    $env:PK_MODEL_TOKEN=$null
    $env:PK_MODEL_UI_TEST='1'
    $log=Join-Path $root 'installed.log'
    $ui=Start-Process -WindowStyle Hidden -FilePath $app -RedirectStandardError $log -PassThru
    if(!$ui.WaitForExit(120000)){$ui.Kill(); throw 'Installed UI timeout'}
    $out=Get-Content $log -Raw
    Write-Host $out
    if($ui.ExitCode -ne 0 -or $out -notmatch 'PASS warm' -or $out -match 'R2 onnx'){throw 'Installed UI failed'}
    Write-Host 'PASS NSIS cold install and warm reuse without token'
} finally {
    $env:PK_MODEL_TOKEN=$null
    $uninstall=Join-Path $dir 'uninstall.exe'
    if((Resolve-Path -LiteralPath $dir).Path -eq $dir -and (Test-Path $uninstall)){
        $end=Start-Process -WindowStyle Hidden -FilePath $uninstall -ArgumentList '/S' -PassThru -Wait
        if($end.ExitCode -ne 0 -or (Test-Path $app)){throw 'Staging uninstall incomplete'}
        $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($product,$true)
        if($key){
            try {
                if($key.GetValue('') -eq $dir){
                    if($null -eq $oldDir){$key.DeleteValue('')}else{$key.SetValue('',$oldDir)}
                }
            } finally {$key.Dispose()}
        }
    }
}
