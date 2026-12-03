<#
.SYNOPSIS
Keeps the PC from going to sleep while lane workers run (or for some hours), without changing any power setting.

.DESCRIPTION
Asks Windows to stay awake (SetThreadExecutionState with ES_CONTINUOUS and
ES_SYSTEM_REQUIRED, what PowerToys Awake does) for as long as this script runs. The
screen may still turn off and lock; the PC does not sleep on its idle timer. Closing the
lid or choosing Sleep still sleeps. When the script ends, for any reason, the request
ends with it: nothing is left changed. `powercfg /requests` shows it while it holds.

By default it holds while any lane's worker is alive (checked every minute) and ends
when none is. -Hours holds for that long instead. Start it hidden to keep it out of the way:
  Start-Process pwsh -WindowStyle Hidden -ArgumentList '-NoProfile -File tools/dev/awake.ps1'

.PARAMETER Lane
Only these lanes' workers count. Default: every lane.

.PARAMETER Hours
Hold for this many hours, whatever the workers do.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/dev/awake.ps1

.EXAMPLE
pwsh tools/dev/awake.ps1 -Hours 8
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string[]]$Lane,
    [double]$Hours = 0,
    [string]$Root
)
. (Join-Path $PSScriptRoot '..\lane\lib.ps1')

Add-Type -Namespace LaneTools -Name Power -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
$ES_CONTINUOUS = [uint32]2147483648
$ES_SYSTEM_REQUIRED = [uint32]1

function Get-LiveWorkers([string]$Root) {
    $dir = Join-Path $Root '.worktrees'
    if (-not (Test-Path -LiteralPath $dir)) { return @() }
    @(Get-ChildItem -LiteralPath $dir -Directory | Where-Object { -not $Lane -or $Lane -contains $_.Name } |
        Where-Object { Test-WorkerAlive (Read-WorkerInfo $_.FullName) } | ForEach-Object Name)
}

Invoke-Main {
    $root = Resolve-Root $Root
    $until = if ($Hours -gt 0) { (Get-Date).AddHours($Hours) } else { $null }
    if (-not $until -and @(Get-LiveWorkers $root).Count -eq 0) { 'no live worker; nothing to hold awake (use -Hours to hold anyway)'; return }
    if ([LaneTools.Power]::SetThreadExecutionState($ES_CONTINUOUS -bor $ES_SYSTEM_REQUIRED) -eq 0) { Stop-Failed 'Windows refused the request' }
    try {
        if ($until) { "holding the PC awake until $($until.ToString('HH:mm'))" } else { 'holding the PC awake while workers run' }
        while ($true) {
            $wait = 60
            if ($until) {
                $left = ($until - (Get-Date)).TotalSeconds
                if ($left -le 0) { break }
                $wait = [math]::Min($wait, [math]::Ceiling($left))
            }
            elseif (@(Get-LiveWorkers $root).Count -eq 0) { break }
            Start-Sleep -Seconds $wait
        }
    }
    finally {
        [LaneTools.Power]::SetThreadExecutionState($ES_CONTINUOUS) | Out-Null
    }
    "released at $((Get-Date).ToString('HH:mm'))"
}
