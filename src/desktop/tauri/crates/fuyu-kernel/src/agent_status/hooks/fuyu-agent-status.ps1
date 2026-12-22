param(
  [Parameter(Mandatory = $true, Position = 0)]
  [ValidatePattern("^(?!updatedAt$|statusPath$|others$)[A-Za-z][A-Za-z0-9_-]{0,31}$")]
  [string]$Provider,

  [Parameter(Mandatory = $true, Position = 1)]
  [ValidateSet("idle", "running", "completed", "failed")]
  [string]$Phase,

  [Parameter(Position = 2)]
  [string]$TaskId = "",

  [string]$StatusPath = "",

  [int]$MinimumRunningVisibleMs = 800,

  [switch]$HookResponse
)

$ErrorActionPreference = "Stop"

if ($env:FUYU_AGENT_STATUS -eq "off") {
  if ($HookResponse) { [Console]::Out.Write('{"continue":true,"suppressOutput":true}') }
  exit 0
}

if ($Provider -eq "claudeCode" -and $env:CURSOR_VERSION) { exit 0 }

function New-AgentTaskStatus {
  param(
    [string]$Phase = "idle",
    [string]$TaskId = "",
    [long]$UpdatedAt = 0
  )

  $status = [ordered]@{
    phase = $Phase
    updatedAt = $UpdatedAt
  }

  if ($TaskId) {
    $status.taskId = $TaskId
  }

  return $status
}

function Copy-AgentTaskStatus {
  param(
    [object]$Source
  )

  if ($null -eq $Source) {
    return New-AgentTaskStatus
  }

  $phase = "idle"
  if ($Source.PSObject.Properties.Name -contains "phase") {
    $candidatePhase = [string]$Source.phase
    if (@("idle", "running", "completed", "failed") -contains $candidatePhase) {
      $phase = $candidatePhase
    }
  }

  $updatedAt = 0
  if ($Source.PSObject.Properties.Name -contains "updatedAt") {
    $updatedAt = [long]$Source.updatedAt
  }

  $taskId = ""
  if ($Source.PSObject.Properties.Name -contains "taskId") {
    $taskId = [string]$Source.taskId
  }

  return New-AgentTaskStatus -Phase $phase -TaskId $taskId -UpdatedAt $updatedAt
}

function Get-DefaultStatusPath {
  if ($env:FOCUSD_AGENT_STATUS_PATH) {
    return $env:FOCUSD_AGENT_STATUS_PATH
  }

  return Join-Path $PSScriptRoot "agent-status.json"
}

$Providers = @("codex", "claudeCode", "workbuddy", "antigravity", "dsh", "qoder", "codebuddy", "qwen", "trae", "traeCn", "zcode", "kimiCode", "grok", "copilot", "droid", "pi", "cursor")

function Get-AgentMarkerNames {
  param(
    [string]$Provider
  )

  return @{
    Running = "agent-$Provider-running.flag"
    Hold = "agent-$Provider-running-hold.flag"
  }
}

function Update-AgentRunningMarkers {
  param(
    [string]$Provider,
    [string]$Phase,
    [string]$StatusDirectory,
    [long]$Now,
    [int]$MinimumRunningVisibleMs
  )

  $markerNames = Get-AgentMarkerNames -Provider $Provider
  $runningPath = Join-Path $StatusDirectory $markerNames.Running
  $holdPath = Join-Path $StatusDirectory $markerNames.Hold

  if ($Phase -eq "running") {
    [System.IO.File]::WriteAllText($runningPath, "", [System.Text.UTF8Encoding]::new($false))
    Remove-Item -LiteralPath $holdPath -Force -ErrorAction SilentlyContinue
    return
  }

  $visibleUntil = 0
  if (Test-Path -LiteralPath $runningPath) {
    $markerUpdatedAt = [DateTimeOffset](Get-Item -LiteralPath $runningPath).LastWriteTimeUtc
    $elapsedMs = [Math]::Max(0, $Now - $markerUpdatedAt.ToUnixTimeMilliseconds())
    $remainingMs = [Math]::Max(0, $MinimumRunningVisibleMs - $elapsedMs)
    if ($remainingMs -gt 0) {
      $visibleUntil = $Now + $remainingMs
    }
  }

  Remove-Item -LiteralPath $runningPath -Force -ErrorAction SilentlyContinue
  if ($visibleUntil -gt $Now) {
    [System.IO.File]::WriteAllText($holdPath, [string]$visibleUntil, [System.Text.UTF8Encoding]::new($false))
  } else {
    Remove-Item -LiteralPath $holdPath -Force -ErrorAction SilentlyContinue
  }
}

