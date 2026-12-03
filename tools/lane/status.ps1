<#
.SYNOPSIS
One table of every lane, then the free space on the drive. Changes nothing.

.DESCRIPTION
For each folder in .worktrees\ (and each worktree git has registered there): its branch,
last commit, files not committed, commits ahead of main, whether it is merged into main,
whether its worker is alive, and the size of its .lane folder. Then the free space.

Reads only: git runs with --no-optional-locks, so it does not even refresh a lane's index.

.PARAMETER Main
The branch lanes are compared with. Default: main.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/lane/status.ps1
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Main = 'main',
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

Invoke-Main {
    $root = Resolve-Root $Root
    if ((Invoke-Git @('-C', $root, 'rev-parse', '--verify', '--quiet', "$Main^{commit}") -AllowFail).Code -ne 0) { Stop-Failed "no branch $Main" }
    $wtDir = Join-Path $root '.worktrees'

    # Lanes: registered worktrees under .worktrees\, and folders there git does not know.
    $lanes = [ordered]@{}
    foreach ($w in Get-Worktrees $root) {
        # Lanes are the folders directly in .worktrees\ (not worktrees nested deeper).
        if (Test-SamePath (Split-Path -Parent $w.Path) $wtDir) { $lanes[$w.Path.ToLowerInvariant()] = [pscustomobject]@{ Path = $w.Path; Wt = $w } }
    }
    if (Test-Path -LiteralPath $wtDir) {
        foreach ($d in Get-ChildItem -LiteralPath $wtDir -Directory -Force) {
            $key = $d.FullName.ToLowerInvariant()
            if (-not $lanes.Contains($key)) { $lanes[$key] = [pscustomobject]@{ Path = $d.FullName; Wt = $null } }
        }
    }

    $rows = foreach ($l in $lanes.Values) {
        $name = Split-Path -Leaf $l.Path
        $row = [ordered]@{ Lane = $name; Branch = ''; 'Last commit' = ''; Uncommitted = ''; Ahead = ''; Merged = ''; Worker = ''; '.lane' = '' }
        $exists = Test-Path -LiteralPath $l.Path -PathType Container
        if (-not $l.Wt) { $row.Branch = '(not a worktree)' }
        elseif (-not $exists) { $row.Branch = '(folder gone; git worktree prune)' }
        else {
            $branch = $l.Wt.Branch
            $row.Branch = if ($branch) { $branch } else { '(detached)' }
            $last = Invoke-Git @('-C', $l.Path, 'log', '-1', '--format=%h %cd %s', '--date=format:%m-%d %H:%M') -AllowFail
            if ($last.Code -eq 0 -and $last.Out.Count -gt 0) {
                $text = $last.Out[0]
                $row.'Last commit' = if ($text.Length -gt 48) { $text.Substring(0, 47) + '~' } else { $text }
            }
            $st = Invoke-Git @('--no-optional-locks', '-C', $l.Path, 'status', '--porcelain', '--untracked-files=all') -AllowFail
            $row.Uncommitted = if ($st.Code -eq 0) { "$($st.Out.Count)" } else { '?' }
            $ref = if ($branch) { $branch } else { $l.Wt.Head }
            $ahead = Invoke-Git @('-C', $root, 'rev-list', '--count', "$Main..$ref") -AllowFail
            $row.Ahead = if ($ahead.Code -eq 0) { $ahead.Out[0] } else { '?' }
            $merged = Invoke-Git @('-C', $root, 'merge-base', '--is-ancestor', $ref, $Main) -AllowFail
            $row.Merged = switch ($merged.Code) { 0 { 'yes' } 1 { 'no' } default { '?' } }
        }
        if ($exists) {
            $row.Worker = Get-WorkerSummary $l.Path
            $row.'.lane' = Format-Bytes (Get-FolderBytes (Join-Path $l.Path '.lane'))
        }
        [pscustomobject]$row
    }

    if (-not $rows) { "no lanes in $wtDir" }
    else { ($rows | Format-Table -AutoSize | Out-String -Width 250).TrimEnd() }
    ''
    Get-DriveLine $root
}
