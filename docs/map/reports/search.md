# レーン search の報告（Search Everything）

## 1. 足したファイルと変えたファイル

足したもの:
- `crates/app/src/search_all.rs`（純ロジック: 種類、チップ、`>`、一致と順位、行き先、最近開いたもの、古い検索の打ち切り `Requests`）
- `crates/app/src/search_all/tests.rs`（純ロジックのテスト 10 本 + 手で回す 4000 件の計測 1 本）
- `crates/app/src/shell/search_box.rs`（画面: 箱、チップ、行、行き先への移動）

変えたもの（★ = 共有ファイル。どれも足しただけで、並べ替え・整形なし）:
- ★ `crates/app/src/commands.rs`: `Command::SearchEverything`（id `search.everything`、`Ctrl+K`、File メニューの Search in Notes... の下、分類 App）、`second_key()`（Alt+Space）、テスト 2 本
- ★ `crates/app/src/ui.rs`: 「Search Everything」の定数のかたまり 1 つと `search_list_height`
- ★ `crates/app/src/shell/mod.rs`: `mod search_box;`、欄 `search_box`、`open_file` で「最近開いたもの」に記録する 1 行
- ★ `crates/app/src/shell/actions.rs`: 2 つ目のキーの割り当て、`run` の 1 行、`search_box::bind_keys`、テスト 1 本
- ★ `crates/app/src/shell/overlays.rs`: 箱を開く・閉じる関数（ダイアログは overlays 経由の決まりどおり）、`open_palette_with`、`close_palette`、`open_palette` の頭で箱を閉じる 1 行
- `crates/app/src/main.rs`: `mod search_all;`
- `crates/app/src/shell/index.rs`: 索引を `Arc<Vault>` で持ち、裏の検索と共有（変更は `Arc::make_mut`）
- `crates/app/src/shell/notes.rs`: `NoteDoc::reveal_line`（ソース表示で行頭にカーソル、行を見える所へ）、`reveal_note_line`
- `crates/app/src/shell/storyboard.rs`: `show_board_named`（新しいペインなら次のフレームで開く板を `wanted` に）
- `crates/app/src/shell/guide_view.rs`: `open_guide_page`、`GuideView::show_found`
- `crates/app-core/src/notes/search.rs`: `Vault::search_grouped`（種類ごとの上限つきで 1 回走査）
- `crates/app-core/src/notes/vault.rs`: `Vault` と中身に `Clone`
- `crates/app-core/src/notes/search/tests.rs`: テスト 2 本
- `tools/ui-check/post.ps1`: `PostMessage` を Unicode 版に（`type:` で日本語が送れるように。5 節）

`.cargo/config.toml` はそのまま。新しいクレートなし、通信なし、ディスクへの書き込みなし。

## 2. ユーザーができるようになったこと

- `Ctrl+K`（パレット、File > Search Everything... からも）で、どこからでも 1 つの箱が開く。もう一度押すか Esc で閉じる。
- 打つと、メモ（名前と本文、合った行つき）、クリップ（題名・アドレス・引用）、投稿（本文・キャンペーン・状態）、板（名前と横のテキスト）、ファイル（画像・動画・PDF などを名前で）、開いているもの（セクション、Browser のタブの題名とアドレス）、ガイドのページ（題名と見出し）、コマンド（キーつき）が、種類ごとのまとまりで出る。日本語も英語も、大文字小文字を問わず、空白なしの部分一致、複数語は全部・順不同。
- 何も打たないと「Recent」: この起動で開いたもの、足りなければ最近変わったメモ。
- 上下で選び、Enter で行く。メモは合った行にカーソルを置いて開く。投稿は Post Draft、板は Storyboard、ファイルはツリーと同じ開き方、コマンドは実行、ガイドはそのページ（見出しへ）、セクションとページは前面へ。
- Tab / Shift+Tab とクリックでチップ（All, Notes, Clips, Posts, Files, Commands, Guide）。先頭の `>` はコマンドだけ。
- 何も合わないと静かな 1 行と「Search in Notes...」（同じ語で）。フォルダが無いときは「Open Folder...」。
- `Go to Note`、`Search in Notes`、パレットはそのまま。

## 3. 指示書が決めていなかったことの判断

