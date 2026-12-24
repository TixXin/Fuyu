$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$OutputEncoding = [Text.Encoding]::UTF8
$root = $p.root
$main = Join-Path $root "repo"
$locks = Join-Path $root "locks"
$out = Join-Path $root "out"
$job = if ($p.id) { Join-Path $out $p.id } else { $null }
New-Item -ItemType Directory -Force -Path $root, $locks, $out, (Join-Path $root "wt"), (Join-Path $root "wt-light") | Out-Null

function Get-JobPid {
  $owner = Get-Content -Path "$job.pid" -ErrorAction SilentlyContinue
  if ($owner) { return [int]$owner }
  return $null
}

if ($p.step -eq "follow") {
  $offset = [long]$p.offset
  $idleTimeoutSec = if ($null -ne $p.idleTimeoutSec) { [int]$p.idleTimeoutSec } else { 600 }
  $stdout = [Console]::OpenStandardOutput()
  $buffer = New-Object byte[] 65536
  $since = Get-Date
  $lastOutput = Get-Date
  while ($true) {
    $done = Test-Path "$job.exit"
    $got = 0
    if (Test-Path "$job.log") {
      $stream = [IO.File]::Open("$job.log", [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
      try {
        [void]$stream.Seek($offset, [IO.SeekOrigin]::Begin)
        while (($read = $stream.Read($buffer, 0, $buffer.Length)) -gt 0) {
          $stdout.Write($buffer, 0, $read)
          $stdout.Flush()
          $offset += $read
          $got += $read
        }
      } finally { $stream.Dispose() }
    }
    if ($got -gt 0) { $lastOutput = Get-Date }
    if ($done) { exit 0 }
    $owner = Get-JobPid
    $gone = if ($owner) { -not (Get-Process -Id $owner -ErrorAction SilentlyContinue) } else { ((Get-Date) - $since).TotalSeconds -gt 60 }
    if ($gone -and -not (Test-Path "$job.exit")) { exit 3 }
    if ($idleTimeoutSec -gt 0 -and ((Get-Date) - $lastOutput).TotalSeconds -ge $idleTimeoutSec) { exit 4 }
    Start-Sleep -Milliseconds 400
  }
}

if ($p.step -eq "status") {
  $owner = Get-JobPid
  $code = Get-Content -Path "$job.exit" -ErrorAction SilentlyContinue
  [pscustomobject]@{
    done = $null -ne $code
    code = if ($null -ne $code) { [int]$code } else { $null }
    started = $null -ne $owner
    alive = [bool]($owner -and (Get-Process -Id $owner -ErrorAction SilentlyContinue))
  } | ConvertTo-Json -Compress
  exit 0
}

if ($p.step -eq "cancel") {
  Set-Content -Path "$job.cancel" -Value ""
  $owner = Get-JobPid
  if ($owner) {
    & taskkill /PID $owner /T /F 2>&1 | Out-Null
    Get-ChildItem -Path $locks -Directory | Where-Object { (Get-Content -Path (Join-Path $_.FullName "pid") -ErrorAction SilentlyContinue) -eq "$owner" } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  }
  if (-not (Test-Path "$job.exit")) { Set-Content -Path "$job.exit" -Value 130 }
  exit 0
}

if ($p.step -eq "start") {
  try { [IO.File]::Open("$job.started", [IO.FileMode]::CreateNew).Dispose() } catch [IO.IOException] { exit 0 }
  Set-Content -Path "$job.path" -Value $env:Path
  $pwsh = (Get-Command pwsh).Source
  $line = "cmd /d /c `"`"$pwsh`" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$job.ps1`" < NUL > `"$job.log`" 2>&1`""
  try {
    $made = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $line; CurrentDirectory = $root }
    if ($made.ReturnValue -ne 0) { throw "Win32_Process.Create returned $($made.ReturnValue)" }
  } catch {
    Remove-Item -Force -Path "$job.started"
    throw
  }
  exit 0
}

if ($p.step -eq "run") {
  Set-Content -Path "$job.pid" -Value $PID
  if (Test-Path "$job.cancel") {
    if (-not (Test-Path "$job.exit")) { Set-Content -Path "$job.exit" -Value 130 }
    exit 130
  }
  $savedPath = Get-Content -Path "$job.path" -ErrorAction SilentlyContinue
  if ($savedPath) { $env:Path = $savedPath }
  if (-not (Get-Command sh -ErrorAction SilentlyContinue)) {
    $gitExe = Get-Command git -ErrorAction SilentlyContinue
    if ($gitExe) {
      $gitBin = Join-Path (Split-Path (Split-Path $gitExe.Source)) "usr\bin"
      if (Test-Path (Join-Path $gitBin "sh.exe")) { $env:Path = "$env:Path;$gitBin" }
    }
  }
}

function Invoke-Git {
  & git @args
  if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' ') failed ($LASTEXITCODE)" }
}

