# 枝 guide の報告（2026-12-04）

## 1. 足したファイル・変えたファイル

足した:
- `crates/app/src/guide.rs` — ガイドの純ロジック。`docs/guide/` を `include_str!` で組み込む表 `PAGES`（順番と題）、言語（`Lang`、片方しか無いページの代替表示）、見出しの名前（GitHub と同じ作り方）、リンクの種類の判定、画像を代替テキストに替える処理、システムの UI 言語の判定。テスト 11 本。
- `crates/app/src/shell/guide_view.rs` — Guide のビュー（左に一覧、右にページ、狭いと上に選ぶボタン）と、シェル側（`sync_guides`、`open_guide`、`swap_guides`）。
- `docs/guide/postiz.md`、`docs/guide/postiz.ja.md` — Postiz のページ（新規）。

変えた（★ は共有ファイル。どれも足すだけ）:
- ★ `crates/app/src/panes.rs` — `PaneKind::Guide`（id `guide`、built）。`ALL` に追加、`OPENABLE` には入れない。
- ★ `crates/app/src/commands.rs` — `Command::Guide`（`help.guide`、F1、分類 Help）。Help メニューの先頭。テスト 1 本。
- ★ `crates/app/src/ui.rs` — Guide の定数のかたまり（`GUIDE_*`）。
- ★ `crates/app/src/views.rs` — Guide をシェルが描く種類の側に足しただけ。
- ★ `crates/app/src/shell/mod.rs` — `mod guide_view`、欄 2 つ（`guides`、`guide_language`）、`sync_guides` と `swap_guides` の呼び出し。
- ★ `crates/app/src/shell/tiles.rs` — `render_pane` に 1 行。
- ★（リーダーの一覧で共有）`crates/app/src/persist.rs` — 設定 `guide_language`（`"en"` / `"ja"` / `null`）。テスト 1 本と既存テストへの追記。
- `crates/app/src/main.rs`（`mod guide`）、`nav.rs`（`NavEntry::Guide`、テスト 1 本）、`store.rs`（テストの `LayoutView` に 1 行）、`shell/saving.rs`（1 行）、`shell/actions.rs`（1 行）、`shell/nav_rail.rs`、`shell/settings.rs`、`shell/overlays.rs`（`close_settings`）、`shell/converter.rs`（Guide ボタン）。
- `docs/README.md`、`docs/README.ja.md`、`docs/guide/usage.md`・`.ja.md`、`shortcuts.md`・`.ja.md`、`getting-started.md`・`.ja.md`。

`.cargo/config.toml` には触れていない。git の変更操作はしていない。

## 2. ユーザーができるようになったこと

- 左のナビゲーションのいちばん下の `?`（Guide）、F1、Help → Guide、コマンドパレットの「Help: Guide」で、ガイドがアプリの中で開く。ビューのボタンを Settings で消しても `?` は残る。名前を出すと「Guide」と出る。
- 左に 5 ページの一覧（はじめる、使い方、Postiz で投稿する、キーの一覧、フォルダとファイル）、右にページ。メモのプレビューと同じ描画（`TextView`）。幅 620 未満のペインでは、一覧がページの上の選ぶボタンになる。
- 上の `EN | 日本語` で言語を切り替える。最初はシステムの UI 言語に従い、押したあとはその選択を保存する（`state.json` の `guide_language`）。ページ先頭の「English | 日本語」のリンクを押しても同じ。
- ページの中のリンク: 別のページ → このビューで開き、Back で戻る（戻ると前の位置のまま）。見出し → そこまでスクロール（別ページの見出しでも）。https のアドレス → 押したときにだけ Browser のペインで開く。リポジトリのほかのファイル（`../README.md` など）→ リンクにせず普通の文字。画像 → 代替テキストを斜体で出す。
- フォルダを開いていなくても動く。ユーザーのフォルダは読みも書きもしない。ネットワークも使わない（ページは本体に組み込み）。
- Settings → Posting の先頭の「How to connect Postiz」で、設定が閉じて Postiz のページが開く。
- Convert / Compress で ffmpeg が無いときの囲みに「Guide」ボタン。使い方の「Convert / Compress」の見出しで開く。
- ガイドがすでにそのセクションにあれば、F1 などはそれにフォーカスを移すだけ（2 枚目を作らない）。上の 2 か所からは、そのペインが該当ページへ移る。

## 3. 指示書が決めていなかったことの判断（1 行ずつ）

