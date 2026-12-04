# 報告: lane social-deck（SNS 列の上を 1 行に。タブ ＝ 列の見出し）

## 0. 持ち主の 3 つの不満にどう答えたか

1. 「タブが出てるところは何が何だかわからん」: 上のタブの帯と各列の見出しの 2 段をやめ、1 行にした。この行は列の見出しそのもので、サイトの名前が 2 回出ることはもうない。
2. 「表示されてる tab と上のアイコンのタブを繋げて」: 1 つの列に 1 つのセルがあり、セルは列と同じ幅で、その列のすぐ上にある。セルとページは同じ flex の列の上下なので、ずれようがない。列の間の細い線は行の中まで通っている。選んでいる列のセルだけがオレンジの線と光で「いまここ」を示す（フォーカス中のペインのとき）。
3. 「ほかの列はどこへ行ったのか」: 入りきらない列は、サイトのマークだけのチップとして、その列がある側の端に並ぶ（左にある列は最初のセルの左端、右にある列は最後のセルの右端）。チップを押すと、並びを最小限だけずらしてその列を見せる。

## 1. 足したファイル、変えたファイル（★ は共有ファイル）

- 追加: `crates/app/src/shell/social_deck.rs`（行の状態 `DeckState`、セル、チップ、More メニュー、空の画面、ドラッグ中の写し）
- 変更: `crates/app/src/social.rs`（並び run の純ロジックとテスト。`Site.frame` を削除）
- 変更: `crates/app/src/shell/social.rs`（選択、追加、閉じる、移動、run の書き留め、保存用の run）
- 変更: `crates/app/src/shell/browser.rs`（旧 `social_tabs`、`social_columns`、`render_column_header` を削除。`Web::page`、`Web::layer` を追加。ページのクリックで列を選ぶ。Ctrl+D は選んでいる列を切り抜く。フレームの始めに More メニューを片付ける）
- 変更: `crates/app/src/shell/strip_motion.rs`（SNS 列は帯のタブではなくなったので外した）
- ★ `crates/app/src/ui.rs`: 「SNS deck」の定数を 1 つの塊で追加。使われなくなった `SOCIAL_HEADER_*` 5 つを削除
- ★ `crates/app/src/commands.rs`: コマンド 5 つと `COLUMN_COMMANDS`、テスト 1 つを追加
- ★ `crates/app/src/shell/mod.rs`: `mod social_deck;`、欄 `deck`、`Layout` の `social_runs` を受け取る、起動時の `select_restored_column()`、ペインの入れ替えで `swap_column_runs`（どれも足しただけ）
- ★ `crates/app/src/shell/tiles.rs`: `DraggedTab::column` / `column_from` を追加。`render_pane` で、SNS 列のペインが自分の行を描くときは帯を描かず、本体の上の角を丸める（3 行）
- ★ `crates/app/src/persist.rs`: 保存に `social_runs` を 1 つ追加（形は下の 3 節）とテスト
- 変更: `crates/app/src/shell/actions.rs`（コマンドの実行 5 行）、`crates/app/src/shell/saving.rs`（1 行）、`crates/app/src/store.rs`（テストの 1 行）
- 触っていない: `panes.rs`、`views.rs`、`crates/app-core`、`web-pane`。新しいクレートなし、通信なし

## 2. ユーザーができるようになったこと

- SNS 列のペインの上は 1 行だけ。各セルに サイトのマーク、名前、戻る、再読み込み（読み込み中は止める）、ホーム、More（⋯）、閉じる（×）。
- 入りきらない列はチップ（マークだけ、控えめ）。ポインタを乗せると名前が伸びて出る（ツールチップはページの下に隠れるので使わない）。
- チップを押すと、その列が並びの端に入るように最小限だけずれて、その列が選ばれる。セルやページを押すと、その列が選ばれ、何も動かない。
- More メニュー（Extract と同じ、ページを穴あけするオーバーレイの道）: Clip Page（Ctrl+D を横に表示）、Move Left、Move Right、Reload（読み込み中は Stop）、Close Column。セルが狭い（260 未満、または入りきらない）ときは Back、Reload、Home もここへ畳まれる。
- セルやチップを別のセルやチップへドラッグすると並べ替え（動かした列が選ばれ、見えたまま）。セルを中クリックで閉じる。
- 最後のセルの右端に Add Column（＋、サイトの一覧）と Close Tab（⊠。列の × と見分けるため ClosePane のアイコン）。
- 列が 0 のとき: ペインはふつうの 1 枚のタブ「SNS Columns」になり、中身は空の画面の型（アイコン、「Your feeds side by side, one column per site.」、Add Column ボタン）。
- パレットに Social: Next Column / Previous Column / Move Column Left / Move Column Right / Close Column（キーなし）。既存の Add … Column、Clip Page（Ctrl+D）、Ctrl+PageDown/Up もそのまま。
- 各ペインの並びの始まり（run）はレイアウトと一緒に保存され、次の起動で同じ所から始まる。

