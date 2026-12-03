<#
.SYNOPSIS
Saves a lane's work: stages everything in it (its own folders stay out), commits with the message, pushes lane/<Name>.

.DESCRIPTION
Stages every change in the lane's worktree with git add -A, leaving out .lane\ and
.cargo\ (ignored through info/exclude, which it checks first, and refused if they were
staged all the same), commits with -Message (read from a file,
so any text works), and pushes lane/<Name> to origin unless -NoPush. With nothing to
commit it says so and still pushes (unless -NoPush), in case earlier commits are unpushed.

Refuses (exit 2) while the lane's worker is alive, when the lane is not on lane/<Name>,
or when something under .lane\ or .cargo\ would be committed. Exit 1 on errors.

.PARAMETER Name
The lane.

.PARAMETER Message
The commit message.

.PARAMETER NoPush
Commit only.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/lane/save.ps1 -Name convert -Message "convert: Convert / Compress with the user's own ffmpeg"

.EXAMPLE
pwsh tools/lane/save.ps1 -Name convert -Message "wip" -NoPush
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Name,
    [string]$Message,
    [switch]$NoPush,
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

Invoke-Main {
    Assert-LaneName $Name
    if (-not $Message -or -not $Message.Trim()) { Stop-Failed 'give the commit message: -Message <text>' }
    $root = Resolve-Root $Root
    $lane = (Get-ExistingLane $root $Name).Path
    $branch = "lane/$Name"
    $info = Read-WorkerInfo $lane
    if (Test-WorkerAlive $info) { Stop-Refused "lane '$Name' has a live worker (pid $($info.Pid)); save after it ends" }

    $added = @(Confirm-GitExclude $root)
    if ($added.Count -gt 0) { "info/exclude: added $($added -join ' ')" }

    # .lane\ and .cargo\ are ignored (info/exclude); what got staged is checked below.
    Invoke-Git @('-C', $lane, 'add', '-A') | Out-Null
    $staged = @((Invoke-Git @('-C', $lane, 'diff', '--cached', '--name-only')).Out)
    $private = @($staged | Where-Object { $_ -match '^\.(lane|cargo)/' })
    if ($private.Count -gt 0) {
        Invoke-Git @('-C', $lane, 'reset', '-q', '--', '.lane', '.cargo') -AllowFail | Out-Null
        Stop-Refused "these must never be committed and are already known to git in this lane: $($private -join ', ')"
    }

    if ($staged.Count -eq 0) { 'nothing to commit' }
    else {
        $msgFile = [IO.Path]::GetTempFileName()
        try {
            [IO.File]::WriteAllText($msgFile, $Message.TrimEnd() + "`n", [Text.UTF8Encoding]::new($false))
            $c = Invoke-Git @('-C', $lane, 'commit', '-q', '-F', $msgFile) -AllowFail
        }
        finally { Remove-Item -LiteralPath $msgFile -Force -ErrorAction SilentlyContinue }
        if ($c.Code -ne 0) { Stop-Failed "git commit failed: $($c.Err) $($c.Out -join ' ')" }
        $head = (Invoke-Git @('-C', $lane, 'log', '-1', '--format=%h %s')).Out[0]
        "committed $($staged.Count) file(s) on ${branch}: $head"
    }

    if ($NoPush) { 'not pushed (-NoPush)'; return }
    $p = Invoke-Git @('-C', $lane, 'push', '-u', 'origin', $branch) -AllowFail
    if ($p.Code -ne 0) { Stop-Failed "git push failed: $($p.Err)" }
    "pushed $branch to origin"
}
