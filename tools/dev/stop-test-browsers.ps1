<#
.SYNOPSIS
  Shows, and with -Apply stops, browsers that screen checks left running.

.DESCRIPTION
  A check script starts a headless Edge on a throwaway profile in the temp
  folder. When the script dies before it closes the browser, the browser stays:
  about ten processes and half a gigabyte each, with nothing on screen to show
  for it. On 2026-12-03 twenty-four of them (234 processes, 14 GB) were found
  after an afternoon of checks.

  This looks only at msedge.exe processes started with --headless and
  --remote-debugging-port on a profile inside the temp folder. The owner's own
  Edge (no --headless, its usual profile) is never listed and never stopped.

  Without -Apply it only lists. With -Apply it stops those processes and
  removes their profile folders.

.PARAMETER Apply
  Stop the processes and remove their profile folders.

.PARAMETER OlderThanMinutes
  Leave alone browsers younger than this (default 0: all of them). Use it when
  another worker may be in the middle of a check.

.EXAMPLE
  pwsh tools/dev/stop-test-browsers.ps1
  pwsh tools/dev/stop-test-browsers.ps1 -Apply -OlderThanMinutes 30
#>
[CmdletBinding()]
param(
    [switch]$Apply,
    [int]$OlderThanMinutes = 0
)

$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetFullPath($env:TEMP).TrimEnd('\')
$cutoff = (Get-Date).AddMinutes(-$OlderThanMinutes)

function Get-FreeMemoryGB {
    $os = Get-CimInstance Win32_OperatingSystem
    [math]::Round($os.FreePhysicalMemory / 1MB, 1)
}

# Every process of one browser carries the same --user-data-dir, so the
# profile folder is what groups them.
$groups = @{}
foreach ($p in Get-CimInstance Win32_Process -Filter "Name='msedge.exe'") {
    $line = $p.CommandLine
    if (-not $line) { continue }
    if ($line -notmatch '--user-data-dir="?([^"]+?)"?(\s--|\s*$)') { continue }
    $profile = [IO.Path]::GetFullPath($Matches[1]).TrimEnd('\')
    if (-not $profile.StartsWith($temp + '\', [StringComparison]::OrdinalIgnoreCase)) { continue }
    if (-not $groups.ContainsKey($profile)) {
        $groups[$profile] = [pscustomobject]@{ Profile = $profile; Headless = $false; Started = $p.CreationDate; Processes = @(); Bytes = 0 }
    }
    $g = $groups[$profile]
    $g.Processes += $p.ProcessId
    $g.Bytes += $p.WorkingSetSize
    if ($p.CreationDate -lt $g.Started) { $g.Started = $p.CreationDate }
    if ($line -match '--headless' -and $line -match '--remote-debugging-port') { $g.Headless = $true }
}

$found = @($groups.Values | Where-Object { $_.Headless -and $_.Started -le $cutoff } | Sort-Object Started)
if ($found.Count -eq 0) {
    'No leftover test browsers.'
    exit 0
}

$total = ($found | Measure-Object Bytes -Sum).Sum
foreach ($g in $found) {
    '{0:HH:mm}  {1,3} processes  {2,6:N0} MB  {3}' -f $g.Started, $g.Processes.Count, ($g.Bytes / 1MB), (Split-Path $g.Profile -Leaf)
}
'{0} browsers, {1} processes, {2:N1} GB.' -f $found.Count, ($found | ForEach-Object { $_.Processes.Count } | Measure-Object -Sum).Sum, ($total / 1GB)

if (-not $Apply) {
    'Nothing was stopped. Run again with -Apply to stop them and remove their profile folders.'
    exit 0
}

$before = Get-FreeMemoryGB
foreach ($g in $found) {
    foreach ($id in $g.Processes) {
        try { Stop-Process -Id $id -Force -ErrorAction Stop } catch {}
    }
}
Start-Sleep -Seconds 2
$left = 0
foreach ($g in $found) {
    try { Remove-Item -LiteralPath $g.Profile -Recurse -Force -ErrorAction Stop } catch { $left++ }
}
'Stopped. Free memory {0} GB -> {1} GB.' -f $before, (Get-FreeMemoryGB)
if ($left -gt 0) { "$left profile folders could not be removed yet (still in use); run again in a moment." }
