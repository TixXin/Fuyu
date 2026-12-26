$ErrorActionPreference = 'Stop'
if ($env:FUYU_AGENT_STATUS -eq 'off') { exit 0 }
$routes = @{
    codex = 'codex/permission-request'
    workbuddy = 'workbuddy/permission-request'
    qoder = 'qoder/permission-request'
    zcode = 'zcode/permission-request'
    codebuddy = 'codebuddy/permission-request'
    qwen = 'qwen/permission-request'
    copilot = 'copilot/permission-request'
    trae = 'trae/pre-tool-use'
    traeCn = 'traeCn/pre-tool-use'
    droid = 'droid/pre-tool-use'
    dsh = 'dsh/pre-tool-use'
    cursor = 'cursor/permission'
}
$agent = if ($args.Count -gt 0) { [string]$args[0] } else { 'codex' }
$route = $routes[$agent]
if ($agent -eq 'zcode' -and $args.Count -gt 1 -and [string]$args[1] -eq 'question') { $route = 'zcode/ask-user-question' }
if ($agent -eq 'claudeCode') {
    if ($env:CURSOR_VERSION) { exit 0 }
    $mode = if ($args.Count -gt 1) { [string]$args[1] } else { '' }
    $route = switch ($mode) { 'question' { 'claude/ask-user-question' } 'activity' { 'claude/activity' } default { 'claude/permission-request' } }
}
if (-not $route) { exit 0 }
function Write-CursorAsk {
  if ($agent -ne 'cursor') { return }
  $encoding = New-Object System.Text.UTF8Encoding($false)
  $output = [Console]::OpenStandardOutput()
  $payload = $encoding.GetBytes('{"permission":"ask"}')
  $output.Write($payload, 0, $payload.Length)
  $output.Flush()
}
function ConvertTo-Hex([byte[]]$bytes) {
    return -join ($bytes | ForEach-Object { $_.ToString('x2') })
}
function Get-Hash([byte[]]$bytes) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { return ConvertTo-Hex $sha.ComputeHash($bytes) } finally { $sha.Dispose() }
}
function Get-Signature([string]$token, [string]$text) {
    $hmac = New-Object System.Security.Cryptography.HMACSHA256 (,[System.Text.Encoding]::ASCII.GetBytes($token))
    try { return ConvertTo-Hex $hmac.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($text)) } finally { $hmac.Dispose() }
}
function Send-Approval($config, $body, $utf8) {
    $port = [int]$config.port
    $token = [string]$config.token
    if ($token -notmatch '^[0-9a-fA-F]{64}$') { return $null }
    $probe = New-Object System.Net.Sockets.TcpClient
    try {
        $connected = $probe.ConnectAsync('127.0.0.1', $port).Wait(300)
    } catch {
        $connected = $false
    }
    $probe.Close()
    if (-not $connected) { return $null }

    $nonceBytes = New-Object byte[] 16
    $random = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try { $random.GetBytes($nonceBytes) } finally { $random.Dispose() }
    $nonce = ConvertTo-Hex $nonceBytes
    $now = [string][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $bytes = $utf8.GetBytes($body)
    $bodyHash = Get-Hash $bytes

    [System.Net.ServicePointManager]::Expect100Continue = $false
    $request = [System.Net.HttpWebRequest]::Create("http://127.0.0.1:$port/$route")
    $request.Method = 'POST'
    $request.Proxy = $null
    $request.ContentType = 'application/json'
    $request.Headers.Add('X-Fuyu-Nonce', $nonce)
    $request.Headers.Add('X-Fuyu-Time', $now)
    $request.Headers.Add('X-Fuyu-Signature', (Get-Signature $token "fuyu-approval-request`n$nonce`n$now`n/$route`n$bodyHash"))
    $limit = if ($route -eq 'claude/activity') { 5000 } else { 140000 }
    $request.Timeout = $limit
    $request.ReadWriteTimeout = $limit
    $request.ContentLength = $bytes.Length
    $stream = $request.GetRequestStream()
    $stream.Write($bytes, 0, $bytes.Length)
    $stream.Close()

    try {
        $response = $request.GetResponse()
    } catch [System.Net.WebException] {
        return $null
    }
    $buffer = New-Object System.IO.MemoryStream
    $response.GetResponseStream().CopyTo($buffer)
    $sent = [string]$response.Headers['X-Fuyu-Signature']
    $response.Close()
    $raw = $buffer.ToArray()
    $wanted = Get-Signature $token "fuyu-approval-response`n$nonce`n$bodyHash`n$(Get-Hash $raw)"
    if (-not $sent -or $sent.Trim() -ne $wanted) { return $null }
    return [string]$utf8.GetString($raw).Trim()
}
try {
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    $body = (New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf8)).ReadToEnd()
    $files = @(Join-Path $PSScriptRoot 'agent-approval.json') + @(Get-ChildItem -LiteralPath $PSScriptRoot -Filter 'agent-approval.lane-*.json' -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
    foreach ($file in $files) {
        if (-not (Test-Path -LiteralPath $file)) { continue }
        try {
            $config = Get-Content -Raw -Encoding UTF8 -LiteralPath $file | ConvertFrom-Json
        } catch {
            continue
        }
        if (-not $config.port -or -not $config.token) { continue }
        try {
            $answer = Send-Approval $config $body $utf8
        } catch {
            continue
        }
        if ($null -eq $answer) { continue }
        if ($answer -and $answer -ne '{}') {
            $out = [Console]::OpenStandardOutput()
            $data = $utf8.GetBytes($answer)
            $out.Write($data, 0, $data.Length)
            $out.Flush()
            exit 0
        }
        break
    }
    Write-CursorAsk
} catch {
    Write-CursorAsk
}
exit 0