if (-not (Test-Path (Join-Path $main ".git"))) {
  Write-Host "[heavy:remote] first run: cloning $($p.origin) into $main"
  Invoke-Git clone --quiet --no-checkout $p.origin $main
}
$exclude = Join-Path $main ".git\info\exclude"
New-Item -ItemType Directory -Force -Path (Split-Path $exclude) | Out-Null
foreach ($pattern in @("src-tauri/target", "src/desktop/tauri/target", "src/desktop/tauri/gen", "src/fuyu/target", "src/fuyu/app/target")) {
  if (-not (Select-String -Path $exclude -SimpleMatch -Pattern $pattern -Quiet -ErrorAction SilentlyContinue)) {
    Add-Content -Path $exclude -Value $pattern
  }
}
if ($p.step -eq "prepare") { exit 0 }

function Get-LogSize([string]$logPath) {
  if (-not (Test-Path -LiteralPath $logPath)) { return 0L }
  try {
    $stream = [IO.File]::Open($logPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
    try { return $stream.Length } finally { $stream.Dispose() }
  } catch {
    return 0L
  }
}

function Get-ProcessTreeLines([int]$rootId) {
  $all = @(Get-CimInstance Win32_Process -ErrorAction SilentlyContinue | Select-Object ProcessId, ParentProcessId, CommandLine)
  $lines = @()
  $queue = [System.Collections.Generic.Queue[int]]::new()
  $queue.Enqueue($rootId)
  while ($queue.Count -gt 0) {
    $id = $queue.Dequeue()
    foreach ($child in $all | Where-Object { $_.ParentProcessId -eq $id }) {
      $lines += "  pid $($child.ProcessId): $($child.CommandLine)"
      $queue.Enqueue([int]$child.ProcessId)
    }
  }
  return $lines
}

function Invoke-MonitoredNode([string]$script, [object[]]$argv, [string]$workDir, [string]$logPath, [int]$idleTimeoutSec) {
  $nodeExe = (Get-Command node).Source
  $psi = [System.Diagnostics.ProcessStartInfo]::new($nodeExe)
  $psi.WorkingDirectory = $workDir
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  [void]$psi.ArgumentList.Add($script)
  foreach ($arg in $argv) {
    [void]$psi.ArgumentList.Add([string]$arg)
  }
  $child = [System.Diagnostics.Process]::Start($psi)
  $child.StandardInput.Close()
  $lastSize = Get-LogSize $logPath
  $lastAt = Get-Date
  while (-not $child.WaitForExit(1000)) {
    $size = Get-LogSize $logPath
    if ($size -ne $lastSize) {
      $lastSize = $size
      $lastAt = Get-Date
    } elseif ($idleTimeoutSec -gt 0 -and ((Get-Date) - $lastAt).TotalSeconds -ge $idleTimeoutSec) {
      Write-Host "[heavy:remote] 超过 $idleTimeoutSec 秒无输出，终止进程树（pid $($child.Id)）并释放槽位。中止时还在跑的子命令（最后一行是最里层）："
      foreach ($line in Get-ProcessTreeLines $child.Id) { Write-Host $line }
      & taskkill /PID $child.Id /T /F 2>&1 | Out-Null
      try { [void]$child.WaitForExit(5000) } catch {}
      $child.Dispose()
      return 124
    }
  }
  $exitCode = $child.ExitCode
  $child.Dispose()
  return $exitCode
}

$code = 1
$taken = $null
$pass = $null
$poolName = if ($p.pool -eq "light" -and $p.lightWorktrees -gt 0) { "wt-light" } else { "wt" }
$poolCount = if ($poolName -eq "wt-light") { [int]$p.lightWorktrees } else { [int]$p.worktrees }
try {
  if ($p.release) {
    $pass = Open-ReleasePass $locks $p.release
    if ($pass) { Write-Host "[heavy:remote] release job, first in line for a checkout" } else { Write-Host "[heavy:remote] a release $($p.release) job is already here; this one waits in the ordinary line" }
  }
  $taken = Enter-Checkout $locks $poolCount $poolName ([bool]$pass)
  $slot = $taken.n
  $wtDir = Join-Path $root $poolName
  $wtGitName = if ($poolName -eq "wt-light") { "light-$slot" } else { "$slot" }
  $wt = Join-Path $wtDir $wtGitName
  Remove-Item -Force -Path (Join-Path $main ".git\worktrees\$wtGitName\index.lock") -ErrorAction SilentlyContinue
  if (-not (Test-Path (Join-Path $wt ".git"))) {
    Invoke-Git -C $main worktree prune
    Invoke-Git -C $main worktree add --quiet --detach $wt $p.sha
  }
  Invoke-Git -C $wt checkout --quiet --force --detach $p.sha
  Invoke-Git -C $wt clean -fdq
  $marker = Join-Path $wtDir "$slot.lockhash"
  $lockHash = (Get-FileHash -Path (Join-Path $wt "pnpm-lock.yaml")).Hash
  if ((Get-Content -Path $marker -ErrorAction SilentlyContinue) -ne $lockHash -or -not (Test-Path (Join-Path $wt "node_modules"))) {
    Write-Host "[heavy:remote] installing dependencies in checkout $poolName/$slot"
    Push-Location $wt
    try { & pnpm install --frozen-lockfile --prefer-offline --reporter=silent } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "pnpm install failed ($LASTEXITCODE)" }
    Set-Content -Path $marker -Value $lockHash
  }
  foreach ($name in $p.env.PSObject.Properties.Name) { Set-Item -Path "Env:$name" -Value $p.env.$name }
  $env:FUYU_HEAVY_REMOTE = "off"
  if ($pass) { $env:FUYU_HEAVY_RELEASE = "1" } else { Remove-Item Env:FUYU_HEAVY_RELEASE -ErrorAction SilentlyContinue }
  if ($poolName -eq "wt") {
    $target = Initialize-CheckoutTarget $wt
    $env:FUYU_CARGO_TARGET_ROOT = $target
  } else {
    Remove-Item Env:FUYU_CARGO_TARGET_ROOT -ErrorAction SilentlyContinue
  }
  Write-Host "[heavy:remote] $env:COMPUTERNAME checkout $poolName/$slot at $($p.sha.Substring(0, 9)): $($p.argv -join ' ')"
  $idleTimeoutSec = if ($null -ne $p.idleTimeoutSec) { [int]$p.idleTimeoutSec } else { 600 }
  $at = if ($p.subdir) { Join-Path $wt $p.subdir } else { $wt }
  Push-Location $at
  try {
    $code = Invoke-MonitoredNode (Join-Path $wt "scripts\heavy\heavy.mjs") @($p.argv) $at "$job.log" $idleTimeoutSec
  } finally { Pop-Location }
  & git -C $wt add -A 2>$null
  $patch = Join-Path $out "$($p.id).patch"
  & git -C $wt diff --cached --binary "--output=$patch" $p.sha
  & git -C $wt reset --quiet 2>$null
} catch {
  Write-Host "[heavy:remote] $($_.Exception.Message)"
  $code = 1
} finally {
  if ($taken) { Exit-Checkout $locks $taken $poolName }
  if ($pass) { $pass.Dispose() }
  $old = & git -C $main for-each-ref --sort=-committerdate --format="%(refname)" refs/fuyu-jobs/ | Select-Object -Skip 40
  foreach ($ref in $old) { & git -C $main update-ref -d $ref }
  Get-ChildItem -Path $out -File | Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-1) } | Remove-Item -Force -ErrorAction SilentlyContinue
  Set-Content -Path "$job.exit" -Value $code
}
exit $code
