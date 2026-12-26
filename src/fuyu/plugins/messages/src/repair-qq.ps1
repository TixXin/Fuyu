$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.UI.Notifications.ToastNotification, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$manager = [Windows.UI.Notifications.ToastNotificationManager]
function Get-State {
    try {
        $state = $manager::CreateToastNotifier('QQ').Setting
        if ($null -ne $state) { return $state.ToString() }
    } catch { }
    return 'Unavailable'
}
$before = Get-State
if ($before -eq 'Enabled') { 'fine'; exit }
if ($before -ne 'Unavailable') { 'off'; exit }
$shell = New-Object -ComObject Shell.Application
$found = $false
foreach ($root in @([Environment]::GetFolderPath('StartMenu'), [Environment]::GetFolderPath('CommonStartMenu'))) {
    foreach ($file in @(Get-ChildItem -LiteralPath $root -Filter 'QQ.lnk' -Recurse -ErrorAction SilentlyContinue)) {
        $item = $shell.NameSpace($file.DirectoryName).ParseName($file.Name)
        $target = $item.ExtendedProperty('System.Link.TargetParsingPath')
        if ($item.ExtendedProperty('System.AppUserModel.ID') -ne 'QQ' -or [IO.Path]::GetFileName($target) -ine 'QQ.exe') { continue }
        if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { continue }
        $signature = Get-AuthenticodeSignature -LiteralPath $target
        if ($signature.Status -eq 'Valid' -and $signature.SignerCertificate.Subject -match 'Tencent') { $found = $true }
    }
}
if (-not $found) { 'missing'; exit }
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml('<toast><visual><binding template="ToastGeneric"><text>Fuyu QQ notification diagnostic</text><text>Local channel test; this is not a chat message.</text></binding></visual><audio silent="true" /></toast>')
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
$toast.Tag = 'FuyuDiag'
$toast.Group = 'FuyuDiag'
$toast.SuppressPopup = $true
$toast.ExpirationTime = [DateTimeOffset]::Now.AddMinutes(1)
try {
    $manager::CreateToastNotifier('QQ').Show($toast)
    $after = Get-State
} finally {
    $manager::History.Remove('FuyuDiag', 'FuyuDiag', 'QQ')
}
if ($after -eq 'Enabled') { 'repaired' } else { 'failed' }
