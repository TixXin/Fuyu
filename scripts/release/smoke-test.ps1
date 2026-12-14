param(
  [Parameter(Mandatory = $true)][string]$Installer,
  [int]$StartSeconds = 25,
  [int]$HostSeconds = 90,
  [int]$DownloadSeconds = 300,
  [int]$GraceSeconds = 12
)
$ErrorActionPreference = "Stop"

function Fail([string]$Message) {
  Write-Host "::error::$Message"
  exit 1
}

function Format-ExitCode($Code) {
  if ($null -eq $Code) { return "unknown" }
  $unsigned = [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]$Code), 0)
  return "0x$($unsigned.ToString('X8')) ($Code)"
}

if (-not (Test-Path $Installer)) { Fail "No installer at $Installer" }
$hash = (Get-FileHash $Installer -Algorithm SHA256).Hash.ToLower()
Write-Host "Installer: $(Split-Path $Installer -Leaf) sha256 $hash"

$install = Start-Process -FilePath $Installer -ArgumentList "/S" -Wait -PassThru
if ($install.ExitCode -ne 0) { Fail "The installer exited with $($install.ExitCode)" }

$key = @(
  "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Fuyu",
  "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Fuyu"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $key) { Fail "The installer left no uninstall entry" }
$entry = Get-ItemProperty $key
$dir = $entry.InstallLocation.Trim('"')
$exe = Join-Path $dir "fuyu.exe"
if (-not (Test-Path $exe)) { Fail "No fuyu.exe in $dir" }
Write-Host "Installed $($entry.DisplayVersion) to $dir"
& ./scripts/ci/windows-release-smoke.ps1 -Exe $exe -ManifestOnly
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
node scripts/plugins-v3/release-resources.mjs --verify $dir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$cli = Join-Path $dir "bin\fuyu.exe"
if (-not (Test-Path $cli)) { Fail "No fuyu command at $cli" }
$cliVersion = (& $cli --version) -join " "
if ($LASTEXITCODE -ne 0 -or $cliVersion -notmatch '^fuyu \d') { Fail "$cli --version printed '$cliVersion' (exit $LASTEXITCODE)" }
Write-Host "The fuyu command answers: $cliVersion"

$desktops = @([Environment]::GetFolderPath("Desktop"), [Environment]::GetFolderPath("CommonDesktopDirectory")) | Where-Object { $_ -and (Test-Path $_) }
$shortcutName = "$([char]0x6D6E)$([char]0x5C7F).lnk"
$shortcut = $desktops | ForEach-Object { Join-Path $_ $shortcutName } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $shortcut) { Fail "No $shortcutName on the desktop" }
$oldShortcut = $desktops | ForEach-Object { Join-Path $_ "Fuyu.lnk" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if ($oldShortcut) { Fail "Old shortcut $oldShortcut exists on the desktop" }

$data = Join-Path $env:USERPROFILE ".fuyu"
foreach ($old in @($data, (Join-Path $env:APPDATA "com.tixxin.fuyu"))) {
  if (Test-Path $old) { Fail "$old exists before the first start; the runner is not clean" }
}
$logs = if ($env:FUYU_SMOKE_LOGS) { $env:FUYU_SMOKE_LOGS } else { Join-Path ([IO.Path]::GetTempPath()) "fuyu-smoke" }
New-Item -ItemType Directory -Force $logs | Out-Null

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class SmokeWindows {
  const uint WM_CLOSE = 0x0010;
  delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint uMode);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lParam);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc proc, IntPtr lParam);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr hWnd, StringBuilder name, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr hWnd, StringBuilder text, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

  public static int Visible(uint pid) {
    int count = 0;
    EnumWindows((h, l) => { uint owner; GetWindowThreadProcessId(h, out owner); if (owner == pid && IsWindowVisible(h)) count++; return true; }, IntPtr.Zero);
    return count;
  }

  public static int RequestClose(uint pid) {
    int sent = 0;
    EnumWindows((h, l) => {
      uint owner;
      GetWindowThreadProcessId(h, out owner);
      if (owner != pid) return true;
      var cls = new StringBuilder(64);
      GetClassNameW(h, cls, cls.Capacity);
      if (!string.Equals(cls.ToString(), "Tauri Window", StringComparison.Ordinal)) return true;
      PostMessageW(h, WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
      sent++;
      return true;
    }, IntPtr.Zero);
    return sent;
  }

  public static string[] DescribeTauriWindows(uint pid) {
    var found = new List<string>();
    EnumWindows((h, l) => {
      uint owner;
      GetWindowThreadProcessId(h, out owner);
      if (owner != pid) return true;
      var cls = new StringBuilder(64);
      GetClassNameW(h, cls, cls.Capacity);
      if (!string.Equals(cls.ToString(), "Tauri Window", StringComparison.Ordinal)) return true;
      var title = new StringBuilder(128);
      GetWindowTextW(h, title, title.Capacity);
      found.Add(title + (IsWindowVisible(h) ? " [visible]" : " [hidden]"));
      return true;
    }, IntPtr.Zero);
    return found.ToArray();
  }

  public static string[] FindErrorDialogs(string exeLeaf) {
    var dialogs = new List<string>();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h)) return true;
      var cls = new StringBuilder(64);
      GetClassNameW(h, cls, cls.Capacity);
      if (!string.Equals(cls.ToString(), "#32770", StringComparison.Ordinal)) return true;
      var titleBuf = new StringBuilder(512);
      GetWindowTextW(h, titleBuf, titleBuf.Capacity);
      string title = titleBuf.ToString();
      if (title.IndexOf(exeLeaf, StringComparison.OrdinalIgnoreCase) < 0) return true;
      var parts = new List<string>();
      EnumChildWindows(h, (child, clp) => {
        var textBuf = new StringBuilder(512);
        GetWindowTextW(child, textBuf, textBuf.Capacity);
        string text = textBuf.ToString().Trim();
        if (text.Length > 0) parts.Add(text);
        return true;
      }, IntPtr.Zero);
      dialogs.Add(title + (parts.Count > 0 ? " | " + string.Join(" / ", parts) : ""));
      return true;
    }, IntPtr.Zero);
    return dialogs.ToArray();
  }
}
"@

