# レーン post-insight 報告（2026-12-05）

指示書の 1（広告を隠す）・2（スコア）・4（Clips の右クリック、複数選択、削除、編集、ラベル）を全部実装した。git は触っていない。

## 1. 足した・変えたファイル（★ = 複数の作業役が触る共有ファイル）

新しいファイル
- `crates/app-core/src/clips/score.rs`: X Score の `calculateScore` を Rust に移した純関数（`engagement_score`、`EngagementScore`、`js_length`）とテスト
- `crates/app-core/src/clips/score/parity.mjs` / `parity.json`: 比較表（34 行）と、それを作る・確かめる node のスクリプト
- `crates/app-core/src/clips/tags.rs` と `tags/tests.rs`: ラベル（frontmatter の `tags`）の読み書き、`Workspace::set_clip_tags`、`frontmatter_close_line`
- `crates/app/src/clip_actions.rs`: Clips の操作（11 個）、メニューの並び、複数選択、ラベルの箱の計算、削除の問い
- `crates/app/src/post_insight.rs`: Log の 1 行
- `crates/web-pane/tests/post_clip/ads.html`、`ads-xweb.html`: 広告と X Score のバッジのフィクスチャ

変えたファイル
- web-pane: `post_clip.rs`（`PostPage`、`page_script`、`HIDDEN`、`hidden_params`/`hidden_count`）、`post_clip/core.js`（スコアの式と表示、隠した数）、`post_clip/x.js`（広告の判定、セル、スコアの入力、押下に `chars`/`media`/`verified`）、`post_clip/start.js`（広告を隠す、スコアを出す、バッジがあれば出さない）、`native.rs`（設定つきでスクリプトを入れ直す、ページを離れるとき数を聞く）、`view.rs`（`BrowserOptions::post_page`、`set_post_page`、`BrowserEvent::AdsHidden`）、`lib.rs`、`tests/post_clip/check.ps1`
- app-core: `clips/post.rs`（`score` を frontmatter と数の行に、`note_score`）、`clips/post/tests.rs`、`clips.rs`、★`lib.rs`（再エクスポートを足しただけ）
- app: `clip_list.rs`（スコア、ラベル、並び替え、ラベルの絞り込み）、`clip_io.rs`、`shell/clips.rs`（画面）、★`commands.rs`（`Command::Clip(ClipAction)` を 1 つ足し、各 match に 1 行ずつ）、`shell/actions.rs`、★`shell/mod.rs`（設定の 2 フィールドを足しただけ）、`shell/settings.rs`、`shell/browser.rs`、`persist.rs`、`store.rs`、`shell/saving.rs`、`shell/file_tree/mod.rs`（`reveal`）、`shell/storyboard.rs`（`board_in_section`、`put_clips_on_board`）、`shell/board/view/panel.rs`（`place_notes`）、★`ui.rs`（定数を 1 ブロック）、`main.rs`
- 文書: `docs/guide/usage.md`、`usage.ja.md`、`THIRD_PARTY_NOTICES.md`（X Score の MIT 表示）、`memory/decisions.md`（2026-12-05 の項）

## 2. 持ち主ができるようになったこと（操作の入口）

- 広告: アプリの Browser / SNS 列の x.com で「Ad」「プロモーション」の投稿の枠が消える。ページを離れると Log パネルに `Hid 3 promoted posts on a page of x.com.`。止めるのは Settings（Ctrl+,）→ Browser → Hide ads on X。
- スコア: x.com の各投稿の Clip ボタンの左に灰色の `0.20` のような数（ポインタで説明）。Clip すると `score: 0.20` が frontmatter に入り、数の行の後ろに `Engagement score: 0.20.`。X Score 拡張機能が入っていればその数だけ。止めるのは Settings → Browser → Engagement score on posts。
- Clips の並び: 検索欄の右の Newest / Score ボタン。行に `score 3.61`。
- 右クリックのメニュー（Clips の行）: Open Note（Enter）、Open Page in Browser、Edit、Copy Link as Markdown、Copy Address、Copy Text、Put on Board、Labels...、Show in File Tree、Rename...（F2）、Delete（Delete キー）。コマンドパレット（Ctrl+Shift+P）に「Clips: ...」で同じもの。一覧の中で Menu キー / Shift+F10 はパレットを開く。
- 複数選択: Ctrl+クリックで足す／外す、Shift+クリックで範囲、↑↓で移動。メニューは選んだ全部に働く（Open・Edit・Rename・Show in File Tree は 1 件のときだけ）。
- 削除: 件数入りの確認（Delete 3 clips? → Delete All）のあと、ごみ箱へ。
- ラベル: Labels... で、フォルダで使っているラベルが箱つきで出る（一部だけにあるものは横棒）。クリックで切り替え、新しいラベルは欄に打って Enter（または Apply）。行に小さいチップ、一覧の上のラベルの列で絞り込み（複数は全部を持つもの、もう一度で解除）。検索欄でもラベルで探せる。

