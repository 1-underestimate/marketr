# tools

開発の道具。PowerShell のものは PowerShell 7（`pwsh`）で動き、`-?` で使い方が出る（全部は `Get-Help tools/lane/run.ps1 -Full`）。`lane/` と `dev/` の終了コードは、0 が成功、1 が失敗、2 が「安全のために断った（何も変えていない）」。どれも対話の問いかけをしない。並列の回し方の全体は `docs/map/build.md` の 5〜6 節。

`-Root <フォルダ>` を付けないとき、`lane/` と `dev/` のスクリプトは、自分が入っているリポジトリの本線の作業フォルダ（`.worktrees\` と `target\` がある所）を相手にする。枝の中の写しから実行しても同じ。

## lane/ — 枝（作業用の複製）を回す

- **`new.ps1`**: 枝を作る。`.worktrees/<名前>`（ブランチ `lane/<名前>`）、`.lane/` の決まりと指示書、ほかの枝と重ならない値の `.cargo/config.toml`。名前やブランチが既にあれば断る。
  `pwsh tools/lane/new.ps1 -Name convert`（指示書は `docs/map/briefs/convert.md`。`-Brief <ファイル>`、`-From <起点>` で変えられる）
- **`run.ps1`**: 作業者を 1 人、画面なしで起動する（claude、grok、opencode、codex）。その枝に生きている作業者がいれば断る。出力は `.lane/worker.log`、最後の報告は `.lane/report.md`。
  `pwsh tools/lane/run.ps1 -Name convert -Tool claude`（試すだけなら `-DryRun`: 本物の代わりに待って 1 行書く代役が走る）
- **`status.ps1`**: 全部の枝を 1 つの表に。ブランチ、最後のコミット、コミットしていないファイル、main より進んだ数、取り込み済みか、作業者が生きているか、`.lane` の大きさ。最後にドライブの空き。何も変えない。
  `pwsh tools/lane/status.ps1`
- **`save.ps1`**: 枝の成果を保存する。全部をステージし（`.lane/` と `.cargo/` は入れない）、コミットして `lane/<名前>` を push。作業者が生きている間は断る。
  `pwsh tools/lane/save.ps1 -Name convert -Message "convert: ..."`（push しないなら `-NoPush`）
- **`done.ps1`**: 取り込み済みで、コミットしていない物が無い枝を片付ける（複製とそのフォルダを消す。ブランチは残す）。そうでなければ `-Force` が要る。作業者や、枝の中のアプリのコピーが動いていれば、`-Force` でも断る。
  `pwsh tools/lane/done.ps1 -Name convert`
- **`clean-target.ps1`**: 共有の `target` の中で、消してよい物（6 時間触られていない増分キャッシュ、1 日経った `target/ui-check/`・`target/delegate/` のフォルダ）を見せる。`-Apply` で消す（cargo か rustc が動いていれば断る）。前後の大きさを出す。
  `pwsh tools/lane/clean-target.ps1`、`pwsh tools/lane/clean-target.ps1 -Apply`
- `lib.ps1`、`worker-host.ps1`、`stand-in.ps1` は上のスクリプトの部品。直接は使わない。

## dev/ — ビルドと確かめ

- **`check.ps1`**: 出す前の確かめ（`cargo test -p app-core`、`cargo test -p app`、`cargo check -p app`）を走らせ、結果の行と、警告・失敗だけを出す。枝では共有の `target` を使う。
  `pwsh tools/dev/check.ps1 -Lane convert`（本線なら `-Lane` なし）
- **`build-copy.ps1`**: アプリをビルドし、`app.exe` をフォルダにコピーする。共有の `app.exe` は最後にビルドした枝のものに替わるので、コピーが自分の木のものか確かめ、違えばビルドし直す。
  `pwsh tools/dev/build-copy.ps1 -Lane convert -To .worktrees/convert/.lane`
- **`awake.ps1`**: 作業者が走っている間、PC を眠らせない（設定は変えない。スクリプトが終われば元どおり）。`-Hours 8` で時間を決めても。
  `Start-Process pwsh -WindowStyle Hidden -ArgumentList '-NoProfile -File tools/dev/awake.ps1'`
- **`stop-test-browsers.ps1`**: 確認のスクリプトが閉じ残した、画面の出ない Edge を数える。`-Apply` で止めて、捨てプロファイルも消す。持ち主の Edge は対象にならない。
  `pwsh tools/dev/stop-test-browsers.ps1 -Apply -OlderThanMinutes 30`

## ui-check/ — 画面の確かめ

- **`post.ps1`**: アプリのコピーを起動し、その窓にだけクリック、ドラッグ、ホイール、文字を送って、画面を撮る。本物のマウスとキーボードは動かさない。`--folder` が無ければ空のフォルダを足し、`-Temp` でアプリの TEMP/TMP を分ける。
  `./tools/ui-check/post.ps1 -Exe .lane/app.exe -OutPrefix .lane/shots/a -AppArgs @('--fresh','--section','2') -Steps @('wait:2000','click:30,250','wheel:600,400,-120','shot:1')`（PowerShell 7 の中から呼ぶ。`pwsh -File` では `@(...)` の一覧が崩れる）
- **`strip.ps1`**: 何枚かの画像の同じ所を縦に並べる（アニメーションのコマを見比べる）。
  `./tools/ui-check/strip.ps1 -Files a-1.png,a-2.png -Out strip.png -Crop 0,0,400,80`
- **`focus.ps1`**: ページとアプリの間で、キーボードがどちらにあるかを見る（送った操作だけで）。
  `./tools/ui-check/focus.ps1 -Exe .lane/app.exe -OutPrefix .lane/shots/f -Steps @('page:200,200','focus')`
- **`site-shot.mjs`**: ウェブサイトのページを自前の見えない Edge で開き、手順を踏んで画像を撮る。
  `node tools/ui-check/site-shot.mjs site/index.html .lane/shots/site wait:500 shot:top`
