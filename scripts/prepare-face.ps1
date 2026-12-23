# Extract native Windows x64 libraries only. No interpreter or package installation.
[CmdletBinding()]
param([string]$Destination = (Join-Path $PSScriptRoot '../artifacts/ai'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$dest = (New-Item -ItemType Directory -Force -Path $Destination).FullName
$package = Invoke-RestMethod https://pypi.org/pypi/onnxruntime-directml/1.24.4/json
$wheel = $package.urls | Where-Object filename -eq 'onnxruntime_directml-1.24.4-cp313-cp313-win_amd64.whl'
if (!$wheel) { throw 'Missing runtime archive' }
$tmp = [IO.Path]::GetTempFileName()
try {
    Invoke-WebRequest $wheel.url -OutFile $tmp
    if ((Get-FileHash $tmp).Hash -ne $wheel.digests.sha256) { throw 'Invalid archive' }
    $zip = [IO.Compression.ZipFile]::OpenRead($tmp)
    try {
        foreach ($name in 'DirectML.dll','onnxruntime.dll','onnxruntime_providers_shared.dll') {
            $entry = $zip.GetEntry("onnxruntime/capi/$name")
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,(Join-Path $dest $name),$true)
        }
    } finally { $zip.Dispose() }
    Invoke-WebRequest https://raw.githubusercontent.com/Linzaer/Ultra-Light-Fast-Generic-Face-Detector-1MB/master/models/onnx/version-RFB-320.onnx -OutFile $tmp
    if ((Get-FileHash $tmp).Hash -ne '34CD7E60AEFF28744C657DE7A3DC64E872D506741DE66987F3426F2B79F88017') { throw 'Invalid model' }
    Copy-Item -LiteralPath $tmp -Destination (Join-Path $dest 'face.onnx')
    Invoke-WebRequest https://raw.githubusercontent.com/zhaoyk1986/pfld_106_face_landmarks/master/output/v3.onnx -OutFile $tmp
    if ((Get-FileHash $tmp).Hash -ne '8BBB907FAEBA5F2AC14C4ED4F9D64CD061C3EEA3C1EE12B19E1780FCF4451425') { throw 'Invalid landmark model' }
    Copy-Item -LiteralPath $tmp -Destination (Join-Path $dest 'landmark.onnx')
    Invoke-WebRequest https://pkfoto-assets-staging.clf-api.workers.dev/pkfoto/07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9.onnx -OutFile $tmp
    if ((Get-FileHash $tmp).Hash -ne '07C308CF0FC7E6E8B2065A12ED7FC07E1DE8FEBB7DC7839D7B7F15DD66584DF9') { throw 'Invalid matting model' }
    Copy-Item -LiteralPath $tmp -Destination (Join-Path $dest 'matting.onnx')
    Invoke-WebRequest https://pkfoto-assets-staging.clf-api.workers.dev/pkfoto/506b4c6e514a348980a49fd3f19d53ce3807dac57fedac127e917165fac0e928.onnx -OutFile $tmp
    if ((Get-FileHash $tmp).Hash -ne '506B4C6E514A348980A49FD3F19D53CE3807DAC57FEDAC127E917165FAC0E928') { throw 'Invalid parsing model' }
    Copy-Item -LiteralPath $tmp -Destination (Join-Path $dest 'parsing.onnx')
} finally { Remove-Item -LiteralPath $tmp }