function Start-Fuyu([string]$Name) {
  $log = Join-Path $logs "$Name.stderr.log"
  Remove-Item $log, "$log.out" -ErrorAction SilentlyContinue
  $started = Start-Process -FilePath $exe -WorkingDirectory $dir -PassThru -RedirectStandardError $log -RedirectStandardOutput "$log.out"
  $null = $started.Handle
  return @{ Process = $started; Log = $log; Name = $Name }
}

function Read-Log([string]$Path) {
  if (-not (Test-Path $Path)) { return "" }
  $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete)
  try { return (New-Object IO.StreamReader($stream)).ReadToEnd() } finally { $stream.Dispose() }
}

function Show-Log([string]$Path, [int]$Lines = 40) {
  $all = (Read-Log $Path) -split "`r?`n"
  Write-Host "----- first $Lines of $($all.Count) lines of fuyu.exe stderr ($Path) -----"
  $all | Select-Object -First $Lines | ForEach-Object { Write-Host $_ }
  Write-Host "----- last $Lines lines -----"
  $all | Select-Object -Last $Lines | ForEach-Object { Write-Host $_ }
  Write-Host "-----"
}

function Assert-NoDialogs($Run) {
  $dialogs = [SmokeWindows]::FindErrorDialogs("fuyu.exe")
  if ($dialogs.Count -gt 0) {
    try { Stop-Process -Id $Run.Process.Id -Force -ErrorAction SilentlyContinue } catch {}
    Show-Log $Run.Log
    Fail "fuyu.exe triggered a Windows error dialog during $($Run.Name): $($dialogs -join '; ')"
  }
}

function Stop-Fuyu($Run) {
  $proc = $Run.Process
  $deadline = (Get-Date).AddSeconds($GraceSeconds)
  $closed = [SmokeWindows]::RequestClose([uint32]$proc.Id)
  $lastSignal = Get-Date
  while (-not $proc.HasExited -and (Get-Date) -lt $deadline) {
    if ($proc.WaitForExit(250)) { break }
    $proc.Refresh()
    if (-not $proc.HasExited -and ((Get-Date) - $lastSignal).TotalSeconds -ge 2) {
      $closed = [SmokeWindows]::RequestClose([uint32]$proc.Id)
      $lastSignal = Get-Date
    }
  }
  if (-not $proc.HasExited) {
    $remaining = [SmokeWindows]::DescribeTauriWindows([uint32]$proc.Id)
    Show-Log $Run.Log
    try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
    Get-Process -Name node -ErrorAction SilentlyContinue | Stop-Process -Force
    $detail = if ($remaining.Count -gt 0) { "; remaining Tauri window(s): $($remaining -join ', ')" } else { "" }
    Fail "fuyu.exe did not exit gracefully within ${GraceSeconds}s after WM_CLOSE during $($Run.Name) ($closed window(s) signalled$detail)"
  }
  $code = $proc.ExitCode
  if ($code -ne 0) {
    Show-Log $Run.Log
    Fail "fuyu.exe exited with non-zero code $(Format-ExitCode $code) after WM_CLOSE during $($Run.Name)"
  }
  $hostDeadline = (Get-Date).AddSeconds(6)
  while ((Get-Process -Name node -ErrorAction SilentlyContinue) -and (Get-Date) -lt $hostDeadline) {
    Start-Sleep -Milliseconds 250
  }
  $lingering = Get-Process -Name node -ErrorAction SilentlyContinue
  if ($lingering) {
    $lingering | Stop-Process -Force -ErrorAction SilentlyContinue
    Write-Host "::warning::Cleaned up lingering node process(es) after graceful fuyu.exe exit ($($Run.Name))"
  }
  Write-Host "Graceful exit OK ($($Run.Name)): fuyu.exe exited 0 after WM_CLOSE ($closed window(s))"
}

