<#
.SYNOPSIS
Shows, and with -Apply removes, what in the shared target folder is safe to lose; prints the size before and after.

.DESCRIPTION
Safe to lose:
  - target\debug\incremental\* (the compiler's incremental caches) not written to for
    -OlderThanHours hours (default 6). A crate's cache is rebuilt by its next build.
  - folders under target\ui-check\ and target\delegate\ with nothing in them written to
    for a day (app copies of screen checks, delegate briefs).
Never anything else: not target\debug\app-live.exe, not the built programs, not
dependencies, nothing outside target, no linked folder, no folder a running program was
started from.

Without -Apply it only lists. -Apply refuses (exit 2) while any cargo, rustc, rustdoc or
clippy process runs: a build in progress may be using an old cache.

.PARAMETER OlderThanHours
How long an incremental cache must have been untouched. Default 6.

.PARAMETER Apply
Remove them.

.PARAMETER Root
The main tree whose target folder is cleaned. Default: the main working tree of the
repository this script is in.

.EXAMPLE
pwsh tools/lane/clean-target.ps1

.EXAMPLE
pwsh tools/lane/clean-target.ps1 -OlderThanHours 2 -Apply
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [double]$OlderThanHours = 6,
    [switch]$Apply,
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

# The newest write time of the folder and of everything in it.
function Get-LastWrite([IO.DirectoryInfo]$Dir, [switch]$Deep) {
    $last = $Dir.LastWriteTimeUtc
    $o = [IO.EnumerationOptions]::new()
    $o.RecurseSubdirectories = [bool]$Deep
    $o.IgnoreInaccessible = $true
    $o.AttributesToSkip = [IO.FileAttributes]::ReparsePoint
    foreach ($e in $Dir.EnumerateFileSystemInfos('*', $o)) { if ($e.LastWriteTimeUtc -gt $last) { $last = $e.LastWriteTimeUtc } }
    $last
}

Invoke-Main {
    if ($OlderThanHours -lt 0) { Stop-Failed '-OlderThanHours must not be negative' }
    $root = Resolve-Root $Root
    $target = Join-Path $root 'target'
    if (-not (Test-Path -LiteralPath $target -PathType Container)) { Stop-Failed "no target folder: $target" }
    $live = Join-Path $target 'debug\app-live.exe'
    $now = [DateTime]::UtcNow
    $groups = @(
        @{ Name = 'debug\incremental'; Cutoff = $now.AddHours(-$OlderThanHours); Deep = $false; Rule = "untouched for $OlderThanHours h" }
        @{ Name = 'ui-check'; Cutoff = $now.AddDays(-1); Deep = $true; Rule = 'untouched for a day' }
        @{ Name = 'delegate'; Cutoff = $now.AddDays(-1); Deep = $true; Rule = 'untouched for a day' }
    )

    # Folders running programs were started from are left alone.
    $running = @(Get-Process | ForEach-Object { try { $_.Path } catch { $null } } | Where-Object { $_ -and (Test-InsidePath $_ $target) })

    $before = Get-FolderBytes $target
    $candidates = [Collections.Generic.List[object]]::new()
    "target   $target"
    "size     $(Format-Bytes $before)"
    ''
    foreach ($g in $groups) {
        $dir = Join-Path $target $g.Name
        $all = @(if (Test-Path -LiteralPath $dir -PathType Container) { [IO.DirectoryInfo]::new($dir).GetDirectories() })
        $picked = @()
        $inUse = 0
        foreach ($d in $all) {
            if ($d.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if (-not (Test-InsidePath $d.FullName $target)) { continue }
            if (Test-InsidePath $live $d.FullName) { continue }
            if ((Get-LastWrite $d -Deep:$g.Deep) -ge $g.Cutoff) { continue }
            if (@($running | Where-Object { Test-InsidePath $_ $d.FullName }).Count -gt 0) { $inUse++; continue }
            $picked += [pscustomobject]@{ Group = $g.Name; Path = $d.FullName; Bytes = (Get-FolderBytes $d.FullName) }
        }
        $sum = [long]0; foreach ($p in $picked) { $sum += $p.Bytes }
        $note = if ($inUse -gt 0) { ", $inUse in use by a running program" } else { '' }
        '{0,-18} {1,4} of {2,4} folders {3} ({4}{5})' -f $g.Name, $picked.Count, $all.Count, (Format-Bytes $sum).PadLeft(9), $g.Rule, $note
        foreach ($p in $picked) { $candidates.Add($p) }
    }
    $total = [long]0; foreach ($c in $candidates) { $total += $c.Bytes }
    ''
    if (-not $Apply) {
        "would free $(Format-Bytes $total), leaving about $(Format-Bytes ($before - $total)). Nothing was removed (pass -Apply)."
        Get-DriveLine $root
        return
    }

    $busy = @(Get-Process -Name cargo, rustc, rustdoc, clippy-driver, cargo-clippy -ErrorAction SilentlyContinue)
    if ($busy.Count -gt 0) {
        Stop-Refused "a build is running ($(($busy | ForEach-Object { "$($_.ProcessName) $($_.Id)" }) -join ', ')); try again when it is done"
    }
    $failed = 0
    foreach ($c in $candidates) {
        try { Remove-Item -LiteralPath $c.Path -Recurse -Force }
        catch { $failed++; Write-Note "could not remove $($c.Path): $($_.Exception.Message)" }
    }
    $after = Get-FolderBytes $target
    "removed  $($candidates.Count - $failed) folder(s)$(if ($failed) { ", $failed failed" })"
    "size     $(Format-Bytes $before) -> $(Format-Bytes $after) (freed $(Format-Bytes ($before - $after)))"
    Get-DriveLine $root
    if ($failed -gt 0) { exit 1 }
}
