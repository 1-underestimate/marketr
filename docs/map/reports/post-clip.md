# 枝 post-clip の報告: 投稿ごとの Clip ボタン（X）

## 先に: まだ誰も見ていないもの

- **ログインしたタイムライン**。画面で確かめたのは、ログインしていない訪問者に見える公開の投稿ページ（https://x.com/jack/status/20）だけ。
- **長いスクロール**（投稿が次々に足され、古い投稿が DOM から消えていく状態）。フィクスチャでは「読み込んだあとに足された投稿」と「描き直された操作の列」までしか見ていない。
- **X の新しいクライアント（x-web）の本物**。新しいクライアントの印（`data-engagement-action`、`data-href` の行）は持ち主の拡張の選択子から作ったフィクスチャでだけ確かめた。画面で開いた x.com がどちらのクライアントだったかは分からない。
- **SNS の列の中**。画面で押したのは Browser のペインだけ。列も同じ `open_browser` を通り同じ設定が入るが、列で押してはいない。
- **明るいテーマでボタンが出ているところ**（アプリで）。明るいテーマで撮ったのは、設定の行と、切ったあとにボタンが無いページ。白い背景の上のボタンはフィクスチャ（legacy）の絵だけ。

持ち主にまず試してほしいこと:
1. SNS の X の列（ログインした状態）でホームのタイムラインを長めにスクロールし、いくつかの投稿で Clip を押す。リンク入り、引用ポスト、リポストされたもの、画像つき、「さらに表示」で切られた長い投稿、動画つき。
2. できた `clips/` のメモを開き、本文・リンクの本当のアドレス・引用・画像・数・`posted` が合っているか見る。特に `posted` が入っているか（6 節）。
3. 同じ投稿で 2 回押す（ファイルが増えず、ステータスバーが既存のファイルを示す）。
4. Settings の Browser > Clip button on posts を切って列を再読み込み（ボタンが消える）→ 入れ直して再読み込み（戻る）。
5. Clips ビューからボードへドラッグ。

## 1. 足したファイルと変えたファイル（★ は共有ファイル）

足した:
- `crates/app-core/src/clips/post.rs`（投稿をクリップのメモにする: 読み取り、上限、拒否、Markdown、同じ投稿の検出、保存）と `clips/post/tests.rs`
- `crates/web-pane/src/post_clip.rs`（隔離ワールドのスクリプトの組み立て、DevTools のパラメータ、バインディング呼び出しの読み取り、連打の制限 FloodGate、テスト）
- `crates/web-pane/src/post_clip/core.js`（共通: ボタン、押下の送信、返事）、`x.js`（X のアダプタ）、`start.js`（開始と変化の監視）
- `crates/web-pane/tests/post_clip/legacy.html`、`xweb.html`、`hostile.html`、`check.ps1`（フィクスチャと、その確認を 1 回で回すスクリプト）

変えた:
- `crates/app-core/src/clips.rs`（`head_with` を足し `head_markdown` はそれを呼ぶだけに。投稿用の切れた印の行を `from_markdown` が読む。従来のクリップと抜き出しの出力は同じバイト列）
- ★ `crates/app-core/src/lib.rs`（再エクスポートを足しただけ）
- `crates/web-pane/src/lib.rs`、`native.rs`、`view.rs`
- `crates/app/src/clip_io.rs`（投稿の保存と文言、テスト）、`board_cards.rs`（テスト 1 つ）、`store.rs`（テストの `LayoutView` に 1 行）
- ★ `crates/app/src/persist.rs`（設定 `post_clip_buttons`。型 C の通り足すだけ）
- ★ `crates/app/src/shell/mod.rs`（`Shell` の欄 1 つと初期化 2 行）
- `crates/app/src/shell/browser.rs`、`saving.rs`、`settings.rs`
- `docs/guide/files.md`、`files.ja.md`（投稿のクリップの形。ファイルの追加・改名はしていない）
- `tools/ui-check/site-shot.mjs`（`--serve`、`--isolated/--world/--binding`、`--bare`、手順 `bind`・`answer`）、`tools/ui-check/post.ps1`（`pclick`/`pmove`: ページの子ウィンドウへのクリック、`steps:<ファイル>`: 絵を見てから次の手順を渡す）

