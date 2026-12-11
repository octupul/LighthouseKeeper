$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path $PSScriptRoot -Parent
$destination = Join-Path $root 'assets\LighthouseKeeper.ico'
$sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
$images = @()

function Fill-Polygon($graphics, $brush, [float[]]$coordinates) {
    $points = for ($i = 0; $i -lt $coordinates.Length; $i += 2) {
        New-Object System.Drawing.PointF($coordinates[$i], $coordinates[$i + 1])
    }
    $graphics.FillPolygon($brush, [System.Drawing.PointF[]]$points)
}

$navy = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#102238'))
$white = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#F4F8FC'))
$mint = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#67E8D0'))
$teal = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#268D91'))
$gold = New-Object System.Drawing.SolidBrush([System.Drawing.ColorTranslator]::FromHtml('#FFD166'))
try {
    foreach ($size in $sizes) {
        $bitmap = New-Object System.Drawing.Bitmap($size, $size)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        $background = New-Object System.Drawing.Drawing2D.GraphicsPath
        $stream = New-Object System.IO.MemoryStream
        try {
            $graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
            $graphics.ScaleTransform(($size / 64.0), ($size / 64.0))
            $background.AddArc(0, 0, 24, 24, 180, 90)
            $background.AddArc(40, 0, 24, 24, 270, 90)
            $background.AddArc(40, 40, 24, 24, 0, 90)
            $background.AddArc(0, 40, 24, 24, 90, 90)
            $background.CloseFigure()
            $graphics.FillPath($navy, $background)
            Fill-Polygon $graphics $gold @(23, 23, 7, 17, 7, 32)
            Fill-Polygon $graphics $gold @(41, 23, 57, 17, 57, 32)
            Fill-Polygon $graphics $white @(24, 19, 32, 12, 40, 19)
            $graphics.FillRectangle($mint, 26, 22, 12, 9)
            Fill-Polygon $graphics $white @(26, 33, 38, 33, 42, 52, 22, 52)
            Fill-Polygon $graphics $teal @(25, 39, 39, 39, 40, 44, 24, 44)
            $graphics.FillRectangle($navy, 30, 46, 4, 6)
            $graphics.FillRectangle($white, 20, 53, 24, 4)
            # Use 32-bit DIB entries: Framework's native icon serializer reduces
            # the artwork to a 16-color palette, and large PNG entries render poorly.
            $imageWriter = New-Object System.IO.BinaryWriter($stream)
            $rectangle = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
            $pixels = $bitmap.LockBits($rectangle, [System.Drawing.Imaging.ImageLockMode]::ReadOnly,
                [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
            try {
                $imageWriter.Write([int]40)
                $imageWriter.Write([int]$size)
                $imageWriter.Write([int]($size * 2))
                $imageWriter.Write([uint16]1)
                $imageWriter.Write([uint16]32)
                for ($field = 0; $field -lt 6; $field++) { $imageWriter.Write([int]0) }
                $row = New-Object byte[] ($size * 4)
                $maskStride = [int]([Math]::Ceiling($size / 32.0) * 4)
                $mask = New-Object byte[] ($maskStride * $size)
                for ($y = $size - 1; $y -ge 0; $y--) {
                    [System.Runtime.InteropServices.Marshal]::Copy(
                        [IntPtr]::Add($pixels.Scan0, $y * $pixels.Stride), $row, 0, $row.Length)
                    $imageWriter.Write([byte[]]$row)
                    for ($x = 0; $x -lt $size; $x++) {
                        if ($row[$x * 4 + 3] -eq 0) {
                            $index = ($size - 1 - $y) * $maskStride + [int][Math]::Floor($x / 8.0)
                            $mask[$index] = $mask[$index] -bor (128 -shr ($x % 8))
                        }
                    }
                }
                $imageWriter.Write([byte[]]$mask)
                $imageWriter.Flush()
                $images += ,($stream.ToArray())
            }
            finally {
                $bitmap.UnlockBits($pixels)
                $imageWriter.Dispose()
            }
        }
        finally {
            $stream.Dispose()
            $background.Dispose()
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    }
}
finally {
    $navy.Dispose()
    $white.Dispose()
    $mint.Dispose()
    $teal.Dispose()
    $gold.Dispose()
}

$file = [System.IO.File]::Create($destination)
$writer = New-Object System.IO.BinaryWriter($file)
try {
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]$sizes.Length)
    $offset = 6 + 16 * $sizes.Length
    for ($i = 0; $i -lt $sizes.Length; $i++) {
        $dimension = $sizes[$i]
        if ($dimension -eq 256) { $dimension = 0 }
        $writer.Write([byte]$dimension)
        $writer.Write([byte]$dimension)
        $writer.Write([byte]0)
        $writer.Write([byte]0)
        $writer.Write([uint16]1)
        $writer.Write([uint16]32)
        $writer.Write([uint32]$images[$i].Length)
        $writer.Write([uint32]$offset)
        $offset += $images[$i].Length
    }
    foreach ($image in $images) { $writer.Write([byte[]]$image) }
}
finally { $writer.Dispose() }
Write-Output "Generated $destination"
