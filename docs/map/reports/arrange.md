# レーン arrange の報告（2026-12-04）

持ち主の不満「4 分割すると 2×2 の正方形になって見づらい、手で並べ替えられない」に対して、(1) 新しいペインは横並びを優先する規則に変え、(2) Arrange（Columns / Rows / Grid / Turn Split / Even Out）を足した。

## 1. 足したファイルと変えたファイル（★ は複数レーンが触る共有ファイル）

足した:
- `crates/app/src/panes/arrange.rs`: 手で並べる純ロジック（`Arrangement`、`Refusal`、`PaneTree::arrange` / `arrangement` / `turn_split` / `even_shares`）とそのテスト 10 本。
- `crates/app/src/panes/plan_tests.rs`: 新しい分割規則（`PaneTree::plan`）のテスト 8 本（サイズと種類の総当たりを含む）。
- `crates/app/src/shell/arrange.rs`: シェル側。コマンドの実行、分割サイズの付け直し、断りの文をステータスバーとログへ、ステータスバーのペイン数ボタンと Arrange メニュー。

変えた:
- ★ `crates/app/src/panes.rs`: 分割の決め方だけ。`PaneKind::comfortable_width` を追加、`plan` を追加（`slot_of` を置き換え）、`open_in` / `place` / `new_tab` が `plan` を使う、`settle_pair` は「閉じた直後だけ」かつ各ビューの快適な幅で判定、`PaneTree` に非公開の欄 `settle` を 1 つ。既存テストのうち 5 か所を、何がなぜ変わったかのコメント付きで直した（4 節）。先頭に `mod arrange; mod plan_tests; pub use arrange::{Arrangement, Refusal};`。
- ★ `crates/app/src/commands.rs`: `Command::Arrange(Arrangement)`、`TurnSplit`、`EvenOut`。`MenuEntry::Submenu(&'static str, &'static [MenuEntry])`、`ARRANGE_HEADING`、`ARRANGE_MENU`。Window メニューに `Arrange ▸`。テスト 1 本追加、メニューのテスト 2 本をサブメニュー対応に。
- ★ `crates/app/src/ui.rs`: 「Arrange」の定数のかたまり 1 つ（`WIDE_VIEW_MIN_WIDTH` 520、`ARRANGE_MIN_WIDTH` 240、`ARRANGE_MIN_HEIGHT` 160、アイコン 5 つ）。
- ★ `crates/app/src/shell/mod.rs`: `mod arrange;` の 1 行だけ。
- `crates/app/src/shell/actions.rs`: `Shell::run` に 3 行、メニューの組み立てを `menu_item` に切り出してサブメニュー対応、テスト 1 本。
- `crates/app/src/shell/chrome.rs`: ステータスバーの「Social · 4 panes」の文字を `render_pane_count`（ボタン）に置き換えただけ。
- `crates/app/src/shell/file_tree/render.rs`: `MenuEntry::Submenu` の腕を 1 行（ツリーのメニューには無いので何もしない）。
- `crates/app/src/sections.rs`: 既定のセクションを組み立てる広さを 2400×1600 から「最初の窓のペイン領域」（`ui::initial_pane_area(false)`）に変えた。理由は 3 節の 4。

保存するレイアウトの形式は変えていない。新しいクレート、通信は無い。

## 2. ユーザーができるようになったこと

