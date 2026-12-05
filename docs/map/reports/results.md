# lane results: 報告（2026-12-05）

Part A・B・C を全部終えた。前の 2 人のコミット（ce83d5a、a8ef2ee）の上に足した。git は読むだけで、何も変えていない。

## 1. 足したファイル、変えたファイル（★は複数のワーカーが触る共有ファイル）

新しく作ったもの:
- `crates/app/src/analytics.rs` … Analytics の純ロジック（一覧に出す投稿、絞り込み、並べ替え、合計、週ごとの棒、列の出し方、CSV）とテスト 11 本
- `crates/app/src/shell/analytics.rs` … Analytics のビュー、Export CSV、パレットの Add Results

前のワーカーのものを見直したもの:
- `crates/app-core/src/posts/results.rs`、`results/tests.rs`、`posts.rs` … Part A。ブリーフと「型 D」に照らして問題なしと判断し、変えていない（テスト 23 本は通る）
- `crates/app/src/shell/post_doc/results.rs` … Part B を書き直した（3 節）
- `crates/app/src/shell/post_doc.rs` … 前のワーカーの「行の書き込み中は保存を止める」処理を外し、`finish_save` の世代の確認と、保存が済んだら「Results saved for X.」を出す 1 行だけ残した
- `crates/app/src/shell/post_doc/flow.rs` … 前のワーカーの 3 行のまま（Results の行を投稿の行の下に置く）

共有ファイルの変更（どれも足すだけ）:
- ★`crates/app/src/commands.rs` … `post.add-results` のアイコン、Post メニューに区切りと Add Results（コマンドの登録は前のワーカー）
- ★`crates/app/src/panes.rs` … `is_built(Analytics)` を true、両方の一覧を名指すテストを直した
- ★`crates/app/src/views.rs` … Analytics をシェルが描く側へ移し、下絵の `analytics()` を消した
- ★`crates/app/src/shell/mod.rs` … `mod analytics;` の 1 行
- ★`crates/app/src/shell/tiles.rs` … `PaneKind::Analytics => render_analytics` の 1 行。全部の種類がそろって届かなくなった `_ => None` を消した（警告のため）
- ★`crates/app/src/ui.rs` … 「Results」の定数のまとまり 1 つ（前のワーカーのまとまりを整え、全部に説明を付けた）
- `crates/app/src/main.rs` … `mod analytics;`
- `crates/app/src/shell/actions.rs` … `Command::AddResults` の実行と Esc のキーの登録
- `crates/app/src/shell/posts.rs` … Analytics のペインごとの状態（絞り込み、並べ替え、測った大きさ）。ペインが消えたら捨て、入れ替えで付いていく
- `crates/app/src/shell/status_note.rs` … ステータスバーの 1 行がファイルを持てる。押すとファイルツリーでそのファイルを見せる
- `crates/app/src/shell/file_tree/mod.rs` … `FileTree::reveal(path)`（上のフォルダを開いて選ぶ）

## 2. ユーザーができるようになったこと

- **投稿済みの下書きに数字を書く。** Post Draft で状態が Posted の下書きを開くと、下の方に `Results` の行。各媒体の最新の数字が控えめな文字で並ぶ（例 `Threads 2026-11-18 900 views · 40 likes · 6 comments · 2 shares`）。
  - `+ Add results` → その場に行が開く（ダイアログなし）。日付（今日）、媒体（下書きの媒体。いま開いている媒体のタブが先頭）、数字の欄（表にある既知の列。新しい表なら views / likes / comments / shares）。カーソルは最初の欄。
  - 欄には数字、`,`、`.`、`k`、`m` だけが入る（K / M は小文字に、ほかは消える）。
  - **Enter** か `Add` で保存、**Esc** か `Cancel` で閉じる。保存すると行がすぐ新しい数字になり、書けたらステータスバーに `Results saved for Threads.`。
  - パレット（Ctrl+Shift+P）の `Add Results`、メニューの **Post → Add Results** でも同じ行が開く（フォーカスのある Post Draft、無ければこのセクションの最初の Post Draft の下書き）。開けないときは理由をステータスバーに出す。
  - 読めない行がある表は `Rows that could not be read: 2` と出る。Add results は使える。見出しが読めない表は `The results table can not be read. Fix it in the file by hand.` と出て、ボタンは押せない（ツールチップで理由）。
  - Posted でない下書きには行は出ない。
