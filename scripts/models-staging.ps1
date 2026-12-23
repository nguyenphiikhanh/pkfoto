# Internal staging only. Keep the Worker credential out of the WebView and build.
[CmdletBinding()]
param([switch]$Test, [switch]$Install)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
$previous = $env:PK_MODEL_TOKEN
try {
    $secret = Get-Content artifacts/private/models.dpapi | ConvertTo-SecureString
    $env:PK_MODEL_TOKEN = [Net.NetworkCredential]::new('', $secret).Password
    if ($Test) {
        cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --lib local_model_stream -- --ignored --nocapture
        if ($LASTEXITCODE) { throw 'Private model test failed' }
    } elseif ($Install) {
        $setup=@(Get-ChildItem src-tauri/target/debug/bundle/nsis -Filter 'PK-Foto Staging_*_x64-setup.exe')
        if($setup.Count -ne 1){throw 'Expected one staging installer'}
        & $setup[0].FullName | Out-Null
        if($LASTEXITCODE){throw 'Installer failed'}
    } else {
        $exe=Get-Item src-tauri/target/debug/pk-foto.exe,src-tauri/target/debug/pk-foto-staging.exe -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if(!$exe){throw 'Build debug first'}
        & $exe.FullName
    }
} finally {
    $env:PK_MODEL_TOKEN = $previous
    Pop-Location
}
