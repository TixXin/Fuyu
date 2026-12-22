function Open-CheckoutLock([string]$locks, [int]$n, [string]$prefix = "wt") {
  $held = $null
  try {
    $held = [IO.File]::Open((Join-Path $locks "$prefix-$n.lock"), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  } catch [IO.DirectoryNotFoundException] {
    throw
  } catch [IO.IOException] {
    return $null
  }
  $marker = Join-Path $locks "$prefix-$n"
  try {
    if (Test-Path $marker) {
      if (-not (Test-Path (Join-Path $marker "held"))) {
        $owner = Get-Content -Path (Join-Path $marker "pid") -ErrorAction SilentlyContinue
        $busy = if ($owner) { [bool](Get-Process -Id $owner -ErrorAction SilentlyContinue) } else { ((Get-Date) - (Get-Item $marker).CreationTime).TotalSeconds -lt 30 }
        if ($busy) {
          $held.Dispose()
          return $null
        }
      }
      Remove-Item -Recurse -Force -Path $marker
    }
    New-Item -ItemType Directory -Path $marker | Out-Null
    Set-Content -Path (Join-Path $marker "pid") -Value $PID
    Set-Content -Path (Join-Path $marker "held") -Value ""
    return $held
  } catch {
    $held.Dispose()
    Write-Host "[heavy:remote] checkout $prefix-$n lock: $($_.Exception.Message)"
    return $null
  }
}

function Test-FirstInLine([string]$line, [string]$ticket) {
  Set-Content -Path (Join-Path $line $ticket) -Value $PID
  $waiting = Get-ChildItem -Path $line -File -ErrorAction SilentlyContinue | Sort-Object Name
  foreach ($file in $waiting) {
    if ($file.Name -eq $ticket) { return $true }
    if ($file.Name -notmatch "^[0-9]+-([0-9]{1,9})$") { continue }
    $owner = [int]$Matches[1]
    if ((Get-Process -Id $owner -ErrorAction SilentlyContinue) -and ((Get-Date) - $file.LastWriteTime).TotalSeconds -lt 60) { return $false }
    Remove-Item -Force -Path $file.FullName -ErrorAction SilentlyContinue
  }
  return $true
}

function Open-ReleasePass([string]$locks, [string]$kind) {
  try {
    return [IO.File]::Open((Join-Path $locks "release-$kind.lock"), [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  } catch [IO.DirectoryNotFoundException] {
    throw
  } catch [IO.IOException] {
    return $null
  }
}

function Enter-Checkout([string]$locks, [int]$count, [string]$prefix = "wt", [bool]$release = $false) {
  $line = Join-Path $locks "$prefix-line"
  New-Item -ItemType Directory -Force -Path $line | Out-Null
  $order = "{0:D20}" -f [DateTime]::UtcNow.Ticks
  if ($release) { $order = "000" + $order.Substring(3) }
  $ticket = "$order-$PID"
  $since = Get-Date
  $noted = $null
  $pause = 100
  try {
    while ($true) {
      if (Test-FirstInLine $line $ticket) {
        foreach ($n in 1..$count) {
          $held = Open-CheckoutLock $locks $n $prefix
          if ($held) { return [pscustomobject]@{ n = $n; prefix = $prefix; held = $held } }
        }
      }
      if (-not $noted -or ((Get-Date) - $noted).TotalSeconds -ge 60) {
        $ahead = @(Get-ChildItem -Path $line -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -lt $ticket }).Count
        Write-Host "[heavy:remote] all $count remote checkouts ($prefix) are busy; $ahead ahead, waited $([int]((Get-Date) - $since).TotalMinutes) min"
        $noted = Get-Date
      }
      Start-Sleep -Milliseconds $pause
      $pause = [Math]::Min(3000, $pause * 2)
    }
  } finally {
    Remove-Item -Force -Path (Join-Path $line $ticket) -ErrorAction SilentlyContinue
  }
}

function Exit-Checkout([string]$locks, $taken, [string]$prefix = "wt") {
  $p = if ($taken.prefix) { $taken.prefix } else { $prefix }
  $marker = Join-Path $locks "$p-$($taken.n)"
  try {
    if ((Get-Content -Path (Join-Path $marker "pid") -ErrorAction SilentlyContinue) -eq "$PID") { Remove-Item -Recurse -Force -Path $marker }
  } catch {
    Write-Host "[heavy:remote] checkout $p-$($taken.n) lock: $($_.Exception.Message)"
  }
  $taken.held.Dispose()
}
