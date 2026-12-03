<#
.SYNOPSIS
Builds the app (cargo build -p app) and copies app.exe to a folder in one go; run the copy, never target\debug\app.exe.

.DESCRIPTION
target\debug\app.exe in the shared target folder is replaced by whichever lane built
last, so the copy is made right after this build, and checked: cargo's record next to it
(target\debug\app.d) must name this tree's crates\app\src\main.rs before and a second
after the copy. If another lane's build replaced it in between, the script builds again
(cargo then only puts this tree's program back) and copies again, up to three times.

Runs in the main tree, or with -Lane in that lane's folder (with its own cargo setting).
Refuses (exit 2) to copy into target\debug (target\debug\app-live.exe is the owner's)
or over an app.exe that is running. Exit 1 on errors.

.PARAMETER Lane
Build this lane instead of the main tree.

.PARAMETER To
The folder app.exe is copied to (made if missing). For a lane, usually its .lane folder.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/dev/build-copy.ps1 -Lane convert -To .worktrees/convert/.lane

.EXAMPLE
pwsh tools/dev/build-copy.ps1 -To target/ui-check/main
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Lane,
    [string]$To,
    [string]$Root
)
. (Join-Path $PSScriptRoot '..\lane\lib.ps1')

# cargo's record of the program it put in target\debug lists its sources with
# full paths (spaces written as "\ ").
function Test-BuiltFrom([string]$DepFile, [string]$Source) {
    if (-not (Test-Path -LiteralPath $DepFile -PathType Leaf)) { return $false }
    $text = [IO.File]::ReadAllText($DepFile)
    $rx = '(^|\s)' + [regex]::Escape($Source.Replace(' ', '\ ')) + '(\s|$)'
    [regex]::IsMatch($text, $rx, [Text.RegularExpressions.RegexOptions]::IgnoreCase)
}

Invoke-Main {
    if (-not $To) { Stop-Failed 'name the folder to copy to: -To <folder>' }
    $root = Resolve-Root $Root
    $dir = Resolve-BuildFolder $root $Lane
    $target = Join-Path $root 'target'
    $debug = Join-Path $target 'debug'
    $dest = ConvertTo-FullPath $To
    if (Test-InsidePath $dest $debug) { Stop-Refused "not into ${debug}: that folder is cargo's, and app-live.exe in it is the owner's" }
    $destExe = Join-Path $dest 'app.exe'
    $running = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { try { $_.Path -and (Test-SamePath $_.Path $destExe) } catch { $false } })
    if ($running.Count -gt 0) { Stop-Refused "$destExe is running (pid $(($running | ForEach-Object Id) -join ', ')); close it first" }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null

    $source = Join-Path $dir 'crates\app\src\main.rs'
    $depFile = Join-Path $debug 'app.d'
    $builtExe = Join-Path $debug 'app.exe'
    $saved = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = $target
    $state = New-CargoOutputState
    $done = $false
    Push-Location -LiteralPath $dir
    try {
        for ($attempt = 1; $attempt -le 3 -and -not $done; $attempt++) {
            "== cargo build -p app ($(if ($Lane) { "lane $Lane" } else { 'main tree' }))"
            $state.Waited = $false
            & cargo build -p app 2>&1 | ForEach-Object { Select-CargoLine $state "$_" -Progress }
            $code = $LASTEXITCODE
            Complete-CargoPending $state $null
            if ($code -ne 0) { Stop-Failed "cargo build failed (exit $code)" }
            if (Test-BuiltFrom $depFile $source) {
                Copy-Item -LiteralPath $builtExe -Destination $destExe -Force
                Start-Sleep -Seconds 1
                if (Test-BuiltFrom $depFile $source) { $done = $true; break }
            }
            "   target\debug\app.exe was replaced by another tree's build; building again"
        }
    }
    finally {
        Pop-Location
        $env:CARGO_TARGET_DIR = $saved
    }
    if (-not $done) { Stop-Failed 'another build kept replacing target\debug\app.exe; try again' }
    $f = Get-Item -LiteralPath $destExe
    "copied   $destExe ($(Format-Bytes $f.Length), built from $dir)"
    "warnings $($state.Warnings)"
}
