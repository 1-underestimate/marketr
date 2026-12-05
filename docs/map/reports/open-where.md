# 枝 open-where の報告

左のバーのビューのボタンは「開いているものへ行く」ようになり、どこに置くかを選べるようになった（Alt+クリック・右クリックのメニュー、ペインへのドラッグ）。セクションのペインには上限（既定 6、設定で 4〜8）がある。

## 1. 足したファイル・変えたファイル（★ は共有ファイル）

足した:
- `crates/app/src/open_where.rs`: 純ロジック。一つだけのビュー（`is_single`）、上限の既定値と範囲、`Recent`（最後に使ったペイン）、`find_open` / `on_click`（クリックで何が起きるか）、`plan_view` / `plan_new` / `plan_tab` / `menu_line`（置き場所の判断と断る理由 `Why`）、`area_at`（ドロップの領域）、`same_page`（掃除した URL で同じページか）、`tab_count`、文。テスト 14 本。
- `crates/app/src/panes/sides.rs`: ペインの木の操作。`Side`、`Blocked`、`room_beside` / `insert_beside`（横に新しいペイン）、`room_to_move` / `move_beside`（ペインを id のまま動かす）、`replace_view`、`room_for_new` / `open_new`（ほかのビューを置き換えない開き方）、`new_tab_within`。テスト 7 本。
- `crates/app/src/shell/open_where.rs`: 画面側。クリック、メニュー、ドラッグ中の領域の表示、ドロップ、上限の設定、帯の頁数。

変えた:
- ★ `crates/app/src/panes.rs`: `mod sides;` と `pub use` の 2 行だけ。公開の関数・既存のテストはそのまま（全部通る）。
- ★ `crates/app/src/ui.rs`: 末尾に「Open where」の定数のかたまり（`DROP_EDGE_SHARE` ほか）と `rail_open_dot_left()`。
- ★ `crates/app/src/commands.rs`: `Command::OpenAt(PaneKind, Placement)`（パレットの「Open X Here / to the Right / Below / in New Tab」、id は `view.open-right.calendar` など）。`Command::Open` の説明を新しい動きに。テスト 1 本。
- ★ `crates/app/src/shell/mod.rs`: `mod open_where;`、`Shell` の欄 1 つ、`Layout` の受け取り、`Shell::open` を `open_view` に、`new_tab` に上限、`show_in` と `drop_on_section` に「一つだけ」の確かめ、`render` に 1 行。
- ★ `crates/app/src/shell/tiles.rs`: ペインのカードに `on_drag_move`（2 種）、`DraggedView` の `drag_over` と `on_drop`、タブの `on_drop` を `drop_tab` に、上からの光（`drop_veil`）の代わりに `render_drop_area`、`DraggedTab::pane`、`TabPreview` を `pub(super)`、Browser の帯に頁数。
- `crates/app/src/shell/nav_rail.rs`: クリック（Alt でメニュー）、右クリック、ドラッグ、点。
- `crates/app/src/shell/actions.rs`: `Open` → `go_to_view`、`OpenAt` → `place_view`。
- `crates/app/src/shell/browser.rs`: 同じページのタブへ行く（`tab_showing`）、`page_count`、`browse` と `open_in_browser_tabs` が上限に従う、New Browser Tab の行き先。
- `crates/app/src/persist.rs`, `shell/saving.rs`, `shell/settings.rs`: 設定 `Panes per section`（保存のキー `panes_per_section`、4〜8、範囲外は近い方へ、数でなければ既定にして報告）。テスト 1 本と往復のテストに 1 行。
- `crates/app/src/store.rs`: テストの `LayoutView` に新しい欄を 1 行（コンパイルのため）。
- `crates/app/src/main.rs`: `mod open_where;`。`crates/app/src/nav.rs`: 説明のコメントだけ。
- `tools/ui-check/post.ps1`: 手順 `hold:x1,y1,x2,y2`（押したまま動かす）と `release:x,y` を足した。ドラッグの途中を撮るため。

## 2. ユーザーができるようになったこと（操作の入口）

- **左のバーのビューのボタンを普通にクリック**（`Ctrl`+数字、パレットの「Open X」も同じ）: そのビューがこのセクションで開いていれば、そのペインにフォーカスが移る（複数なら最後に使ったもの）。もうフォーカスがあれば何も起きない。ほかのセクションにだけあれば、そのセクションに切り替えてフォーカスし、ステータスバーに「Storyboard is in Story.」と出る。どこにも無いときだけ新しく開く。
  - 例外: フォーカスしているのが空のタブ（`Ctrl+T` の New Tab）なら、クリックしたビューがそこに入る（一つだけのビューがこのセクションにあるときは、そちらへ行く）。
