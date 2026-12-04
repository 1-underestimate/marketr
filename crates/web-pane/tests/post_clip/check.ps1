<#
.SYNOPSIS
Checks the posts' Clip buttons (web-pane's post_clip) against the fixture pages, in a
headless Edge, without the network.

.DESCRIPTION
Each fixture is served as https://x.com/home by tools/ui-check/site-shot.mjs, which
answers that address with the file and fails every other request. The post script runs
as the app runs it: in its own isolated world, added to new documents with only the Page
domain enabled, and the binding exposed to that world's context once the page has loaded.

What it shows:
- legacy.html (X's older client): a button at the end of every post's row of actions,
  also on a post added after load and in a row drawn again; never two in one row; what
  a press sends; a press is answered (a check mark in the same box, or back to Clip); the page never sees
  the click.
- xweb.html (X's newer client): the same for its markup.
- hostile.html: the page's own scripts try every way to press the button or call the
  binding; nothing arrives. Then a real press arrives once; a press on a button the
  page made invisible does not.
- covered.html: the page draws a decoy over the button that lets clicks through
  (pointer-events: none) and, under it, makes up presses of its own; then moves the
  button under another decoy. A press through the decoy lands on the button: a known
  limit, accepted (memory/decisions.md, 2026-12-04, post-clip), reported as KNOWN as
  long as it is no more than the one real press, of the post on that page. Anything
  more fails. Moving the button does not work (the script puts it back in its row).

Run from the repository root: pwsh crates/web-pane/tests/post_clip/check.ps1 [-Shots <folder>]
Every browser it starts is closed by site-shot.mjs.
#>
#Requires -Version 7.4
param([string]$Shots)

$ErrorActionPreference = 'Stop'
# The browser's answers hold Japanese text and emoji.
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$OutputEncoding = [Text.Encoding]::UTF8
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..\..')).Path
$shot = Join-Path $root 'tools\ui-check\site-shot.mjs'
$script = 'crates/web-pane/src/post_clip'
$files = "$script/core.js,$script/x.js,$script/start.js"
if (-not $Shots) { $Shots = Join-Path ([IO.Path]::GetTempPath()) 'post-clip-check' }
New-Item -ItemType Directory -Force -Path $Shots | Out-Null
$failed = 0

function Invoke-Fixture([string]$name, [int]$height, [string[]]$steps) {
    Push-Location $root
    try {
        $out = & node $shot 'https://x.com/home' (Join-Path $Shots $name) --width 700 --height $height `
            --serve "https://x.com/home=crates/web-pane/tests/post_clip/$name.html" `
            --isolated $files --world web-pane-post-clip --binding webPanePostClip --bare @steps 2>&1
    } finally {
        Pop-Location
    }
    @($out | ForEach-Object { "$_" })
}

function Test-That([string]$what, [bool]$ok) {
    if ($ok) { "  ok    $what" } else { "  FAIL  $what"; $script:failed++ }
}

# A limit that is known, written down and accepted: it does not fail the run.
function Test-Known([string]$what, [string]$where) {
    "  KNOWN $what"
    "        $where"
}

# Where each button is: [post id, x, y, in a row, last in its row].
$where = "eval:JSON.stringify([...document.querySelectorAll('web-pane-post-clip')].map(h => { const r = h.getBoundingClientRect(); " +
    "return [(h.closest('article') || {}).id || '', Math.round(r.x + r.width / 2), Math.round(r.y + r.height / 2), " +
    "h.parentElement.getAttribute('role') === 'group', h === h.parentElement.lastElementChild]; }))"

function Get-Buttons([string[]]$lines) {
    $line = $lines | Where-Object { $_ -like 'eval: "`[*' } | Select-Object -First 1
    if (-not $line) { return , @() }
    $json = $line.Substring(6) | ConvertFrom-Json
    return , ($json | ConvertFrom-Json -NoEnumerate)
}

"legacy.html (X's older client)"
$first = Invoke-Fixture 'legacy' 900 @('wait:1200', $where, "eval:document.querySelectorAll('[role=group] > web-pane-post-clip').length + ' in ' + document.querySelectorAll('[role=group]').length + ' rows'")
$buttons = Get-Buttons $first
Test-That 'a button on each of the 3 posts, one added after load and one row drawn again' ($buttons.Count -eq 3)
Test-That 'every button is the last of its row of actions' (@($buttons | Where-Object { $_[3] -and $_[4] }).Count -eq 3)
Test-That 'no row holds two' (($first -join "`n") -match 'eval: "3 in 3 rows"')
if ($buttons.Count -ge 2) {
    $p1 = $buttons | Where-Object { $_[0] -eq 'p1' }
    $p2 = $buttons | Where-Object { $_[0] -eq 'p2' }
    $run = Invoke-Fixture 'legacy' 900 @('wait:1200', 'bind', "click:$($p1[1]),$($p1[2])", 'wait:300',
        "answer:globalThis.__webPanePostClipAnswer(1, 'saved')", "click:$($p2[1]),$($p2[2])", 'wait:300',
        "answer:globalThis.__webPanePostClipAnswer(2, 'failed')", 'move:300,800', 'wait:300', 'shot:answered',
        "eval:JSON.stringify([...document.querySelectorAll('web-pane-post-clip')].map(h => h.closest('article').id))",
        "eval:'widths ' + [...document.querySelectorAll('web-pane-post-clip')].map(h => Math.round(h.getBoundingClientRect().width)).join(',')",
        "eval:'opened ' + window.__opened")
    $sent = @($run | Where-Object { $_ -like 'binding: *' })
    Test-That 'two presses sent two posts' ($sent.Count -eq 2)
    if ($sent.Count -ge 1) {
        $post = $sent[0].Substring(9) | ConvertFrom-Json
        Test-That 'the permalink, author and handle' ($post.url -eq 'https://x.com/alice_ex/status/1795936320123456789' -and $post.name -eq 'Alice 🌸 Example' -and $post.handle -eq 'alice_ex')
        Test-That 'the text with its line breaks and the real address of the link' ($post.text -eq "First line of the post`nsecond line https://example.com/real?utm_source=x`n`nafter a blank #tag and @carol")
        Test-That 'cut by Show more' ($post.cut -eq $true)
        Test-That 'the time the page carries' ($sent[0] -like '*"time":"2026-11-29T06:00:30.000Z"*')
        Test-That 'its own two pictures, not the quoted post''s' (($post.images -join ' ') -eq 'https://pbs.twimg.com/media/AAA?format=jpg&name=small https://pbs.twimg.com/media/BBB?format=png&name=small')
        Test-That 'a video' ($post.video -eq $true)
        Test-That 'the quoted post' ($post.quote.handle -eq 'carol' -and $post.quote.name -eq 'Carol' -and $post.quote.text -eq "Quoted line`nsecond")
        Test-That 'who reposted it' ($post.repost.name -eq 'Bob' -and $post.repost.handle -eq 'bob')
        Test-That 'the counts from the labels' ($post.counts.replies -eq 12 -and $post.counts.reposts -eq 1 -and $post.counts.likes -eq 3456 -and $post.counts.views -eq 1234567 -and $null -eq $post.counts.bookmarks)
        Test-That 'a press number' ($post.n -eq 1 -and $post.site -eq 'x')
    }
    Test-That 'the page never saw the clicks' (($run -join "`n") -match 'eval: "opened 0"')
    # p1 is clipped, p2 and p3 are not: one box for every state.
    Test-That 'a clipped button keeps the size of the others' (($run -join "`n") -match 'eval: "widths 34,34,34"')
}

"xweb.html (X's newer client)"
$first = Invoke-Fixture 'xweb' 500 @('wait:800', $where)
$buttons = Get-Buttons $first
Test-That 'a button at the end of the row' ($buttons.Count -eq 1 -and $buttons[0][3] -and $buttons[0][4])
if ($buttons.Count -eq 1) {
    $run = Invoke-Fixture 'xweb' 500 @('wait:800', 'bind', "click:$($buttons[0][1]),$($buttons[0][2])", 'wait:300',
        "answer:globalThis.__webPanePostClipAnswer(1, 'already')", 'move:300,400', 'wait:300', 'shot:answered', "eval:'opened ' + window.__opened")
    $sent = @($run | Where-Object { $_ -like 'binding: *' })
    Test-That 'one press sent one post' ($sent.Count -eq 1)
    if ($sent.Count -eq 1) {
        $post = $sent[0].Substring(9) | ConvertFrom-Json
        Test-That 'the permalink from the row' ($post.url -eq 'https://x.com/dave/status/2000000000000000001' -and $post.name -eq 'Dave Writer')
        Test-That 'the text and the real address' ($post.text -eq "日本語の投稿です。`n二行目 https://example.jp/path。")
        Test-That 'the counts: exact from labels, else as shown' ($post.counts.replies -eq 5 -and $post.counts.reposts -eq 2 -and $post.counts.likes -eq 44643 -and $post.counts.views -eq 12000)
        Test-That 'its picture' (($post.images -join ' ') -eq 'https://pbs.twimg.com/media/CCC?format=jpg&name=small')
        # This client has no <time>: the app takes the time from the post's number.
        Test-That 'no time where the page carries none' ($post.time -eq '')
    }
    Test-That 'the row never saw the click (data-navigation-stop)' (($run -join "`n") -match 'eval: "opened 0"')
}

"hostile.html (the page tries to press it)"
$first = Invoke-Fixture 'hostile' 400 @('wait:800', $where)
$buttons = Get-Buttons $first
if ($buttons.Count -eq 1) {
    $at = "$($buttons[0][1]),$($buttons[0][2])"
    $run = Invoke-Fixture 'hostile' 400 @('wait:800', 'bind', "eval:window.__attack().then(t => t.join(' | '))", 'wait:1500',
        "eval:'MARK after the attack'", 'eval:window.__stringified = 0', "click:$at", 'wait:400',
        "eval:'MARK stringify ' + window.__stringified", "answer:globalThis.__webPanePostClipAnswer(1, 'saved')",
        "eval:document.querySelector('web-pane-post-clip').style.opacity = '0'", 'wait:700', "click:$at", 'wait:400',
        "eval:document.querySelector('web-pane-post-clip').style.opacity = ''; document.getElementById('victim').style.opacity = '0'",
        'wait:700', "click:$at", 'wait:400', "eval:'MARK end'")
    $text = $run -join "`n"
    $attack = $text.Substring(0, $text.IndexOf('MARK after the attack'))
    Test-That 'the page sees no binding, no answer function, no shadow root, no listener' ($attack -match 'typeof webPanePostClip: undefined' -and $attack -match 'typeof __webPanePostClipAnswer: undefined' -and $attack -match 'shadowRoot: null' -and $attack -match 'shadow roots caught: 0' -and $attack -match 'click listeners caught on buttons: 0' -and $attack -match 'typeof frame binding: undefined')
    # Each call of the binding is a line of its own that starts so.
    $mark = { param($m) [array]::FindIndex([string[]]$run, [Predicate[string]] { param($l) $l -like "*$m*" }) }
    $calls = { param($from, $to) @($run[$from..$to] | Where-Object { $_ -like 'binding: *' }).Count }
    $after = & $mark 'MARK after the attack'
    $stringify = & $mark 'MARK stringify'
    Test-That 'nothing the page did reached the host' ((& $calls 0 $after) -eq 0)
    Test-That 'a real press arrives, once' ((& $calls $after $stringify) -eq 1)
    Test-That 'the button used none of the page''s functions' ($text -match 'MARK stringify 0')
    Test-That 'a press on a button the page made invisible sends nothing' ((& $calls $stringify ($run.Count - 1)) -eq 0)
} else {
    Test-That 'the hostile page has its button' $false
}

"covered.html (the page draws over the button and lets the click through)"
$first = Invoke-Fixture 'covered' 400 @('wait:800', $where)
$buttons = Get-Buttons $first
if ($buttons.Count -eq 1) {
    $at = "$($buttons[0][1]),$($buttons[0][2])"
    # The first press is answered, so the button takes presses again.
    $run = Invoke-Fixture 'covered' 400 @('wait:800', 'bind', "eval:'MARK start'", "click:$at", 'wait:600',
        "eval:'MARK uncovered'", "answer:globalThis.__webPanePostClipAnswer(1, 'failed')", 'eval:window.__cover()', 'wait:300', "click:$at", 'wait:600',
        "eval:'MARK covered'", "answer:globalThis.__webPanePostClipAnswer(2, 'failed')",
        "eval:document.querySelector('.decoy').remove(), 'decoy gone'", 'wait:700',
        "click:$at", 'wait:600', "eval:'MARK uncovered again'", 'eval:window.__move()', 'wait:300',
        'click:350,267', 'wait:600', "eval:'MARK end'")
    $mark = { param($m) [array]::FindIndex([string[]]$run, [Predicate[string]] { param($l) $l -like "*$m*" }) }
    $calls = { param($from, $to) @($run[$from..$to] | Where-Object { $_ -like 'binding: *' }).Count }
    $start = & $mark 'MARK start'
    $uncovered = & $mark 'MARK uncovered'
    $covered = & $mark 'MARK covered'
    $again = & $mark 'MARK uncovered again'
    $end = & $mark 'MARK end'
    Test-That 'a press on the button in plain sight arrives' ((& $calls $start $uncovered) -eq 1)
    # A known limit (memory/decisions.md, 2026-12-04, post-clip): a press on a decoy
    # the page draws over the button, letting clicks through, lands on the button.
    # Accepted only as it is: at most the one real press, of the post on that page.
    # The page's own made-up presses on the covered button must still send nothing.
    $decoy = @($run[$uncovered..$covered] | Where-Object { $_ -like 'binding: *' })
    $victim = 'https://x.com/mallory/status/1000000000000000001'
    $same = @($decoy | Where-Object { ($_.Substring(9) | ConvertFrom-Json).url -eq $victim }).Count -eq $decoy.Count
    if ($decoy.Count -eq 0) {
        Test-That 'a press through a decoy drawn over the button sends nothing (the known limit is gone: update decisions.md)' $true
    } elseif ($decoy.Count -eq 1 -and $same) {
        Test-Known 'a press through a decoy over the button lands on it: one clip, of the post on that page' `
            'accepted, see memory/decisions.md (2026-12-04, post-clip: a decoy over the Clip button)'
    } else {
        Test-That "a press through a decoy sent $($decoy.Count) calls, or a post not on the page: more than the known limit" $false
    }
    Test-That 'once the decoy is gone, a press arrives again' ((& $calls $covered $again) -eq 1)
    Test-That 'a press on a decoy where the page moved the button sends nothing' ((& $calls $again $end) -eq 0)
} else {
    Test-That 'the covered page has its button' $false
}

if ($failed) { "FAILED: $failed"; exit 1 } else { 'all passed'; exit 0 }