## 3. 指示書が決めていなかったこと（1 行ずつ）、他のアプリから借りた考え

- 指示書とコードの食い違い: 指示書は「選んでいる列は今も保存されている」と書いているが、実際は保存されていない。保存に足したのは run だけ（`"social_runs": [{"section":1,"pane":2,"first":1}]`、first は 6 未満、それ以外の項目は飛ばす）。選択は保存せず、起動時に「アクティブなセクションのペインの保存された run の最初の列」を選ぶことで、run が保存どおりに残るようにした。
- 古いファイル（v0.3.50）: `social_runs` が無ければ、今までどおり「選んでいる列から」始まる（テストあり）。古い版は知らないキーを読み飛ばす（既存のテスト `a_newer_version_is_read_...` のとおり）。
- 「いまここ」の印: フォーカス中のペインで、選んでいる列のセルの上辺に 2px のオレンジの線と、光るタブと同じ光（斜線は省いた）。セルの地は、選んだ列だけカード色、ほかは帯の色。フォーカスの無いペインではオレンジなし。
- セルの中のボタン（戻る、⋯ など）を押しても、その列が選ばれ、ペインにフォーカスが移る。⋯ のメニューは、その列に対して働く。
- 並べ替えのドロップと Move Left/Right は、動かした列を選ぶ（ほかのペインも含め、見えたまま追う）。
- Ctrl+D（Clip Page）は「キーボードのあるページ」ではなく「選んでいる列（光っている列）」を切り抜くように変えた。ページを押すとその列が選ばれるので、ふだんは同じ。
- 名前の消え方: 名前は「戻る・再読み込み・ホームの分＋40px」が残るときだけ出す。こうすると狭めていくとき名前が先に消え、ボタンが畳まれても名前が戻ってこない（単調）。
- 行のボタンにツールチップは付けていない（ページの下に開いて見えない）。名前は More メニューとパレットで読める。
- サイト固有の見出しの地色（`Site.frame`）はやめ、テーマの役割（カード、帯）で描く。使わなくなった `frame` と `SOCIAL_HEADER_*` は削除。
- 列を選ぶコマンドとして Next Column / Previous Column も足した（Ctrl+PageDown/Up はフォーカス中の SNS ペインでは今までどおり列を移る）。新しいコマンドにはキーを割り当てず、メニューバーにも入れていない（共有ファイルの衝突を減らすため）。
- More メニューの角は 14（design.md のポップオーバーの段）。行の高さ 28、角 8。
- 空の画面の文: 最初は「… Add one to start.」としたが、2 行目に「Add / one to start.」と折れたので、用途を言う 1 文に縮め、幅の上限を 360 にした（8 枚目の撮影のあと。撮り直していない）。
- 借りた考え: TweetDeck（X Pro）の「列の見出しがそのままタブ」、VS Code の「アクティブなタブの上辺の線」、Chrome の「ドラッグしたタブが選ばれる」。コードは写していない。

## 4. テスト

```
[src\lib.rs] test result: ok. 204 passed; 0 failed; 0 ignored; ...
[tests\*.rs] すべて ok（confinement 4、listing 11、notes_load 5、notes_perf 1、ops 14、perf 2、regressions 3、review_fixes 20、text_files 10、watch 6）
[src\main.rs] test result: ok. 462 passed; 0 failed; 3 ignored; ...
cargo test -p app-core   ok
cargo test -p app        ok
cargo check -p app       ok
warnings: 0
```

足したテスト: `social.rs` の run（並び）、チップの前後の全組み合わせ（列数 0〜6 × 入る数 × 始まり）、「列を見せる」の最小移動、幅で入る数が 1〜6 に変わっても選んだ列が必ず見える、列を閉じたあと、列を足したあと、セルが狭いときに名前が先に消える、320 幅で 1 列のときマーク・More・閉じる・全チップが入る。`persist.rs` の往復、項目ごとの不正値、v0.3.50 のファイル。`social_deck.rs` の run の入れ替え・閉じた列・幅の変化。`commands.rs` の新コマンド。