- **点**: このセクションで開いているビューのボタンには、アイコンの下に小さな点が付く（ふだんは控えめな色、フォーカス中のものはオレンジ）。
- **ボタンを Alt+クリック、または右クリック**: メニューが開く。見出し（ビュー名）、`Go to Open One`（開いているときだけ）、`Open Here`（フォーカス中のペインの中身と入れ替え）、`Open to the Right`、`Open Below`、`Open in New Tab`（新しいタブが行く場所）。できない行は灰色で、下に理由（`Too small to split`、`At this section's limit of 6 panes`、`Open in this section already`、`Already here`）。パレットにも同じ 4 つが全ビュー分ある（フォーカス中のペインに対して）。
- **ボタンをペインへドラッグ**: ペインの上で、左・右・上・下（その側に新しいペイン、ペインを半分に割る）と真ん中（そのペインの中身を置き換え）の 5 つの領域。行き先が明るくなる（真ん中は上からの光、横は半分）。置けないときは灰色で理由が出る。落とすとその通りになる。
- **ペインのタブを別のペインへドラッグ**: 同じ 5 つの領域が出る。真ん中は前と同じ入れ替え、横はそのペインをその側へ動かす（中身・タブ・ページはそのまま）。
- **一つだけのビュー**（Content Calendar、Analytics、Clips、Asset Library、Guide、Convert / Compress）は、同じセクションに二つ目が開かない。どの開き方でも今あるものへ行く。メニューやドラッグで場所を言うと、今あるものがそこへ動く（メニューの表示は `Move Here` / `Move to the Right` / `Move Below`）。別のセクションへタブを落としたとき、そこに同じものがあれば断ってステータスバーで言う。
- **上限**: 設定（`Ctrl+,` か右上の歯車）→ Layout → **Panes per section**（4 5 6 7 8、既定 6、保存される）。上限で新しいビューを開こうとすると何も変わらず、ステータスバーとログに「This section is at its limit of 6 panes. Close one, or use Open Here.」。New Tab も同じく断る（「…or raise it in Settings.」）。中身の入れ替え・ペインの移動は上限に関係なくできる。何も勝手には閉じない。
- **Browser**: 同じペインで開いているページ（`clean_url` で掃除したあと、スキームとホストの大小文字と末尾の `/` だけ同一視）をもう一度開くと、そのタブへ行く。メモのリンク、ページからの新しいタブ、投稿の Open all が対象。15 枚から帯に「15/20」と控えめに出る（上限 20 はそのまま）。

## 3. 指示書で決まっていなかったこと（各 1 行）

- ペインは 1 つのビューしか持たない（帯のタブは Browser のページ、Notes のメモ、SNS の列）。だから上限では「タブとして開く」ではなく、文を出して断る形にした（指示書の代わりの案）。
- 空のタブにフォーカスがあるときの普通のクリックは、そこを埋める（Ctrl+T のあとに左のバーで選ぶ流れを壊さないため）。
- ほかのセクションにだけあるとき切り替えるのは、全ビュー同じにした。Notes や Browser は「ここに欲しい」と思う人もいるはず。そのときは Ctrl+T してからクリック、か右クリック → Open … で、ここに開ける。
- 一つだけのビューは、場所を言われたら断らずに今あるものを動かす（真ん中なら入れ替え）。`Open in New Tab` だけは灰色。
- タブのドラッグにも横の領域を付けた（「両方のドラッグを同じ見た目・同じふるまいに」を、ペインを横へ動かす動きとして実装）。
- 真ん中で置き換えるとき確認を出すのは、ページを持つ Browser ペインだけ。メモ・ボード・下書きは閉じるときに保存されるので聞かない。
- `Shell::open`（ほかのビューからの「Open Calendar」ボタン、メモ・下書き・ボードを開く、Guide、SNS の列を足す、プレビュー）も新しい規則を通る。割る余地が無いとき、前はフォーカス中のビューを黙って置き換えていたが、今は断って文を出す（`PaneTree::open_in` 自体は残してある）。
- New Browser Tab を Browser 以外のペインから使うと、セクションの Browser ペインにページを足す（新しいペインを作らない）。
- 上限は新しいペインにだけ効く。タブを別のセクションへ落とす移動は、今まで通り `MAX_PANES`（8）まで。上限より多いペインを持つ保存済みのレイアウトはそのまま。
- 「最後に使った」はメモリの中だけ（保存しない）。起動直後は読む順で最初のもの。
- ドラッグ中、ページ（WebView）の上でも領域が見えるよう、領域の形にページを切り抜く（SNS の列の More メニューと同じ `WebLayer` の Popup の穴）。
- 文はステータスバーで切れないよう 80 字以内にした（最初の画面確認で長い文が切れたため）。