- Guide は `OPENABLE` に入れない。新しいタブのタイルにも、Ctrl+数字にも、ナビのビューの列にも出ない（「ビューの列から離して下に」に合わせた）。
- 開く場所は `Shell::open`（ナビのビューのボタンと同じ）: 空のタブ → 分割 → 余地が無ければフォーカス中のペインを置き換える。New Tab のように「余地が無いと断る」にはしていない。
- システム言語は `GetUserDefaultUILanguage`（kernel32 を直接宣言。クレートも windows-sys の feature も足していない）。主言語が日本語なら日本語、ほかは英語。この PC は en-GB なので英語で開いた。
- 片方の言語しか無いページで出す 1 行は、読みたかった言語で書く（日本語を選んだ人には日本語の 1 行）。画面の部品ではなくページの中身として扱った。
- ページの「English | 日本語」のリンクを押すのも、言語の選択として保存する。
- 戻れるページは 20 まで（`guide::HISTORY`）。ページごとに描画の状態を持つので、Back でスクロール位置が戻る。
- 言語の設定は Settings に行を足していない。ビューのスイッチだけが操作で、保存の道（型 C の persist / saving）だけ通した。
- ナビは、ビューの列を縮む側の箱に入れ、Guide を下に固定した。窓が低いときに隠れるのはビューの列の下側で、Guide は残る。
- Settings のリンクは Posting のかたまりの先頭に、ghost の小さいボタン（アイコンつき）で置いた。
- `docs/README.ja.md` も英語版と同じに直した（指示書の範囲は README.md のみ。食い違いを避けるため）。
- 既存のページに 3 か所足した: 使い方のビューの表に Guide の行とナビの説明、キーの一覧に F1、はじめるの「次に読むもの」に Postiz のページとガイドの開き方。

他のアプリから借りた考え: F1 = ヘルプ（Windows の慣習）、左に目次・右に本文と Back（一般的なヘルプビューア）、見出しの名前は GitHub の作り方（既存の文書のリンクがその形のため）。コードは写していない。

## 4. テスト

```
cargo test -p app-core   [src\lib.rs] test result: ok. 204 passed; 0 failed; 0 ignored
cargo test -p app        [src\main.rs] test result: ok. 463 passed; 0 failed; 3 ignored
cargo check -p app       ok, warnings: 0
```
（`pwsh tools/dev/check.ps1 -Lane guide`。app-core の結合テストも全部 ok）

足したテスト: 表とフォルダの一致（足りない・余分の両方で落ちる、組み込んだ中身がファイルと同じ）、言語の代替、リンクの種類（ページ・見出し・ウェブ・その他）、見出しの名前、コードの中を除いた見出しと重複の番号、画像の置き換え、全ページ×両言語の下ごしらえと「文書の中の全リンクの行き先（見出しまで）が存在する」、Settings / Convert から開く見出しが両言語にある、言語の往復と言語 id、F1 と Help メニュー、ナビの Guide、設定の保存と読み込み。

指示書の「全ページを描画器に通して panic しない」は単体テストでは書けなかった。描画器（gpui-base の `TextView`）の解析は crate の外から呼べず、窓のテストには gpui-kit の `test-support` が要る（GPUI 一式が別の feature で作り直しになる）。代わりに画面で、全 5 ページ×2 言語を開いてホイールでスクロールし、アプリが落ちないことを確かめた（2 枚目の前の操作）。

## 5. 画面の確かめ（8 枚。全部 `--fresh` か使い捨ての state file）

- `.lane/shots/g1-rail-and-view.png` — フォルダ無し（ツリーは「No folder is open.」）。ナビのいちばん下に Guide（フォーカス中なのでオレンジ）、ビューは一覧とページ（表、コード）。
- `.lane/shots/g2-ja-usage.png` — 全ページ×両言語をクリックとホイールで通したあと（落ちない）。日本語の使い方、一覧も日本語、Back、スクロールバー。
- `.lane/shots/g3-settings-posting.png` — Settings → Posting の先頭に「How to connect Postiz」。
- `.lane/shots/g4-postiz-from-settings.png` — 押すと設定が閉じ、空のタブに Postiz のページが開いた。
- `.lane/shots/g5-narrow.png` — 約 330×226 のペイン。選ぶボタン「Getting started」と EN | 日本語、その下にページ。
- `.lane/shots/g6-light-ja-heading.png` — 明るいテーマ、日本語の使い方、目次のリンク → 「コマンドパレット」の見出しが上に来た。画像の代替テキスト（斜体）。日本語の長い行はきれいに折り返す。
- `.lane/shots/g7-web-link.png` — Postiz のページの「Postiz's documentation」を押すと、横に Browser のペインが開き docs.postiz.com を表示。ガイドは狭い形に切り替わり、選ぶボタンは左寄せ（1 回目は中央に寄っていたので直した）。
- `.lane/shots/g8-cross-page-heading.png` — キーの一覧のリンク → 使い方の「The command palette」の見出しで開いた（別ページの解析を待ってからスクロールする道）。Back あり。

