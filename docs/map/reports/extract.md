# extract の枝: 作業者の報告（2026-12-03）

見ているページをメモにする機能を実装した。テストは通過、`cargo check` は警告なし。

## 司令塔からの注意（取り込む人へ）

この枝でいちばん大事なのは、指示書の「越えてはいけない線」: **ユーザーが開いて、いま見ているページだけを読む。ほかのページを取りに行かない、裏で読み込まない、やり直さない、巡回しない、別のブラウザに見せかけない、サイトの検査をすり抜けない。ページの中身を書き換えない、押さない、Cookie や保存領域やトークンを取らない。** 差分の全部の JS（`crates/web-pane/src/extract/*.js`）と、それを走らせる Rust を、この線に照らして読むこと。

- 「似たものを選ぶ」は、選んでいる間、ページの上に囲みを描き、クリックがページに届かないようにしている。終わったとき（選んだ、Esc、Cancel）に、足した物が全部ページから消えること、リスナーが残らないことを確かめる。
- DevTools プロトコルの `Runtime.evaluate`（awaitPromise）を使っている。ページからアプリへの web message は切ったまま、と作業者は書いている。プロトコルで呼べる範囲が、読むためのスクリプトの実行だけに限られていること（ネットワークの操作、Cookie の読み出し、別ページへの移動などを呼んでいないこと）を確かめる。
- ページから来た文字列は全部データとして扱われているか（エスケープ、URL の掃除、大きさの上限）。

## 1. ファイル（★ は共有ファイル）

- 追加: `crates/app-core/src/extract.rs`、`extract/tests.rs`（JSON を読む、Markdown を組み立てる、1 MB で切る、保存）
- 追加: `crates/web-pane/src/extract.rs` と、読むだけのスクリプト `extract/{common,text,links,table,pick}.js`
- 追加: `crates/app/src/extract_io.rs`（保存と、ステータスバー・Log の文言）
- 変更: `crates/app-core/src/clips.rs`（frontmatter と見出しの書き出し、安全な保存を、クリップと共用にした）、★`app-core/src/lib.rs`
- 変更: `crates/web-pane/src/view.rs`、`native.rs`、`icons.rs`、`lib.rs`、`Cargo.toml`（serde_json の `raw_value` の機能。`Cargo.lock` は変わらない）
- 変更: ★`crates/app/src/commands.rs`、★`ui.rs`（定数のかたまり 1 つ）、`shell/browser.rs`、`shell/actions.rs`、`clip_io.rs`、`main.rs`
- 新しいビューは作っていない（`is_built` は変えていない）。

## 2. できるようになったこと

- Browser のツールバーの Clip の隣に `Extract`。メニューは Text / Links / Table / Pick similar items。
- Text: 記事を、見出し・段落・リスト・引用・コード・表の Markdown に。本文の中のリンクはアドレスつきで残る。
- Links: 見えているリンクを、アドレスごとに 1 つにまとめて、ページの順に。
- Table: ページの表を Markdown の表に。文字を選んでいれば、その表か、いちばん近い表だけ。
- Pick similar items: 指している項目を囲み、同じ形の項目を点線で囲む。クリックでまとめて保存。Esc か `Cancel pick` でやめる。
- 保存先は `clips/`、`extract:` のキーがついたクリップ。ステータスバーと Log に 1 行（通知は出さない）。隣の Notes でメモが開く。Clips の一覧にも出る。
- 抜き出すものが無いとき、読み込めなかったページでは、そう言って何も保存しない。
- パレットと Browser メニューに 4 つのコマンド（キーなし）。

## 3. 指示書にない判断

- Extract は Browser のペインだけ。SNS の列には付けていない。
- ページの h1 は `##` に 1 段下げた。
- 表: 見出しの行が無ければ空の見出しを付ける。セルの中の改行は `<br>`、colspan は空のセルで埋める。
- Links: 同じページの中を指すリンク（`#…`）は入れない。
- Pick: 項目のリンクは「文字を持つ最初のリンク」。
- 読み込みに失敗したページの判定は 2 重: スクリプトで `location.protocol`（エラーページは `chrome-error://`）、view の側で、キャンセル以外の失敗を失敗のまま持つ。
- 大きさの上限: Markdown は 1,000,000 バイト。ページの中では 1,500,000 UTF-16 単位で止め、Rust の側は 4.8 MB を超える結果を読まない。
- 抜き出した中身は、クリップボードに写さない。
- 借りた考え（コードは写していない）: 本文の選び方は Readability（Mozilla、Apache-2.0）の段落の加点、リンクの密度、周りの要素の class 名による除外。選ぶ操作は、Web Scraper 系の「似た要素を選ぶ」と、DevTools の要素ピッカーの囲み。

## 4. テスト

- app-core: 134 passed（統合も全部 ok）。web-pane: 59 passed。app: 326 passed。
- `cargo check -p app` は警告なし。web-pane と app-core の `--all-targets` も警告なし。
- JS は別に、ヘッドレスの Edge で、127.0.0.1 に置いた手元の試験ページに対して確かめた。

## 5. 画面（`.lane/shots/`、8 枚）

`extract-1-menu`（メニュー）、`extract-2-text-note`（Wikipedia の本文がメモになり、隣で開いた）、`extract-3-pick-outline`（HN で 1 件が実線、残り 29 件が点線）、`extract-4-list-note`（「Saved 30 items」。この時点では行頭の番号がリンクになっていた。直したあとはファイルで確かめた）、`extract-5-clips-view`、`extract-6-nothing-and-failed`（表の無いページで「No table was found… Nothing was saved.」。**同時に、読み込めなかったページのエラーページを保存してしまう不具合も写っている。直したあと、同じ手順で何も保存されないことをファイルで確かめた。画面では見ていない**）、`try-1`、`try-2`。

## 6. 確かめていないこと・弱い所

作業者の報告は、保存されたファイルの例の途中で切れて届いた。弱い所の節は受け取れていない。取り込むときに、上の「線」と、直したあとに画面で見ていない 2 点（一覧の行頭の番号、読み込めなかったページ）を自分で確かめること。
