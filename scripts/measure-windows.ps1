# Measure a running editor and its child processes without starting or closing the app.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][int[]] $RootProcessId,
    [ValidateRange(5,3600)][int] $Seconds = 60,
    [string] $Csv = "profile-$(Get-Date -Format yyyyMMdd-HHmmss).csv"
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Csv) { throw 'Choose a new output file' }
foreach ($rootId in $RootProcessId) { Get-Process -Id $rootId | Out-Null }
$clock = [Diagnostics.Stopwatch]::StartNew()
$gpuAvailable = $true
$rows = while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    $ids = [Collections.Generic.HashSet[int]]::new()
    foreach ($rootId in $RootProcessId) { [void] $ids.Add($rootId) }
    $tree = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId)
    do {
        $previous = $ids.Count
        foreach ($proc in $tree) {
            if ($ids.Contains([int]$proc.ParentProcessId)) {
                [void] $ids.Add([int]$proc.ProcessId)
            }
        }
    } while ($ids.Count -gt $previous)
    $stats = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process |
        Where-Object { $ids.Contains([int]$_.IDProcess) })
    if (!$stats.Count) { throw 'No editor counters found' }
    $gpu = $null
    if ($gpuAvailable) {
        try {
            $engines = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine |
                Where-Object { $_.Name -match '^pid_(\d+)_' -and $ids.Contains([int]$Matches[1]) })
            if ($engines.Count) { $gpu = ($engines | Measure-Object UtilizationPercentage -Maximum).Maximum }
        } catch {
            $gpuAvailable = $false
            Write-Warning 'GPU engine counters unavailable'
        }
    }
    [pscustomobject]@{
        ElapsedMs = $clock.ElapsedMilliseconds
        Processes = $stats.Count
        CpuPercentOfMachine = [math]::Round(($stats | Measure-Object PercentProcessorTime -Sum).Sum / [Environment]::ProcessorCount, 2)
        PrivateWorkingSetMiB = [math]::Round(($stats | Measure-Object WorkingSetPrivate -Sum).Sum / 1MB, 2)
        MaxSingleProcessEnginePercent = $gpu
    }
    Start-Sleep -Milliseconds 1000
}
$rows | Export-Csv -LiteralPath $Csv -NoTypeInformation -NoClobber
$rows | Measure-Object CpuPercentOfMachine,PrivateWorkingSetMiB -Average -Maximum
