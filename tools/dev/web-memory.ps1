<#
.SYNOPSIS
  Prints how many WebView2 processes belong to one running copy of the app and
  how much memory they hold. Nothing about any other program.

.DESCRIPTION
  Every web page the app shows runs in the system's WebView2, whose processes
  are named msedgewebview2.exe (Task Manager shows them as "Microsoft Edge
  WebView2"). Other programs use WebView2 too, and so does every other copy of
  the app, so this counts only the processes of the one copy you name:

  - The copy is named by its process id (-Id) or by its exe name (-Exe, for
    example app-light.exe). An exe name must belong to exactly one running
    process; when several copies run under that name, give -Id.
  - WebView2 writes the app's exe name (--webview-exe-name=) and the profile's
    data folder (--user-data-dir=) on the command lines of its processes. A
    data folder is the copy's when its browser process (the one without
    --type=) carries the copy's exe name and was started by the copy itself.
    Every msedgewebview2.exe of such a data folder is counted (its crash
    reporter may carry no exe name, but it has the data folder).

  For each sample it prints the app's own memory and, for its WebView2
  processes: how many, their working set (WS, what Windows counts as in use;
  shared pages count once per process), their private working set (what Task
  Manager's Memory column shows) and their private bytes (memory they have
  committed, in RAM or in the page file).

.PARAMETER Id
  Process id of the app copy.

.PARAMETER Exe
  Exe name of the app copy (with or without .exe; no folder).

.PARAMETER Label
  A word printed with each sample (for example after-load).

.PARAMETER Every
  Seconds between samples. 0 (default): one sample.

.PARAMETER For
  With -Every: how long to keep sampling, in seconds (default 60).

.PARAMETER Detail
  Also one line per kind of process (browser, renderer, gpu-process, utility,
  crashpad-handler) and per data folder.

.PARAMETER SelfTest
  Check the command-line reading against written samples and exit.

.EXAMPLE
  pwsh tools/dev/web-memory.ps1 -Exe wl-after.exe -Label after-load -Detail
  pwsh tools/dev/web-memory.ps1 -Id 12345 -Every 10 -For 120
  pwsh tools/dev/web-memory.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [int]$Id = 0,
    [string]$Exe = '',
    [string]$Label = '',
    [int]$Every = 0,
    [int]$For = 60,
    [switch]$Detail,
    [switch]$SelfTest
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

# The value of --name= on a command line: quoted ("C:\a b") or up to the next
# space. $null when the switch is not there.
function Get-SwitchValue([string]$Line, [string]$Name) {
    if (-not $Line) { return $null }
    $rx = '(?:^|\s)"?--' + [regex]::Escape($Name) + '=(?:"([^"]*)"|([^\s"]+))'
    $m = [regex]::Match($Line, $rx, [Text.RegularExpressions.RegexOptions]::IgnoreCase)
    if (-not $m.Success) { return $null }
    if ($m.Groups[1].Success) { return $m.Groups[1].Value }
    $m.Groups[2].Value
}

