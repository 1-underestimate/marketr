param(
    [Parameter(Mandatory = $true)][string[]]$Files,
    [Parameter(Mandatory = $true)][string]$Out,
    # The part of each picture to keep: x, y, width, height.
    [Parameter(Mandatory = $true)][int[]]$Crop,
    [int]$Scale = 2
)
# Stacks the same part of several captures into one picture, top to bottom,
# to compare frames of an animation.
Add-Type -AssemblyName System.Drawing
$x, $y, $w, $h = $Crop
$sheet = New-Object System.Drawing.Bitmap ($w * $Scale), (($h * $Scale + 4) * $Files.Count)
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$g.Clear([System.Drawing.Color]::Magenta)
$row = 0
foreach ($file in $Files) {
    $img = [System.Drawing.Image]::FromFile($file)
    $src = New-Object System.Drawing.Rectangle $x, $y, $w, $h
    $dst = New-Object System.Drawing.Rectangle 0, ($row * ($h * $Scale + 4)), ($w * $Scale), ($h * $Scale)
    $g.DrawImage($img, $dst, $src, [System.Drawing.GraphicsUnit]::Pixel)
    $img.Dispose()
    $row++
}
$g.Dispose()
$sheet.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()
"sheet $Out"
