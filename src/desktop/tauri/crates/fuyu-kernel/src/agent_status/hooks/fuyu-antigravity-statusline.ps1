$ErrorActionPreference = "SilentlyContinue"
$utf8 = New-Object System.Text.UTF8Encoding $false

$directory = $PSScriptRoot
$text = (New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf8)).ReadToEnd()

if ($text -match '"context_window"' -and $text -match '"context_window_size"') {
  $target = Join-Path $directory "antigravity-statusline.json"
  $temporary = Join-Path $directory ".antigravity-statusline-$PID"
  try {
    [System.IO.File]::WriteAllText($temporary, $text, $utf8)
    Move-Item -LiteralPath $temporary -Destination $target -Force
  } catch {
    Remove-Item -LiteralPath $temporary -Force
  }
}

$nextPath = Join-Path $directory "antigravity-statusline-next.txt"
if (-not (Test-Path -LiteralPath $nextPath)) { exit 0 }
$command = ([System.IO.File]::ReadAllText($nextPath, $utf8)).Trim()
if (-not $command -or $command -like "*fuyu-antigravity-statusline*") { exit 0 }

function Find-GitBash([string]$git) {
  $candidates = @($env:CLAUDE_CODE_GIT_BASH_PATH)
  if ($env:EXEPATH) { $candidates += @((Join-Path $env:EXEPATH "bin\bash.exe"), (Join-Path $env:EXEPATH "bash.exe")) }
  $directory = if ($git) { Split-Path $git } else { "" }
  for ($level = 0; $directory -and $level -lt 4; $level++) {
    $candidates += Join-Path $directory "bin\bash.exe"
    $directory = Split-Path $directory
  }
  foreach ($candidate in $candidates) {
    if ($candidate -match '^([A-Za-z]:[\\/]|[\\/]{2}[^\\/])' -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
  }
}

function Find-Git {
  foreach ($entry in "$env:PATH".Split(";")) {
    $folder = $entry.Trim(" `"")
    if ($folder -notmatch '^([A-Za-z]:[\\/]|[\\/]{2}[^\\/])') { continue }
    $git = $folder.TrimEnd("\/") + "\git.exe"
    if ([System.IO.File]::Exists($git)) { return $git }
  }
}

$bash = Find-GitBash (Find-Git)

$start = New-Object System.Diagnostics.ProcessStartInfo
$start.EnvironmentVariables["FUYU_STATUSLINE_NEXT"] = $command
if ($bash) {
  $start.FileName = $bash
  $start.Arguments = '-c "eval \"$FUYU_STATUSLINE_NEXT\""'
} else {
  $start.FileName = Join-Path ([Environment]::SystemDirectory) "cmd.exe"
  $start.Arguments = '/d /s /c "%FUYU_STATUSLINE_NEXT%"'
}
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.StandardOutputEncoding = $utf8
$start.CreateNoWindow = $true
$process = [System.Diagnostics.Process]::Start($start)
$writer = New-Object System.IO.StreamWriter($process.StandardInput.BaseStream, $utf8)
$writer.Write($text)
$writer.Close()
$output = $process.StandardOutput.ReadToEnd()
$process.WaitForExit()
$bytes = $utf8.GetBytes([string]$output)
$stdout = [Console]::OpenStandardOutput()
$stdout.Write($bytes, 0, $bytes.Length)
$stdout.Flush()
