param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutPrefix,
    # Steps: "click:x,y", "rclick:x,y", "dblclick:x,y" (pixels in the captured
    # picture), "shot:name", "wait:ms".
    [Parameter(Mandatory = $true)][string[]]$Steps,
    [string[]]$AppArgs = @()
)
# Drives the app's own window with posted mouse messages. The real cursor and
# the keyboard focus are not touched.
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PM {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[PM]::SetProcessDPIAware() | Out-Null
if ($AppArgs.Count -gt 0) { $proc = Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru } else { $proc = Start-Process -FilePath $Exe -PassThru }
$deadline = (Get-Date).AddMilliseconds(20000)
while ((Get-Date) -lt $deadline) {
    $proc.Refresh()
    if ($proc.HasExited) { "exited early: $($proc.ExitCode)"; exit 1 }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 200
}
Start-Sleep -Milliseconds 3500
$h = $proc.MainWindowHandle
$r = New-Object PM+RECT
[PM]::GetWindowRect($h, [ref]$r) | Out-Null
$o = New-Object PM+POINT
[PM]::ClientToScreen($h, [ref]$o) | Out-Null
$dx = $o.X - $r.Left; $dy = $o.Y - $r.Top
"window $($r.Right - $r.Left)x$($r.Bottom - $r.Top), client offset $dx,$dy"

function LParam([int]$x, [int]$y) { [IntPtr]((($y - $dy) -shl 16) -bor (($x - $dx) -band 0xFFFF)) }
function Post([uint32]$msg, [int]$w, [int]$x, [int]$y) { [PM]::PostMessage($h, $msg, [IntPtr]$w, (LParam $x $y)) | Out-Null }

try {
    foreach ($step in $Steps) {
        $kind, $arg = $step -split ':', 2
        if ($proc.HasExited) { "app exited during steps"; break }
        switch ($kind) {
            'wait' { Start-Sleep -Milliseconds ([int]$arg) }
            'shot' {
                [PM]::GetWindowRect($h, [ref]$r) | Out-Null
                $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
                $bmp = New-Object System.Drawing.Bitmap $w, $hh
                $g = [System.Drawing.Graphics]::FromImage($bmp)
                $hdc = $g.GetHdc()
                [PM]::PrintWindow($h, $hdc, 2) | Out-Null
                $g.ReleaseHdc($hdc)
                $path = "$OutPrefix-$arg.png"
                $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
                $g.Dispose(); $bmp.Dispose()
                "shot $path"
            }
            'new' { Set-Content -Path $arg -Value 'made outside the app'; "new $arg" }
            'drag' {
                # Press at the first point, move to the second in steps, release.
                $x1, $y1, $x2, $y2 = ($arg -split ',') | ForEach-Object { [int]$_ }
                Post 0x0200 0 $x1 $y1
                Start-Sleep -Milliseconds 120
                Post 0x0201 1 $x1 $y1
                Start-Sleep -Milliseconds 120
                foreach ($i in 1..12) {
                    $x = [int]($x1 + ($x2 - $x1) * $i / 12)
                    $y = [int]($y1 + ($y2 - $y1) * $i / 12)
                    Post 0x0200 1 $x $y
                    Start-Sleep -Milliseconds 40
                }
                Start-Sleep -Milliseconds 200
                Post 0x0202 0 $x2 $y2
                Start-Sleep -Milliseconds 900
                "drag $arg"
            }
            'mem' {
                $web = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like "*$arg*" }
                $mb = [math]::Round((($web | Measure-Object WorkingSetSize -Sum).Sum) / 1MB)
                $proc.Refresh()
                "memory: app $([math]::Round($proc.WorkingSet64 / 1MB)) MB; web processes $(@($web).Count), $mb MB"
            }
            'type' {
                foreach ($c in $arg.ToCharArray()) { [PM]::PostMessage($h, 0x0102, [IntPtr][int]$c, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 40 }
                Start-Sleep -Milliseconds 400
                "type $arg"
            }
            'key' {
                $vk = [int]$arg
                [PM]::PostMessage($h, 0x0100, [IntPtr]$vk, [IntPtr]1) | Out-Null
                Start-Sleep -Milliseconds 50
                [PM]::PostMessage($h, 0x0101, [IntPtr]$vk, [IntPtr]0xC0000001) | Out-Null
                Start-Sleep -Milliseconds 700
                "key $vk"
            }
            default {
                $x, $y = $arg -split ','
                $x = [int]$x; $y = [int]$y
                Post 0x0200 0 $x $y   # WM_MOUSEMOVE
                Start-Sleep -Milliseconds 120
                if ($kind -eq 'rclick') {
                    Post 0x0204 2 $x $y; Start-Sleep -Milliseconds 60; Post 0x0205 0 $x $y
                } else {
                    Post 0x0201 1 $x $y; Start-Sleep -Milliseconds 60; Post 0x0202 0 $x $y
                    if ($kind -eq 'dblclick') {
                        Start-Sleep -Milliseconds 80
                        Post 0x0201 1 $x $y; Start-Sleep -Milliseconds 60; Post 0x0202 0 $x $y
                    }
                }
                # "fclick" returns at once, to capture what follows the click.
                if ($kind -ne 'fclick') { Start-Sleep -Milliseconds 900 }
                "$kind $x,$y"
            }
        }
    }
}
finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
