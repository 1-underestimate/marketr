# Helpers shared by tools/lane/*.ps1 and tools/dev/*.ps1 (docs/map/build.md,
# sections 5 and 6). Dot-source it; nothing here changes anything by itself.
#
#   . (Join-Path $PSScriptRoot 'lib.ps1')            # from tools/lane
#   . (Join-Path $PSScriptRoot '..\lane\lib.ps1')    # from tools/dev
#
# Exit codes of every script that uses Invoke-Main: 0 done, 1 failed,
# 2 refused (a safety check said no; nothing was changed).

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false

# The one line every worker gets (docs/map/lanes.md, section 5).
$script:LanePrompt = 'Read .lane/rules.md, then .lane/brief.md, and carry out the brief from start to finish. Finish with the report the rules ask for.'

# Environment variables a worker must not inherit from the shell that starts
# it: the starting Claude Code session's own (a nested `claude` would think it
# runs inside it), and keys that would switch a tool to pay-per-use billing
# instead of the signed-in subscription (global rule: no metered use).
$script:WorkerEnvDrop = '^(CLAUDECODE|CLAUDE_PID|CLAUDE_CODE_(SESSION_ID|SESSION_ATTENDED|ENTRYPOINT|SSE_PORT|CHILD_[A-Z_]+|MESSAGING_[A-Z_]+)|ANTHROPIC_API_KEY|OPENAI_API_KEY|XAI_API_KEY)$'

function Write-Note([string]$Text) { [Console]::Error.WriteLine($Text) }

# Stops the script: something went wrong.
function Stop-Failed([string]$Text) {
    Write-Note "error: $Text"
    exit 1
}

# Stops the script: a safety check refused; nothing was changed.
function Stop-Refused([string]$Text) {
    Write-Note "refused: $Text"
    exit 2
}

