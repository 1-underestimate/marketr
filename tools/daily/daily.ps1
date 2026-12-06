<#
.SYNOPSIS
  The nightly routine: work one small GitHub issue labelled `daily`, and release it
  to main when the checks pass.

.DESCRIPTION
  1. Gives up quietly (and logs why) when the main tree is not clean, not level with
     origin/main, or another release is under way.
  2. Picks the oldest open issue labelled `daily` and not `daily-failed`.
  3. Makes a lane for it (tools/lane/new.ps1) with a brief built from the issue and
     the rules below, and runs one headless opencode worker on a free model
     (tools/lane/run.ps1), for at most -WorkerMinutes.
  4. Accepts the result only when: something changed; no Cargo manifest or lock file
     changed; the change is at most -MaxLines lines; tests and check pass
     (tools/dev/check.ps1).
  5. Accepted: commits on the lane ("... (fixes #N)"), raises the version, fast-forwards
     main, tags, pushes main and the tag. GitHub closes the issue from the message.
     Not accepted: pushes the lane's branch, comments on the issue with the reason,
     labels it `daily-failed`.
  It never touches target\debug\app-live.exe, never force-pushes, never rewrites history.
  The log of each night is target\daily\<date>.log.

.PARAMETER DryRun
  Pick the issue and print what would happen; change nothing.

.EXAMPLE
  pwsh tools/daily/daily.ps1 -DryRun
#>
[CmdletBinding()]
param(
    [switch]$DryRun,
    [int]$WorkerMinutes = 75,
    [int]$MaxLines = 400,
    [string[]]$Models = @('opencode/big-pickle', 'opencode/deepseek-v4.1-flash-free'),
    [string]$Repo = '1-underestimate/marketr'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot)
Set-Location $root
$stamp = Get-Date -Format 'yyyy-MM-dd'
$logDir = Join-Path $root 'target\daily'
New-Item -ItemType Directory -Force $logDir | Out-Null
$log = Join-Path $logDir "$stamp.log"
function Say([string]$text) { $line = "[{0:HH:mm:ss}] {1}" -f (Get-Date), $text; $line; Add-Content -LiteralPath $log -Value $line -Encoding utf8 }
function GitOk { $out = & git @args 2>&1; if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' '): $out" }; $out }

# TEMP inside a repository breaks one app-core test; keep it outside.
$env:TEMP = Join-Path $env:LOCALAPPDATA 'Temp'; $env:TMP = $env:TEMP

Say "daily routine starts$(if ($DryRun) { ' (dry run)' })"

# 1. The main tree must be clean and level with origin.
GitOk fetch origin -q | Out-Null
# Only tracked changes count: untracked folders (the owner's Promotion/, other
# tools' own folders) do not stop a fast-forward.
$dirty = @(GitOk status --porcelain --untracked-files=no | Where-Object { $_ })
$ahead = (GitOk rev-list --left-right --count 'main...origin/main') -split '\s+'
if ($dirty.Count -gt 0 -or $ahead[0] -ne '0' -or $ahead[1] -ne '0' -or (Test-Path (Join-Path $root '.git\MERGE_HEAD'))) {
    Say "main tree is busy (changed: $($dirty.Count), ahead/behind: $($ahead -join '/')); nothing done tonight"; exit 0
}

# 2. The issue.
$issues = gh issue list -R $Repo --state open --label daily --json number,title,body,labels --limit 50 | ConvertFrom-Json
$issue = $issues | Where-Object { -not ($_.labels.name -contains 'daily-failed') } | Sort-Object number | Select-Object -First 1
if (-not $issue) { Say 'no open issue labelled daily; nothing to do'; exit 0 }
Say "issue #$($issue.number): $($issue.title)"
$name = "daily-$($issue.number)"
if ($DryRun) { Say "would make lane $name and run $($Models[0])"; exit 0 }

# 3. The lane and its brief.
if (Test-Path (Join-Path $root ".worktrees\$name")) { Say "lane $name exists from an earlier night; removing it first"; pwsh -NoProfile -File tools/lane/done.ps1 -Name $name -Force | Out-Null; & git branch -D "lane/$name" 2>$null | Out-Null }
$briefFile = Join-Path $logDir "$name.brief.md"
@"
# Daily issue #$($issue.number): $($issue.title)

Read ``.lane/rules.md`` first. This is a small, self-contained job from the project's GitHub issues, done unattended at night. Keep it small and safe.

## The issue

$($issue.body)

## Rules for a daily job

- Change only what the issue needs. At most about $MaxLines changed lines in total, tests included.
- No new crate, no change to any Cargo.toml or Cargo.lock, no change to a saved file's format, no network request from new code, no change to the structure of shared files (``panes.rs``, ``ui.rs``, ``commands.rs``, ``shell/mod.rs``, ``persist.rs``): add to them only.
- Add or update tests for what you change. Documents in ``docs/guide/`` come in two languages (``name.md`` and ``name.ja.md``): change both; never add or rename a file there.
- Run ``pwsh tools/dev/check.ps1 -Lane $name`` until it passes with no warnings.
- No screen check, no app copy, no browser.
- Never run a git command that changes anything; the routine commits.
- If the issue turns out to be bigger than this, or unclear, change nothing and write why to ``.lane/report.md``.