`panes.rs`、`ui.rs`、`commands.rs`、`tiles.rs`、`social_deck.rs`（SNS の上の列）は触っていない。

## 2. ユーザーができるようになったこと

- X（x.com、twitter.com）では、Browser でも SNS の列でも、投稿 1 つ 1 つの操作の列の最後に Clip ボタンが出る。X の灰色のアイコンと同じ色、ホバーでアプリのオレンジ。投稿を開かずに 1 回押せば、その投稿がクリップになる。
- 押すと `clips/` にメモが 1 つでき、Clips ビューにすぐ並ぶ。ボタンは保存を確かめてから「✓ Clipped」になり、ページが生きている間そのまま（X が同じ投稿を描き直しても）。ステータスバーは `Clipped @jack's post to clips/….md.`
- 取るもの: 固定リンク、名前とハンドル、本文（改行のまま、t.co は本当のアドレスで）、時刻、画像のアドレス、動画の有無、引用ポスト（リンク・書いた人・本文）、リポストした人、出ている数（返信・リポスト・いいね・ブックマーク・表示）、「さらに表示」で切られていればその印。
- 同じ投稿をもう一度押すとファイルは増えず、ステータスバーが `@jack's post is already in the clips: clips/….md.`
- 失敗（フォルダが開いていない、投稿のアドレスでない、など）はステータスバーとログに理由。ボタンは Clip に戻る。
- Settings に Browser > **Clip button on posts**（既定 ON、保存される）。切ると、そのあと開いたページにボタンが出ない。

## 3. 指示書が決めていなかったことの判断

- **通り道（第 3 部）**: スクリプトは DevTools の `Page.addScriptToEvaluateOnNewDocument`（`worldName` で専用の隔離ワールド）。戻りは `Runtime.addBinding` だが、`executionContextName` での登録は **Runtime ドメインを有効にしないと新しい文書に入らない**ことを headless Edge で確かめた。そこで文書ごと（DOMContentLoaded）に `Page.getFrameTree` → `Page.createIsolatedWorld`（同じ名前のワールドが返る）→ `Runtime.addBinding({executionContextId})` で、そのワールドの 1 つのコンテキストにだけ出す。
- **Runtime.enable は使わない**（ページから DevTools 付きと見分けられる代表的な手がかりで、サイトに自動操作のブラウザに見えるため）。**Page.enable は使う**（無いと新しい文書にスクリプトが入らないことを確かめた）。Page.enable がページから見える手段は知られていないが、断言はできない。
- スクリプトを足すのは、開こうとしているページが X のときだけ（NavigationStarting で足し、X 以外へ行くとき外す）。どのサイトのどの iframe にも隔離ワールドを作らないため。
- ボタンは楽観的に Clipped にしない。アプリが同じワールドへ返事（saved / already / failed / off）を返してから変える。5 秒返事が無ければ Clip に戻す。
- 投稿のクリップはクリップボードに書かない（Clip Page は書く）。タイムラインで押すたびにクリップボードを奪わないため。
- 失敗は通知でなくステータスバーとログ（通知はページを絵に替えて止めるため。Extract の失敗と同じ）。
- 重複の判定は、`author` を持つメモで投稿の番号が同じもの（x.com と twitter.com、数の違いは同じ投稿）。同じアドレスの Clip Page のメモは別物。保存中の 2 回目はアプリでも止める。
- タイトルは `名前 (@handle): 本文の 1 行目（60 字まで）`。同じ人の同じ日の投稿が copy だらけにならないよう、書いた人に加えて書き出しを入れた。
- 本文中のアドレスも `clean_url` に通す。日本語の句読点（。、」など）でアドレスを区切る。
- 画像のアドレスはページに出ていたまま（`name=small` を大きい版に書き換えない）。
- 数は出ているものだけ。aria-label の正確な数、無ければ表示の「3.4K」「4.4万」を数にする（概数）。出ていない数（タイムラインのブックマーク数など）は書かない。
- 投稿が切られた印は別の行 `[The timeline showed only this much of the post.]`。`Clip::from_markdown` は両方の印を「切れた」と読む。
- `posted` はページの `datetime`。無いときは投稿の番号（2010 年 11 月以降の X の番号は時刻を持つ）から。画面で取った jack/status/20 のメモに `posted` が無かったのを見て足した（20 番は 2006 年で番号に時刻が無く、今も無い）。
- 連打の制限: ページ側で 1 つのボタンにつき 0.5 秒に 1 回、アプリ側（ビューごと）で 1 秒に 3 回まで。超えた分は理由をステータスバーに出す。
- 見えないボタンへの押下は送らない: ページが透明にした（祖先も含む）、極端に小さい、画面の外。クリックジャッキング対策。
- 設定は新しい「Browser」の組。切ったとき、今出ているボタンの押下には off と答える。
- 「開いた時点で、もうクリップにある投稿を Clipped で出す」はページから問い合わせる道を足すことになるので作らなかった（指示書の「安くなければ置いておく」）。

