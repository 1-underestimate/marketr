<#
.SYNOPSIS
Internal: what run.ps1 -DryRun starts instead of a real worker.

.DESCRIPTION
Prints the command it stands for, its folder and the environment the worker would get
(without any secret value), waits, prints a last line and a line on the error output,
and hands over a final message the way the tool does: claude as a "result" event,
codex in the -ReportFile, grok as its printed output, opencode not at all.
#>
param([int]$Seconds = 20, [string]$Tool = '', [string]$Command = '', [string]$ReportFile = '')
"stand-in for $Tool (no real worker is started)"
"would run: $Command"
"folder: $((Get-Location).Path)"
"CARGO_TARGET_DIR=$env:CARGO_TARGET_DIR"
"TEMP=$env:TEMP"
"TMP=$env:TMP"
$session = @(Get-ChildItem env: | Where-Object { $_.Name -match '^(CLAUDECODE|CLAUDE_PID|CLAUDE_CODE_SESSION_ID)$' } | ForEach-Object Name)
"starting session's variables passed on: $(if ($session) { $session -join ', ' } else { 'none' })"
$keys = @('ANTHROPIC_API_KEY', 'OPENAI_API_KEY', 'XAI_API_KEY' | Where-Object { Test-Path "env:$_" })
"API keys passed on: $(if ($keys) { $keys -join ', ' } else { 'none' })"
Start-Sleep -Seconds $Seconds
"stand-in done after $Seconds s"
[Console]::Error.WriteLine('stand-in: a line on the error output')
$final = "stand-in report for ${Tool}: finished after $Seconds s"
switch ($Tool) {
    'claude' { [ordered]@{ type = 'result'; subtype = 'success'; is_error = $false; result = $final } | ConvertTo-Json -Compress }
    'codex' { if ($ReportFile) { [IO.File]::WriteAllText($ReportFile, $final + "`n") } }
}
exit 0
