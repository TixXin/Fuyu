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

function Enter-Checkout([string]$locks, [int]$count, [string]$prefix = "wt") {
  $noted = $false
  while ($true) {
    foreach ($n in 1..$count) {
      $held = Open-CheckoutLock $locks $n $prefix
      if ($held) { return [pscustomobject]@{ n = $n; prefix = $prefix; held = $held } }
    }
    if (-not $noted) {
      Write-Host "[heavy:remote] all $count remote checkouts ($prefix) are busy; waiting"
      $noted = $true
    }
    Start-Sleep -Seconds 3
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