ほかから借りたもの:
- 持ち主の X Score 拡張（MIT、`content.js` と `styles.css`）: 投稿の選択子、引用と自分の要素の見分け方、固定リンク（時刻を囲むリンク、行の `data-href`）、数の読み方、操作の列の見つけ方、`data-navigation-stop`。コードは写さず、出どころを `x.js` の頭に書いた。
- アイコンは Lucide（ISC）の bookmark-plus と check の線（アプリが同梱しているもの）を、スクリプトの中で SVG にした。
- 隔離ワールドとバインディングで部品を作る考え方は Puppeteer/Playwright と同じ（コードは借りていない）。

## 4. テストの結果

- `cargo test -p app-core`: `[src\lib.rs] test result: ok. 217 passed; 0 failed`
- `cargo test -p app`: `[src\main.rs] test result: ok. 480 passed; 0 failed; 3 ignored`
- `cargo check -p app`: ok、warnings 0
- `cargo test -p web-pane --lib`: `test result: ok. 66 passed; 0 failed`
- `pwsh crates/web-pane/tests/post_clip/check.ps1`（headless Edge、ネットワーク無し、Page だけ有効・Runtime 無効、文書ごとのバインディング = アプリと同じ道）: 27 項目すべて ok、`all passed`。
  - 古いクライアント: 3 つの投稿すべてにボタン（読み込み後に足された投稿、描き直された列も）、どれも列の最後、1 つの列に 2 つは無い、送られる中身（固定リンク、名前「Alice 🌸 Example」、改行と t.co の本当のアドレス、Show more、時刻、自分の画像 2 枚だけ、動画、引用、リポスト、aria-label の正確な数）、ページはクリックを見ていない（opened 0）。
  - 新しいクライアント: 行の data-href から固定リンク、日本語の本文、数、画像、data-navigation-stop で行が開かない。
  - 敵対ページ: ページが先に attachShadow・addEventListener・Event.prototype.isTrusted・JSON.stringify・Date.now を差し替え、host.click()、合成の pointer/mouse/keyboard イベント、elementFromPoint の先のクリック、捕まえたシャドウルートとリスナーの呼び出し、それらしい名前の関数、iframe 経由、postMessage、CustomEvent を試す → バインディングは 1 回も呼ばれず、ページからはバインディングも返事の関数もシャドウルートもリスナーも見えない。そのあとの本物の押下（CDP の入力 = isTrusted）はちょうど 1 回届き、ページの JSON.stringify は使われていない。ページがボタン（または祖先）を透明にしたあとの本物の押下は届かない。
- Rust のテストで確かめたもの: アプリに届くものの拒否（大きすぎる、JSON でない、X 以外、投稿でないアドレス 24 通り、別のバインディング名、押下番号の無いもの）、各欄の上限（名前、本文 3 万字、画像 8 枚・https のみ・掃除、数の型と範囲、時刻の形）、本文が画像・リンク・HTML・タグ・表にならない、本文中のアドレスの掃除、投稿のメモの全文（改行、画像、引用、リポスト、切れ、数、動画）、`Clip::from_markdown` と `author`/`posted` の読み戻し、古いクリップがそのまま読めて書き戻しても同じバイト列、同じ投稿で 2 つ目のファイルを作らない、連打の制限、設定の保存（既定 ON、OFF の往復、型違い）、ボードのカードが投稿のメモを読める、web-pane と app-core の大きさの上限が一致。