- **Analytics を開く。** 左バーのグラフのアイコン、**Ctrl+8**、パレットの `Open Analytics`、Browser メニュー、新しいタブのタイル（Sketch の印は消えた）。Social セクションには最初から入っている。
  - 一覧: Posted か結果のある下書きが 1 行ずつ。出した日、題（無ければ本文の 1 行目）、媒体のマーク、最新の Views / Likes / Comments / Shares（表示中の媒体の合計）。数字の無い投稿は `No results yet`、その列だけ無いときは `–`。行を押すと Post Draft で開く（Calendar と同じ）。見えている行だけ描く。
  - 列の名前を押すと、その数字の大きい順（`Date` で新しい順）。いまの列に印。
  - 上の行: 媒体（All platforms / 各媒体）、期間（Last 7 / 30 / 90 days、All time）、キャンペーン（どれかにあるときだけ）、右端に `Export CSV`。その下に表示中の合計（Posts、Views、Likes、Comments、Shares）。
  - その下に棒グラフ: 並べ替えている数字（日付順なら Views）を、出した日の週ごとに合計。控えめな文字色。高さ 120 px、ペインが 320 px 未満なら出さない。
  - 空のとき: フォルダ無し → `Open Folder`。Posted が無い → 「Posted posts show up here, with the numbers you write down for them.」と `Open Calendar`。絞り込みで 0 件 → 「No posted post matches these filters.」と `Show All Posts`。
  - `Export CSV` → `exports/analytics-2026-12-05.csv`（あれば `-2`、`-3`。上書きしない）。ステータスバーにファイル名、その 1 行を押すとファイルツリーでそのファイルが選ばれる。

## 3. ブリーフが決めていなかったので決めたこと

- **行を足す書き方**: 前のワーカーは行を `with_folder` で直接書き、その間は下書きの保存を止めていた。保存待ちの打鍵やウォッチャーの「外で変わった」と競合しうるので、`record_sent` と同じ形にした。下書きが持つファイルの本文に `PostFile::with_result` で 1 行足し、いつもの保存（NoteWriter、stamp つきの `write_text`、改行と BOM はそのまま）で書く。未保存の変更も同じ 1 回の書き込みに入る。先に並んでいた古い保存の完了が、行の無い本文を「いまのファイル」にしないよう、世代の番号で見分ける（前のワーカーの仕組みを残した）。`Workspace::add_post_result` は app-core に残した（テスト付き。CSV 取り込みで使える）。
- **数字の欄**: 既知の 6 列のうち表にあるものだけ。知らない列（`reach` など）は新しい行で空。
- **読めない行の言い方**: `2 rows could not be read` ではなく `Rows that could not be read: 2`（design.md 9 節「複数形の分岐を作らない」）。
- **`Export CSV...` の「...」を外した**（design.md 9 節。押すとすぐ書き、次の画面は出ない）。
- **キー**: Add Results にキーは付けていない。Post Draft は文字を打つ場所で、空いている Ctrl の組み合わせ（Ctrl+R など）はブラウザのペインの再読み込みと重なる。ボタン、パレット、Post メニューから届く。Esc は行の中だけで効く。
- **`Results saved for X.` の X** は媒体の名前（選んだ媒体を確かめられる）。
- **一覧の題**: 題、無ければ本文の最初の空でない行、無ければファイル名。
- **期間**: `date` が期間に入る投稿。日付の無い投稿は All time だけ。今日を含めて 7 / 30 / 90 日。既定は All time。
- **媒体の絞り込み**: その媒体の下書き、またはその媒体の結果の行がある投稿。数字はその媒体の分だけ。
- **数字で並べたとき**: その数字がある投稿を大きい順、次に結果はあるがその数字が無い投稿、最後に `No results yet`。それぞれ新しい順。
- **狭いペイン**: 幅を測って列を決める。並べ替えている数字 1 つ → 日付 → 残りの数字 → 媒体のマーク（`analytics::columns`、テストあり）。
- **棒の数**: 1 本 4 px 以上で入るだけ、新しい週から。最大幅 28 px。上に「Likes per week」と「Most in a week: 1,400」、下に最初と最後の週。
- **CSV の列**: `date,post,platforms,views,likes,comments,shares,file`。媒体は名前を `, ` でつなぐ（引用される）。数字は区切りなし。画面の並び順のまま。
- **コマンドの id**: `post.add-results`（ブリーフは `post.add_results`。ほかの id のハイフンに合わせた前のワーカーの決定のまま）。
- **ほかのアプリから取ったもの**: なし。CSV の数式よけ（先頭の `=+-@` に `'`）は OWASP の CSV Injection 対策として知られた形。

