<#
.SYNOPSIS
Starts an app copy and drives its own window with posted messages: clicks, drags, wheel, typed text, screenshots. The real cursor and keyboard are never touched.

.DESCRIPTION
Steps (x,y are pixels in the captured picture):
  click:x,y  fclick:x,y (returns at once)  rclick:x,y  dblclick:x,y
  drag:x1,y1,x2,y2        left-button drag
  hold:x1,y1,x2,y2        left-button drag that stays pressed at the second point (to shoot
                          a drag in progress); end it with release:x,y
  mdrag:x1,y1,x2,y2       middle-button drag
  wheel:x,y,delta[,mod]   wheel message (delta 120 = one notch away from the user, -120 toward);
                          mod is ctrl, shift or ctrl+shift: set as flags in the message.
                          GPUI ignores those flags: it reads the real keyboard (GetKeyState),
                          so Ctrl + wheel and Shift + wheel cannot be posted.
  hwheel:x,y,delta        sideways wheel message (what Shift + wheel would give)
  type:text (any text, Japanese too: one WM_CHAR per UTF-16 unit; no IME)
  key:virtual-key  shot:name  wait:ms  new:path (writes a file)  mem:filter
  pclick:x,y  pmove:x,y  a click (or a move) inside a web page: posted to the deepest child
                          window of this app copy's own window at that point (the page's
                          window, which WebView2 parents under it), in its own coordinates
  steps:path              wait (up to ten minutes) for that file, then run the steps in it, one
                          per line: to decide the next steps after looking at a picture
App arguments with spaces are quoted. Without --folder in -AppArgs, the app gets
--folder <a new empty scratch folder> (a debug build without it opens the owner's
Dummy-project). -Temp gives the app copy TEMP and TMP of its own (its own throwaway
browser profile under --fresh), so two copies can show web pages at the same time.

Run it from a PowerShell 7 prompt (`& ./tools/ui-check/post.ps1 ...`): the @(...) lists do
not survive `pwsh -File`.

.EXAMPLE
./tools/ui-check/post.ps1 -Exe .lane/app.exe -OutPrefix .lane/shots/a -AppArgs @('--fresh','--section','2') -Steps @('wait:2000','click:30,250','shot:1')

.EXAMPLE
./tools/ui-check/post.ps1 -Exe .lane/app.exe -OutPrefix .lane/shots/b -Temp .lane/tmp -AppArgs @('--fresh','--folder','.lane/scratch/my board','--run','view.open.storyboard') -Steps @('wheel:600,400,-240','mdrag:600,400,500,300','shot:board')
#>
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutPrefix,
    # Steps: see the help above.
    [Parameter(Mandatory = $true)][string[]]$Steps,
    [string[]]$AppArgs = @(),
    # TEMP and TMP for the app copy.
    [string]$Temp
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
    // Unicode: typed text (WM_CHAR) reaches the app as it is, Japanese too.
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern IntPtr ChildWindowFromPointEx(IntPtr h, POINT p, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
}
'@
[PM]::SetProcessDPIAware() | Out-Null

# Quotes one argument the way Windows programs split their command line.
function Quote-Arg([string]$a) {
    if ($a -eq '') { return '""' }
    if ($a -notmatch '[\s"]') { return $a }
    $sb = [Text.StringBuilder]::new('"')
    $slashes = 0
    foreach ($c in $a.ToCharArray()) {
        if ($c -eq [char]92) { $slashes++; continue }
        if ($c -eq [char]34) { [void]$sb.Append([char]92, 2 * $slashes + 1); [void]$sb.Append([char]34); $slashes = 0; continue }
        if ($slashes -gt 0) { [void]$sb.Append([char]92, $slashes); $slashes = 0 }
        [void]$sb.Append($c)
    }
    [void]$sb.Append([char]92, 2 * $slashes)
    [void]$sb.Append('"')
    $sb.ToString()
}

$AppArgs = @($AppArgs)
if (-not ($AppArgs | Where-Object { $_ -eq '--folder' -or $_ -like '--folder=*' })) {
    $checkout = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $empty = if (Test-Path -LiteralPath (Join-Path $checkout '.lane')) { Join-Path $checkout ".lane\scratch\empty-$stamp" } else { Join-Path $checkout "target\ui-check\empty-$stamp" }
    New-Item -ItemType Directory -Force -Path $empty | Out-Null
    $AppArgs += @('--folder', $empty)
    "no --folder given: the app opens the empty folder $empty"
}
$start = @{ FilePath = $Exe; PassThru = $true }
if ($AppArgs.Count -gt 0) { $start.ArgumentList = (($AppArgs | ForEach-Object { Quote-Arg $_ }) -join ' ') }
if ($Temp) {
    $tempDir = [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Temp))
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
    $start.Environment = @{ TEMP = $tempDir; TMP = $tempDir }
    "TEMP and TMP: $tempDir"
}
$proc = Start-Process @start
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
# Wheel messages carry screen coordinates, not client ones.
function ScreenLParam([int]$x, [int]$y) {
    $wr = New-Object PM+RECT
    [PM]::GetWindowRect($h, [ref]$wr) | Out-Null
    $sx = $wr.Left + $x; $sy = $wr.Top + $y
    [IntPtr]([int64]((($sy -band 0xFFFF) -shl 16) -bor ($sx -band 0xFFFF)))
}
function Post-Wheel([uint32]$msg, [string]$arg) {
    $parts = $arg -split ','
    $x = [int]$parts[0]; $y = [int]$parts[1]; $delta = [int]$parts[2]
    $flags = 0
    if ($parts.Count -gt 3) {
        foreach ($m in ($parts[3] -split '\+')) {
            switch ($m.Trim()) { 'ctrl' { $flags = $flags -bor 0x0008 } 'shift' { $flags = $flags -bor 0x0004 } '' { } default { throw "unknown modifier '$m' (ctrl, shift)" } }
        }
    }
    Post 0x0200 0 $x $y   # WM_MOUSEMOVE first, so the window knows where the pointer is
    Start-Sleep -Milliseconds 120
    $w = [IntPtr]([int64]((($delta -band 0xFFFF) -shl 16) -bor $flags))
    [PM]::PostMessage($h, $msg, $w, (ScreenLParam $x $y)) | Out-Null
    Start-Sleep -Milliseconds 600
}

