Add-Type -AssemblyName System.Drawing

$ErrorActionPreference = 'Stop'
$dir = 'D:\smart-typer\smart-typer\src-tauri\installer'
$iconPath = 'D:\smart-typer\smart-typer\src-tauri\icons\icon.png'

# Кириллица кодами (не зависит от кодировки файла скрипта)
$title = -join [char[]]@(0x0428,0x0443,0x0441,0x0442,0x0440,0x043E,0x043F,0x0438,0x0441,0x044C)
$subtitle = -join [char[]]@(0x0411,0x044B,0x0441,0x0442,0x0440,0x0430,0x044F,0x0020,0x0432,0x0441,0x0442,0x0430,0x0432,0x043A,0x0430,0x0020,0x0442,0x0435,0x043A,0x0441,0x0442,0x0430)

$icon = New-Object System.Drawing.Bitmap($iconPath)

# ---- Палитра (dark-тема приложения) ----
$accent      = [System.Drawing.Color]::FromArgb(255, 37, 141, 252)  # #258DFC
$textMain    = [System.Drawing.Color]::FromArgb(255, 236, 240, 245)
$textMuted   = [System.Drawing.Color]::FromArgb(255, 150, 160, 175)
$bgTop       = [System.Drawing.Color]::FromArgb(255, 26, 29, 38)
$bgBottom    = [System.Drawing.Color]::FromArgb(255, 15, 17, 22)

$fmtCenter = New-Object System.Drawing.StringFormat
$fmtCenter.Alignment = [System.Drawing.StringAlignment]::Center
$fmtCenter.LineAlignment = [System.Drawing.StringAlignment]::Center
$fmtCenter.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap

function New-Flat([int]$w, [int]$h) {
    $bmp = New-Object System.Drawing.Bitmap($w, $h, [System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    return $bmp
}

function Fill-VGradient($g, $rect, $cTop, $cBottom) {
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, $cTop, $cBottom, 90.0)
    $g.FillRectangle($brush, $rect)
    $brush.Dispose()
}

# ============================================================
# SIDEBAR  (welcome / finish page) - 328x628 (2x от 164x314)
# ============================================================
$sw = 328; $sh = 628
$side = New-Flat $sw $sh
$g = [System.Drawing.Graphics]::FromImage($side)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

Fill-VGradient $g (New-Object System.Drawing.Rectangle(0,0,$sw,$sh)) $bgTop $bgBottom

# Мягкое синее свечение за иконкой
$glowRect = New-Object System.Drawing.Rectangle(64, 114, 200, 200)
$glow = New-Object System.Drawing.Drawing2D.GraphicsPath
$glow.AddEllipse($glowRect)
$pathBrush = New-Object System.Drawing.Drawing2D.PathGradientBrush($glow)
$pathBrush.CenterColor = [System.Drawing.Color]::FromArgb(120, 37, 141, 252)
$pathBrush.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 37, 141, 252))
$g.FillPath($pathBrush, $glow)
$pathBrush.Dispose(); $glow.Dispose()

# Иконка по центру в верхней части
$iconSize = 176
$iconX = [int](($sw - $iconSize) / 2)
$iconY = 142
$iconRect = New-Object System.Drawing.Rectangle($iconX, $iconY, $iconSize, $iconSize)
$g.DrawImage($icon, $iconRect)

# Акцентная черта под иконкой
$lineW = 90; $lineH = 5
$lineX = [int](($sw - $lineW) / 2); $lineY = 374
$accBrush = New-Object System.Drawing.SolidBrush($accent)
$roundRect = New-Object System.Drawing.Rectangle($lineX, $lineY, $lineW, $lineH)
$g.FillRectangle($accBrush, $roundRect)
$accBrush.Dispose()