- Alt+Space: 2 つ目のキーとして割り当てた（理由と確かめ方は 5 節の最後）。
- 「Recent」は記憶だけ（この起動の間）。開いたものが 6 件に満たないときは、最近変わったメモ（索引の更新時刻）で埋める。同じ見出しの下。
- まとまりの順は固定: Notes, Clips, Posts, Boards, Files, Open, Guide, Commands。All のときの件数: メモ 5、コマンド 4、ほか 3。チップで 1 種類なら 60 まで。
- チップに Boards は無いので、板は Files のチップに入れた。Open（セクションとページ）は All のときだけ。
- 種類の見分け方: frontmatter の `type: clip` はクリップ、`posts/` の下で `type: post` は投稿、`boards/<名前>.md` は板の横のテキスト、ほかはメモ。frontmatter の行で合ったときは、その行ではなくホスト名・状態・キャンペーンを出す。
- 何も打たずにチップを選ぶと、その種類の一覧（新しい順のメモ・クリップ・投稿、全ファイル、全コマンド、全ガイドページ）。`>` だけで全コマンド。
- コマンドも他と同じ部分一致（パレットのあいまい一致ではない）。同点は登録簿の順。箱の中に Search Everything 自身は出さない。
- ガイドはページの題名を両言語で、見出しは読んでいる言語のものだけ。
- 合わないときの「Search in Notes...」は 1 つの行にした（Enter で選べる）。チップで絞っているときの文は「Nothing of this kind matches. Tab shows the other kinds.」。
- 索引は `Arc<Vault>` で共有。検索が握っている間に索引が変わると、その 1 回だけ索引全体を写す（箱は前面のダイアログなので、まず起きない）。
- 他のアプリから借りた考え: VS Code の Quick Open（1 つの箱、`>` でコマンド）、Obsidian のクイックスイッチャー（最近のもの、部分一致）、Linear や Raycast のコマンドメニュー（種類で絞る）。コードは写していない。

指示書とコードの食い違い（作らずに報告）:
- 「クリップは自分のビューで開く」: Clips ビューにはクリップ 1 件を開いた状態が無く、行を押すとクリップのメモが開く。箱も同じにした。
- 「Ctrl+Enter で横に」: 今のコードに、種類を問わず「横に開く」置き方が無いので作っていない。

## 4. テストの結果

`pwsh tools/dev/check.ps1 -Lane search`:
- app-core: `[src\lib.rs] test result: ok. 206 passed; 0 failed`（ほかの統合テストも全部 ok）
- app: `[src\main.rs] test result: ok. 491 passed; 0 failed; 4 ignored`
- `cargo check -p app`: ok、warnings 0

計測（テストの中、デバッグビルド opt-level 1。索引はアプリが既に持っているもの）:
- メモ 240 + クリップ 60 + 投稿 60 + 板 3 + 画像 120 など、計 489 ファイル: 索引の読み込み 13.4 ms。検索 1 回: "launch" 1.14 ms（初回でガイドの表を作る分を含む）、"発表" 0.27 ms、"明日 資料" 0.24 ms、"campaign 3" 0.29 ms、"photo 4" 0.17 ms、">theme" 0.01 ms、空 0.04 ms、合うもの無し 0.18 ms。
- メモ 4000 本、計 8009 ファイル（`cargo test -p app thousands -- --ignored --nocapture`）: 索引 157 ms。検索 1 回 3.7〜7.6 ms、">theme" 0.01 ms、空 1.4 ms。

## 5. 画面での確かめ（8 枚、どれも `--fresh`、`.lane/scratch/search-demo`（295 ファイル、`.lane/tools/make-demo.sh` で生成）、アプリは 1 つずつ、SNS のセクションは開いていない）

- `.lane/shots/s1-01-empty.png`（暗いテーマ）: 何も打たない箱。Recent に起動時に開いた Launch Plan が先頭、続いて最近変わった板・投稿。各行に種類のアイコンと 2 行目（場所、状態・キャンペーン）。欄の下にチップ、All がオン。
- `s1-02-groups.png`: "launch"。Notes（題名で合ったものが先、各行に合った行）、その下に Clips。最初の行が選ばれている。
- `s1-03-japanese.png`: 失敗。`post.ps1` が `PostMessageA` で文字を送るため「発表」が "zh" として届いた。合うもの無しの状態は正しく出ている。`post.ps1` を直して s2-07 で撮り直した。
- `s1-04-chips.png`: Tab 3 回で Posts のチップがオン（静かな塗り、オレンジではない）。語は化けたまま。
- `s1-05-nomatch.png`: Posts のチップで "zzqx"。静かな 1 行と「Search in Notes...」（同じ語）。その後チップのときの文を変えたので、新しい文は画面では見ていない。
- `s1-06-note-line.png`: 語が化けたため Enter が「Search in Notes...」を選び、パレットが Search in notes で同じ語のまま開いた（"No note has this text."）。申し出の行が動くことの確認になった。
- `s2-07-light-small-japanese.png`（明るいテーマ、820×560 の窓）: Posts のチップで "launch teaser" → Enter で Post Draft に投稿「Launch teaser」が開いた（後ろに見えている）。File > Search Everything...（メニューをキーで）でもう一度開き、「質問を受ける」で Notes に「新アプリ発表の段取り」と合った行。
- `s2-08-light-small-line.png`: Enter でそのメモが Notes にソース表示で開き、93 行目「当日のデモは 15 分で…」の行頭にカーソル、行が見える所にある。横に Post Draft が残っている。

