#requires -Version 5.1
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false

$processes = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine, ExecutablePath)
$islands = @($processes | Where-Object { $_.Name -eq 'fuyu-next.exe' })
$rows = @(foreach ($island in $islands) {
    $id = [int]$island.ProcessId
    $live = Get-Process -Id $id -ErrorAction SilentlyContinue
    if (-not $live) { continue }
    $dedicated = [long]0
    $shared = [long]0
    try {
        $gpu = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name LIKE 'pid[_]$id[_]%'" -ErrorAction Stop)
        foreach ($adapter in $gpu) {
            $dedicated += [long]$adapter.DedicatedUsage
            $shared += [long]$adapter.SharedUsage
        }
    } catch {
        $dedicated = $null
        $shared = $null
    }
    $version = ''
    if ($island.ExecutablePath -and (Test-Path -LiteralPath $island.ExecutablePath)) {
        $version = [string](Get-Item -LiteralPath $island.ExecutablePath).VersionInfo.ProductVersion
    }
    [ordered]@{
        pid = $id
        parent = [int]$island.ParentProcessId
        path = [string]$island.ExecutablePath
        plugins = [bool]([string]$island.CommandLine -match '(^|\s)--plugins(\s|$)')
        version = $version
        privateBytes = [long]$live.PrivateMemorySize64
        peakBytes = [long]$live.PeakPagedMemorySize64
        threads = [int]$live.Threads.Count
        handles = [int]$live.HandleCount
        gpuBytes = $dedicated
        gpuSharedBytes = $shared
        otherChildren = @($processes | Where-Object { $_.ParentProcessId -eq $id -and $_.Name -ne 'fuyu-next.exe' }).Count
    }
})
Write-Output ('FUYU-MEMORY ' + (ConvertTo-Json -InputObject @($rows) -Depth 4 -Compress))
