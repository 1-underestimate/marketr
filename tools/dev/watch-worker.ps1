<#
.SYNOPSIS
  Waits until a lane's worker exits, or has made no progress for -StallMinutes.
.DESCRIPTION
  Progress means: its log grew, or a file under the lane's crates/ or docs/ changed.
  Prints why it returned. Changes nothing and stops nothing.
.EXAMPLE
  pwsh tools/dev/watch-worker.ps1 -Name post-insight -StallMinutes 10
#>
param([Parameter(Mandatory)][string]$Name, [int]$StallMinutes = 10)
$lane = Join-Path (Split-Path (Split-Path $PSScriptRoot)) ".worktrees\$Name"
$pidFile = Join-Path $lane '.lane\worker.pid'
$workerPid = [int]((Get-Content $pidFile -TotalCount 1) -replace '\D.*$', '')
$log = Join-Path $lane '.lane\worker.err.log'
function Get-Mark {
  $size = if (Test-Path $log) { (Get-Item $log).Length } else { 0 }
  $newest = Get-ChildItem (Join-Path $lane 'crates'), (Join-Path $lane 'docs') -Recurse -File -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty LastWriteTime
  "$size|$newest"
}
$mark = Get-Mark; $since = Get-Date
while ($true) {
  Start-Sleep -Seconds 60
  if (-not (Get-Process -Id $workerPid -ErrorAction SilentlyContinue)) { "$Name : worker exited"; exit 0 }
  $now = Get-Mark
  if ($now -ne $mark) { $mark = $now; $since = Get-Date; continue }
  if (((Get-Date) - $since).TotalMinutes -ge $StallMinutes) { "$Name : STALLED (no progress for $StallMinutes min, pid $workerPid still alive)"; exit 2 }
}
