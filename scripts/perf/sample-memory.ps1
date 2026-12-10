#requires -Version 5.1
param(
    [int]$ProcessId,
    [string]$ExecutablePath,
    [ValidateRange(1, 3600)][int]$IntervalSeconds = 60,
    [ValidateRange(0.01, 240)][double]$Hours = 8,
    [string]$Output,
    [string]$StopFile,
    [switch]$WaitForStart,
    [ValidateRange(1, 300)][int]$WaitPollSeconds = 5
)

$ErrorActionPreference = 'Stop'
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

Add-Type -Namespace FuyuPerf -Name Native -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError = true)]
public static extern IntPtr OpenProcess(uint access, bool inherit, uint processId);
[DllImport("kernel32.dll")]
public static extern bool CloseHandle(IntPtr handle);
[DllImport("user32.dll")]
public static extern uint GetGuiResources(IntPtr process, uint flags);
'@

function Get-GuiCount([uint32]$Id, [uint32]$Flag) {
    $handle = [FuyuPerf.Native]::OpenProcess(0x0400, $false, $Id)
    if ($handle -eq [IntPtr]::Zero) { return -1 }
    try { return [int][FuyuPerf.Native]::GetGuiResources($handle, $Flag) } finally { $null = [FuyuPerf.Native]::CloseHandle($handle) }
}

function Get-GpuDedicatedMap() {
    $map = @{}
    try {
        $samples = (Get-Counter '\GPU Process Memory(*)\Dedicated Usage' -ErrorAction Stop).CounterSamples
        foreach ($sample in $samples) {
            if ($sample.InstanceName -match 'pid_(\d+)_') {
                $pidKey = [int]$Matches[1]
                $bytes = [long][Math]::Max(0, [Math]::Round([double]$sample.CookedValue))
                if ($map.ContainsKey($pidKey)) {
                    $map[$pidKey] = [long]$map[$pidKey] + $bytes
                } else {
                    $map[$pidKey] = $bytes
                }
            }
        }
    } catch {
        return @{}
    }
    return $map
}

function Get-Kind($Process, [bool]$IsRoot) {
    if ($IsRoot) { return 'island' }
    $name = $Process.Name.ToLowerInvariant() -replace '\.exe$', ''
    $line = [string]$Process.CommandLine
    if ($name -eq 'node' -and $line -match 'plugin-base[\\/].*host[\\/]main\.mjs') { return 'plugin-host' }
    if ($name -ne 'msedgewebview2') { return $name }
    if ($line -notmatch '--type=([a-z-]+)') { return 'browser' }
    $type = $Matches[1]
    if ($type -eq 'utility' -and $line -match '--utility-sub-type=([A-Za-z_.]+)') {
        return 'utility:' + (($Matches[1] -split '\.')[0])
    }
    return $type
}

function Test-StopRequested([string]$Path) {
    return (-not [string]::IsNullOrWhiteSpace($Path)) -and (Test-Path -LiteralPath $Path)
}

function Find-TargetProcess([int]$WantedPid, [string]$WantedExe) {
    if ($WantedPid -gt 0) {
        return Get-CimInstance Win32_Process -Filter "ProcessId = $WantedPid"
    }
    $candidates = @(Get-CimInstance Win32_Process -Filter "Name = 'fuyu.exe'")
    if ($WantedExe) {
        $resolved = if (Test-Path -LiteralPath $WantedExe) { (Resolve-Path -LiteralPath $WantedExe).Path } else { [IO.Path]::GetFullPath($WantedExe) }
        $candidates = @($candidates | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.Equals($resolved, [StringComparison]::OrdinalIgnoreCase) })
    }
    if ($candidates.Count -eq 1) { return $candidates[0] }
    if ($candidates.Count -gt 1) { throw "Found $($candidates.Count) fuyu.exe processes; pass -ProcessId or -ExecutablePath." }
    return $null
}

function Write-Meta([string]$MetaPath, [hashtable]$Meta) {
    $Meta | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $MetaPath -Encoding utf8
}

function Wait-Interruptible([int]$Seconds, [datetime]$Deadline, [string]$Path) {
    $until = (Get-Date).AddSeconds($Seconds)
    if ($until -gt $Deadline) { $until = $Deadline }
    while ((Get-Date) -lt $until) {
        if (Test-StopRequested $Path) { return $true }
        $remaining = ($until - (Get-Date)).TotalMilliseconds
        if ($remaining -le 0) { break }
        Start-Sleep -Milliseconds ([int][Math]::Min(1000, $remaining))
    }
    return (Test-StopRequested $Path)
}

$root = Find-TargetProcess $ProcessId $ExecutablePath
while (-not $root) {
    if (-not $WaitForStart) {
        if ($ProcessId -gt 0) { throw "Process $ProcessId is not running." }
        throw "Found 0 fuyu.exe processes; pass -ProcessId, -ExecutablePath, or -WaitForStart."
    }
    if (Test-StopRequested $StopFile) {
        Write-Host 'Stop requested while waiting for target process.'
        exit 0
    }
    Start-Sleep -Seconds $WaitPollSeconds
    $root = Find-TargetProcess $ProcessId $ExecutablePath
}