- ビューを開くと、まず横に並ぶ。持ち主の最大化した窓（ファイルツリーを隠して約 1700×950）で 4 つ開くと、幅 425 の 4 列になる（2×2 にならない）。列を足す余地が無くなったときだけ縦に積む。
- 幅が要るビュー（Storyboard、Content Calendar、Analytics、Asset Library、Convert / Compress）は、アプリが自分で選ぶ横分割で 520 px より細くされない。読むビュー（Browser、SNS Columns、Notes、Clips、Post Draft、Preview、空のタブ）は 320 px まで。
- フォーカス中のペインに余地が無くても、ほかのペインに余地があればそこを割る（前はフォーカス中のペインを置き換えていた）。
- ステータスバーの「Social · 4 panes」を押すと、上に Arrange メニューが開く: Columns / Rows / Grid（今の並びに印）、Turn Split（Ctrl+Alt+R）、Even Out。
- Window メニューの `Arrange ▸` と、コマンドパレット（「Arrange: Columns」など）からも同じ 5 つ。
- Columns: 全ペインを読み順で横一列、等幅。Rows: 縦一列、等高。Grid: 列を先に、行と列がなるべく同じ数（4 枚は 2×2、3 枚は上 2 下 1）。どれも 1 回押せば終わり、もう一度押せば等分に戻る。
- 手で選んだ並びは自動の下限より細くてよい。ただし 1 枚 240×160 まで。それを割るときは何も変えず、ステータスバー（とログ）に 1 文: 例「Four columns need a wider window. Widen it or close a pane.」
- Turn Split: フォーカス中のペインを含む分割を回す（横並び⇔縦積み）。両側の中身と比率はそのまま。下限を割るときは断る。
- Even Out: そのセクションの分割を全部等分に戻す。
- 並べ替えても、各ペインのビュー、タブ、ページ、フォーカスはそのまま（ペインの id を変えないので、ブラウザの WebView は作り直されない）。
- 手で選んだ形（Rows など）は、1 枚閉じても自動で横並びに戻されない。次にビューを開いて自動で割ったら、また元の「閉じたら横並びに直す」に戻る。

## 3. 指示書が決めていなかったことの判断（1 行ずつ）

1. Preview は読むビュー（320）に入れた。画像も動画もペインに合わせて縮むため。
2. 規則の 2 番「いちばん広いペインを横に」は「横に割って両方が快適な幅を保てるペインのうち、いちばん広いもの」と読んだ（同じ幅なら読み順で先）。いちばん広いのが Calendar で割れず、狭い Notes なら割れる場合に、縦積みへ落ちないように。
3. 規則の 3 番（縦積み）は書かれたとおり。来るビューの快適な幅は縦積みでは見ない（幅は変わらないので）。
4. 既定のセクション（Social / Story / Contents / Research）を 2400×1600 で組むと、新しい規則では Contents が 3 列（Asset Library | Post Draft | Calendar）になり、1440×900 の最初の窓で Calendar が 286 px になる。そこで最初の窓のペイン領域で組むようにした。結果の形は以前と同じ（Contents は Assets | (Post Draft / Calendar)、ほかは 2 枚横並び）。テストで確認。
5. `settle_pair`（3 枚から 1 枚閉じて縦に 2 枚残ったら横並びにする）を、毎フレームではなく「閉じた後」だけ効くようにした。そうしないと、ユーザーが Rows や Turn Split で縦に積んだ 2 枚が次のフレームで横並びに戻されてしまう。保存から読み込んだレイアウトにも手を出さない。判定も各ビューの快適な幅で（Calendar が 492 px になるなら回さない）。
6. Window メニューの「見出し Arrange」は、サブメニュー `Arrange ▸` にした（GPUI のメニュー項目に見出し専用の型が無い）。そのため `MenuEntry` に `Submenu` を足した。ステータスバーのメニューは見出し（ラベル）付きの平らな一覧。
7. 今の並びの印は、ステータスバーのメニュー（開くたびに作る）にだけ付けた。Window メニューは起動時に一度作る作りで、並びが変わるたびに作り直すと描画のたびに仕事が増えるので、印は付けていない。
8. 2 枚のとき Grid と Columns は同じ形になるので、印は Columns に付ける（「どれか 1 つのとき印」を守るため）。1 枚のときは印なし。
9. Grid の行の分け方: 列数は n 枚が入る最小の正方形の一辺、行はそれで足りる最小。行の差は 1 まで、多い行を上に。3 = 2/1、5 = 3/2、7 = 3/2/2、8 = 3/3/2。
10. 等分は、二分木を半分ずつ（前半は切り捨て）に割り、各分割に「前半の枚数 ÷ 全体」の比率を与えて作る。Even Out も同じ考えで、各分割を「その向きに並ぶ枚数」で割る（A | (B | C) なら 1/3 と 1/2。全部 0.5 にすると Columns の後の Even Out で等幅が崩れるため）。
11. 1 枚しかないセクションで 5 つのどれを押しても、「This section has one pane. Open another view first.」と言うだけ（メニュー項目は灰色にしない。灰色だと理由が言えないため）。
12. 断りの文はステータスバーとログ。通知は使わない（指示書どおり。通知はページを静止画に替えるため）。
13. Turn Split のキーは Ctrl+Alt+R（rotate）。登録簿、メモの編集欄、板、ツリー、ブラウザ自身のキーのどれとも重ならず、既存の Ctrl+Alt+B と同じ形。Columns / Rows / Grid / Even Out にはキーなし。
14. パレットの分類名は「Arrange」（「Arrange: Columns」）。Columns だけだと SNS の列と紛れるため。
15. 並べ替えにアニメーションは付けなかった（即座に変わる）。既存の「入ってくるペイン」の動きを全ペインに付けると、片側だけが葉の分割で、そのペインが幅 0 から伸びる動きになって不自然なため。
16. 下限 240×160 と快適な幅 520 は、出発値のまま変えていない（理由は 5 節）。
17. タブを別のセクションへドラッグしたときの `place` は、規則で割れる所が無ければ、これまでどおり最小を下回っても割る（置き換えない）。Calendar がここで 520 を割ることはあり得る。

