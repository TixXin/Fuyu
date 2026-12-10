param([ValidateSet('status', 'headless', 'window', 'stop', 'spawn-window')][string]$Mode = 'status')
$root = "$env:LOCALAPPDATA\Android"
$sdk = "$root\Sdk"
$env:JAVA_HOME = "$root\jdk"
$env:ANDROID_HOME = $sdk
$adb = "$sdk\platform-tools\adb.exe"
$avd = 'medium_phone'
$task = 'FuyuAndroidEmulator'
$emulator = "$sdk\emulator\emulator.exe"

function Emulators { @(Get-Process | Where-Object { $_.ProcessName -match '^qemu-system' }) }
function Booted {
  if (-not ((& $adb devices) -match 'emulator-\d+\s+device')) { return $false }
  return "$(& $adb shell getprop sys.boot_completed 2>$null)".Trim() -eq '1'
}
function WaitBoot {
  for ($t = 0; $t -lt 240; $t += 5) { if (Booted) { "booted after ${t}s"; return }; Start-Sleep 5 }
  "not booted after 240s"
}
function RegisterWindowTask {
  $action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Mode spawn-window"
  $principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive
  $settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries
  Register-ScheduledTask -TaskName $task -Action $action -Principal $principal -Settings $settings -Force | Out-Null
}
function NoCrashPrompt {
  $key = 'HKCU:\Software\Android Open Source Project\Emulator\set'
  if (-not (Test-Path $key)) { New-Item -Path $key -Force | Out-Null }
  Set-ItemProperty -Path $key -Name crashReportPreference -Value 2
  Get-ChildItem "$env:TEMP\AndroidEmulator" -Filter 'emu-crash-*.db' -Directory -ErrorAction SilentlyContinue | ForEach-Object { Get-ChildItem "$($_.FullName)\reports" -File -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue }
}
function Status {
  $list = Emulators
  if ($list.Count -eq 0) { "emulator: not running" }
  foreach ($p in $list) { "emulator: pid $($p.Id) " + $(if ($p.SessionId -eq 0) { 'headless' } else { 'window' }) + " since $($p.StartTime)" }
  & $adb devices | Select-Object -Skip 1 | Where-Object { $_ }
}

switch ($Mode) {
  'status' { Status }
  'headless' {
    if ((Emulators).Count) { Status; "already running: stop it first if you need another mode"; break }
    NoCrashPrompt
    $cmd = "`"$emulator`" -avd $avd -no-window -no-audio -no-boot-anim -no-snapshot"
    $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd }
    "started pid $($r.ProcessId)"
    WaitBoot
  }
  'window' {
    if ((Emulators).Count) { Status; "already running: stop it first if you need another mode"; break }
    Stop-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
    NoCrashPrompt
    RegisterWindowTask
    Start-ScheduledTask -TaskName $task
    WaitBoot
  }
  'stop' {
    Stop-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
    if ((& $adb devices) -match 'emulator-\d+\s+device') { & $adb emu kill 2>&1 | Out-Null }
    for ($t = 0; $t -lt 60 -and (Emulators).Count; $t += 3) { Start-Sleep 3 }
    $left = Emulators
    foreach ($p in $left) { Stop-Process -Id $p.Id -Force; "killed stuck $($p.ProcessName) $($p.Id)" }
    Get-Process netsimd, emulator -ErrorAction SilentlyContinue | ForEach-Object { Stop-Process -Id $_.Id -Force }
    Get-ChildItem "$env:USERPROFILE\.android\avd\$avd.avd" -Filter *.lock -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    "stopped"
  }
  'spawn-window' {
    Start-Process -FilePath $emulator -ArgumentList '-avd', $avd, '-no-boot-anim', '-no-snapshot' -WorkingDirectory (Split-Path $emulator)
  }
}
