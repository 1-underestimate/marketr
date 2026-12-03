# devtools の枝: 作業者の報告（2026-12-03）

枝のスクリプト一式、開発の小道具、`post.ps1` の追加、ツールチェーンの固定、文書の更新。本物の作業者は一度も起動していない（代役だけ）。テストは通り、`cargo check` は警告 0。

## 司令塔からの注意（取り込む人へ）

- **`rust-toolchain.toml` は取り込まない。** この機械の rustc 1.98.0 は `stable` という名前で入っているので、このファイルが入ると、最初の cargo で rustup が `1.98.0` を新しくダウンロードする（数百 MB）。依存の作り直しが起きないかも確かめられていない。夜のあいだに何本も枝が走っている最中には入れない。枝からこのファイルを外してから取り込み、「持ち主が戻ってから決める」と決定メモに書く。
- `docs/map/build.md`、`docs/map/briefs/rules.md`、`docs/map/lanes.md` は、この枝が切られたあとに本線でも書き換えている（投稿を送る機能の決まり、一時フォルダの注意など）。両方を残す。

## スクリプトと、試したこと

- `tools/lane/new.ps1`: 複製、`.lane` のフォルダ、決まりと指示書の写し、ほかと重ならない `codegen-units`、除外の設定。同じ名前・不正な名前・指示書なしでは断る。
- `tools/lane/run.ps1`: 4 つの道具（claude、grok、codex、opencode）を、代役で起動して確かめた。環境変数、ログ、報告、二重起動の拒否。**試験中に本物の不具合を 1 つ見つけて直した**（同時に 2 つ起動すると両方通っていた。共有しない鍵ファイルに直した）。作業者には、呼び出したセッションの変数と、従量課金になる API キー（ANTHROPIC / OPENAI / XAI）を渡さない。
- `tools/lane/status.ps1`、`save.ps1`（作業者が生きている間は断る。`.lane` と `.cargo` は入らない）、`done.ps1`（未取り込みなら断る）、`clean-target.ps1`（見るだけで動かした。`-Apply` は使っていない）。
- `tools/dev/check.ps1`、`build-copy.ps1`、`awake.ps1`（作業者がいる間だけ、電源の設定を変えずにスリープを止める。指示に無いが足した）。
- 試験用の枝 `zz-test` は作って消した。push は一度もしていない。

## 各道具の画面なしの起動（この機械の `--help` から）

- claude: `-p … --permission-mode acceptEdits --allowedTools Read,Edit,Write,Glob,Grep,Bash,PowerShell --permission-prompts none --output-format stream-json --verbose`
- grok: `-p … --cwd … --always-approve`
- codex: `exec -C … -s workspace-write --add-dir <本線>/target -o .lane/report.md`
- opencode: `run --dir … --auto`（最後の報告だけを分けて出す手段が無いので、`worker.log` を読む）

## `post.ps1` の追加と、ホイールの調べ

- 空白入りの引数を引用する。`-Temp`。`--folder` が無ければ、空の試験用のフォルダを足す。
- ふつうのホイールは送れる（2 ノッチでちょうど 144px）。**Ctrl と Shift の印は効かない**（GPUI が修飾キーを、本物のキーボードの状態から読むため）。横ホイール（`hwheel`）は送れて、Shift + ホイールと同じ横移動になる。中ボタンのドラッグ（`mdrag`）は動くが、送った距離の約半分しか動かない（原因は不明）。

## 文書で見つけた誤り

- 「ホイールは送れない」「`post.ps1` は空白を含む引数を引用しない」は古くなったので直した。
- 枝ごとの cargo の設定で分かれるのは dev と test の成果物だけ。`--release` は枝のあいだで混ざる。
- `post.ps1` を `pwsh -File` から呼ぶと、`@(...)` の一覧が崩れる。例を、PowerShell の中から呼ぶ形に直した。

## 確かめていないこと

本物の作業者の起動、push、`clean-target -Apply`、パス全体に空白を含む `-Root`。

## 変えたファイル

- 新規: `tools/lane/`（new、run、status、save、done、clean-target、lib、worker-host、stand-in）、`tools/dev/`（check、build-copy、awake）、`tools/README.md`、`rust-toolchain.toml`
- 変更: `tools/ui-check/post.ps1`、`docs/map/build.md`（4〜6 節と 9 節の 1 行）、`docs/map/briefs/rules.md`、`docs/map/lanes.md`（5 節）、`.gitignore`（`/.cargo/` を追加）