function Wait-Window($Run) {
  $windows = 0
  for ($i = 0; $i -lt $StartSeconds; $i++) {
    Start-Sleep -Seconds 1
    $Run.Process.Refresh()
    if ($Run.Process.HasExited) {
      Show-Log $Run.Log
      Fail "fuyu.exe exited $($i + 1)s after starting during $($Run.Name) (code $(Format-ExitCode $Run.Process.ExitCode))"
    }
    Assert-NoDialogs $Run
    $windows = [SmokeWindows]::Visible([uint32]$Run.Process.Id)
    if ($windows -gt 0 -and $i -ge 9) { break }
  }
  if ($windows -eq 0) { Show-Log $Run.Log; Fail "fuyu.exe ran ${StartSeconds}s without showing a window during $($Run.Name)" }
  return $windows
}

function Wait-PluginHost($Run, [string]$Source, [int]$Seconds) {
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    $text = Read-Log $Run.Log
    if ($text -match '\[plugins-v3\] no Node for the plugin host: ([^\r\n]*)') { Show-Log $Run.Log; Fail "The plugin host got no Node: $($Matches[1])" }
    if ($text -match '\[plugins-v3\] the plugin host did not start: ([^\r\n]*)') { Show-Log $Run.Log; Fail "The plugin host did not start: $($Matches[1])" }
    $used = [regex]::Match($text, '\[plugins-v3\] using Node (\S+) \(([^)]+)\) at ([^\r\n]*)')
    if ($used.Success -and $used.Groups[2].Value -ne $Source) { Show-Log $Run.Log; Fail "The plugin host used Node $($used.Groups[1].Value) $($used.Groups[2].Value) at $($used.Groups[3].Value), expected one $Source" }
    $ready = [regex]::Match($text, '\[plugins-v3\] host ready \([^)]*\)')
    if ($used.Success -and $ready.Success) {
      $text -split "`r?`n" | Where-Object { $_ -match '^\[plugins-v3\] ' } | ForEach-Object { Write-Host "  $_" }
      return $used.Groups[3].Value
    }
    $Run.Process.Refresh()
    if ($Run.Process.HasExited) { Show-Log $Run.Log; Fail "fuyu.exe exited (code $(Format-ExitCode $Run.Process.ExitCode)) before the plugin host was ready during $($Run.Name)" }
    Assert-NoDialogs $Run
    Start-Sleep -Seconds 1
  }
  Show-Log $Run.Log
  if ((Read-Log $Run.Log) -notmatch '\[plugins-v3\]') { Fail "fuyu.exe wrote no [plugins-v3] line to stderr in ${Seconds}s; the plugin host never started or its log was not captured" }
  Fail "The plugin host was not ready with Node $Source within ${Seconds}s"
}

function Get-ProcessesUnder([string]$Folder) {
  $prefix = "$Folder\"
  return @(Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) })
}

function Move-Aside([string]$Place, [string]$Aside, [int]$Seconds = 10) {
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ($true) {
    $holders = Get-ProcessesUnder $Place
    $reason = "a process still runs from it"
    if (-not $holders) {
      try {
        Rename-Item -LiteralPath $Place -NewName (Split-Path $Aside -Leaf) -ErrorAction Stop
        return
      } catch {
        $reason = "$_"
      }
    }
    if ((Get-Date) -ge $deadline) { break }
    Start-Sleep -Milliseconds 250
  }
  foreach ($holder in (Get-ProcessesUnder $Place)) {
    Write-Host "  still running: pid $($holder.ProcessId), parent $($holder.ParentProcessId), $($holder.CommandLine)"
  }
  Fail "Could not move $Place aside to hide its Node after ${Seconds}s: $reason"
}

