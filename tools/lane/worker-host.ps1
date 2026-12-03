<#
.SYNOPSIS
Internal: the hidden host of one worker, started by run.ps1. Do not run it by hand.

.DESCRIPTION
Reads the spec run.ps1 wrote (.lane\worker.json), starts the tool with the given
arguments, folder and environment, copies its output to .lane\worker.log and its error
output to .lane\worker.err.log, keeps .lane\worker.pid up to date, and when the tool ends
writes .lane\report.md (when the tool can give its final message) and .lane\worker.exit.
#>
#Requires -Version 7.4
param([string]$SpecFile)
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$spec = Get-Content -Raw -LiteralPath $SpecFile | ConvertFrom-Json
$me = Get-Process -Id $PID

function Write-PidFile([string[]]$Lines) {
    $text = ($Lines -join "`n") + "`n"
    for ($i = 0; $i -lt 20; $i++) {
        try { [IO.File]::WriteAllText($spec.pidFile, $text, $utf8); return } catch { Start-Sleep -Milliseconds 100 }
    }
}

$out = [IO.FileStream]::new($spec.log, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1)
$err = [IO.FileStream]::new($spec.errLog, [IO.FileMode]::Create, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite, 1)
function Write-ErrLine([string]$Text) {
    $b = $utf8.GetBytes("[worker-host $(Get-Date -Format 'HH:mm:ss')] $Text`n")
    $err.Write($b, 0, $b.Length)
}

$started = $me.StartTime.ToString('o')
$code = -1
try {
    $psi = [Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $spec.file
    foreach ($a in @($spec.args)) { $psi.ArgumentList.Add([string]$a) }
    $psi.WorkingDirectory = $spec.lane
    $psi.UseShellExecute = $false
    # The tool shares this host's hidden console, so the commands it runs open
    # no windows of their own on the owner's screen.
    $psi.CreateNoWindow = $false
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    foreach ($n in @($psi.Environment.Keys)) { if ($n -match $spec.drop) { [void]$psi.Environment.Remove($n) } }
    foreach ($p in $spec.env.PSObject.Properties) { $psi.Environment[$p.Name] = [string]$p.Value }

    Write-ErrLine "start: $($spec.display)"
    $proc = [Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Close()
    $toolStarted = try { $proc.StartTime.ToString('o') } catch { '' }
    Write-PidFile @("$PID", "started=$started", 'state=running', "tool=$($spec.tool)", "toolpid=$($proc.Id)", "toolstarted=$toolStarted")

    $copyOut = $proc.StandardOutput.BaseStream.CopyToAsync($out)
    $copyErr = $proc.StandardError.BaseStream.CopyToAsync($err)
    $proc.WaitForExit()
    [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($copyOut, $copyErr))
    $code = $proc.ExitCode
    Write-ErrLine "end: exit $code"
}
catch {
    Write-ErrLine "failed: $($_.Exception.Message)"
    $out.Dispose(); $err.Dispose()
    Write-PidFile @("$PID", "started=$started", 'state=failed', "tool=$($spec.tool)")
    exit 1
}
$out.Dispose()

# The final message, when the tool can give it alone.
try {
    switch ($spec.reportMode) {
        'claude-result' {
            $lines = [IO.File]::ReadAllLines($spec.log)
            for ($i = $lines.Count - 1; $i -ge 0; $i--) {
                if ($lines[$i] -notmatch '"type"\s*:\s*"result"') { continue }
                $evt = $lines[$i] | ConvertFrom-Json
                if ($evt.type -eq 'result' -and $evt.PSObject.Properties['result']) {
                    [IO.File]::WriteAllText($spec.report, [string]$evt.result, $utf8)
                    break
                }
            }
        }
        'stdout' { Copy-Item -LiteralPath $spec.log -Destination $spec.report -Force }
    }
    if ($spec.reportMode -ne 'none' -and -not (Test-Path -LiteralPath $spec.report)) { Write-ErrLine 'no final message was found for report.md' }
}
catch { Write-ErrLine "report: $($_.Exception.Message)" }
$err.Dispose()

$ended = (Get-Date).ToString('o')
[IO.File]::WriteAllText($spec.exitFile, "exit=$code`nended=$ended`n", $utf8)
Write-PidFile @("$PID", "started=$started", 'state=exited', "tool=$($spec.tool)", "exit=$code", "ended=$ended")
exit 0