try {
    $queue = [System.Collections.Generic.List[string]]::new([string[]]$Steps)
    for ($i = 0; $i -lt $queue.Count; $i++) {
        $step = $queue[$i]
        $kind, $arg = $step -split ':', 2
        if ($kind -eq 'steps') {
            $deadline = (Get-Date).AddMinutes(10)
            while (-not (Test-Path -LiteralPath $arg) -and (Get-Date) -lt $deadline -and -not $proc.HasExited) { Start-Sleep -Milliseconds 500 }
            if (Test-Path -LiteralPath $arg) {
                $more = @(Get-Content -LiteralPath $arg | Where-Object { $_.Trim() })
                $queue.InsertRange($i + 1, [string[]]$more)
                "steps from $arg`: $($more -join ' ')"
            } else { "no steps came in $arg" }
            continue
        }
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
            { $_ -eq 'drag' -or $_ -eq 'mdrag' } {
                # Press at the first point, move to the second in steps, release.
                # drag: left button; mdrag: middle button.
                $x1, $y1, $x2, $y2 = ($arg -split ',') | ForEach-Object { [int]$_ }
                if ($kind -eq 'mdrag') { $down = 0x0207; $up = 0x0208; $held = 0x0010 } else { $down = 0x0201; $up = 0x0202; $held = 1 }
                Post 0x0200 0 $x1 $y1
                Start-Sleep -Milliseconds 120
                Post $down $held $x1 $y1
                Start-Sleep -Milliseconds 120
                # Not $i: that is the step loop's place in the queue.
                foreach ($k in 1..12) {
                    $x = [int]($x1 + ($x2 - $x1) * $k / 12)
                    $y = [int]($y1 + ($y2 - $y1) * $k / 12)
                    Post 0x0200 $held $x $y
                    Start-Sleep -Milliseconds 40
                }
                Start-Sleep -Milliseconds 200
                Post $up 0 $x2 $y2
                Start-Sleep -Milliseconds 900
                "$kind $arg"
            }
            'hold' {
                # As drag, without letting go: the drag is still on.
                $x1, $y1, $x2, $y2 = ($arg -split ',') | ForEach-Object { [int]$_ }
                Post 0x0200 0 $x1 $y1
                Start-Sleep -Milliseconds 120
                Post 0x0201 1 $x1 $y1
                Start-Sleep -Milliseconds 120
                foreach ($k in 1..12) {
                    Post 0x0200 1 ([int]($x1 + ($x2 - $x1) * $k / 12)) ([int]($y1 + ($y2 - $y1) * $k / 12))
                    Start-Sleep -Milliseconds 40
                }
                Start-Sleep -Milliseconds 600
                "hold $arg"
            }
            'release' {
                $x, $y = ($arg -split ',') | ForEach-Object { [int]$_ }
                Post 0x0200 1 $x $y
                Start-Sleep -Milliseconds 120
                Post 0x0202 0 $x $y
                Start-Sleep -Milliseconds 900
                "release $arg"
            }
            { $_ -eq 'pclick' -or $_ -eq 'pmove' } {
                # The deepest visible child window under the point, below this
                # copy's own window only.
                $x, $y = ($arg -split ',') | ForEach-Object { [int]$_ }
                [PM]::GetWindowRect($h, [ref]$r) | Out-Null
                $screen = New-Object PM+POINT
                $screen.X = $r.Left + $x; $screen.Y = $r.Top + $y
                $target = $h
                for ($depth = 0; $depth -lt 16; $depth++) {
                    $p = $screen
                    [PM]::ScreenToClient($target, [ref]$p) | Out-Null
                    $child = [PM]::ChildWindowFromPointEx($target, $p, 5)   # skip invisible and transparent
                    if ($child -eq [IntPtr]::Zero -or $child -eq $target) { break }
                    $target = $child
                }
                $p = $screen
                [PM]::ScreenToClient($target, [ref]$p) | Out-Null
                $lp = [IntPtr]((($p.Y -band 0xFFFF) -shl 16) -bor ($p.X -band 0xFFFF))
                $class = New-Object System.Text.StringBuilder 128
                [PM]::GetClassName($target, $class, 128) | Out-Null
                [PM]::PostMessage($target, 0x0200, [IntPtr]0, $lp) | Out-Null   # WM_MOUSEMOVE
                Start-Sleep -Milliseconds 150
                if ($kind -eq 'pclick') {
                    [PM]::PostMessage($target, 0x0201, [IntPtr]1, $lp) | Out-Null   # WM_LBUTTONDOWN
                    Start-Sleep -Milliseconds 60
                    [PM]::PostMessage($target, 0x0202, [IntPtr]0, $lp) | Out-Null   # WM_LBUTTONUP
                }
                Start-Sleep -Milliseconds 900
                "$kind $arg in $($class.ToString()) at $($p.X),$($p.Y)"
            }
            'wheel' { Post-Wheel 0x020A $arg; "wheel $arg" }    # WM_MOUSEWHEEL
            'hwheel' { Post-Wheel 0x020E $arg; "hwheel $arg" }  # WM_MOUSEHWHEEL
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