## 4. 表の形式

```markdown
## Results
| date | platform | views | likes | comments | shares |
|---|---|---|---|---|---|
| 2026-12-06 | x | 1200 | 34 | 3 | 5 |
```

アプリが足す行: `| 2026-12-05 | threads | 3400 | | | |`（空の欄は `| |`、数字は区切りなし、媒体は id）。

画面で足した後の実ファイル（`.lane/scratch/results-demo/posts/broken-table.md` の最後。LF のまま、最後の改行あり、368 → 406 バイト、増えたのはこの 1 行だけ）:

```
## Results
| date | platform | views | likes | comments | shares |
|---|---|---|---|---|---|
| 2026-11-18 | threads | 900 | 40 | 6 | 2 |
| last week | threads | 950 | 41 | 6 | 2 |
| 2026-11-20 | threads | lots |
| 2026-12-05 | threads | 3400 | | | |
```

### 使い始める前に変えるか考えたいこと（形式はユーザーのファイルへの約束になる）

1. `date` は「数字を見た日」で「出した日」ではない。名前だけでは分かりにくい。`checked` などにするなら今のうち。
2. 媒体の欄に書くのは id（`x`、`instagram`）。読みは表示名（`Instagram`）も受ける。Obsidian で手で書く人は表示名で書きそうなので、書く側も表示名にするか。
3. 同じ日の 2 行はファイルで後の行が勝つ。時刻は持たない。
4. 小数を許している（`4.5`）。既知の列は全部回数。率の列を想定するか。
5. `1.2k` は読むが、書くときは `1200` に展開する。

## 5. テストの結果（`pwsh tools/dev/check.ps1 -Lane results`、最後の実行）

```
cargo test -p app-core   ok   [src\lib.rs] test result: ok. 229 passed; 0 failed（統合テストも全部 ok）
cargo test -p app        ok   [src\main.rs] test result: ok. 526 passed; 0 failed; 3 ignored
cargo check -p app       ok
warnings: 0
```

足したテスト: app-core の results 23 本（前のワーカー。Part A の項目を全部覆う）、app の `analytics` 11 本（一覧に出る投稿、媒体・期間・キャンペーン、並べ替え、合計、週の棒、狭いペインの列、棒の数、CSV の引用と数式よけ、題の無い投稿、棒の色が両テーマで 3:1 以上でオレンジでないこと、アイコンの同梱）、`post_doc::results` 4 本（欄の文字、Esc のキーの文脈、文言）。

## 6. 画面で見たもの（指示の上限 4 枚）

