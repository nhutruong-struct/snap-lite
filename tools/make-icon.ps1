# Draws the SnapLite icon (a viewfinder) and writes it to app.ico in several sizes.
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\rust\crates\snaplite\assets\app.ico'
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$pngs = foreach ($s in $sizes) {
    $bmp = [Drawing.Bitmap]::new($s, $s, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp); $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'Half'
    $u = $s / 32.0
    $r = 7 * $u; $path = [Drawing.Drawing2D.GraphicsPath]::new()
    $path.AddArc(0, 0, 2*$r, 2*$r, 180, 90); $path.AddArc($s-2*$r, 0, 2*$r, 2*$r, 270, 90)
    $path.AddArc($s-2*$r, $s-2*$r, 2*$r, 2*$r, 0, 90); $path.AddArc(0, $s-2*$r, 2*$r, 2*$r, 90, 90); $path.CloseFigure()
    $bg = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.PointF]::new(0,0), [Drawing.PointF]::new($s,$s), [Drawing.Color]::FromArgb(255,20,184,166), [Drawing.Color]::FromArgb(255,15,98,168))
    $g.FillPath($bg, $path)
    $pen = [Drawing.Pen]::new([Drawing.Color]::White, [Math]::Max(1.6, 2.8*$u)); $pen.StartCap='Round'; $pen.EndCap='Round'; $pen.LineJoin='Round'
    $a = 7*$u; $b = 25*$u; $k = 5.5*$u
    foreach ($c in @(@($a,$a,1,1), @($b,$a,-1,1), @($b,$b,-1,-1), @($a,$b,1,-1))) {
        $pts = [Drawing.PointF[]]@([Drawing.PointF]::new($c[0]+$c[2]*$k,$c[1]), [Drawing.PointF]::new($c[0],$c[1]), [Drawing.PointF]::new($c[0],$c[1]+$c[3]*$k))
        $g.DrawLines($pen, $pts)
    }
    $dot = 3.6*$u; $g.FillEllipse([Drawing.Brushes]::White, $s/2-$dot, $s/2-$dot, 2*$dot, 2*$dot)
    $g.Dispose(); $ms = [IO.MemoryStream]::new(); $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    , $ms.ToArray()
}
$fs = [IO.File]::Create($out); $w = [IO.BinaryWriter]::new($fs)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $off = 6 + 16*$sizes.Count
for ($i=0; $i -lt $sizes.Count; $i++) {
    $d = [byte]($sizes[$i] % 256); $w.Write($d); $w.Write($d); $w.Write([byte]0); $w.Write([byte]0); $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$pngs[$i].Length); $w.Write([uint32]$off); $off += $pngs[$i].Length
}
foreach ($p in $pngs) { $w.Write([byte[]]$p) }
$w.Dispose()