# Runs the body of a script: UTF-8 for what git prints, every unexpected
# error turned into a message and exit code 1.
function Invoke-Main([scriptblock]$Body) {
    $saved = $null
    try { $saved = [Console]::OutputEncoding; [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { $saved = $null }
    try {
        & $Body
    }
    catch {
        Write-Note "error: $($_.Exception.Message)"
        exit 1
    }
    finally {
        if ($saved) { try { [Console]::OutputEncoding = $saved } catch { } }
    }
}

function ConvertTo-FullPath([string]$Path) {
    $full = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    $full = [IO.Path]::GetFullPath($full).Replace('/', '\')
    if ($full.Length -gt 3) { $full = $full.TrimEnd('\') }
    $full
}

function Test-SamePath([string]$A, [string]$B) {
    [string]::Equals((ConvertTo-FullPath $A), (ConvertTo-FullPath $B), [StringComparison]::OrdinalIgnoreCase)
}

# True when $Path is $Parent or inside it.
function Test-InsidePath([string]$Path, [string]$Parent) {
    $p = ConvertTo-FullPath $Path
    $q = ConvertTo-FullPath $Parent
    $p.Equals($q, [StringComparison]::OrdinalIgnoreCase) -or $p.StartsWith($q + '\', [StringComparison]::OrdinalIgnoreCase)
}

# Runs git with an argument array. Returns Code, Out (lines), Err (text).
function Invoke-Git([string[]]$Arguments, [switch]$AllowFail) {
    $errFile = [IO.Path]::GetTempFileName()
    try {
        $out = & git -c core.quotepath=false @Arguments 2> $errFile
        $code = $LASTEXITCODE
        $err = [IO.File]::ReadAllText($errFile)
    }
    finally { Remove-Item -LiteralPath $errFile -Force -ErrorAction SilentlyContinue }
    $lines = @($out | ForEach-Object { [string]$_ })
    if ($code -ne 0 -and -not $AllowFail) {
        throw "git $($Arguments -join ' ') failed (exit $code): $($err.Trim())"
    }
    [pscustomobject]@{ Code = $code; Out = $lines; Err = $err.Trim() }
}

# The main tree: the folder that holds .worktrees\, target\ and docs\map\.
# By default the main working tree of the repository these scripts are in
# (also when they are run from a lane's copy); -Root names another one.
function Resolve-Root([string]$Root) {
    if ($Root) {
        $full = ConvertTo-FullPath $Root
        if (-not (Test-Path -LiteralPath $full -PathType Container)) { Stop-Failed "root folder not found: $full" }
        $top = Invoke-Git @('-C', $full, 'rev-parse', '--show-toplevel') -AllowFail
        if ($top.Code -ne 0 -or -not (Test-SamePath $top.Out[0] $full)) { Stop-Failed "not the top of a git working tree: $full" }
        return $full
    }
    $common = Invoke-Git @('-C', $PSScriptRoot, 'rev-parse', '--path-format=absolute', '--git-common-dir') -AllowFail
    if ($common.Code -ne 0) { Stop-Failed "these scripts are not inside a git repository ($PSScriptRoot)" }
    Split-Path -Parent (ConvertTo-FullPath $common.Out[0])
}

function Get-GitCommonDir([string]$Root) {
    ConvertTo-FullPath (Invoke-Git @('-C', $Root, 'rev-parse', '--path-format=absolute', '--git-common-dir')).Out[0]
}

function Assert-LaneName([string]$Name) {
    if (-not $Name) { Stop-Failed 'name the lane: -Name <lane>' }
    if ($Name -cnotmatch '^[a-z0-9][a-z0-9-]{0,39}$') {
        Stop-Failed "a lane name is lower-case letters, digits and '-', at most 40 characters: '$Name'"
    }
}

function Get-LanePath([string]$Root, [string]$Name) { Join-Path $Root ".worktrees\$Name" }

# Every worktree git knows: Path, Head, Branch ('' when detached), Prunable.
function Get-Worktrees([string]$Root) {
    $r = Invoke-Git @('-C', $Root, 'worktree', 'list', '--porcelain')
    $list = [Collections.Generic.List[object]]::new()
    $cur = $null
    foreach ($line in @($r.Out) + @('')) {
        if ($line -eq '') {
            if ($cur) { $list.Add([pscustomobject]$cur); $cur = $null }
            continue
        }
        $parts = $line -split ' ', 2
        $key = $parts[0]
        $value = if ($parts.Count -gt 1) { $parts[1] } else { '' }
        switch ($key) {
            'worktree' { $cur = [ordered]@{ Path = (ConvertTo-FullPath $value); Head = ''; Branch = ''; Prunable = $false } }
            'HEAD' { if ($cur) { $cur.Head = $value } }
            'branch' { if ($cur) { $cur.Branch = $value -replace '^refs/heads/', '' } }
            'prunable' { if ($cur) { $cur.Prunable = $true } }
        }
    }
    $list
}

# The worktree registered at the lane's folder, or $null.
function Get-LaneWorktree([string]$Root, [string]$Name) {
    $path = Get-LanePath $Root $Name
    foreach ($w in Get-Worktrees $Root) { if (Test-SamePath $w.Path $path) { return $w } }
    $null
}

# A lane that must exist: its folder, registered with git, on lane/<name>.
function Get-ExistingLane([string]$Root, [string]$Name) {
    $path = Get-LanePath $Root $Name
    $wt = Get-LaneWorktree $Root $Name
    if (-not $wt) { Stop-Failed "no lane '$Name' (no worktree at $path)" }
    if (-not (Test-Path -LiteralPath $path -PathType Container)) { Stop-Failed "lane '$Name' is registered but its folder is gone: $path (git worktree prune)" }
    if ($wt.Branch -ne "lane/$Name") {
        $on = if ($wt.Branch) { $wt.Branch } else { 'a detached HEAD' }
        Stop-Refused "lane '$Name' is on $on, not lane/$Name"
    }
    $wt
}

# --- The worker's pid file (.lane\worker.pid) --------------------------------
# Line 1: the process id of the worker's host (tools/lane/worker-host.ps1).
# Then key=value lines: started, state (starting|running|exited|failed),
# tool, toolpid, toolstarted, exit.

function Read-WorkerInfo([string]$LanePath) {
    $file = Join-Path $LanePath '.lane\worker.pid'
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { return $null }
    $lines = @()
    try { $lines = @([IO.File]::ReadAllLines($file)) } catch { $lines = @() }
    $info = [ordered]@{ File = $file; Pid = 0; Started = ''; State = ''; Tool = ''; ToolPid = 0; ToolStarted = ''; Exit = ''; Written = (Get-Item -LiteralPath $file).LastWriteTime }
    $n = 0
    if ($lines.Count -gt 0 -and [int]::TryParse($lines[0].Trim(), [ref]$n)) { $info.Pid = $n }
    foreach ($line in ($lines | Select-Object -Skip 1)) {
        $kv = $line -split '=', 2
        if ($kv.Count -ne 2) { continue }
        $v = $kv[1].Trim()
        switch ($kv[0].Trim()) {
            'started' { $info.Started = $v }
            'state' { $info.State = $v }
            'tool' { $info.Tool = $v }
            'toolpid' { if ([int]::TryParse($v, [ref]$n)) { $info.ToolPid = $n } }
            'toolstarted' { $info.ToolStarted = $v }
            'exit' { $info.Exit = $v }
        }
    }
    [pscustomobject]$info
}

# A process with that id runs and (when known) started at that time, so a
# reused id does not count.
function Test-ProcessAlive([int]$Id, [string]$Started) {
    if ($Id -le 0) { return $false }
    $p = Get-Process -Id $Id -ErrorAction SilentlyContinue
    if (-not $p) { return $false }
    if (-not $Started) { return $true }
    try {
        $want = [datetime]::Parse($Started, [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::RoundtripKind)
        $have = $p.StartTime
    }
    catch { return $true }
    [math]::Abs(($have.ToUniversalTime() - $want.ToUniversalTime()).TotalSeconds) -lt 2
}

function Test-WorkerAlive($Info) {
    if (-not $Info) { return $false }
    (Test-ProcessAlive $Info.Pid $Info.Started) -or (Test-ProcessAlive $Info.ToolPid $Info.ToolStarted)
}

function Get-WorkerSummary([string]$LanePath) {
    $info = Read-WorkerInfo $LanePath
    if (-not $info) { return '-' }
    if (Test-WorkerAlive $info) {
        $what = if ($info.Tool) { $info.Tool } else { 'starting' }
        return "alive ($what, pid $($info.Pid))"
    }
    if ($info.State -eq 'exited') { return "exited ($($info.Exit))" }
    if ($info.State -eq 'failed') { return 'failed to start' }
    'gone'
}

# Processes whose program file is inside the folder (an app copy run from
# .lane\, a tool installed there).
function Get-ProcessesInside([string]$Folder) {
    $found = @()
    foreach ($p in Get-Process) {
        $path = $null
        try { $path = $p.Path } catch { $path = $null }
        if ($path -and (Test-InsidePath $path $Folder)) { $found += $p }
    }
    $found
}

# --- Sizes ------------------------------------------------------------------

function Get-FolderBytes([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return [long]0 }
    $o = [IO.EnumerationOptions]::new()
    $o.RecurseSubdirectories = $true
    $o.IgnoreInaccessible = $true
    $o.AttributesToSkip = [IO.FileAttributes]::ReparsePoint
    $sum = [long]0
    foreach ($f in [IO.DirectoryInfo]::new($Path).EnumerateFiles('*', $o)) { $sum += $f.Length }
    $sum
}

function Format-Bytes([long]$Bytes) {
    if ($Bytes -ge 1GB) { return '{0:N1} GB' -f ($Bytes / 1GB) }
    if ($Bytes -ge 1MB) { return '{0:N0} MB' -f ($Bytes / 1MB) }
    if ($Bytes -ge 1KB) { return '{0:N0} KB' -f ($Bytes / 1KB) }
    "$Bytes B"
}

function Get-DriveLine([string]$Path) {
    $d = [IO.DriveInfo]::new([IO.Path]::GetPathRoot((ConvertTo-FullPath $Path)))
    "free on $($d.Name.TrimEnd('\').TrimEnd(':')): $(Format-Bytes $d.AvailableFreeSpace) of $(Format-Bytes $d.TotalSize)"
}

# --- Lane set-up --------------------------------------------------------------

# Makes sure the repository's info/exclude keeps the lane folders out of git.
# Returns the lines it added.
function Confirm-GitExclude([string]$Root) {
    $file = Join-Path (Get-GitCommonDir $Root) 'info\exclude'
    $dir = Split-Path -Parent $file
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $text = if (Test-Path -LiteralPath $file) { [IO.File]::ReadAllText($file) } else { '' }
    $have = @($text -split "`r?`n" | ForEach-Object { $_.Trim() })
    $added = @('.worktrees/', '.lane/', '.cargo/' | Where-Object { $have -notcontains $_ })
    if ($added.Count -gt 0) {
        $add = ''
        if ($text.Length -gt 0 -and -not $text.EndsWith("`n")) { $add += "`n" }
        $add += ($added -join "`n") + "`n"
        [IO.File]::AppendAllText($file, $add, [Text.UTF8Encoding]::new($false))
    }
    $added
}

# codegen-units values the .cargo\config.toml of every worktree (and every
# folder under .worktrees\, registered or not) already uses: value -> folder.
function Get-UsedCodegenUnits([string]$Root) {
    $dirs = [Collections.Generic.List[string]]::new()
    $dirs.Add($Root)
    foreach ($w in Get-Worktrees $Root) { $dirs.Add($w.Path) }
    $wt = Join-Path $Root '.worktrees'
    if (Test-Path -LiteralPath $wt) { foreach ($d in Get-ChildItem -LiteralPath $wt -Directory -Force) { $dirs.Add($d.FullName) } }
    $used = @{}
    foreach ($d in ($dirs | Sort-Object -Unique)) {
        $cfg = Join-Path $d '.cargo\config.toml'
        if (-not (Test-Path -LiteralPath $cfg -PathType Leaf)) { continue }
        foreach ($m in [regex]::Matches([IO.File]::ReadAllText($cfg), 'codegen-units\s*=\s*(\d+)')) {
            $used[[int]$m.Groups[1].Value] = $d
        }
    }
    $used
}

function Get-LaneCodegenUnits([string]$LanePath) {
    $cfg = Join-Path $LanePath '.cargo\config.toml'
    if (-not (Test-Path -LiteralPath $cfg -PathType Leaf)) { return $null }
    $m = [regex]::Match([IO.File]::ReadAllText($cfg), 'codegen-units\s*=\s*(\d+)')
    if ($m.Success) { [int]$m.Groups[1].Value } else { $null }
}

# --- Cargo's output, cut down to what a reader needs ----------------------------
# Keeps: test result lines (with the test binary they belong to), failed tests,
# panics, warnings and errors with their location (each once), and a single
# line when the shared target folder is locked by another build.

# The folder cargo runs in: the main tree, or a lane, which must have its own
# cargo setting (cargo reads .cargo\config.toml from the folder it runs in).
function Resolve-BuildFolder([string]$Root, [string]$Lane) {
    if (-not $Lane) { return $Root }
    Assert-LaneName $Lane
    $dir = (Get-ExistingLane $Root $Lane).Path
    if (-not (Get-LaneCodegenUnits $dir)) {
        Stop-Refused "lane '$Lane' has no .cargo\config.toml with codegen-units: without it, its build can silently use another lane's code"
    }
    $dir
}

function New-CargoOutputState {
    @{ Pending = $null; Unit = ''; Waited = $false; AfterPanic = $false; Seen = [Collections.Generic.HashSet[string]]::new(); Warnings = 0; Errors = 0 }
}

function Complete-CargoPending($State, [string]$Location) {
    $msg = $State.Pending
    $State.Pending = $null
    if (-not $msg) { return }
    if (-not $State.Seen.Add("$msg|$Location")) { return }
    if ($Location) {
        if ($msg -like 'warning*') { $State.Warnings++ } else { $State.Errors++ }
    }
    "   $msg"
    if ($Location) { "      --> $Location" }
}

function Select-CargoLine($State, [string]$Line, [switch]$Progress) {
    if ($State.Pending) {
        if ($Line -match '^\s+--> (.+)$') { Complete-CargoPending $State $Matches[1]; return }
        Complete-CargoPending $State $null
    }
    if ($State.AfterPanic) {
        if ($Line.Trim()) { "      $($Line.Trim())"; $State.AfterPanic = $false }
        return
    }
    if ($Line -match '^\s*Blocking waiting for file lock') {
        if (-not $State.Waited) { $State.Waited = $true; '   (waiting: another build holds the target folder)' }
        return
    }
    if ($Line -match '^(warning|error)(\[\w+\])?: ') { $State.Pending = $Line; return }
    if ($Line -match '^\s*Running (?:unittests )?(.+?) \(') { $State.Unit = $Matches[1]; return }
    if ($Line -match '^\s*Doc-tests (\S+)') { $State.Unit = "doc-tests $($Matches[1])"; return }
    if ($Line -match '^test result: ') { "   [$($State.Unit)] $Line"; return }
    if ($Line -match '^test .+ \.\.\. FAILED$') { "   $Line"; return }
    if ($Line -match 'panicked at') { "   $($Line.Trim())"; $State.AfterPanic = $true; return }
    if ($Progress -and $Line -match '^\s*(Compiling (app|app-core|web-pane) v|Finished )') { "   $($Line.Trim())" }
}

# --- Command lines --------------------------------------------------------------

# Quotes one argument the way Windows programs split their command line.
function ConvertTo-CommandArg([string]$Arg) {
    if ($Arg -eq '') { return '""' }
    if ($Arg -notmatch '[\s"]') { return $Arg }
    $sb = [Text.StringBuilder]::new()
    [void]$sb.Append('"')
    $slashes = 0
    foreach ($c in $Arg.ToCharArray()) {
        if ($c -eq [char]92) { $slashes++; continue }
        if ($c -eq [char]34) {
            [void]$sb.Append([char]92, 2 * $slashes + 1)
            [void]$sb.Append([char]34)
            $slashes = 0
            continue
        }
        if ($slashes -gt 0) { [void]$sb.Append([char]92, $slashes); $slashes = 0 }
        [void]$sb.Append($c)
    }
    [void]$sb.Append([char]92, 2 * $slashes)
    [void]$sb.Append('"')
    $sb.ToString()
}

function Join-CommandLine([string[]]$Arguments) {
    ($Arguments | ForEach-Object { ConvertTo-CommandArg $_ }) -join ' '
}

# Finds the program behind a command name. npm installs a .cmd shim; the
# program it calls is started directly so arguments are passed exactly.
# Returns File, Pre (arguments before the tool's own), Via; or $null.
function Resolve-ToolCommand([string]$Name) {
    $apps = @(Get-Command $Name -CommandType Application -All -ErrorAction SilentlyContinue | Where-Object { $_.Source })
    $exe = @($apps | Where-Object { $_.Source -match '\.exe$' })
    if ($exe.Count -gt 0) { return [pscustomobject]@{ File = $exe[0].Source; Pre = @(); Via = $exe[0].Source } }
    $shims = @($apps | Where-Object { $_.Source -match '\.(cmd|bat)$' })
    foreach ($shim in $shims) {
        $text = [IO.File]::ReadAllText($shim.Source)
        $dir = Split-Path -Parent $shim.Source
        $m = [regex]::Match($text, '"%dp0%\\([^"%]+\.exe)"')
        if ($m.Success) {
            $target = Join-Path $dir $m.Groups[1].Value
            if (Test-Path -LiteralPath $target -PathType Leaf) { return [pscustomobject]@{ File = $target; Pre = @(); Via = "$($shim.Source) -> $target" } }
        }
        $m = [regex]::Match($text, '"%dp0%\\([^"%]+\.js)"')
        if ($m.Success) {
            $script = Join-Path $dir $m.Groups[1].Value
            $node = Join-Path $dir 'node.exe'
            if (-not (Test-Path -LiteralPath $node -PathType Leaf)) {
                $n = @(Get-Command node -CommandType Application -ErrorAction SilentlyContinue | Where-Object { $_.Source -match '\.exe$' })
                $node = if ($n.Count -gt 0) { $n[0].Source } else { $null }
            }
            if ($node -and (Test-Path -LiteralPath $script -PathType Leaf)) {
                return [pscustomobject]@{ File = $node; Pre = @($script); Via = "$($shim.Source) -> node $script" }
            }
        }
    }
    $null
}