起動は `.lane/app.exe`、`--fresh`、`--folder .lane/scratch/results-demo`（posted 6 本: 媒体 5 種、キャンペーン 2 つ、読めない行のある 1 本、結果の無い 1 本）。操作は `tools/ui-check/post.ps1` だけ。

- `.lane/shots/r1-post.png` … Post Draft だけのセクション。一覧の位置の確認（最初のクリックはツリーに当たった）。
- `.lane/shots/r2-post.png` … 読めない行のある下書き。`Results  Rows that could not be read: 2`、`+ Add results`、`Threads 2026-11-18 900 views · 40 likes · 6 comments · 2 shares`。
- `.lane/shots/r3-added.png` … `Add results` → `3.4kx` と打って Enter。`Threads 2026-12-05 3,400 views`、ステータスバーに `Results saved for Threads.`（`x` は入らなかった）。
- `.lane/shots/r4-analytics.png` … 明るいテーマの Analytics。`Likes` で並べ替え（印あり）、`Export CSV`、ステータスバーの 1 行を押した。一覧 6 行、合計（Posts 6、Views 44,800、Likes 2,431、Comments 148、Shares 237。手で足して合う）、`Likes per week` の棒、`No results yet`、`–`。ツリーで `exports/analytics-2026-12-05.csv` が開いて選ばれていた（撮ったときステータスバーの 1 行は時間切れで消えていた）。

書き出した CSV（BOM あり、CRLF 7 行、裸の LF なし）の最初:

```
date,post,platforms,views,likes,comments,shares,file
2026-11-24,Behind the scenes reel,"Instagram, TikTok",23600,1400,65,146,posts/behind-the-scenes.md
2026-11-10,Five mistakes carousel,Instagram,4500,520,33,70,posts/carousel.md
2026-12-01,Launch teaser,"Instagram, X",5500,271,19,9,posts/launch-teaser.md
```

**画面で見ていないもの**（枚数の上限のため。テストのあるものはテストで見た）:
- 開いた Add results の行の見た目（日付、媒体のメニュー、欄）。保存までは通ったが、開いた状態は撮っていない。媒体のメニューは押していない。
- Esc で閉じること（キーの文脈はテスト済み）。パレットと Post メニューからの Add Results。
- Analytics の空の画面 3 通り、暗いテーマの Analytics、320×220 のペイン（列は `analytics::columns` のテストだけ）、媒体・期間・キャンペーンのメニュー、行を押して Post Draft で開くこと、2 回目の書き出しの `-2`（app-core のテストでは確認）。
- 画面で見たのは、最後の小さな変更（数字で並べたとき、結果はあるがその数字が無い投稿を「結果なし」より前に）の前のビルド。この変更はテストで確かめた。

後始末: このレーンのアプリのコピーは動いていない。`pwsh tools/dev/stop-test-browsers.ps1` は `No leftover test browsers.`。作業の途中、私のミス（.NET の相対パス）でメインのツリーに空のファイル `crates/app/src/shell/post_doc/results.rs`（0 バイト、未追跡、作った直後）を作り、すぐ消した。メインのツリーの `git status` に私のものは残っていない。

## 7. 弱いところ、やっていないこと

- ガイドの文書（`docs/guide/usage*.md`）に Results と Analytics を書いていない。
- `Import CSV...` はブリーフどおり入れていない。
- 棒にポインタを当てても値は出ない（canvas で描き、当たり判定は無い）。
- 表に既知の列が 1 つも無いと（`date | platform | reach`）欄が 0 個で、Add は「Type at least one number.」で止まる。
- 欄の絞り込みは 1 文字ずつなので、`1,200 likes` を貼ると `1,200k` になる（欄に見えるので Enter の前に気づける）。
- 行を足した保存が衝突や失敗になると、行は下書きの中に残り、いつもの「Keep mine / Load the file」や「Could not save」に従う。足した行だけ取り消す手段は無い。