function Save-Text {
  param(
    [string]$Path,
    [string]$TemporaryPath,
    [string]$Text
  )

  [System.IO.File]::WriteAllText($TemporaryPath, $Text, (New-Object System.Text.UTF8Encoding $false))
  Move-Item -LiteralPath $TemporaryPath -Destination $Path -Force
}

function Get-PendingFiles {
  param(
    [string]$Directory,
    [string]$ProviderPattern
  )

  if (-not (Test-Path -LiteralPath $Directory)) { return @() }
  return @(Get-ChildItem -LiteralPath $Directory -Filter "*.json" | Where-Object { $_.Name -match "^$ProviderPattern-\d+-\d+\.json$" })
}

function Save-PendingStatus {
  param(
    [string]$Directory,
    [string]$Provider,
    [object]$Status
  )

  New-Item -ItemType Directory -Force -Path $Directory | Out-Null
  $name = "$Provider-$($Status.updatedAt)-$PID"
  $older = Get-PendingFiles -Directory $Directory -ProviderPattern $Provider
  $path = Join-Path $Directory "$name.json"
  Save-Text -Path $path -TemporaryPath (Join-Path $Directory "$name.tmp") -Text ($Status | ConvertTo-Json -Compress)
  $older | Where-Object { $_.FullName -ne $path } | Remove-Item -Force -ErrorAction SilentlyContinue
}

if (-not $StatusPath) {
  $StatusPath = Get-DefaultStatusPath
}

$mutex = New-Object System.Threading.Mutex($false, "FocuSD.AgentStatus")
$hasLock = $false

try {
  try {
    $hasLock = $mutex.WaitOne([TimeSpan]::FromSeconds(2))
  } catch [System.Threading.AbandonedMutexException] {
    $hasLock = $true
  }

  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  $current = New-AgentTaskStatus -Phase $Phase -TaskId $TaskId -UpdatedAt $now
  $statusDirectory = Split-Path -Parent $StatusPath
  $pendingDirectory = Join-Path $statusDirectory "agent-status-pending"
  New-Item -ItemType Directory -Force -Path $statusDirectory | Out-Null
  Update-AgentRunningMarkers -Provider $Provider -Phase $Phase -StatusDirectory $statusDirectory -Now $now -MinimumRunningVisibleMs $MinimumRunningVisibleMs

  if (-not $hasLock) {
    Save-PendingStatus -Directory $pendingDirectory -Provider $Provider -Status $current
  } else {
    $state = [ordered]@{}
    foreach ($name in $Providers) {
      $state[$name] = New-AgentTaskStatus
    }

    if (Test-Path -LiteralPath $StatusPath) {
      try {
        $existing = Get-Content -LiteralPath $StatusPath -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($name in $Providers) {
          $state[$name] = Copy-AgentTaskStatus -Source $existing.$name
        }
        foreach ($prop in $existing.PSObject.Properties) {
          if ($prop.Name -notin $Providers -and $prop.Name -ne "updatedAt" -and $null -ne $prop.Value) {
            $state[$prop.Name] = $prop.Value
          }
        }
      } catch {
        foreach ($name in $Providers) {
          $state[$name] = New-AgentTaskStatus
        }
      }
    }

    $pending = @(Get-PendingFiles -Directory $pendingDirectory -ProviderPattern "[A-Za-z][A-Za-z0-9_-]{0,31}")
    foreach ($file in $pending) {
      try {
        $late = Copy-AgentTaskStatus -Source (Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8 | ConvertFrom-Json)
        $name = $file.Name -replace "-\d+-\d+\.json$", ""
        if ($late.updatedAt -gt [long]$state[$name].updatedAt) { $state[$name] = $late }
      } catch { }
    }

    $state[$Provider] = $current
    $state.updatedAt = $now
    Save-Text -Path $StatusPath -TemporaryPath "$StatusPath.hook.tmp" -Text ($state | ConvertTo-Json -Depth 5)
    $pending | Remove-Item -Force -ErrorAction SilentlyContinue
  }
} finally {
  if ($hasLock) {
    $mutex.ReleaseMutex() | Out-Null
  }
  $mutex.Dispose()
}

if ($HookResponse) {
  [Console]::Out.Write('{"continue":true,"suppressOutput":true}')
}
