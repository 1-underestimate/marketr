param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutPrefix,
    # Steps: "page:x,y" (click inside the web page, at x,y of the page),
    # "click:x,y" (click the app window, in picture pixels), "focus" (print
    # which window has the keyboard), "shot:name", "wait:ms".
    [Parameter(Mandatory = $true)][string[]]$Steps,
    [string[]]$AppArgs = @()
)
# Checks keyboard focus hand-off between a web page and the app, with posted
# messages only: the real cursor and the user's keyboard are not touched.
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class FW {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct GUITHREADINFO {
        public int cbSize; public int flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public RECT rcCaret;
    }
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc proc, IntPtr l);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint thread, ref GUITHREADINFO info);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    public static string ClassOf(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
    public static List<IntPtr> Children(IntPtr parent) {
        var list = new List<IntPtr>();
        EnumChildWindows(parent, (h, l) => { list.Add(h); return true; }, IntPtr.Zero);
        return list;
    }
}
'@
[FW]::SetProcessDPIAware() | Out-Null
$proc = Start-Process -FilePath $Exe -ArgumentList $AppArgs -PassThru
$deadline = (Get-Date).AddMilliseconds(20000)
while ((Get-Date) -lt $deadline) {
    $proc.Refresh()
    if ($proc.HasExited) { "exited early: $($proc.ExitCode)"; exit 1 }
    if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 200
}
Start-Sleep -Milliseconds 6000
$h = $proc.MainWindowHandle
$r = New-Object FW+RECT
[FW]::GetWindowRect($h, [ref]$r) | Out-Null
$o = New-Object FW+POINT
[FW]::ClientToScreen($h, [ref]$o) | Out-Null
$dx = $o.X - $r.Left; $dy = $o.Y - $r.Top
$pidOut = 0
$thread = [FW]::GetWindowThreadProcessId($h, [ref]$pidOut)

function Pages { [FW]::Children($h) | Where-Object { [FW]::ClassOf($_) -eq 'Chrome_RenderWidgetHostHWND' -and [FW]::IsWindowVisible($_) } }
function LP([int]$x, [int]$y) { [IntPtr](($y -shl 16) -bor ($x -band 0xFFFF)) }
function Click([IntPtr]$target, [int]$x, [int]$y) {
    [FW]::PostMessage($target, 0x0200, [IntPtr]0, (LP $x $y)) | Out-Null
    Start-Sleep -Milliseconds 120
    [FW]::PostMessage($target, 0x0201, [IntPtr]1, (LP $x $y)) | Out-Null
    Start-Sleep -Milliseconds 60
    [FW]::PostMessage($target, 0x0202, [IntPtr]0, (LP $x $y)) | Out-Null
    Start-Sleep -Milliseconds 900
}

"pages visible: $(@(Pages).Count)"
try {
    foreach ($step in $Steps) {
        $kind, $arg = $step -split ':', 2
        if ($proc.HasExited) { "app exited during steps"; break }
        switch ($kind) {
            'wait' { Start-Sleep -Milliseconds ([int]$arg) }
            'focus' {
                $info = New-Object FW+GUITHREADINFO
                $info.cbSize = [Runtime.InteropServices.Marshal]::SizeOf($info)
                [FW]::GetGUIThreadInfo($thread, [ref]$info) | Out-Null
                $where = if ($info.hwndFocus -eq $h) { 'the app window' } elseif ($info.hwndFocus -eq [IntPtr]::Zero) { 'nothing' } else { "a child: $([FW]::ClassOf($info.hwndFocus))" }
                "keyboard focus: $where"
            }
            'page' {
                $x, $y = $arg -split ','
                $page = @(Pages)[0]
                if ($null -eq $page) { "no page window"; break }
                Click $page ([int]$x) ([int]$y)
                "page click $x,$y"
            }
            'click' {
                $x, $y = $arg -split ','
                Click $h ([int]$x - $dx) ([int]$y - $dy)
                "click $x,$y"
            }
            'shot' {
                [FW]::GetWindowRect($h, [ref]$r) | Out-Null
                $w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
                $bmp = New-Object System.Drawing.Bitmap $w, $hh
                $g = [System.Drawing.Graphics]::FromImage($bmp)
                $hdc = $g.GetHdc()
                [FW]::PrintWindow($h, $hdc, 2) | Out-Null
                $g.ReleaseHdc($hdc)
                $path = "$OutPrefix-$arg.png"
                $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
                $g.Dispose(); $bmp.Dispose()
                "shot $path"
            }
        }
    }
}
finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