ほかのアプリから借りた考え（コードは写していない）:
- tmux の `select-layout even-horizontal / even-vertical / tiled` → Columns / Rows / Grid。
- VS Code の「Toggle Vertical/Horizontal Editor Layout」、i3 / sway の `layout toggle split` → Turn Split。

## 4. テストの結果

`pwsh tools/dev/check.ps1 -Lane arrange`:

```
== cargo test -p app-core
   [src\lib.rs] test result: ok. 204 passed; 0 failed; 0 ignored
   （tests\*.rs もすべて ok）
== cargo test -p app
   [src\main.rs] test result: ok. 470 passed; 0 failed; 3 ignored
== cargo check -p app
== summary
cargo test -p app-core   ok
cargo test -p app        ok
cargo check -p app       ok
warnings: 0
```

`cargo check` に警告なし。新しいテストは 20 本（arrange.rs 10、plan_tests.rs 8、commands.rs 1、actions.rs 1）。

規則の変更で直した既存テスト（どれもコメントに「Changed with the side-by-side rule (2026-12-04)」と理由を書いた）:
- `opening_splits_in_half_alternating_direction` → `opening_splits_in_half_side_by_side_first`: 交互（横・縦・横）から横 3 本に。
- `a_split_never_goes_below_the_minimum_size`: フォーカス中が割れなくても、余地のある Notes を縦に割るようになった。全部 600×400 になってから置き換わることを確かめる。
- `open_in_uses_the_real_split_ratio` と `a_shrunk_pane_is_reused_instead_of_split`: Assets / Calendar は横に 520 要るようになったので、読むビューに差し替え。縮めたペインの代わりに広い隣が割れること、どこにも余地が無いときだけ置き換えることを確かめる。
- `three_panes` の説明文: Browser と Storyboard が縦積みでなく横並びになった（入れ子は同じなので、使うテストはそのまま通る）。