他のアプリから借りた考え（コードは写していない）: VS Code・JetBrains のエディタグループのドロップ（端の 1/4 で横、真ん中で置き換え）、VS Code のアクティビティバー（押すと開いているところへ）、ブラウザの「このタブに切り替え」、macOS の Dock の起動中の点。

## 4. テスト

- `cargo test -p app-core`: `test result: ok. 254 passed; 0 failed`（結合テストもすべて ok）
- `cargo test -p app`: `test result: ok. 613 passed; 0 failed; 4 ignored`（新しいテスト 23 本: `open_where::tests` 14、`panes::sides::tests` 7、`persist` 1、`commands` 1）
- `cargo check -p app`: 警告 0（`tools/dev/check.ps1 -Lane open-where` の summary: ok / ok / ok、warnings: 0）
- 既存のテストは 1 本も変えていない（`panes.rs` のテストは全部そのまま通る）。

## 5. 画面での確認（`--fresh`、`--folder .lane/scratch/s1`、`--section 3`、`--nav-expanded`、アプリのコピー 1 つ、6 枚。終わったあとアプリは残っていない。`stop-test-browsers.ps1`: `No leftover test browsers.`）

- `.lane/shots/ow-1.png`（暗）: Contents。Asset Library（オレンジ、フォーカス中）、Content Calendar、Post Draft のボタンに点。
- `.lane/shots/ow-2.png`（暗）: 左のバーの Content Calendar を押したあと、既存の Calendar ペインにフォーカス（オレンジの枠、光るタブ、右下に Content Calendar）、ペインは 3 のまま。続けて Notes を右クリックしたメニュー: Notes / Go to Open One / Open Here / Open to the Right（灰、Too small to split）/ Open Below（灰、同じ）/ Open in New Tab。
- `.lane/shots/ow-3.png`（暗）: Clips のボタンを押したまま Asset Library の下の方へ。カードの枠がオレンジ、下半分が行き先として光り、指の下に「Clips」のチップ。
- `.lane/shots/ow-4.png`（暗）: 離したあと、Clips が Asset Library の下に入った（4 panes、Clips がフォーカス）。設定のダイアログに新しい行「Panes per section 4 5 6 7 8」（6 が選択）。
- `.lane/shots/ow-5.png`（明るいテーマ）: 上限を 4 にして Convert / Compress を押した。何も開かず、ステータスバーに上限の文。ここで文が長くて切れていたので、そのあと短くした（短くした文は画面ではまだ見ていない。テストで 80 字以内を確かめている）。明るいテーマでも点が見える。
- `.lane/shots/ow-6.png`（明るい）: Storyboard を押した。Story に切り替わり Storyboard にフォーカス、ステータスバーに「Storyboard is in Story.」。

画面で見ていないもの:
- Alt+クリック（修飾キーは送れない）。右クリックと同じ関数を呼ぶだけ。メニューの中身はテスト（`menu_line`）、動作はパレットのコマンド `view.open-*.*` と同じ道。
- `Ctrl`+数字（修飾キー）。`Command::Open` は左のバーと同じ `go_to_view`。
- メニューの項目を押したときの動作（Esc で閉じただけ）。`Move …`（一つだけのビューを動かす）、入れ替え、Browser を置き換えるときの確認。
- タブを横の領域へドラッグしてペインを動かす動作、灰色の（置けない）ドロップ領域の見た目。
- ページ（Browser・SNS の列）の上での領域の見え方（ページの切り抜き）。
- Browser の同じページのタブへ行く動き、15/20 の表示、New Tab を上限で断る文。
- Alt を押したとき Windows がメニューバーに移る挙動と干渉しないか。

## 6. 弱いところ・やり残し

- `docs/guide/usage.md`・`usage.ja.md`（アプリに組み込まれる案内）は、この枝の範囲（`crates/app` だけ）の外なので直していない。「ビューを開く」の節の「3 つの入口はどれも同じことをする」が古くなった。設定の表にも Panes per section が無い。取り込むときに直す必要がある。
- 左のバーのツールチップは名前だけで、右クリックでメニューが出ることは画面のどこにも書いていない（見つけやすさの課題）。
- 「最後に使った」は保存しないので、起動直後は読む順で選ぶ。
- 上限の文はログにも出すが、通知にはしない（design.md 8 節どおり）。気づかれにくいかもしれない。
- `post.ps1` に手順を 2 つ足した（共有の道具。取り込むかどうかは判断してほしい）。
