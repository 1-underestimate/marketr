<#
.SYNOPSIS
Runs the checks every change must pass (cargo test -p app-core, cargo test -p app, cargo check -p app) and prints only the result lines, warnings and failures.

.DESCRIPTION
Runs in the main tree, or with -Lane in that lane's folder (cargo reads the lane's own
.cargo\config.toml from there). CARGO_TARGET_DIR is always the main tree's target folder,
so the big dependencies are shared and not rebuilt. Builds of other lanes wait for each
other; the script says so once when it has to wait.

Prints, per command, each "test result" line (with the test binary it belongs to), each
failed test and panic, and every warning or error with its location, once. Exit 0 when
all three commands pass, 1 otherwise.

.PARAMETER Lane
Check this lane instead of the main tree.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/dev/check.ps1 -Lane convert

.EXAMPLE
pwsh tools/dev/check.ps1
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Lane,
    [string]$Root
)
. (Join-Path $PSScriptRoot '..\lane\lib.ps1')

Invoke-Main {
    $root = Resolve-Root $Root
    $dir = Resolve-BuildFolder $root $Lane
    $where = if ($Lane) { "lane $Lane" } else { 'main tree' }
    $saved = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = Join-Path $root 'target'
    "checking the $where in $dir (CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR)"
    $state = New-CargoOutputState
    $results = @()
    Push-Location -LiteralPath $dir
    try {
        foreach ($c in @(@('test', '-p', 'app-core'), @('test', '-p', 'app'), @('check', '-p', 'app'))) {
            $label = "cargo $($c -join ' ')"
            "== $label"
            $state.Waited = $false
            $state.Unit = ''
            & cargo @c 2>&1 | ForEach-Object { Select-CargoLine $state "$_" }
            $code = $LASTEXITCODE
            Complete-CargoPending $state $null
            $results += [pscustomobject]@{ Command = $label; Code = $code }
            if ($code -ne 0) { "   FAILED (exit $code)" }
        }
    }
    finally {
        Pop-Location
        $env:CARGO_TARGET_DIR = $saved
    }
    '== summary'
    foreach ($r in $results) { '{0,-24} {1}' -f $r.Command, $(if ($r.Code -eq 0) { 'ok' } else { "FAILED (exit $($r.Code))" }) }
    "warnings: $($state.Warnings)"
    if (@($results | Where-Object { $_.Code -ne 0 }).Count -gt 0) { exit 1 }
}