主なテストの中身:
- 1700×950 で読むビュー 4 つ → 横 4 列、各 425 幅。New Tab 4 回でも同じ。
- 1050×900 → 最初の 2 つは横、残り 2 つは縦に積んで 2×2（列の余地が無いので以前と同じ結果）。
- Calendar は自動の横分割で 520 を割らない（900 幅なら縦積み、1200 幅なら横）。
- 総当たり: 幅 400〜2600、高さ 300〜1500、隙間 0 と 8、ビューの並び 4 通りで `open_in` と `place` を計 1 万回以上。割ったときは両側が快適な幅（横）か最小の高さ（縦）を保つこと、縦に積んだときは横に割れるペインが無かったこと、フォーカス優先・広い順・高い順を守ること、置き換えたときはどのペインにも余地が無かったことを毎回確かめる。
- 1〜8 枚 × 3 つの並び: 読み順、フォーカス、ビューが変わらない、分割は全部新しい id で比率つき、行は等高で行の中は等幅、Even Out がその比率を変えない。
- 下限: 7 列は 1700 幅で断る（6 列は通る）。断ったときは木もフォーカスも変わらない。文は 2 文（何が邪魔か、出口）。
- Turn Split: フォーカス中のペインの分割だけ回り、比率 0.6 が残る。戻すと Columns に戻る。下限を割る向きは断り、木は変わらない。
- 手で選んだ形は 1 枚閉じても `settle_pair` が直さない。保存から読んだ木も直さない。Calendar と Notes の縦 2 枚は、幅 1000 では横にしない（492 になるため）、1200 ならする。
- 並べた木を `persist` で保存して読み戻すと、木、フォーカス、比率（4 桁）が同じで、並びも同じと判定される。
- 既定のセクションは、最初の窓でどのビューも快適な幅を割らない。

## 5. 画面での確かめ（スクリーンショット 8 枚、`.lane/shots/`）

起動は、窓の大きさを起動時に決めるため `--fresh` の代わりに `--state-file`（自分のレーンの `.lane/tmp/state-*.json`。持ち主の保存には触れない。ブラウザは使い捨てのプロファイル、`-Temp .lane/tmp`）と、空の試験フォルダ `.lane/scratch/arrange-check`。セクションは「Arrange」1 つだけで始め、Social のセクションは一度も開いていない。Browser は 1 枚だけ、https://example.com/ （ログイン不要）。アプリは 1 度に 1 つ、撮り終えたら閉じた。

- `a-1-columns.png`（暗いテーマ、窓 1880×1010、ファイルツリーなし）: Browser、Notes、Clips、New Tab の順に開いた結果が、等幅（約 456）の 4 列。2×2 にならない。4 つ目（New Tab）は、いちばん広かった Browser の隣（2 列目）に入った。
- `a-2-menu.png`: ステータスバーの「Arrange · 4 panes」を押すと、上向きにメニュー。見出し Arrange、✓ Columns、Rows、Grid、区切り、Turn Split（Ctrl+Alt+R）、Even Out。ページの上にちゃんと重なった。
- `a-3-rows.png`: Rows。4 枚が等高で縦一列、順番（Browser、New Tab、Notes、Clips）とフォーカス（New Tab のオレンジ枠）はそのまま。ページも表示されたまま。
- `a-4-grid.png`: Grid。上 2 枚・下 2 枚の等分。ページは表示されたまま。
- `a-5-turn.png`: Turn Split（フォーカスは New Tab）。上の行の「Browser | New Tab」が「Browser の下に New Tab」に回り、下の行「Notes | Clips」はそのまま。比率 0.5 も保たれた。
- `a-6-columns.png`: もう一度 Columns。等幅の 4 列に戻った。
- `b-7-narrow-refused.png`（明るいテーマ、窓 1100×800、ファイルツリーあり）: 同じ 4 つを開くと、横 2 枚の後は列の余地が無いので縦に積んで 2×2（Browser / New Tab | Notes / Clips）。そこで Columns を押すと、並びは変わらず、ステータスバーに「Four columns need a wider window. Widen it or close a pane.」。明るいテーマで、ボタンも文も読める。
- `c-8-window-menu.png`: 境目のつまみを右へドラッグ（Browser が広くなっている）してから、Window メニュー → Arrange ▸。New Tab / Close Pane / Next Tab / Previous Tab の下に Arrange ▸、開いたサブメニューに 5 つ（Turn Split のキーつき）。この後スクリーンショットなしで Even Out を押し、保存ファイルの比率が 3 つとも 0.5 になったことを確かめた。比較のため、同じドラッグだけをした別の起動では、その分割が 0.814 で保存された（つまり Even Out が効いた）。