# A data folder as one comparable text: full, no trailing slash, lower case.
function Get-FolderKey([string]$Path) {
    if (-not $Path) { return '' }
    $p = $Path.Trim().TrimEnd('\', '/')
    try { $p = [IO.Path]::GetFullPath($p).TrimEnd('\') } catch {}
    $p.ToLowerInvariant()
}

# What a WebView2 process's command line says: the app's exe name (may be
# empty), the data folder, and the kind of process (browser when no --type=).
# $null when the line has no data folder (not a WebView2 process of any app).
function Read-WebViewLine([string]$Line) {
    $data = Get-SwitchValue $Line 'user-data-dir'
    if (-not $data) { return $null }
    $exe = Get-SwitchValue $Line 'webview-exe-name'
    $type = Get-SwitchValue $Line 'type'
    [pscustomobject]@{
        Exe     = if ($exe) { $exe } else { '' }
        DataKey = Get-FolderKey $data
        DataDir = $data
        Type    = if ($type) { $type } else { 'browser' }
    }
}

# The exe name as WebView2 writes it: file name only, with .exe.
function Get-ExeKey([string]$Name) {
    $n = [IO.Path]::GetFileName($Name.Trim())
    if (-not $n.EndsWith('.exe', [StringComparison]::OrdinalIgnoreCase)) { $n += '.exe' }
    $n.ToLowerInvariant()
}

# The WebView2 processes of the app process $AppId (exe name $AppExe), out of
# $Processes (objects with ProcessId, ParentProcessId, CommandLine). Pure.
function Select-CopyProcesses($Processes, [int]$AppId, [string]$AppExe) {
    $exeKey = Get-ExeKey $AppExe
    $read = @(foreach ($p in $Processes) {
        $info = Read-WebViewLine ([string]$p.CommandLine)
        if ($info) { [pscustomobject]@{ Process = $p; Info = $info } }
    })
    # The copy's own browser processes: started by it, carrying its name.
    $folders = @{}
    foreach ($r in $read) {
        if ($r.Info.Type -eq 'browser' -and [int]$r.Process.ParentProcessId -eq $AppId -and
            (Get-ExeKey $r.Info.Exe) -eq $exeKey) {
            $folders[$r.Info.DataKey] = $r.Info.DataDir
        }
    }
    $mine = @(foreach ($r in $read) {
        if (-not $folders.ContainsKey($r.Info.DataKey)) { continue }
        # Another app's process can never be counted, even in the same folder.
        if ($r.Info.Exe -and (Get-ExeKey $r.Info.Exe) -ne $exeKey) { continue }
        [pscustomobject]@{
            ProcessId = [int]$r.Process.ProcessId
            Type      = $r.Info.Type
            DataDir   = $r.Info.DataDir
            Process   = $r.Process
        }
    })
    $mine
}

function Invoke-SelfTest {
    $edge = '"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\158.0.4370.45\msedgewebview2.exe"'
    $mineDir = 'C:\work\.lane\tmp\app\browser\profiles\main\EBWebView'
    $samples = @(
        # The copy (pid 100, wl-after.exe): its browser process and children.
        [pscustomobject]@{ ProcessId = 201; ParentProcessId = 100; CommandLine = "$edge --embedded-browser-webview=1 --webview-exe-name=wl-after.exe --webview-exe-version=0.3.57 --user-data-dir=""$mineDir"" --noerrdialogs --embedded-browser-webview-dpi-awareness=2" }
        [pscustomobject]@{ ProcessId = 202; ParentProcessId = 201; CommandLine = "$edge --type=renderer --noerrdialogs --user-data-dir=""$mineDir"" --webview-exe-name=wl-after.exe --webview-exe-version=0.3.57 --embedded-browser-webview=1 --lang=ja" }
        [pscustomobject]@{ ProcessId = 203; ParentProcessId = 201; CommandLine = "$edge --type=gpu-process --noerrdialogs --user-data-dir=""$mineDir\"" --webview-exe-name=WL-AFTER.EXE --gpu-preferences=UAAAAAAAAADg" }
        # Its crash reporter carries the folder but no exe name.
        [pscustomobject]@{ ProcessId = 204; ParentProcessId = 201; CommandLine = "$edge --type=crashpad-handler --user-data-dir=$mineDir /prefetch:4 --monitor-self-annotation=ptype=crashpad-handler" }
        # A second profile of the same copy, folder without quotes.
        [pscustomobject]@{ ProcessId = 211; ParentProcessId = 100; CommandLine = "$edge --embedded-browser-webview=1 --webview-exe-name=wl-after.exe --user-data-dir=C:\work\.lane\tmp\app\browser\profiles\files\EBWebView --noerrdialogs" }
        [pscustomobject]@{ ProcessId = 212; ParentProcessId = 211; CommandLine = "$edge --type=renderer --user-data-dir=C:\work\.lane\tmp\app\browser\profiles\files\EBWebView --webview-exe-name=wl-after.exe" }
        # The owner's copy (app-live.exe, pid 300).
        [pscustomobject]@{ ProcessId = 301; ParentProcessId = 300; CommandLine = "$edge --embedded-browser-webview=1 --webview-exe-name=app-live.exe --user-data-dir=""C:\Users\me\AppData\Roaming\Marktr\browser\profiles\main\EBWebView"" --noerrdialogs" }
        [pscustomobject]@{ ProcessId = 302; ParentProcessId = 301; CommandLine = "$edge --type=renderer --user-data-dir=""C:\Users\me\AppData\Roaming\Marktr\browser\profiles\main\EBWebView"" --webview-exe-name=app-live.exe" }
        # Another lane's copy under the same exe name, with its own folder.
        [pscustomobject]@{ ProcessId = 401; ParentProcessId = 400; CommandLine = "$edge --embedded-browser-webview=1 --webview-exe-name=wl-after.exe --user-data-dir=""C:\other\.lane\tmp\app\browser\profiles\main\EBWebView""" }
        [pscustomobject]@{ ProcessId = 402; ParentProcessId = 401; CommandLine = "$edge --type=renderer --user-data-dir=""C:\other\.lane\tmp\app\browser\profiles\main\EBWebView"" --webview-exe-name=wl-after.exe" }
        # Another program's WebView2 (a chat app) and the owner's own Edge.
        [pscustomobject]@{ ProcessId = 501; ParentProcessId = 500; CommandLine = "$edge --embedded-browser-webview=1 --webview-exe-name=ms-teams.exe --user-data-dir=""C:\Users\me\AppData\Local\Packages\MSTeams\EBWebView""" }
        [pscustomobject]@{ ProcessId = 601; ParentProcessId = 600; CommandLine = '"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" --type=renderer --lang=ja' }
        # A process the copy started with the same folder but another app's name.
        [pscustomobject]@{ ProcessId = 701; ParentProcessId = 201; CommandLine = "$edge --type=renderer --user-data-dir=""$mineDir"" --webview-exe-name=ms-teams.exe" }
        # No command line (a process of another user).
        [pscustomobject]@{ ProcessId = 801; ParentProcessId = 1; CommandLine = $null }
    )
    $failed = 0
    function Check([string]$What, $Got, $Want) {
        $g = (@($Got) | Sort-Object) -join ','
        $w = (@($Want) | Sort-Object) -join ','
        if ($g -eq $w) { "ok    $What" } else { "FAIL  $What`n      got  $g`n      want $w"; $script:failed++ }
    }
    $script:failed = 0
    function Ids($Found) { @(@($Found) | Where-Object { $_ } | ForEach-Object ProcessId) }
    Check 'the copy: both profiles, every kind, crash reporter included' (Ids (Select-CopyProcesses $samples 100 'wl-after.exe')) @(201, 202, 203, 204, 211, 212)
    Check 'the exe name without .exe and in another case' (Ids (Select-CopyProcesses $samples 100 'WL-After')) @(201, 202, 203, 204, 211, 212)
    Check 'the owner''s copy is found only when named' (Ids (Select-CopyProcesses $samples 300 'app-live.exe')) @(301, 302)
    Check 'another copy under the same name is not the copy' (Ids (Select-CopyProcesses $samples 400 'wl-after.exe')) @(401, 402)
    Check 'a wrong exe name for the pid finds nothing' (Ids (Select-CopyProcesses $samples 100 'app-live.exe')) @()
    Check 'a pid that started no browser finds nothing' (Ids (Select-CopyProcesses $samples 999 'wl-after.exe')) @()
    Check 'kinds' (@(Select-CopyProcesses $samples 100 'wl-after.exe') | ForEach-Object { "$($_.ProcessId)=$($_.Type)" }) @('201=browser', '202=renderer', '203=gpu-process', '204=crashpad-handler', '211=browser', '212=renderer')
    Check 'quoted folder' (Get-SwitchValue "x --user-data-dir=""C:\a b\c"" --y" 'user-data-dir') 'C:\a b\c'
    Check 'plain folder' (Get-SwitchValue 'x --user-data-dir=C:\a\c --y' 'user-data-dir') 'C:\a\c'
    Check 'no such switch' ([string](Get-SwitchValue 'x --type=renderer' 'user-data-dir')) ''
    Check 'a longer switch is not taken for a shorter one' ([string](Get-SwitchValue 'x --webview-exe-name-x=a.exe' 'webview-exe-name')) ''
    if ($script:failed -gt 0) { "$($script:failed) failed"; exit 1 }
    'all passed'
    exit 0
}

if ($SelfTest) { Invoke-SelfTest }

function Format-MB([double]$Bytes) { '{0:N0} MB' -f ($Bytes / 1MB) }

# The app process to measure, from -Id or -Exe.
function Resolve-App {
    if ($Id -gt 0) {
        $app = Get-CimInstance Win32_Process -Filter "ProcessId=$Id"
        if (-not $app) { throw "no running process with id $Id" }
        return $app
    }
    if (-not $Exe) { throw 'name the app copy: -Id <pid> or -Exe <name.exe>' }
    $name = [IO.Path]::GetFileName($Exe)
    if (-not $name.EndsWith('.exe', [StringComparison]::OrdinalIgnoreCase)) { $name += '.exe' }
    $apps = @(Get-CimInstance Win32_Process -Filter "Name='$($name.Replace("'", "''"))'")
    if ($apps.Count -eq 0) { throw "no running process named $name" }
    if ($apps.Count -gt 1) { throw "$($apps.Count) processes are named $name (ids $(($apps | ForEach-Object ProcessId) -join ', ')); give -Id" }
    $apps[0]
}

# Private working set per process id (what Task Manager's Memory column shows).
function Get-PrivateWorkingSets([int[]]$Ids) {
    $map = @{}
    if ($Ids.Count -eq 0) { return $map }
    $want = @{}
    foreach ($i in $Ids) { $want[$i] = $true }
    foreach ($row in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate) {
        $i = [int]$row.IDProcess
        if ($want.ContainsKey($i)) { $map[$i] = [double]$row.WorkingSetPrivate }
    }
    $map
}

function Write-Sample($App) {
    $all = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'")
    $mine = @(Select-CopyProcesses $all ([int]$App.ProcessId) ([string]$App.Name))
    $appNow = Get-CimInstance Win32_Process -Filter "ProcessId=$($App.ProcessId)"
    # Nothing at all when the app is gone.
    if (-not $appNow) { return }
    $ids = @($mine | ForEach-Object ProcessId) + @([int]$App.ProcessId)
    $pws = Get-PrivateWorkingSets $ids
    $ws = 0.0; $priv = 0.0; $pw = 0.0
    foreach ($m in $mine) {
        $ws += [double]$m.Process.WorkingSetSize
        $priv += [double]$m.Process.PrivatePageCount
        if ($pws.ContainsKey($m.ProcessId)) { $pw += $pws[$m.ProcessId] }
    }
    $appPw = if ($pws.ContainsKey([int]$App.ProcessId)) { $pws[[int]$App.ProcessId] } else { 0 }
    $stamp = Get-Date -Format 'HH:mm:ss'
    $tag = if ($Label) { " $Label" } else { '' }
    # Free memory of the machine: when it runs low, Windows trims working sets.
    $free = [double](Get-CimInstance Win32_OperatingSystem -Property FreePhysicalMemory).FreePhysicalMemory * 1KB
    '{0}{1}  WebView2: {2} processes, WS {3}, private WS {4}, private bytes {5}  |  app {6}: WS {7}, private WS {8}, private bytes {9}  |  free {10}' -f `
        $stamp, $tag, $mine.Count, (Format-MB $ws), (Format-MB $pw), (Format-MB $priv), `
        $appNow.Name, (Format-MB ([double]$appNow.WorkingSetSize)), (Format-MB $appPw), (Format-MB ([double]$appNow.PrivatePageCount)), (Format-MB $free)
    if ($Detail) {
        foreach ($g in ($mine | Group-Object Type | Sort-Object Name)) {
            $gws = ($g.Group | ForEach-Object { [double]$_.Process.WorkingSetSize } | Measure-Object -Sum).Sum
            $gpw = ($g.Group | ForEach-Object { if ($pws.ContainsKey($_.ProcessId)) { $pws[$_.ProcessId] } else { 0 } } | Measure-Object -Sum).Sum
            $gpr = ($g.Group | ForEach-Object { [double]$_.Process.PrivatePageCount } | Measure-Object -Sum).Sum
            '    {0,-17} {1,2}  WS {2,9}  private WS {3,9}  private bytes {4,9}' -f $g.Name, $g.Count, (Format-MB $gws), (Format-MB $gpw), (Format-MB $gpr)
        }
        foreach ($g in ($mine | Group-Object { Get-FolderKey $_.DataDir })) {
            '    folder {0} ({1} processes)' -f $g.Group[0].DataDir, $g.Count
        }
    }
}

try {
    $app = Resolve-App
}
catch {
    [Console]::Error.WriteLine("error: $($_.Exception.Message)")
    exit 1
}

if ($Every -le 0) {
    $lines = @(Write-Sample $app)
    if ($lines.Count -eq 0) { [Console]::Error.WriteLine('error: the app is gone'); exit 1 }
    $lines
    exit 0
}
$until = (Get-Date).AddSeconds([Math]::Max($For, $Every))
while ((Get-Date) -lt $until) {
    $lines = @(Write-Sample $app)
    if ($lines.Count -eq 0) { 'the app is gone'; break }
    $lines
    Start-Sleep -Seconds $Every
}