## 3. 指示書で決まっていなかったこと（1 行ずつ）

- スコアの文字数は X Score と同じ「本文要素の textContent の長さ（UTF-16）」。ページが押下に `chars` を入れ、ホストはそれで計算（無ければ本文の長さ）。表示とクリップの数が一致する。
- 投稿に見える数が 1 つも無いときはスコアを付けない。
- 設定は文書の始まりで固定（スクリプトの頭の `OPTIONS` の行）。変えると追加済みのスクリプトを外して入れ直す。Clip ボタンを切ってもスコアと広告隠しは動く。
- 隠した数は、ホストがページを離れるとき（`NavigationStarting`、同じ文書内の URL 変化 `SourceChanged`）にその world へ `Runtime.evaluate` で聞く。スクリプトから binding は呼ばない（押下だけ、のまま）。
- 投稿ページの中心の投稿は広告でも隠さない。スコアの幅は 46px 固定（式の最大 246.01 まで入る）。
- Delete と Move to Recycle Bin は 1 項目（Delete）にまとめた。
- F2・Delete・Enter はレジストリのキーにせず、Clips の一覧が自分で受ける（ファイルツリーが同じキーを持ち、キーの重複を禁じるテストがあるため）。
- Menu キー / Shift+F10 は、右クリックメニューをキーで開く手段が UI キットに無いので、コマンドパレットを開く。
- Open Beside、New Post Draft from Clip は入れていない（アプリに「横に開く」「文から下書きを始める」入口が無い）。
- クリップをボードへドラッグする操作は今のアプリに無い。Put on Board はボードのパネルの「メモを置く」と同じカードを、見えている中央に横並びで置く（このセクションの Storyboard、フォーカスのあるもの優先）。無ければ灰色で「(open a board in this section first)」。
- ラベル: 新しいキーは `tags: [a, b]`。既にある形（1 行のリスト、複数行のリスト、文字列 `tags: a, b`）はその形で書き戻す。`tags: #a`（YAML ではコメント）、`[a, #b]`、入れ子、`{}`、`|`、`&`、閉じない引用、2 つの `tags`、インデントの揃わないリスト、数字だけのタグは「読めない」として書かない。行末が混ざったファイルは既存の保存と同じく多い方に揃う。
- 新しいラベル: 前後の空白と先頭の `#` を取り、空白は `-` に。Obsidian のタグと同じ文字だけ、60 文字まで。
- Search Everything のラベル検索は、本文検索が frontmatter も含むので変更なしで当たる（専用のテストは無い）。
- 他のアプリから取った考え: `placementTracking` の外側だけを見るのは、公開の X 用広告ブロックスクリプト（Greasy Fork）の見分け方を参考にした（コードは写していない）。Ctrl/Shift+クリックはエクスプローラーの一般的な動き。

## 4. テストの結果