画面で確かめていないこと:
- SNS Columns のペインを並べ替えたときにページが残るか（規則どおり Social のセクションと SNS のペインは開いていない）。Browser と同じく、ペインの id で WebView を持つ作りなので同じはずだが、未確認。
- ページが「読み込み直されていない」こと自体。各スクリーンショットでページは表示されたままで、コード上も WebView は作り直されないが、読み込み直しの有無は画面からは判定していない。
- Ctrl+Alt+R（修飾キーは送れない）。テストで、キーが解釈でき、ほかと重ならないことだけ確かめた。
- コマンドパレットの 5 行（テストで、パレットに入ること、表示名が「Arrange: Columns」などであることを確かめた）。
- スクロール位置の保持（6 節）。
- 快適な幅 520 の見た目（Calendar や Storyboard を 520 で開いて見ていない）。

画面で気づいたこと:
- 4 つ目のビューは右端ではなく、いちばん広いペイン（たいてい最初のペイン）の隣に入る（`a-1`: Browser | New Tab | Notes | Clips）。規則どおりだが、「開いたものは右端に」と思う人には意外かもしれない。
- 1 回だけ、送ったドラッグの結果が説明できない値（0.337）で保存された。その回はスクリーンショットを撮っておらず、Arrange を一度も使う前だった。同じドラッグの別の 2 回は見た目どおり（0.81 前後）。既存のつまみのドラッグか送信の道具の側だと思うが、確かめていない。

## 6. 弱い所・やり残し

- スクロール位置: GPUI の要素の状態（`id` + `overflow_y_scroll`）でスクロールを持っているビュー（Notes のプレビュー、Content Calendar、New Tab の選ぶ画面、Post Draft の一部、Convert / Compress の一覧）は、Columns / Rows / Grid の後に先頭へ戻るはず（状態の鍵が要素の道筋で、木の入れ子が変わると道筋が変わる）。今でもペインを割ったり閉じたりしたときに同じことが起きている。自前のスクロールの持ち手を持つもの（Notes の編集欄、Clips、Asset Library、ページ）は残る。直すには各ビューが (セクション, ペイン) ごとに `ScrollHandle` を持つ必要があり、ほかのレーンのファイルなので手を付けていない。Turn Split は分割の id を変えないので、こちらは残るはず（未確認）。
- Window メニューには今の並びの印が無い（3 節の 7）。
- 快適な幅 520 と下限 240×160 は、画面で調整していない出発値のまま。
- 取り込みの注意:
  - `PaneKind` に新しい種類（例: lane-guide の Guide）が入ると、`PaneKind::comfortable_width` の `match` がコンパイルエラーになる。Guide は読むビューなので `MIN_PANE_WIDTH` の側へ。`plan_tests.rs` の `the_wide_views_are_named_and_the_rest_read_at_the_minimum` の一覧にも足す。
  - `MenuEntry` に `Submenu` を足したので、ほかのレーンが `MenuEntry` を網羅的に `match` していると、腕を 1 つ足す必要がある。
- `split_target` の `squeeze` 引数は、いまは常に `true` で呼ばれる（`new_tab` が `plan` に移ったため）。変更を小さくするため残した。
- `memory/decisions.md` には書いていない（共有ファイルのため）。3 節の判断、特に 4（既定のセクション）と 5（`settle_pair` は閉じた後だけ）は、取り込む人が記録してほしい。