撮らずに確かめたこと（アプリが書く state file を読んだ）: 空のタブで F1 → `guide` のペインになる。日本語を押す → `"guide_language": "ja"` が保存される。

描画で気づいたこと: `<kbd>` はキーの形にならず普通の文字（読めるので文書は直していない）。表は折り返して読める。リンクの色はテーマのリンク色（メモのプレビューと同じ）。暗いテーマでは EN | 日本語 の選択中の印が細い枠だけで控えめ。狭いペインでは H1 が大きい。

画面で確かめていないこと:
- Convert / Compress の Guide ボタン（この PC には ffmpeg が入っていて、無いときの囲みが出ない。見出しへの移動はテストと g8 で同じ道を確認）。
- Back を押すこと（出ているのは見た）、狭いペインの選ぶボタンのメニュー、ナビに名前を出した形、ビューのボタンを消した形。
- 日本語の Windows で最初に日本語で開くこと（判定の関数のテストのみ）。
- 片方の言語しか無いページ（今は無い。テストのみ）。
- 長い行のコードブロックを狭いペインで（使い方の画面の図など）。
- 1 回だけ、F1 の前に空のタブが Clips になった実行があった。同じ手順を 4 回やり直して再現しない。外からのクリック（持ち主の操作）の可能性があるが、原因は分かっていない。

最後に: アプリのコピーは全部閉じた（post.ps1 が終了時に止める）。`pwsh tools/dev/stop-test-browsers.ps1` → `No leftover test browsers.`。枝の中の使い捨てのブラウザのプロファイル（`.lane/tmp/marktr-fresh`、14 MB）は消した。

## 6. 弱い所・残したこと

- 一覧の行は div で、キーボードのフォーカスを持たない（Clips の行と同じ作り）。
- Guide のペインを別のセクションへ移すと、ページと履歴は最初に戻る。
- 本文の中のアプリ名は文書のまま（文書は「Marktr」と書いている）。

## Postiz の文書（2026-12-04 に読んだページ）

https://docs.postiz.com/ の llms.txt、general/introduction、cloud/overview、cloud/trial、self-host/installation/docker-compose、self-host/installation/system-requirements、self-host/configuration/reference、self-host/configuration/docker、self-host/architecture、self-host/reverse-proxies/caddy、self-host/providers/overview、self-host/providers/x-twitter、public-api/introduction、public-api/integrations/list、general/settings/developers、general/channels/connect（どれも `.md` 形で取得）。見つからなかった手順は書かず、文書へのリンクにした（Docker Compose の手順、キーを作り直すボタンの名前など）。

## 既存の文書・アプリで見つけた食い違い

直した（両言語）:
- 使い方の Postiz の手順の「Postiz の Settings → Public API」→ 文書では Settings → Developers の「Your API key」。
- 使い方の Clips「ナビゲーションのいちばん下から開く」→ いちばん下は Guide になったので「ビューのボタンの最後」。

直していない（ほかの枝のファイル、または確かめていない）:
- アプリの Settings → Posting の説明文（`shell/publish_view.rs`）が「From Postiz: Settings, Public API.」のまま。文書は Developers。
- アプリが示す自前の Postiz のアドレス `http://localhost:5000/api/public/v1` は API の文書の例と同じ。ただ公式の Docker Compose は 4007 番を Postiz の 5000 番につなぎ、ブラウザでは `http://localhost:4007` で開くと文書にある。このコンピューターから使うなら `http://localhost:4007/api/public/v1` のはず（私の推測。本物では未確認。ページには「試して、Test connection で確かめる」と書いた）。
- 回数の上限の数は、文書では 3 つ（概要のページは投稿を作る要求だけで 1 時間 90、クラウド 100。各要求のページは 1 時間 30。Docker Compose の既定が 30）。アプリの 30 は今もいちばん少ない数なので正しい。使い方の「2 つの数のうち少ないほう」も意味は合っている。