## 5. 画面（アプリのコピー、--fresh、スクラッチのフォルダ、-Temp は枝の中、1 つずつ。8 枚）

`.lane/shots/` に:
- `run1-loaded.png`: 失敗。`--browse` のあとの `--run view.open.clips` が Browser のペインを Clips に置き換えた。
- `run2-loaded.png`: Story の小さいペインで投稿は出たが、ログインを促す帯が操作の列を覆った。
- `run3-loaded.png`: 新しいセクションに Browser と Clips を並べた配置（Google が出た）。
- `run4-x.png`: 暗いテーマ。x.com/jack/status/20 の投稿の操作の列の最後に Clip ボタン（灰色）。下の返信の投稿にも出ている。
- `run5-pressed.png`: ページの子ウィンドウへ投げたクリックで押した直後。ボタンが「✓ Clipped」、ステータスバー `Clipped @jack's post to clips/2026-12-04 jack (@jack) just setting up my twttr.md.`、右の Clips ビューにすぐ並ぶ（Clips: 1）。
- `run5-again.png`: 同じボタンをもう一度押した。ファイルは 1 つのまま、ステータスバー `@jack's post is already in the clips: clips/….md.`
- `run6-light-settings.png`: 明るいテーマの Settings。Browser の組に「Clip button on posts」の行（ON）。
- `run6-light-off.png`: スイッチを切ってから同じ投稿を開き直した明るいテーマのページ。どの投稿にもボタンが無い。

保存されたメモ（`.lane/scratch/clips-a/clips/2026-12-04 jack (@jack) just setting up my twttr.md`）:

    ---
    type: clip
    url: "https://x.com/jack/status/20"
    title: "jack (@jack): just setting up my twttr"
    clipped: 2026-12-04T17:49:34+10:30
    author: "jack (@jack)"
    ---

    # jack (@jack): just setting up my twttr

    > just setting up my twttr

    Counts when clipped: 19,262 replies, 134,256 reposts, 327,594 likes, 25,541 bookmarks.

    [jack (@jack): just setting up my twttr](https://x.com/jack/status/20)

最後のビルド（DOMContentLoaded での結び付けの条件を緩めたあと）でも、撮らずに 1 回押して、別のスクラッチ（clips-b）にメモができたことを確かめた。終わったとき、アプリのコピーは動いておらず、`stop-test-browsers.ps1` は `No leftover test browsers.`

画面で確かめていないもの: SNS の列での押下、明るいテーマでボタンが出ている状態、ボードへのドラッグ（テストだけ）、Enter/Space での押下、設定を入れ直したときに戻ること、ログイン時のタイムライン、長いスクロール。

## 6. 弱い所、未完成の所

- jack/status/20 のメモに `posted` が無い理由は分からないまま（スクリプトが読める time[datetime] がこのページに無かった。20 番は番号から時刻も出せない）。2010 年 11 月以降の投稿なら番号から必ず入るが、ページの datetime が読めているかはログインしたタイムラインで確かめる必要がある。
- X の HTML は予告なく変わる。選択子は持ち主の拡張と同じものに頼っている。引用（div[role="link"]）、リポスト（socialContext と英語・日本語の文言）、「さらに表示」は、新しいクライアントでは確かめていない。
- Page ドメインを有効にしている。ページから見えるとは知られていないが、サイトの検知について断言はできない。
- 設定を切っても、今出ているページのボタンはそのページが生きている間残る（押すと「切ってある」と答えて Clip に戻る）。
- 「Clipped」になるとボタンの幅が増え、X の等間隔の列で隣のアイコンとの間が少し詰まる（run5-pressed.png）。
- フィクスチャの確認は CI に入っていない（check.ps1 を手で回す）。
