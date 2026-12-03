<#
.SYNOPSIS
Makes a lane: a git worktree in .worktrees\<Name> on a new branch lane/<Name>, with the rules, the brief and a cargo setting of its own.

.DESCRIPTION
Creates the worktree from main (or -From), the folders .lane\shots, .lane\scratch and
.lane\tmp, copies docs\map\briefs\rules.md to .lane\rules.md and the brief to
.lane\brief.md, and writes .cargo\config.toml with a codegen-units value for the three
workspace crates that no other worktree uses (250, 249, ... never 256), so the lane's
build artifacts in the shared target folder are its own (docs/map/build.md, section 5).
Makes sure the repository's info\exclude lists .worktrees/, .lane/ and .cargo/.
Prints the folder, the cargo setting and the one line to give a worker.

Refuses (exit 2) when the folder, the branch lane/<Name> (here or on origin) or a
worktree registration of that path already exists. Exit 1 on errors; if a step fails
after the worktree was made, the worktree and the branch are removed again.

.PARAMETER Name
The lane's name: lower-case letters, digits and '-'.

.PARAMETER Brief
The brief to copy. Default: docs\map\briefs\<Name>.md of the main tree.

.PARAMETER From
The commit the branch starts from. Default: main.

.PARAMETER Root
The main tree (holds .worktrees\, docs\map\). Default: the main working tree of the
repository this script is in.

.EXAMPLE
pwsh tools/lane/new.ps1 -Name convert

.EXAMPLE
pwsh tools/lane/new.ps1 -Name fix4 -Brief "C:\briefs\fix 4.md" -From lane/fix3
#>
[CmdletBinding()]
param(
    [string]$Name,
    [string]$Brief,
    [string]$From = 'main',
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

Invoke-Main {
    Assert-LaneName $Name
    $root = Resolve-Root $Root
    $lane = Get-LanePath $root $Name
    $branch = "lane/$Name"

    # --- Everything is checked before anything is made.
    if (Test-Path -LiteralPath $lane) { Stop-Refused "the lane folder exists: $lane" }
    if ((Invoke-Git @('-C', $root, 'show-ref', '--verify', '--quiet', "refs/heads/$branch") -AllowFail).Code -eq 0) {
        Stop-Refused "the branch $branch exists (a lane of that name was made before; pick another name, or delete the branch when it is no longer wanted)"
    }
    if ((Invoke-Git @('-C', $root, 'show-ref', '--verify', '--quiet', "refs/remotes/origin/$branch") -AllowFail).Code -eq 0) {
        Stop-Refused "origin has a branch $branch; pick another name"
    }
    if (Get-LaneWorktree $root $Name) { Stop-Refused "git still has a worktree registered at $lane (run: git worktree prune)" }
    $start = Invoke-Git @('-C', $root, 'rev-parse', '--verify', '--quiet', "$From^{commit}") -AllowFail
    if ($start.Code -ne 0) { Stop-Failed "no such commit or branch to start from: $From" }
    $startShort = (Invoke-Git @('-C', $root, 'rev-parse', '--short', $start.Out[0])).Out[0]

    $rules = Join-Path $root 'docs\map\briefs\rules.md'
    if (-not (Test-Path -LiteralPath $rules -PathType Leaf)) { Stop-Failed "the rules are missing: $rules" }
    $briefFile = if ($Brief) { ConvertTo-FullPath $Brief } else { Join-Path $root "docs\map\briefs\$Name.md" }
    if (-not (Test-Path -LiteralPath $briefFile -PathType Leaf)) {
        Stop-Failed "no brief at $briefFile (write docs\map\briefs\$Name.md, or pass -Brief <file>)"
    }

    $used = Get-UsedCodegenUnits $root
    $units = 0
    for ($v = 250; $v -ge 1; $v--) { if (-not $used.ContainsKey($v)) { $units = $v; break } }
    if ($units -eq 0) { Stop-Failed 'every codegen-units value from 250 down to 1 is taken' }

    $excluded = @(Confirm-GitExclude $root)
    if ($excluded.Count -gt 0) { "info/exclude: added $($excluded -join ' ')" }

    # --- Make it.
    $made = Invoke-Git @('-C', $root, 'worktree', 'add', '-b', $branch, $lane, $From) -AllowFail
    if ($made.Code -ne 0) { Stop-Failed "git worktree add failed: $($made.Err)" }
    try {
        foreach ($sub in '.lane\shots', '.lane\scratch', '.lane\tmp', '.cargo') {
            New-Item -ItemType Directory -Force -Path (Join-Path $lane $sub) | Out-Null
        }
        Copy-Item -LiteralPath $rules -Destination (Join-Path $lane '.lane\rules.md')
        Copy-Item -LiteralPath $briefFile -Destination (Join-Path $lane '.lane\brief.md')
        $config = @(
            "# This lane's own build setting, written by tools/lane/new.ps1 (docs/map/build.md, section 5)."
            '# A codegen-units value no other worktree uses gives the three workspace crates'
            "# artifact names of their own in the shared target folder. Never commit this file."
            '[profile.dev.package.app]'
            "codegen-units = $units"
            '[profile.dev.package.app-core]'
            "codegen-units = $units"
            '[profile.dev.package.web-pane]'
            "codegen-units = $units"
        ) -join "`n"
        [IO.File]::WriteAllText((Join-Path $lane '.cargo\config.toml'), $config + "`n", [Text.UTF8Encoding]::new($false))

        # The lane's own folders must be invisible to git.
        $dirty = Invoke-Git @('--no-optional-locks', '-C', $lane, 'status', '--porcelain', '--untracked-files=all')
        if ($dirty.Out.Count -gt 0) { throw "git sees files that must stay out of it: $($dirty.Out -join '; ')" }
    }
    catch {
        $why = $_.Exception.Message
        Invoke-Git @('-C', $root, 'worktree', 'remove', '--force', $lane) -AllowFail | Out-Null
        if (Test-Path -LiteralPath $lane) { Remove-Item -LiteralPath $lane -Recurse -Force -ErrorAction SilentlyContinue }
        Invoke-Git @('-C', $root, 'worktree', 'prune') -AllowFail | Out-Null
        Invoke-Git @('-C', $root, 'branch', '-D', $branch) -AllowFail | Out-Null
        Stop-Failed "setting up the lane failed, so it was removed again: $why"
    }

    "lane     $Name"
    "folder   $lane"
    "branch   $branch (from $From, $startShort)"
    "cargo    codegen-units = $units for app, app-core, web-pane (.cargo\config.toml; taken: $((($used.Keys | Sort-Object -Descending) -join ', ')))"
    "brief    $briefFile -> .lane\brief.md"
    $rootArg = if ($Root) { ' -Root ' + (ConvertTo-CommandArg $root) } else { '' }
    "start    pwsh tools/lane/run.ps1 -Name $Name -Tool claude$rootArg"
    "line     $LanePrompt"
}
