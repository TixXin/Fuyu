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

  try {
    [System.IO.File]::WriteAllText($TemporaryPath, $Text, (New-Object System.Text.UTF8Encoding $false))
    Move-Item -LiteralPath $TemporaryPath -Destination $Path -Force
  } catch {
    Remove-Item -LiteralPath $TemporaryPath -Force -ErrorAction SilentlyContinue
    throw
  }
}

function Remove-StaleFiles {
  param(
    [string]$Directory,
    [string]$Pattern
  )

  $staleBefore = [DateTime]::UtcNow.AddHours(-1)
  foreach ($file in @(Get-ChildItem -LiteralPath $Directory -Filter "*.tmp" -File -ErrorAction SilentlyContinue)) {
    if ($file.Name -cmatch $Pattern -and $file.LastWriteTimeUtc -lt $staleBefore) {
      Remove-Item -LiteralPath $file.FullName -Force -ErrorAction SilentlyContinue
    }
  }
}

function Test-ValidProviderId {
  param([string]$Id)

  return $Id -cmatch "^(?!updatedAt$|statusPath$|others$)[A-Za-z][A-Za-z0-9_-]{0,31}$"
}

function Get-PendingEntries {
  param(
    [string]$Directory,
    [string]$OnlyProvider = ""
  )

  if (-not (Test-Path -LiteralPath $Directory)) { return @() }
  $entries = @()
  foreach ($file in @(Get-ChildItem -LiteralPath $Directory -Filter "*.json" -File -ErrorAction SilentlyContinue)) {
    if ($file.Name.Length -le 5) { continue }
    $stem = $file.Name.Substring(0, $file.Name.Length - 5)
    $lastDash = $stem.LastIndexOf("-")
    if ($lastDash -le 0) { continue }
    $pidText = $stem.Substring($lastDash + 1)
    $rest = $stem.Substring(0, $lastDash)
    $prevDash = $rest.LastIndexOf("-")
    if ($prevDash -le 0) { continue }
    $atText = $rest.Substring($prevDash + 1)
    $providerName = $rest.Substring(0, $prevDash)
    if ($OnlyProvider -and $providerName -cne $OnlyProvider) { continue }
    if (-not (Test-ValidProviderId -Id $providerName)) { continue }
    if ($atText -cnotmatch "^\d+$" -or $pidText -cnotmatch "^\d+$") { continue }
    $parsedAt = [long]0
    $parsedPid = [long]0
    if (-not [long]::TryParse($atText, [ref]$parsedAt)) { continue }
    if (-not [long]::TryParse($pidText, [ref]$parsedPid)) { continue }
    $entries += [pscustomobject]@{
      File = $file
      Provider = $providerName
      UpdatedAt = $parsedAt
      ProcessId = $parsedPid
    }
  }
  return @($entries | Sort-Object -Property UpdatedAt, ProcessId)
}

function Save-PendingStatus {
  param(
    [string]$Directory,
    [string]$Provider,
    [object]$Status
  )

  New-Item -ItemType Directory -Force -Path $Directory | Out-Null
  $name = "$Provider-$($Status.updatedAt)-$PID"
  $path = Join-Path $Directory "$name.json"
  Save-Text -Path $path -TemporaryPath (Join-Path $Directory "$name.tmp") -Text ($Status | ConvertTo-Json -Compress)

  $entries = @(Get-PendingEntries -Directory $Directory -OnlyProvider $Provider)
  if ($entries.Count -le 1) { return }
  $newest = $entries[-1]
  foreach ($entry in $entries) {
    if ($entry.File.FullName -ne $newest.File.FullName) {
      Remove-Item -LiteralPath $entry.File.FullName -Force -ErrorAction SilentlyContinue
    }
  }
}

function Get-EntryUpdatedAt {
  param([object]$Entry)

  if ($null -eq $Entry) { return [long]-1 }
  if ($Entry -is [System.Collections.IDictionary]) {
    if ($Entry.Contains("updatedAt") -and $null -ne $Entry["updatedAt"]) {
      return [long]$Entry["updatedAt"]
    }
    return [long]0
  }
  if ($Entry.PSObject.Properties.Name -ccontains "updatedAt" -and $null -ne $Entry.updatedAt) {
    return [long]$Entry.updatedAt
  }
  return [long]0
}

function Merge-AgentStateEntry {
  param(
    [System.Collections.Specialized.OrderedDictionary]$State,
    [string]$Name,
    [System.Collections.IDictionary]$Incoming,
    [switch]$Latest
  )

  $incomingAt = [long]$Incoming["updatedAt"]
  $existing = if ($State.Contains($Name)) { $State[$Name] } else { $null }
  if (-not $Latest -and $incomingAt -le (Get-EntryUpdatedAt -Entry $existing)) { return }

  if ($Name -in $Providers -or $null -eq $existing) {
    $State[$Name] = $Incoming
    return
  }

  $merged = [ordered]@{}
  if ($existing -is [System.Collections.IDictionary]) {
    foreach ($key in $existing.Keys) {
      if ($key -cnotin @("phase", "updatedAt", "taskId")) {
        $merged[$key] = $existing[$key]
      }
    }
  } else {
    foreach ($prop in $existing.PSObject.Properties) {
      if ($prop.Name -cnotin @("phase", "updatedAt", "taskId")) {
        $merged[$prop.Name] = $prop.Value
      }
    }
  }
  $merged["phase"] = $Incoming["phase"]
  $merged["updatedAt"] = $incomingAt
  if ($Incoming.Contains("taskId") -and $Incoming["taskId"]) {
    $merged["taskId"] = $Incoming["taskId"]
  }
  $State[$Name] = $merged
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
    $latestUpdatedAt = $now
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

    Merge-AgentStateEntry -State $state -Name $Provider -Incoming $current -Latest

    $pendingEntries = @(Get-PendingEntries -Directory $pendingDirectory)
    $processedFiles = @()
    foreach ($entry in $pendingEntries) {
      $raw = $null
      try {
        $raw = Get-Content -LiteralPath $entry.File.FullName -Raw -Encoding UTF8
      } catch {
        continue
      }
      $processedFiles += $entry.File
      try {
        $late = Copy-AgentTaskStatus -Source ($raw | ConvertFrom-Json)
        $latestUpdatedAt = [Math]::Max($latestUpdatedAt, [long]$late["updatedAt"])
        Merge-AgentStateEntry -State $state -Name $entry.Provider -Incoming $late
      } catch { }
    }

    $state["updatedAt"] = $latestUpdatedAt
    $saved = $false
    try {
      Save-Text -Path $StatusPath -TemporaryPath "$StatusPath.$PID.hook.tmp" -Text ($state | ConvertTo-Json -Depth 5)
      $saved = $true
    } catch {
      Save-PendingStatus -Directory $pendingDirectory -Provider $Provider -Status $current
    }
    if ($saved) {
      foreach ($file in $processedFiles) {
        Remove-Item -LiteralPath $file.FullName -Force -ErrorAction SilentlyContinue
      }
    }
    $statusName = [regex]::Escape((Split-Path -Leaf $StatusPath))
    Remove-StaleFiles -Directory $statusDirectory -Pattern "^$statusName(\.\d+)?\.hook\.tmp$"
    Remove-StaleFiles -Directory $pendingDirectory -Pattern "^[A-Za-z][A-Za-z0-9_-]{0,31}-\d+-\d+\.tmp$"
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
