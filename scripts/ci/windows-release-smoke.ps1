param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$WaitSeconds = 5,
  [switch]$ManifestOnly,
  [string]$Lane = ""
)
$ErrorActionPreference = "Stop"

function Fail([string]$Message) {
  Write-Host "::error::$Message"
  exit 1
}

if (-not (Test-Path -LiteralPath $Exe)) {
  Fail "Executable not found: $Exe"
}
$exePath = (Resolve-Path -LiteralPath $Exe).Path
$exeLeaf = Split-Path -Leaf $exePath

if (-not ([System.Management.Automation.PSTypeName]"WinReleaseSmoke").Type) {
  Add-Type @"
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public sealed class ManifestEntry {
  public string Id;
  public string Xml;
}

public static class WinReleaseSmoke {
  const uint LOAD_LIBRARY_AS_DATAFILE = 0x00000002;
  const uint LOAD_LIBRARY_AS_IMAGE_RESOURCE = 0x00000020;
  const int ERROR_RESOURCE_TYPE_NOT_FOUND = 1813;
  const uint WM_CLOSE = 0x0010;

  delegate bool EnumResNameProc(IntPtr hModule, IntPtr lpszType, IntPtr lpszName, IntPtr lParam);
  delegate bool EnumWinProc(IntPtr hWnd, IntPtr lParam);

  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern IntPtr LoadLibraryExW(string lpLibFileName, IntPtr hFile, uint dwFlags);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern bool FreeLibrary(IntPtr hModule);

  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern bool EnumResourceNamesW(IntPtr hModule, IntPtr lpszType, EnumResNameProc lpEnumFunc, IntPtr lParam);

  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern IntPtr FindResourceW(IntPtr hModule, IntPtr lpName, IntPtr lpType);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern IntPtr LoadResource(IntPtr hModule, IntPtr hResInfo);

  [DllImport("kernel32.dll")]
  static extern IntPtr LockResource(IntPtr hResData);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern uint SizeofResource(IntPtr hModule, IntPtr hResInfo);

  [DllImport("kernel32.dll")]
  public static extern uint SetErrorMode(uint uMode);

  [DllImport("user32.dll")]
  static extern bool EnumWindows(EnumWinProc lpEnumFunc, IntPtr lParam);

  [DllImport("user32.dll")]
  static extern bool EnumChildWindows(IntPtr hWndParent, EnumWinProc lpEnumFunc, IntPtr lParam);

  [DllImport("user32.dll")]
  static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

  [DllImport("user32.dll")]
  static extern bool IsWindowVisible(IntPtr hWnd);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  static extern int GetClassNameW(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

  static bool IsIntResource(IntPtr ptr) {
    return ((ulong)ptr.ToInt64() >> 16) == 0;
  }

  public static ManifestEntry[] ReadManifests(string path) {
    IntPtr module = LoadLibraryExW(path, IntPtr.Zero, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE);
    if (module == IntPtr.Zero) {
      throw new Win32Exception(Marshal.GetLastWin32Error(), "LoadLibraryExW failed");
    }
    try {
      var list = new List<ManifestEntry>();
      IntPtr rtManifest = (IntPtr)24;
      bool ok = EnumResourceNamesW(module, rtManifest, (hMod, type, name, lp) => {
        string id = IsIntResource(name) ? ("#" + name.ToInt64()) : (Marshal.PtrToStringUni(name) ?? "");
        IntPtr res = FindResourceW(hMod, name, type);
        if (res != IntPtr.Zero) {
          uint size = SizeofResource(hMod, res);
          IntPtr loaded = LoadResource(hMod, res);
          IntPtr locked = loaded != IntPtr.Zero ? LockResource(loaded) : IntPtr.Zero;
          if (locked != IntPtr.Zero && size > 0) {
            byte[] bytes = new byte[size];
            Marshal.Copy(locked, bytes, 0, (int)size);
            string text = Encoding.UTF8.GetString(bytes).TrimStart('\uFEFF');
            list.Add(new ManifestEntry { Id = id, Xml = text });
          }
        }
        return true;
      }, IntPtr.Zero);
      if (!ok) {
        int err = Marshal.GetLastWin32Error();
        if (err != ERROR_RESOURCE_TYPE_NOT_FOUND && list.Count == 0) {
          throw new Win32Exception(err, "EnumResourceNamesW failed");
        }
      }
      return list.ToArray();
    } finally {
      FreeLibrary(module);
    }
  }

  public static string[] FindErrorDialogs(string exeLeaf) {
    var dialogs = new List<string>();
    EnumWindows((hWnd, lp) => {
      if (!IsWindowVisible(hWnd)) return true;
      var cls = new StringBuilder(64);
      GetClassNameW(hWnd, cls, cls.Capacity);
      if (!string.Equals(cls.ToString(), "#32770", StringComparison.Ordinal)) return true;
      var titleBuf = new StringBuilder(512);
      GetWindowTextW(hWnd, titleBuf, titleBuf.Capacity);
      string title = titleBuf.ToString();
      if (title.IndexOf(exeLeaf, StringComparison.OrdinalIgnoreCase) < 0) return true;
      var parts = new List<string>();
      EnumChildWindows(hWnd, (child, clp) => {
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

  public static int RequestClose(uint pid) {
    int sent = 0;
    EnumWindows((hWnd, lp) => {
      uint owner;
      GetWindowThreadProcessId(hWnd, out owner);
      if (owner == pid) {
        PostMessageW(hWnd, WM_CLOSE, IntPtr.Zero, IntPtr.Zero);
        sent++;
      }
      return true;
    }, IntPtr.Zero);
    return sent;
  }
}
"@
}

function Format-ExitCode($Code) {
  if ($null -eq $Code) { return "unknown" }
  $unsigned = [BitConverter]::ToUInt32([BitConverter]::GetBytes([int]$Code), 0)
  return "0x$($unsigned.ToString('X8')) ($Code)"
}

function Show-Log([string]$Label, [string]$Path) {
  if (-not (Test-Path -LiteralPath $Path)) { return }
  $content = Get-Content -LiteralPath $Path -Raw -ErrorAction SilentlyContinue
  if ([string]::IsNullOrWhiteSpace($content)) { return }
  Write-Host "----- $Label -----"
  Write-Host $content.TrimEnd()
  Write-Host "-----"
}

$manifests = [WinReleaseSmoke]::ReadManifests($exePath)
if ($manifests.Count -eq 0) {
  Fail "No embedded RT_MANIFEST resource in $exePath"
}
if ($manifests.Count -ne 1) {
  $ids = ($manifests | ForEach-Object { $_.Id }) -join ", "
  Fail "Expected exactly 1 embedded RT_MANIFEST resource in $exePath, found $($manifests.Count): $ids"
}
if ($manifests[0].Id -ne "#1") {
  Fail "Expected RT_MANIFEST resource #1 in $exePath, found $($manifests[0].Id)"
}

try {
  [xml]$doc = $manifests[0].Xml
} catch {
  Fail "Embedded RT_MANIFEST in $exePath is not valid XML: $($_.Exception.Message)"
}

$identities = $doc.SelectNodes("//*[local-name()='dependentAssembly']/*[local-name()='assemblyIdentity']")
$cc6 = $null
foreach ($node in $identities) {
  $name = $node.GetAttribute("name")
  $version = $node.GetAttribute("version")
  $token = $node.GetAttribute("publicKeyToken")
  if ($name -eq "Microsoft.Windows.Common-Controls" -and $version -match '^6\.0(\.\d+){0,2}$' -and $token -eq "6595b64144ccf1df") {
    $cc6 = $node
    break
  }
}
if (-not $cc6) {
  Fail "Embedded RT_MANIFEST in $exePath does not declare Microsoft.Windows.Common-Controls 6.0 (publicKeyToken=6595b64144ccf1df)"
}
Write-Host "Manifest OK: $exePath ($($manifests[0].Id), Microsoft.Windows.Common-Controls $($cc6.GetAttribute('version')))"

if ($ManifestOnly) {
  exit 0
}

$sandbox = Join-Path ([IO.Path]::GetTempPath()) ("fuyu-ci-smoke-" + [Guid]::NewGuid().ToString("N"))
$tempHome = Join-Path $sandbox "home"
$stdoutLog = Join-Path $sandbox "stdout.log"
$stderrLog = Join-Path $sandbox "stderr.log"
New-Item -ItemType Directory -Force -Path $tempHome | Out-Null

$hadHome = Test-Path Env:FUYU_HOME
$prevHome = $env:FUYU_HOME
$hadLane = Test-Path Env:FUYU_DEV_LANE
$prevLane = $env:FUYU_DEV_LANE
$prevErrorMode = [WinReleaseSmoke]::SetErrorMode(0x0003)
$proc = $null

try {
  $env:FUYU_HOME = $tempHome
  if ($Lane) {
    $env:FUYU_DEV_LANE = $Lane
  }
  $proc = Start-Process -FilePath $exePath -WorkingDirectory (Split-Path -Parent $exePath) -PassThru -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog
  $null = $proc.Handle
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $WaitSeconds) {
    $proc.Refresh()
    if ($proc.HasExited) {
      $code = $proc.ExitCode
      $formatted = Format-ExitCode $code
      Show-Log "stdout" $stdoutLog
      Show-Log "stderr" $stderrLog
      if ($code -eq -1073741511) {
        Fail "$exeLeaf exited after $([Math]::Round($sw.Elapsed.TotalSeconds, 2))s with $formatted (STATUS_ENTRYPOINT_NOT_FOUND)"
      }
      Fail "$exeLeaf exited unexpectedly after $([Math]::Round($sw.Elapsed.TotalSeconds, 2))s with $formatted"
    }
    $dialogs = [WinReleaseSmoke]::FindErrorDialogs($exeLeaf)
    if ($dialogs.Count -gt 0) {
      try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
      Show-Log "stdout" $stdoutLog
      Show-Log "stderr" $stderrLog
      Fail "$exeLeaf triggered a Windows error dialog: $($dialogs -join '; ')"
    }
    Start-Sleep -Milliseconds 250
  }

  $closed = [WinReleaseSmoke]::RequestClose([uint32]$proc.Id)
  $graceful = $proc.WaitForExit(3000)
  if ($graceful) {
    if ($proc.ExitCode -ne 0) {
      Show-Log "stdout" $stdoutLog
      Show-Log "stderr" $stderrLog
      Fail "$exeLeaf exited with non-zero code after WM_CLOSE: $(Format-ExitCode $proc.ExitCode)"
    }
    Write-Host "Startup smoke OK: $exeLeaf stayed up ${WaitSeconds}s and exited gracefully after WM_CLOSE ($closed window(s))"
  } else {
    Stop-Process -Id $proc.Id -Force
    if (-not $proc.WaitForExit(5000)) {
      Fail "$exeLeaf (pid $($proc.Id)) did not exit after Stop-Process"
    }
    Write-Host "Startup smoke OK: $exeLeaf stayed up ${WaitSeconds}s with no loader error and terminated cleanly"
  }
} finally {
  [void][WinReleaseSmoke]::SetErrorMode($prevErrorMode)
  if ($hadHome) { $env:FUYU_HOME = $prevHome } else { Remove-Item Env:FUYU_HOME -ErrorAction SilentlyContinue }
  if ($hadLane) { $env:FUYU_DEV_LANE = $prevLane } else { Remove-Item Env:FUYU_DEV_LANE -ErrorAction SilentlyContinue }
  if ($proc -and -not $proc.HasExited) {
    try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
    try { [void]$proc.WaitForExit(3000) } catch {}
  }
  Start-Sleep -Milliseconds 200
  Remove-Item -LiteralPath $sandbox -Recurse -Force -ErrorAction SilentlyContinue
}