小さい窓は、このコピー自身の窓だけを `SetWindowPos`（大きさだけ、前面にしない、入力は送らない）で 820×560 にした（`.lane/tools/session2.ps1`）。`--fresh` では窓の大きさを渡す手段が無いため。

画面では確かめていないもの: `Ctrl+K` と Alt+Space そのもの（修飾キーは送れない。箱は `--run search.everything` と File メニューで開いた）、Esc、Shift+Tab、チップのクリック、行のクリック、板・ガイド・セクション・Browser のページ・ファイル（Preview）へ行くこと、フォルダ無しの空の画面、Web ページの上で開いたとき、行が多いときのスクロール。行き先はテスト（`each_result_goes_where_its_kind_opens`）で、移動の処理はコードを読んで確かめただけ。

Alt+Space について:
- Windows では、Alt+Space は WM_SYSKEYDOWN（VK_SPACE）として窓に届き、誰も受けなければ TranslateMessage → WM_SYSCHAR → DefWindowProc → SC_KEYMENU で窓のシステムメニューが開く。
- GPUI（gpui-pre-windows 0.3.14 の `platform.rs` の `translate_accelerator`）は、WM_KEYDOWN と WM_SYSKEYDOWN を翻訳の前にキー割り当てへ回し、修飾キーは GetKeyState から読む。割り当てが受けると、そのメッセージは翻訳も配送もされないので、システムメニューは開かない。だから、ほかに握っているものが無ければアプリは Alt+Space を受け取れ、割り当てがシステムメニューに勝つ、と判断して 2 つ目のキーにした（コードを読んだ判断で、実機では未確認）。
- このマシンでは Flow Launcher が動いていて（プロセスを読んで確認。設定は読んでいない）、指示書のとおりならシステム全体で Alt+Space を握っているので、アプリには届かない。持ち主の環境では何も変わらず、`Ctrl+K` はいつでも効く。
- 自分のコピーで試せなかった理由: 送れるのは PostMessage だけで、GPUI は Alt を本物のキーボードの状態から読む。SendInput は禁止。持ち主のランチャーは止められない。テストで確かめたのは、`alt-space` が alt とスペースのキーとして読めること、ほかのどのキーとも重ならないこと。
- ページ（WebView）がキーボードを持っているとき: `Ctrl+K` は登録簿のキーなので予約され効く（その代わり、サイト自身の Ctrl+K はページに届かない）。Alt+Space は予約に入っていない（`browser.rs` の `reserved_shortcuts` は 1 つ目のキーだけを見る。別のレーンが `browser.rs` を変えているので触らなかった。`second_key` も足せば 2 行で済む）。
- 代わりに失うもの: ランチャーが無いとき、このアプリでは Alt+Space でシステムメニュー（キーボードでの移動・大きさ変更）が開かなくなる。

## 6. 弱い所、残したこと

- 「板の上の文字」は探していない。板の横のテキスト（`boards/<名前>.md`）はメモとして索引にあるので追加の費用なしで探せるが、板そのものの文字は `boards/<名前>.json` の中にあり、索引は名前しか持っていない。探すには箱を開くたびに全部の板を読み直して解析するか、2 つ目の索引を持つ必要がある。
- 探していないもの: `.md` 以外のファイルの中身（`.txt`、PDF の文字）、SNS の列のページ、設定の 1 項目ずつ（Settings... や Toggle Theme などのコマンドからは届く）、ビューは「Open X」コマンドから。全角と半角、ひらがなとカタカナの同一視は無い（メモの検索と同じ）。
- Recent は保存しない（指示書の「ディスクに書かない」に従った）。索引ができる前に開いたものは、名前から種類を決める（例: 投稿がメモとして出る）。
- 新しい結果が届く前の数ミリ秒に Enter を押すと、1 つ前の語の結果を選ぶことがある。
- 合った行へは、カーソルのある行が画面の端に来る最小のスクロール（中央ではない）。
- ガイドの「キーの一覧」と README に Ctrl+K を書いていない（ガイドのレーンが `docs/guide/` を変えているため）。取り込みのときに足す必要がある。
- `tools/ui-check/post.ps1` の変更は 1 行の宣言（`CharSet = CharSet.Unicode`）とヘルプ。マウスとキーのメッセージは変わらない。これで他のレーンも `type:` で日本語を送れる（IME は通らない）。
- 片付け: アプリのコピーは各回の終わりに止まっている。`pwsh tools/dev/stop-test-browsers.ps1` は `No leftover test browsers.`。