## 5. 画面（`--fresh`、スクラッチの `--folder`、`-Temp .lane/tmp`、同時に 1 つだけ、撮ったらすぐ閉じた）。8 枚

- `.lane/shots/a-1-middle.png`: 4 列（Instagram、X、TikTok、Threads）、2 列が見える。左端に Instagram のチップ、X と TikTok のセル、右端に Threads のチップ、＋、⊠。X のセルにオレンジの線。ページは行のすぐ下から。
- `.lane/shots/a-2-left-chip.png`: 左の Instagram のチップを押したあと。並びが 1 つだけずれて Instagram と X、右端に TikTok と Threads のチップ。Instagram が選ばれ太字。
- `.lane/shots/a-3-menu.png`: Instagram の ⋯ を押した。メニューがページの上に出る（ページは周りで生きている）。Move Left は先頭なので薄い。Clip Page の横に Ctrl+D。
- `.lane/shots/a-4-drag.png`: 右端の Threads のチップを Instagram のセルへドラッグ。Threads が先頭へ移り、選ばれ、Threads と Instagram が見える。⋯ をもう一度押してメニューが閉じたことも確認。
- `.lane/shots/b-5-narrow.png`: 下と右のドックを出して約 404px のペイン。1 列（X）、左に Instagram、右に TikTok のチップ。
- `.lane/shots/b-6-320x220.png`: 分割と下のドックをドラッグして約 320×224。マーク、戻る・再読み込み・ホーム、⋯、×、両側のチップ、＋、⊠ がすべて入る。名前は先に消えている。
- `.lane/shots/c-7-light.png`: 明るいテーマ。選んだセルは白、ほかは帯の色。白いマーク（X）と水色（TikTok）は文字色に置き換わって読める。
- `.lane/shots/c-8-no-columns.png`: × を 3 回押して列 0。ペインは「SNS Columns」の 1 枚のタブ、中身は空の画面と Add Column。（このあと文を縮めた。撮り直していない）
- 拡大の切り抜き（新しい撮影ではない）: `.lane/scratch/zoom/a1-row.png`、`.lane/scratch/zoom/b6-row.png`

画面で確かめていないこと:
- チップにポインタを乗せたとき名前が伸びること（GPUI のホバーは本物のカーソルの位置で決まり、送れない）。
- キーで動くもの（Ctrl+D、Ctrl+PageDown/Up、パレットからの新コマンド）。修飾キーは送れない。テストのみ。
- 次の起動で run が戻ること（`--fresh` は保存しない）。テストのみ。
- 狭いセルで Back/Reload/Home が More に畳まれたメニュー（320 幅・4 列では畳まれない）。
- セル→セル、セル→チップのドラッグ、中クリックで閉じる、セルを別のペインやセクションへドラッグ（ペインごと動くはず）、ページを押すとその列が選ばれること、ページを押すとメニューが閉じること。
- ＋のサイト一覧と、空の画面の Add Column の一覧を開いたところ。
- SNS 列のペインが 2 つあるとき。

片付け: アプリのコピーは毎回閉じた（終了を確認）。`pwsh tools/dev/stop-test-browsers.ps1` は `No leftover test browsers.`。自分の使い捨てブラウザのプロファイル（`.lane/tmp/marktr-fresh`、128MB）は消した。

## 6. 弱い所、終わっていない所

- 行のボタンとチップにツールチップが無い（design.md 11 節の 6 に反する。ページの下に開くため）。キーボードで行のチップやセルにフォーカスを移す手段も無い（design.md 5 節の「キーボードのフォーカス」）。
- `tiles.rs` の `render_tab_strip` の SNS 用の分岐（＋と閉じる）は、もう通らない。共有ファイルの変更を小さくするため残した。消してよい。
- More メニューの穴は四角、メニューの角は丸いので、角の外にわずかに行の地が見える（Extract メニューと同じ）。
- ⋯ ボタンの位置を覚える表は、列を閉じても掃除していない（列の数だけ、ごく小さい）。
- 列が 340px のとき Instagram のログイン画面に横のスクロールが出る（サイト側の幅。以前から）。
- design.md 4 節の部品の表に「列の見出しの行（セルとチップ）」の型はまだ無い。設計側で足すなら、この形（高さ 34、セル内 8、ボタン 22・角 8、チップ 24・角 8、区切りの細線）を元にできる。
- 決めたこと（選択は保存しない、Ctrl+D は選んだ列）は `memory/decisions.md` に書いていない（共有の追記で衝突しやすいので、取り込む人に任せる）。
