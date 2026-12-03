<#
.SYNOPSIS
Starts one headless worker in a lane, with no window and no prompts; refuses when the lane already has a live worker.

.DESCRIPTION
Starts the tool in the lane's folder with the one-line prompt
  Read .lane/rules.md, then .lane/brief.md, and carry out the brief from start to finish. Finish with the report the rules ask for.
with CARGO_TARGET_DIR set to the main tree's target folder and TEMP/TMP set to the
lane's .lane\tmp. The tool runs under a small hidden host (worker-host.ps1) that:
  - writes the tool's output to .lane\worker.log and its error output to .lane\worker.err.log,
  - keeps .lane\worker.pid (line 1: the host's process id; then started, state, tool, toolpid),
  - writes the final message to .lane\report.md when the tool can give it alone,
  - writes .lane\worker.exit (exit code and time) when the tool ends.
Outputs of an earlier run are moved to .lane\runs\<time>\ first.

The worker does not inherit the starting Claude Code session's variables (CLAUDECODE,
CLAUDE_CODE_SESSION_ID, ...) nor ANTHROPIC_API_KEY, OPENAI_API_KEY or XAI_API_KEY, so it
runs on the tool's signed-in subscription, never on metered API billing.

Each tool's headless mode (read from its own --help on this machine, 2026-12-03):
  claude    claude -p <line> --model <m> --permission-mode acceptEdits
            --allowedTools Read,Edit,Write,Glob,Grep,Bash,PowerShell --permission-prompts none
            --output-format stream-json --verbose --name lane-<Name>
            (folder: started in the lane; model default opus; report: the final "result" event)
  grok      grok -p <line> --cwd <lane> --always-approve --output-format plain [-m <m>]
            (report: what it prints, which -p says is the response)
  codex     codex exec -C <lane> -s workspace-write --add-dir <main>\target -o .lane\report.md [-m <m>] <line>
            (exec never asks; edits and commands run in codex's workspace-write sandbox)
  opencode  opencode run --dir <lane> --auto [-m provider/model] <line>
            (no way to print the final message alone: no report.md, read worker.log)
None of them has been started for real by these scripts' author: only the stand-in.

Refuses (exit 2) when the lane has a live worker, lacks .lane\rules.md, .lane\brief.md or
its .cargo\config.toml, or is not on branch lane/<Name>. Two starts at the same moment
cannot both pass: .lane\worker.lock is held open, unshared, for the whole start.
Exit 1 on errors.

To stop a worker: taskkill /T /F /PID <the pid run.ps1 printed> (ends the host and the tool).

.PARAMETER Name
The lane.

.PARAMETER Tool
claude, grok, opencode or codex.

.PARAMETER Model
The model id, passed to the tool's model option. For claude the default is opus.

.PARAMETER DryRun
Start a stand-in (tools/lane/stand-in.ps1: prints the command it stands for, its folder
and environment, waits, prints a last line) instead of the tool. Everything else is real:
the lock, the host, the logs, the pid file, the report.

.PARAMETER DryRunSeconds
How long the stand-in waits. Default 20.

.PARAMETER Root
The main tree. Default: the main working tree of the repository this script is in.

.EXAMPLE
pwsh tools/lane/run.ps1 -Name convert -Tool claude

.EXAMPLE
pwsh tools/lane/run.ps1 -Name convert -Tool grok -Model grok-4 -DryRun
#>
#Requires -Version 7.4
[CmdletBinding()]
param(
    [string]$Name,
    [string]$Tool,
    [string]$Model,
    [switch]$DryRun,
    [int]$DryRunSeconds = 20,
    [string]$Root
)
. (Join-Path $PSScriptRoot 'lib.ps1')

Invoke-Main {
    Assert-LaneName $Name
    if (-not $Tool) { Stop-Failed 'name the tool: -Tool claude|grok|opencode|codex' }
    if (@('claude', 'grok', 'opencode', 'codex') -cnotcontains $Tool) { Stop-Failed "unknown tool '$Tool' (claude, grok, opencode, codex)" }
    if ($Model -and $Model -notmatch '^[A-Za-z0-9._:/@\[\]-]+$') { Stop-Failed "unexpected characters in -Model: $Model" }
    if ($DryRunSeconds -lt 0 -or $DryRunSeconds -gt 3600) { Stop-Failed '-DryRunSeconds is 0 to 3600' }

    $root = Resolve-Root $Root
    $lane = (Get-ExistingLane $root $Name).Path
    $dot = Join-Path $lane '.lane'
    foreach ($f in 'rules.md', 'brief.md') {
        if (-not (Test-Path -LiteralPath (Join-Path $dot $f) -PathType Leaf)) { Stop-Refused "the lane has no .lane\$f (make lanes with tools/lane/new.ps1)" }
    }
    $units = Get-LaneCodegenUnits $lane
    if (-not $units) { Stop-Refused "the lane has no .cargo\config.toml with codegen-units: without it, its build can silently use another lane's code" }
    $info = Read-WorkerInfo $lane
    if (Test-WorkerAlive $info) {
        $what = if ($info.Tool) { $info.Tool } else { 'starting' }
        Stop-Refused "lane '$Name' already has a live worker ($what, pid $($info.Pid)); one worker per lane"
    }

    $target = Join-Path $root 'target'
    $tmp = Join-Path $dot 'tmp'
    $report = Join-Path $dot 'report.md'
    $model = $Model
    if ($Tool -eq 'claude' -and -not $model) { $model = 'opus' }

    switch ($Tool) {
        'claude' {
            $toolArgs = @('-p', $LanePrompt, '--model', $model, '--permission-mode', 'acceptEdits',
                '--allowedTools', 'Read,Edit,Write,Glob,Grep,Bash,PowerShell', '--permission-prompts', 'none',
                '--output-format', 'stream-json', '--verbose', '--name', "lane-$Name")
            $reportMode = 'claude-result'
        }
        'grok' {
            $toolArgs = @('-p', $LanePrompt, '--cwd', $lane, '--always-approve', '--output-format', 'plain')
            if ($model) { $toolArgs += @('-m', $model) }
            $reportMode = 'stdout'
        }
        'codex' {
            $toolArgs = @('exec', '-C', $lane, '-s', 'workspace-write', '--add-dir', $target, '-o', $report)
            if ($model) { $toolArgs += @('-m', $model) }
            $toolArgs += $LanePrompt
            $reportMode = 'file'
        }
        'opencode' {
            $toolArgs = @('run', '--dir', $lane, '--auto')
            if ($model) { $toolArgs += @('-m', $model) }
            $toolArgs += $LanePrompt
            $reportMode = 'none'
        }
    }
    $cmd = Resolve-ToolCommand $Tool
    if (-not $cmd) { Stop-Failed "$Tool is not installed here (no program for it on PATH)" }
    $display = "$Tool " + (Join-CommandLine $toolArgs)

    $pwsh = (Get-Process -Id $PID).Path
    if ($DryRun) {
        $file = $pwsh
        $args2 = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'stand-in.ps1'),
            '-Seconds', "$DryRunSeconds", '-Tool', $Tool, '-Command', (Join-CommandLine (@($cmd.File) + @($cmd.Pre) + $toolArgs)), '-ReportFile', $report)
    }
    else {
        $file = $cmd.File
        $args2 = @($cmd.Pre) + $toolArgs
    }

    $pidFile = Join-Path $dot 'worker.pid'
    $specFile = Join-Path $dot 'worker.json'
    $spec = [ordered]@{
        lane = $lane; name = $Name; tool = $Tool; model = $model; dryRun = [bool]$DryRun
        file = $file; args = @($args2); display = $display
        env = [ordered]@{ CARGO_TARGET_DIR = $target; TEMP = $tmp; TMP = $tmp }
        drop = $WorkerEnvDrop
        log = Join-Path $dot 'worker.log'; errLog = Join-Path $dot 'worker.err.log'
        report = $report; reportMode = $reportMode
        pidFile = $pidFile; exitFile = Join-Path $dot 'worker.exit'
    }

    # One start at a time per lane: a lock file held open (no sharing) until
    # this script ends; the system lets go of it however the script ends.
    $lockFile = Join-Path $dot 'worker.lock'
    try { $lock = [IO.FileStream]::new($lockFile, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None, 1, [IO.FileOptions]::DeleteOnClose) }
    catch { Stop-Refused "another start in lane '$Name' is under way" }
    try {
        # Checked again under the lock: another start may have just finished.
        $info = Read-WorkerInfo $lane
        if (Test-WorkerAlive $info) { Stop-Refused "lane '$Name' already has a live worker ($($info.Tool), pid $($info.Pid)); one worker per lane" }

        # Earlier outputs are kept, not overwritten.
        $old = @('worker.log', 'worker.err.log', 'report.md', 'worker.exit', 'worker.json', 'worker.pid' |
            ForEach-Object { Join-Path $dot $_ } | Where-Object { Test-Path -LiteralPath $_ })
        if ($old.Count -gt 0) {
            $runs = Join-Path $dot ('runs\' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
            New-Item -ItemType Directory -Force -Path $runs | Out-Null
            foreach ($f in $old) { Move-Item -LiteralPath $f -Destination $runs }
            "earlier run moved to $runs"
        }
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null

        try {
            [IO.File]::WriteAllText($specFile, ($spec | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
            $hostArgs = Join-CommandLine @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'worker-host.ps1'), '-SpecFile', $specFile)
            $h = Start-Process -FilePath $pwsh -ArgumentList $hostArgs -WorkingDirectory $lane -WindowStyle Hidden -PassThru
        }
        catch { Stop-Failed "could not start the worker's host: $($_.Exception.Message)" }

        # The pid file names the host at once (unless the host was quicker), so
        # the lane counts as busy even if this script is stopped now.
        try {
            $pf = [IO.File]::Open($pidFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
            try {
                $bytes = [Text.UTF8Encoding]::new($false).GetBytes("$($h.Id)`nstarted=$($h.StartTime.ToString('o'))`nstate=starting`n")
                $pf.Write($bytes, 0, $bytes.Length)
            }
            finally { $pf.Dispose() }
        }
        catch { }

        # Wait until the host has started the tool.
        $deadline = (Get-Date).AddSeconds(30)
        $now = $null
        while ((Get-Date) -lt $deadline) {
            $now = Read-WorkerInfo $lane
            if ($now -and $now.Pid -eq $h.Id -and $now.State -ne 'starting') { break }
            if ($h.HasExited) { break }
            Start-Sleep -Milliseconds 200
        }
        $now = Read-WorkerInfo $lane
        if (-not $now -or $now.Pid -ne $h.Id -or $now.State -eq 'failed' -or $now.ToolPid -le 0) {
            $tail = ''
            if (Test-Path -LiteralPath $spec.errLog) { $tail = (Get-Content -LiteralPath $spec.errLog -Tail 8) -join "`n" }
            Stop-Failed "the worker did not start$(if (-not $h.HasExited) { " (its host, pid $($h.Id), still runs)" }). $tail"
        }
    }
    finally { $lock.Dispose() }

    $standIn = if ($DryRun) { " (stand-in, $DryRunSeconds s: no real worker)" } else { '' }
    "lane     $Name ($lane)"
    "tool     $Tool$(if ($model) { " ($model)" })$standIn"
    "program  $($cmd.Via)"
    "command  $display"
    "env      CARGO_TARGET_DIR=$target; TEMP and TMP=$tmp"
    "pid      $($h.Id) (host), $($now.ToolPid) ($(if ($DryRun) { 'stand-in' } else { $Tool }))"
    "log      $($spec.log) (errors: worker.err.log)"
    switch ($reportMode) {
        'none' { "report   none: $Tool cannot print its final message alone; read worker.log" }
        default { "report   $report (when it ends)" }
    }
    "watch    Get-Content -Wait -LiteralPath $(ConvertTo-CommandArg $spec.log)"
    "stop     taskkill /T /F /PID $($h.Id)"
}
