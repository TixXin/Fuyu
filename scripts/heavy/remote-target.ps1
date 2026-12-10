function Initialize-CheckoutTarget([string]$wt) {
  $target = Join-Path $wt "src\desktop\tauri\target"
  $existing = Get-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue
  if ($existing) {
    if ($existing.Attributes -band [IO.FileAttributes]::ReparsePoint) {
      if ($existing.PSIsContainer) { [IO.Directory]::Delete($target) } else { [IO.File]::Delete($target) }
    } elseif (-not $existing.PSIsContainer) {
      Remove-Item -LiteralPath $target -Force
    }
  }
  New-Item -ItemType Directory -Force -Path $target | Out-Null
  return $target
}
