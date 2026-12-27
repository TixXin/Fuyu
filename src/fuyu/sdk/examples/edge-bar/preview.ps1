using namespace System.Drawing
using namespace System.Drawing.Drawing2D

$ErrorActionPreference = 'Stop'
if ($args.Count -ne 2 -or $args[0] -ne '--shoot') { throw 'preview.ps1 --shoot _shots' }
$folder = New-Item -ItemType Directory -Force -Path $args[1]
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$views = & node --experimental-strip-types (Join-Path $PSScriptRoot 'preview.mjs') | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw '读取界面失败 / Could not read the view' }

function Paint-ButtonShape($graphics, $brush, $x, $y, $width) {
    $path = [GraphicsPath]::new()
    $path.AddArc($x, $y, 14, 14, 180, 90)
    $path.AddArc(($x + $width - 14), $y, 14, 14, 270, 90)
    $path.AddArc(($x + $width - 14), ($y + 14), 14, 14, 0, 90)
    $path.AddArc($x, ($y + 14), 14, 14, 90, 90)
    $path.CloseFigure()
    $graphics.FillPath($brush, $path)
    $path.Dispose()
}

$normal = [Font]::new('Microsoft YaHei UI', 13, [FontStyle]::Regular, [GraphicsUnit]::Pixel)
$bold = [Font]::new('Microsoft YaHei UI', 16, [FontStyle]::Bold, [GraphicsUnit]::Pixel)
$ink = [SolidBrush]::new([Color]::FromArgb(27, 40, 44))
$muted = [SolidBrush]::new([Color]::FromArgb(86, 101, 109))
$accent = [SolidBrush]::new([Color]::FromArgb(33, 100, 85))
$light = [SolidBrush]::new([Color]::FromArgb(232, 238, 239))
$center = [StringFormat]::new()
$center.Alignment = $center.LineAlignment = [StringAlignment]::Center

foreach ($view in $views) {
    $image = [Bitmap]::new([int]($view.width * 2), [int]($view.height * 2))
    $g = [Graphics]::FromImage($image)
    $g.ScaleTransform(2, 2)
    $g.SmoothingMode = [SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [Text.TextRenderingHint]::AntiAliasGridFit
    $g.Clear([Color]::FromArgb(249, 251, 252))
    $items = foreach ($node in $view.stack.children) {
        $button = $node.button
        $font = if ($button) { $normal } else { $bold }
        $label = if ($button) { $button.label } else { $node.text.spans[0].text }
        $width = [Math]::Ceiling($g.MeasureString($label, $font).Width)
        if ($button) { $width += 20 }
        [pscustomobject]@{ width = $width; font = $font; label = $label; button = $button }
    }
    $inset = if ($view.stack.padded) { 12 } else { 0 }
    $x = $y = $inset
    $gap = ($view.width - 2 * $inset - ($items | Measure-Object -Property width -Sum).Sum) / ($items.Count - 1)
    foreach ($item in $items) {
        if (!$view.stack.across) { $x = ($view.width - $item.width) / 2 }
        $color = $ink
        if ($item.button) {
            switch ($item.button.style) {
                'primary' { Paint-ButtonShape $g $accent $x $y $item.width; $color = [Brushes]::White }
                'ghost' { $color = $muted }
                default { Paint-ButtonShape $g $light $x $y $item.width }
            }
            if ($item.button.disabled) { $color = [Brushes]::DarkGray }
        }
        $bounds = [RectangleF]::new($x, $y, $item.width, 28)
        $g.DrawString($item.label, $item.font, $color, $bounds, $center)
        if ($view.stack.across) { $x += $item.width + $gap } else { $y += 36 }
    }
    $image.Save((Join-Path $folder.FullName ($view.name + '.png')), [Imaging.ImageFormat]::Png)
    $g.Dispose()
    $image.Dispose()
}
foreach ($resource in @($center, $normal, $bold, $ink, $muted, $light, $accent)) { $resource.Dispose() }