$ProcessId = [int]$root.ProcessId
if (-not $Output) {
    $directory = Join-Path $repository 'src\desktop\tauri\target\perf'
    $null = New-Item -ItemType Directory -Path $directory -Force
    $Output = Join-Path $directory ((Get-Date -Format 'yyyyMMdd-HHmmss') + "-pid$ProcessId.csv")
} else {
    $outDir = Split-Path -Parent $Output
    if ($outDir) { $null = New-Item -ItemType Directory -Path $outDir -Force }
}
$metaPath = [IO.Path]::ChangeExtension($Output, '.meta.json')

$versionInfo = $null
if ($root.ExecutablePath -and (Test-Path -LiteralPath $root.ExecutablePath)) {
    $versionInfo = (Get-Item -LiteralPath $root.ExecutablePath).VersionInfo
}

'time,elapsedSeconds,pid,kind,privateBytes,workingSetBytes,handles,gdi,user,threads,cpuSeconds,gpuBytes' | Set-Content -LiteralPath $Output -Encoding ascii
$started = Get-Date
$deadline = $started.AddHours($Hours)
$meta = [ordered]@{
    pid = $ProcessId
    executablePath = [string]$root.ExecutablePath
    productVersion = if ($versionInfo) { [string]$versionInfo.ProductVersion } else { '' }
    fileVersion = if ($versionInfo) { [string]$versionInfo.FileVersion } else { '' }
    startedAt = $started.ToString('s')
    finishedAt = $null
    intervalSeconds = $IntervalSeconds
    targetHours = $Hours
    samples = 0
    stopReason = 'running'
    csv = $Output
}
Write-Meta $metaPath $meta
Write-Host "Sampling $($root.ExecutablePath) (pid $ProcessId) every $IntervalSeconds s for $Hours h -> $Output"

$sampleCount = 0
$stopReason = 'completed'
while ((Get-Date) -lt $deadline) {
    if (Test-StopRequested $StopFile) {
        $stopReason = 'stop-file'
        Write-Host 'Stop file detected; sampling stops.'
        break
    }
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine, PrivatePageCount, WorkingSetSize, HandleCount, ThreadCount, KernelModeTime, UserModeTime)
    $gpuByPid = Get-GpuDedicatedMap
    $byId = @{}
    $children = @{}
    foreach ($process in $all) {
        $byId[[int]$process.ProcessId] = $process
        $parent = [int]$process.ParentProcessId
        if (-not $children.ContainsKey($parent)) { $children[$parent] = [Collections.Generic.List[object]]::new() }
        $children[$parent].Add($process)
    }
    if (-not $byId.ContainsKey($ProcessId) -or $byId[$ProcessId].Name -ne $root.Name) {
        $stopReason = 'target-exited'
        Write-Host 'The island exited; sampling stops.'
        break
    }
    $now = Get-Date
    $elapsed = [int]($now - $started).TotalSeconds
    $stamp = $now.ToString('s')
    $queue = [Collections.Generic.Queue[object]]::new()
    $queue.Enqueue($byId[$ProcessId])
    $seen = @{}
    $lines = [Collections.Generic.List[string]]::new()
    while ($queue.Count -gt 0) {
        $process = $queue.Dequeue()
        $id = [int]$process.ProcessId
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        $kind = Get-Kind $process ($id -eq $ProcessId)
        $threads = [int]$process.ThreadCount
        $cpuSeconds = [Math]::Round(([double]$process.KernelModeTime + [double]$process.UserModeTime) / 10000000.0, 3)
        $gpuBytes = if ($gpuByPid.ContainsKey($id)) { [long]$gpuByPid[$id] } else { 0 }
        $lines.Add("$stamp,$elapsed,$id,$kind,$($process.PrivatePageCount),$($process.WorkingSetSize),$($process.HandleCount),$(Get-GuiCount $id 0),$(Get-GuiCount $id 1),$threads,$cpuSeconds,$gpuBytes")
        if ($children.ContainsKey($id)) { foreach ($child in $children[$id]) { $queue.Enqueue($child) } }
    }
    Add-Content -LiteralPath $Output -Value $lines -Encoding ascii
    $sampleCount++
    $meta.samples = $sampleCount
    Write-Meta $metaPath $meta
    if ((Get-Date) -ge $deadline) { break }
    if (Wait-Interruptible $IntervalSeconds $deadline $StopFile) {
        $stopReason = 'stop-file'
        Write-Host 'Stop file detected; sampling stops.'
        break
    }
}

$meta.samples = $sampleCount
$meta.stopReason = $stopReason
$meta.finishedAt = (Get-Date).ToString('s')
Write-Meta $metaPath $meta
Write-Host "Done ($stopReason, $sampleCount samples): $Output"