function Hide-Node {
  $hidden = @()
  $kept = @()
  foreach ($entry in ($env:PATH -split ';')) {
    if (-not $entry) { continue }
    if (Test-Path (Join-Path $entry "node.exe")) { $hidden += "PATH entry $entry" } else { $kept += $entry }
  }
  $env:PATH = $kept -join ';'
  $env:FUYU_NODE = $null
  $moved = @()
  $places = @((Join-Path $env:ProgramFiles "nodejs"), (Join-Path $env:LOCALAPPDATA "Programs\nodejs"), (Join-Path $env:LOCALAPPDATA "Volta\bin"), (Join-Path $env:APPDATA "fnm\aliases\default"), $env:NVM_SYMLINK)
  foreach ($place in $places) {
    if (-not $place -or -not (Test-Path (Join-Path $place "node.exe"))) { continue }
    $aside = "$place.hidden-by-smoke-test"
    Move-Aside $place $aside
    $moved += @{ From = $place; To = $aside }
    $hidden += "folder $place"
  }
  $still = Get-Command node -ErrorAction SilentlyContinue
  if ($still) { Fail "node is still on PATH at $($still.Source) after hiding it" }
  Write-Host "Hid Node from fuyu.exe: $(if ($hidden) { $hidden -join '; ' } else { 'there was none' })"
  return $moved
}

$prevErrorMode = [SmokeWindows]::SetErrorMode(0x0003)
$hadHome = Test-Path Env:FUYU_HOME
$prevHome = $env:FUYU_HOME
$v2Home = Join-Path ([IO.Path]::GetTempPath()) ("fuyu-smoke-v2-" + [Guid]::NewGuid().ToString("N"))

try {
  $first = Start-Fuyu "with-node"
  $windows = Wait-Window $first
  $created = if (Test-Path $data) { "data folder created" } else { "no data folder yet" }
  if (-not (Test-Path $data)) { Write-Host "::warning::fuyu.exe has not created $data yet" }
  Write-Host "fuyu.exe is up with $windows visible window(s); $created"
  $systemNode = Wait-PluginHost $first "found on this computer" $HostSeconds
  Write-Host "The plugin host is ready with this computer's Node at $systemNode"
  Stop-Fuyu $first

  node scripts/release/v2-upgrade-smoke.mjs --seed $v2Home
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  $env:FUYU_HOME = $v2Home
  try {
    $v2Run = Start-Fuyu "v2-upgrade"
    $windows = Wait-Window $v2Run
    Write-Host "fuyu.exe started against simulated legacy v2 plugin home with $windows visible window(s)"
    $v2Node = Wait-PluginHost $v2Run "found on this computer" $HostSeconds
    Write-Host "The plugin host is ready after v2 plugin migration with Node at $v2Node"
    node scripts/release/v2-upgrade-smoke.mjs --verify $v2Home
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Stop-Fuyu $v2Run
  } finally {
    if ($hadHome) { $env:FUYU_HOME = $prevHome } else { Remove-Item Env:FUYU_HOME -ErrorAction SilentlyContinue }
  }

  $runtime = Join-Path $data "runtime"
  if (Test-Path $runtime) { Fail "$runtime exists before the run without Node; the first run should not have downloaded one" }
  $savedPath = $env:PATH
  $moved = Hide-Node
  try {
    $second = Start-Fuyu "without-node"
    $windows = Wait-Window $second
    Write-Host "fuyu.exe is up again with $windows visible window(s) and no Node on this computer"
    $downloaded = Wait-PluginHost $second "downloaded by Fuyu" $DownloadSeconds
    $fullRuntime = (Resolve-Path $runtime).Path
    $downloaded = $downloaded -replace '^\\\\\?\\', ''
    if (-not ([IO.Path]::GetFullPath($downloaded)).StartsWith($fullRuntime, [StringComparison]::OrdinalIgnoreCase)) { Fail "The downloaded Node at $downloaded is not under $runtime" }
    Write-Host "The plugin host is ready with the Node Fuyu downloaded to $downloaded"
    Stop-Fuyu $second
  } finally {
    $env:PATH = $savedPath
    foreach ($move in $moved) { Rename-Item -LiteralPath $move.To -NewName (Split-Path $move.From -Leaf) -ErrorAction SilentlyContinue }
  }
} finally {
  [void][SmokeWindows]::SetErrorMode($prevErrorMode)
  if ($hadHome) { $env:FUYU_HOME = $prevHome } else { Remove-Item Env:FUYU_HOME -ErrorAction SilentlyContinue }
  Remove-Item -LiteralPath $v2Home -Recurse -Force -ErrorAction SilentlyContinue
}

$uninstaller = Join-Path $dir "uninstall.exe"
if (Test-Path $uninstaller) {
  $remove = Start-Process -FilePath $uninstaller -ArgumentList "/S" -Wait -PassThru
  if ($remove.ExitCode -ne 0) { Fail "The uninstaller exited with $($remove.ExitCode)" }
}
Write-Host "Smoke test passed."