Finish by writing ``.lane/report.md`` in English: what you changed and why, in five lines or fewer, and the test result lines.
"@ | Set-Content -LiteralPath $briefFile -Encoding utf8
$made = pwsh -NoProfile -File tools/lane/new.ps1 -Name $name -Brief $briefFile 2>&1
if ($LASTEXITCODE -ne 0) { Say "could not make the lane: $made"; exit 1 }
$lane = Join-Path $root ".worktrees\$name"

function Fail([string]$why) {
    Say "not accepted: $why"
    try {
        pwsh -NoProfile -File tools/lane/save.ps1 -Name $name -Message "daily #$($issue.number) (not accepted): $why" 2>&1 | Out-Null
        gh issue comment $issue.number -R $Repo -b "The nightly routine tried this on $stamp and did not release it: $why. The attempt is on the branch ``lane/$name``." | Out-Null
        gh issue edit $issue.number -R $Repo --add-label daily-failed | Out-Null
    } catch { Say "while recording the failure: $_" }
    exit 1
}

# 3b. The worker, with a fallback model if the first one produces nothing.
foreach ($model in $Models) {
    $started = pwsh -NoProfile -File tools/lane/run.ps1 -Name $name -Tool opencode -Model $model 2>&1
    $workerPid = [int]((Get-Content (Join-Path $lane '.lane\worker.pid') -TotalCount 1) -replace '\D.*$', '')
    Say "worker started with $model (pid $workerPid)"
    $proc = Get-Process -Id $workerPid -ErrorAction SilentlyContinue
    if ($proc -and -not $proc.WaitForExit($WorkerMinutes * 60 * 1000)) {
        Say "worker did not finish in $WorkerMinutes minutes; stopping it"
        & taskkill /T /F /PID $workerPid 2>&1 | Out-Null
    }
    $changed = @(git -C $lane status --porcelain | Where-Object { $_ })
    if ($changed.Count -gt 0) { break }
    Say "no change from $model"
}
$changed = @(git -C $lane status --porcelain | Where-Object { $_ })
if ($changed.Count -eq 0) { Fail 'the worker changed nothing' }

# 4. The gates.
$touched = @(git -C $lane status --porcelain | ForEach-Object { $_.Substring(3) })
if ($touched | Where-Object { $_ -match '(^|/)Cargo\.(toml|lock)$' }) { Fail 'it changed a Cargo manifest or lock file' }
git -C $lane add -A | Out-Null
$stat = git -C $lane diff --cached --shortstat
$lines = 0; foreach ($m in [regex]::Matches("$stat", '(\d+) (insertion|deletion)')) { $lines += [int]$m.Groups[1].Value }
Say "change: $stat"
if ($lines -gt $MaxLines) { Fail "the change is $lines lines, over the limit of $MaxLines" }
$check = pwsh -NoProfile -File tools/dev/check.ps1 -Lane $name 2>&1
Add-Content -LiteralPath $log -Value ($check | Select-Object -Last 8) -Encoding utf8
if ($LASTEXITCODE -ne 0 -or ($check -join "`n") -notmatch 'warnings: 0') { Fail 'tests or check did not pass' }

# 5. Release.
$report = if (Test-Path (Join-Path $lane '.lane\report.md')) { (Get-Content (Join-Path $lane '.lane\report.md') -Raw).Trim() } else { '' }
if ($report.Length -gt 1500) { $report = $report.Substring(0, 1500) }
$toml = Join-Path $lane 'Cargo.toml'
$text = [IO.File]::ReadAllText($toml)
$m = [regex]::Match($text, 'version = "0\.(\d+)\.(\d+)-beta"')
$old = "0.$($m.Groups[1].Value).$($m.Groups[2].Value)-beta"; $new = "0.$($m.Groups[1].Value).$([int]$m.Groups[2].Value + 1)-beta"
[IO.File]::WriteAllText($toml, $text.Replace("version = `"$old`"", "version = `"$new`""))
$lockPath = Join-Path $lane 'Cargo.lock'
$lock = [IO.File]::ReadAllText($lockPath)
foreach ($crate in 'app', 'app-core', 'web-pane') { $lock = [regex]::Replace($lock, "(name = `"$crate`"\r?\nversion = `")$([regex]::Escape($old))`"", "`${1}$new`"") }
[IO.File]::WriteAllText($lockPath, $lock)
$msg = Join-Path $logDir "$name.msg.txt"
@"
v${new}: $($issue.title) (fixes #$($issue.number))

$report

Tests and check passed before release.
"@ | Set-Content -LiteralPath $msg -Encoding utf8
git -C $lane add -A | Out-Null
git -C $lane commit -q -F $msg | Out-Null
GitOk fetch origin -q | Out-Null
if ((GitOk rev-parse main) -ne (GitOk rev-parse origin/main)) { Fail 'main moved on GitHub during the night' }
& git merge --ff-only "lane/$name" 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Fail 'main could not be fast-forwarded (someone released during the night)' }
GitOk tag "v$new" | Out-Null
& git push -q origin main "v$new" 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) { Say 'push was refused; main is ahead of origin locally, a person must look'; exit 1 }
Say "released v$new (fixes #$($issue.number))"
pwsh -NoProfile -File tools/lane/done.ps1 -Name $name | Out-Null
& git branch -d "lane/$name" 2>&1 | Out-Null
pwsh -NoProfile -File tools/dev/stop-test-browsers.ps1 -Apply | Out-Null
Say 'done'
