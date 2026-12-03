<#
.SYNOPSIS
Removes a finished lane: its worktree and all its folders (.lane, .cargo). The branch lane/<Name> is kept.

.DESCRIPTION
Without -Force, only a lane whose branch is merged into main and that has nothing
uncommitted is removed. With -Force it is removed anyway: uncommitted changes are lost
(the script lists how many); commits stay on the branch, which is kept.

Refuses (exit 2), even with -Force, while the lane's worker is alive or while a program
started from inside the lane's folder runs (an app copy in .lane\): close those first.
Exit 1 on errors.

.PARAMETER Name
The lane.

.PARAMETER Force
Remove it even when not merged or not clean.

.PARAMETER Main
The branch the lane must be merged into. Default: main.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/lane/done.ps1 -Name convert

.EXAMPLE
pwsh tools/lane/done.ps1 -Name zz-test -Force
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Name,
    [switch]$Force,
    [string]$Main = 'main',
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

Invoke-Main {
    Assert-LaneName $Name
    $root = Resolve-Root $Root
    $lane = Get-LanePath $root $Name
    $branch = "lane/$Name"
    $wt = Get-LaneWorktree $root $Name
    if (-not $wt) {
        if (Test-Path -LiteralPath $lane) { Stop-Refused "$lane is not a git worktree; look at it and remove it by hand" }
        Stop-Failed "no lane '$Name'"
    }
    if (-not (Test-Path -LiteralPath $lane -PathType Container)) {
        Invoke-Git @('-C', $root, 'worktree', 'prune') | Out-Null
        "the folder was already gone; git's registration of it is pruned"
        return
    }

    $info = Read-WorkerInfo $lane
    if (Test-WorkerAlive $info) { Stop-Refused "lane '$Name' has a live worker (pid $($info.Pid)); it is never removed under a running worker" }
    $inside = @(Get-ProcessesInside $lane)
    if ($inside.Count -gt 0) {
        Stop-Refused "programs from inside the lane are running; close them first: $(($inside | ForEach-Object { "$($_.ProcessName) ($($_.Id))" }) -join ', ')"
    }

    $ref = if ($wt.Branch) { $wt.Branch } else { $wt.Head }
    $merged = (Invoke-Git @('-C', $root, 'merge-base', '--is-ancestor', $ref, $Main) -AllowFail).Code -eq 0
    $dirty = @((Invoke-Git @('--no-optional-locks', '-C', $lane, 'status', '--porcelain', '--untracked-files=all')).Out)
    $problems = @()
    if (-not $merged) {
        $ahead = (Invoke-Git @('-C', $root, 'rev-list', '--count', "$Main..$ref")).Out[0]
        $problems += "$ref is not merged into $Main ($ahead commit(s) only on the branch)"
    }
    if ($dirty.Count -gt 0) { $problems += "$($dirty.Count) file(s) not committed" }
    if ($problems.Count -gt 0 -and -not $Force) {
        Stop-Refused "lane '$Name' is not finished: $($problems -join '; '). Save it (save.ps1) and merge it, or pass -Force"
    }
    if ($problems.Count -gt 0) { "forced: $($problems -join '; ') (uncommitted changes are lost; commits stay on $ref)" }

    $bytes = Get-FolderBytes $lane
    $gitArgs = @('-C', $root, 'worktree', 'remove')
    if ($Force) { $gitArgs += '--force' }
    $gitArgs += $lane
    $r = Invoke-Git $gitArgs -AllowFail
    if ($r.Code -ne 0) { Write-Note "git worktree remove: $($r.Err)" }
    if (Test-Path -LiteralPath $lane) {
        # What git left (files it could not delete, long paths): only this lane's folder.
        if (-not (Test-InsidePath $lane (Join-Path $root '.worktrees')) -or (Test-SamePath $lane (Join-Path $root '.worktrees'))) { Stop-Failed "unexpected lane path $lane" }
        Remove-Item -LiteralPath $lane -Recurse -Force -ErrorAction SilentlyContinue
    }
    Invoke-Git @('-C', $root, 'worktree', 'prune') -AllowFail | Out-Null
    if (Test-Path -LiteralPath $lane) { Stop-Failed "some of $lane could not be removed (a file in use?); remove the rest by hand" }
    if (Get-LaneWorktree $root $Name) { Stop-Failed "git still lists the worktree $lane" }

    "removed  $lane ($(Format-Bytes $bytes))"
    if ($wt.Branch) { "kept     branch $($wt.Branch) (delete it with: git branch -D $($wt.Branch))" }
    Get-DriveLine $root
}