- `pwsh tools/dev/check.ps1 -Lane post-insight`（TEMP/TMP はリポジトリの外）: `cargo test -p app-core` lib 229 passed ほか全 ok、`cargo test -p app` 543 passed; 0 failed; 4 ignored、`cargo check -p app` ok、warnings 0
- `cargo test -p web-pane --lib`: 80 passed; 0 failed
- パリティ: `node crates/app-core/src/clips/score/parity.mjs --extension <持ち主のフォルダ>` → all passed（34 行。元の score.js と表、core.js の移植と表、表示の形）。Rust の `the_port_gives_what_score_js_gives_on_the_whole_table` も 34 行すべて小数 2 桁まで一致（絵文字を 2 と数える JS の文字数も一致）。
- `crates/web-pane/tests/post_clip/check.ps1`（ヘッドレス Edge、ネット無し）: 全項目 ok（KNOWN 1 件は受け入れ済みのおとりの件）。新項目: 古いクライアントで広告 3 件（印つき・Ad・あとから来たプロモーション）が隠れ、本文に Ad とある動画つき投稿と本文にプロモーションとある投稿は残る、隠した投稿にボタン無し、ボタンの左にスコア、X Score のバッジのある行（最初から／あとから）にはスコア無し、数 3 → 0。新しいクライアントでプロモーション・Ad の広告が隠れ、本文だけの投稿は残る、数 2。設定を 1 つずつ切る: 広告を出し数えない、スコアだけ消える、ボタンだけ消える、全部切ると何も足さない。

## 5. 画面の確認（4 枚、--fresh、スクラッチのフォルダ、自前の -Temp、1 つずつ、ログインなし）

- `.lane/shots/x-post.png`: 失敗。`--section` を付け忘れて Social（Instagram の列）で起動し、URL もアドレス欄に入らなかった。すぐ閉じた。
- `.lane/shots/c-layout.png`: Clips（スクラッチの 4 件）。ラベルの列（competitor 1 / idea 2）、行のチップ、`score 3.61` など、Newest ボタン。
- `.lane/shots/c-menu.png`: Score に切り替えた後（12.50 → 3.61 → 0.20 → スコア無し）、行の右クリックメニュー（Open Note Enter … Rename F2 … Delete Delete。Storyboard があるので Put on Board は有効）。
- `.lane/shots/x2-post.png`: Browser で https://x.com/jack/status/20 を開いた。ページは出たが、未ログインの「See all the replies / Continue to X」の帯が操作の列を覆い、スコアとボタンは見えない。
- ヘッドレスの絵 `.lane/shots/check/ads-ads.png`: 広告 3 件が消え、alice の行にスコア 0.20 とボタン、bob と carol の行は X Score のバッジだけ。

誰も確かめていないこと: 本物の x.com でのスコアとボタンの表示（帯で隠れた）、`--extension` で数が 1 つになること（本物では未確認、枚数の上限）、本物のタイムラインの広告隠し（ログインした持ち主にしか見えない）、Settings の 3 つのスイッチの見た目、Ctrl/Shift+クリック（修飾キーは送れない）、Labels のダイアログ、Rename の欄、Delete の確認、Put on Board、Edit、Show in File Tree、Log の 1 行。

持ち主にまず見てほしいこと（自分のタイムライン）
1. ログインした x.com のホームで、プロモーションの投稿が消え、普通の投稿が消えていないこと（スクロールしても）。
2. ページを移ったあと、Log パネルに `Hid N promoted posts on a page of x.com.` が出ること。
3. 各投稿の Clip の左に数が出て、X Score 拡張を入れているときはその数だけになること。

広告の見分け方と、X の変更で外れうること
- 古いクライアント: 投稿を外側から包む `data-testid="placementTracking"`（投稿の中の動画にもあるので外側だけ）。
- どちらも: 投稿自身の（引用の中でない）、本文・リンク・ボタンの外の、子を持たない要素の文字がちょうど `Ad` / `Promoted` / `プロモーション` / `広告`。
- 外れ方: 印の名前やラベルの文言・置き場所が変わると隠れなくなる（漏れる側）。逆に、ボタンでもリンクでも本文でもない葉の要素にちょうど「Ad」とだけある普通の投稿は隠れる。隠すのはセル（`cellInnerDiv`、新しいクライアントは `data-href` の行）の `display: none` だけ。

## 6. 弱いところ・やり残し

- 新しいクライアントの広告の作りは実物を見ていない（ラベルの文字だけが頼り）。
- 隠した数の Log は、ペインを閉じたときの最後のページの分が出ない。同じページで長くスクロールしても、出るのは離れたときの 1 行。
- Menu キー / Shift+F10 は右クリックメニューでなくコマンドパレットを開く。
- ラベルは 1 件ずつ順に書く。書けなかったメモは最初の理由だけをステータスバーに出す。
- 押下の `chars` はページが送る数なので、ページが嘘をつけばクリップのスコアが変わる（上限 1,000,000、数として読むだけ）。
