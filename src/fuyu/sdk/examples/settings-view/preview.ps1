using namespace System.Drawing
using namespace System.Drawing.Drawing2D

$ErrorActionPreference = 'Stop'
if ($args.Count -ne 2 -or $args[0] -ne '--shoot') { throw 'preview.ps1 --shoot _shots' }
$folder = New-Item -ItemType Directory -Force -Path $args[1]
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$views = & node (Join-Path $PSScriptRoot 'preview.mjs') | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw '无法读取示例 / Could not render example' }

function Paint-LabelBox($graphics, $brush, $x, $y, $width, $height) {
    $path = [GraphicsPath]::new()
    $path.AddArc($x, $y, 14, 14, 180, 90)
    $path.AddArc(($x + $width - 14), $y, 14, 14, 270, 90)
    $path.AddArc(($x + $width - 14), ($y + $height - 14), 14, 14, 0, 90)
    $path.AddArc($x, ($y + $height - 14), 14, 14, 90, 90)
    $path.CloseFigure()
    $graphics.FillPath($brush, $path)
    $path.Dispose()
}

$normal = [Font]::new('Microsoft YaHei UI', 14, [FontStyle]::Regular, [GraphicsUnit]::Pixel)
$heading = [Font]::new('Microsoft YaHei UI', 16, [FontStyle]::Bold, [GraphicsUnit]::Pixel)
$ink = [SolidBrush]::new([Color]::FromArgb(32, 40, 49))
$muted = [SolidBrush]::new([Color]::FromArgb(85, 98, 113))
$accent = [SolidBrush]::new([Color]::FromArgb(0, 98, 185))
$fill = [SolidBrush]::new([Color]::FromArgb(232, 238, 243))
$center = [StringFormat]::new()
$center.Alignment = $center.LineAlignment = [StringAlignment]::Center
foreach ($view in $views) {
    $steps = if ($view.locale -eq 'zh') { '打开', '点击后', '关页再打开' } else { 'Open', 'After click', 'Reopen' }
    $wide = $view.width + 40
    $tall = $view.height + 158
    $image = [Bitmap]::new([int](3 * $wide * 2), [int]($tall * 2))
    $g = [Graphics]::FromImage($image)
    $g.ScaleTransform(2, 2)
    $g.SmoothingMode = [SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [Text.TextRenderingHint]::ClearTypeGridFit
    $g.Clear([Color]::FromArgb(248, 250, 252))
    $index = 0
    foreach ($panel in $view.panels) {
        $x = $index * $wide + 20
        $g.DrawString($steps[$index], $normal, $muted, $x, 14)
        Paint-LabelBox $g ([Brushes]::White) ($x - 6) 45 ($view.width + 12) ($tall - 60)
        $g.DrawString($view.group, $heading, $ink, ($x + 10), 60)
        $g.DrawString($view.field, $normal, $ink, ($x + 10), 103)
        Paint-LabelBox $g $fill ($x + 128) 95 182 35
        $g.DrawString($view.caption, $normal, $ink, ($x + 140), 103)
        $g.DrawString($view.title, $heading, $ink, ($x + 10), 151)
        $g.DrawString($panel.name, $normal, $muted, ($x + 10), 193)
        $paint = if ($panel.tone -eq 'accent') { $accent } else { $ink }
        $g.DrawString($panel.text, $normal, $paint, ($x + 140), 193)
        $length = [Math]::Ceiling($g.MeasureString($panel.button, $normal).Width) + 28
        Paint-LabelBox $g $fill ($x + 10) 231 $length 35
        $g.DrawString($panel.button, $normal, $ink, [RectangleF]::new(($x + 10), 231, $length, 35), $center)
        $index++
    }
    $image.Save((Join-Path $folder.FullName ("settings-view-" + $view.locale + '.png')), [Imaging.ImageFormat]::Png)
    $g.Dispose()
    $image.Dispose()
}
foreach ($resource in @($normal, $heading, $center, $fill, $ink, $muted, $accent)) { $resource.Dispose() }