# Заголовок
$titleFont = New-Object System.Drawing.Font('Segoe UI', 34, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$titleBrush = New-Object System.Drawing.SolidBrush($textMain)
$titleRect = New-Object System.Drawing.RectangleF(0, 404, $sw, 52)
$g.DrawString($title, $titleFont, $titleBrush, $titleRect, $fmtCenter)

# Подзаголовок: крупнее и светлее — при масштабе 50% (164x314 в установщике)
# остаётся читаемым (cap-height ~7px, цвет #C9D4E2)
$subFont = New-Object System.Drawing.Font('Segoe UI', 22, [System.Drawing.FontStyle]::Regular, [System.Drawing.GraphicsUnit]::Pixel)
$subColor = [System.Drawing.Color]::FromArgb(255, 201, 212, 226)
$subBrush = New-Object System.Drawing.SolidBrush($subColor)
$subRect = New-Object System.Drawing.RectangleF(0, 456, $sw, 44)
$g.DrawString($subtitle, $subFont, $subBrush, $subRect, $fmtCenter)

$side.Save((Join-Path $dir 'sidebar.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$g.Dispose(); $side.Dispose()
$titleFont.Dispose(); $titleBrush.Dispose(); $subFont.Dispose(); $subBrush.Dispose()

# ============================================================
# HEADER  (inner pages) - 300x114 (2x от 150x57)
# ============================================================
$hw = 300; $hh = 114
$head = New-Flat $hw $hh
$g2 = [System.Drawing.Graphics]::FromImage($head)
$g2.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g2.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
$g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality

Fill-VGradient $g2 (New-Object System.Drawing.Rectangle(0,0,$hw,$hh)) $bgTop $bgBottom

# Тонкая акцентная полоса снизу
$accBrush2 = New-Object System.Drawing.SolidBrush($accent)
$bandY = $hh - 4
$bandRect = New-Object System.Drawing.Rectangle(0, $bandY, $hw, 4)
$g2.FillRectangle($accBrush2, $bandRect)
$accBrush2.Dispose()

# Иконка слева
$hIcon = 64
$hIconY = [int](($hh - $hIcon) / 2) - 2
$hIconRect = New-Object System.Drawing.Rectangle(22, $hIconY, $hIcon, $hIcon)
$g2.DrawImage($icon, $hIconRect)

# Текст справа от иконки.
# Автоподбор размера шрифта по измеренной ширине: с NoWrap текст не
# переносится, а обрезается — фиксированный размер однажды уже потерял
# последний символ («Ь» в «Шустропись»). MeasureString даёт точную ширину.
$hTextX = 98
$hTextMax = $hw - $hTextX - 14          # отступ от правого края
$hTitleBrush = New-Object System.Drawing.SolidBrush($textMain)
$fmtLeft = New-Object System.Drawing.StringFormat
$fmtLeft.Alignment = [System.Drawing.StringAlignment]::Near
$fmtLeft.LineAlignment = [System.Drawing.StringAlignment]::Center
$fmtLeft.FormatFlags = [System.Drawing.StringFormatFlags]::NoWrap
$hTitleFont = $null
for ($fs = 32; $fs -ge 14; $fs--) {
    $candidate = New-Object System.Drawing.Font('Segoe UI', $fs, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $size = $g2.MeasureString($title, $candidate)
    if ($size.Width -le $hTextMax) { $hTitleFont = $candidate; break }
    $candidate.Dispose()
}
if (-not $hTitleFont) {
    $hTitleFont = New-Object System.Drawing.Font('Segoe UI', 14, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
}
$textRect = New-Object System.Drawing.RectangleF($hTextX, 0, $hTextMax, $hh)
$g2.DrawString($title, $hTitleFont, $hTitleBrush, $textRect, $fmtLeft)

$head.Save((Join-Path $dir 'header.bmp'), [System.Drawing.Imaging.ImageFormat]::Bmp)
$g2.Dispose(); $head.Dispose()
$hTitleFont.Dispose(); $hTitleBrush.Dispose()

$icon.Dispose()
Write-Output 'DONE'
