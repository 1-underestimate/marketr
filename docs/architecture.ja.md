# 構造

[English](architecture.md) | **日本語**

コードがどう分かれていて、データがどう流れるか。初めてこのリポジトリを読む人が、10 分で全体をつかむためのページです。細かい作り方は [`map/build.md`](map/build.md)、見た目の決まりは [`map/design.md`](map/design.md) にあります。

[ドキュメントの目次](README.ja.md) ・ [CONTRIBUTING](../CONTRIBUTING.ja.md)

**目次**

- [ひと目で](#ひと目で)
- [リポジトリの中](#リポジトリの中)
- [3 つのクレート](#3-つのクレート)
- [`app-core`: ファイルと、その中身](#app-core-ファイルとその中身)
- [`app`: アプリ本体](#app-アプリ本体)
- [`web-pane`: 埋め込みブラウザ](#web-pane-埋め込みブラウザ)
- [データの流れ](#データの流れ)
- [スレッド](#スレッド)
- [設計の決まり](#設計の決まり)
- [何かを足すときの入口](#何かを足すときの入口)
- [テストと、画面の確かめ](#テストと画面の確かめ)

## ひと目で

Marktr は Rust のネイティブアプリです。画面は [GPUI](https://www.gpui.rs/)（Zed と同じ描画の土台）を `gpui-kit` 経由で使い、Web が要る所（ブラウザ、SNS の列、動画・音声・PDF の表示）だけ、OS の WebView2 をペインに埋め込みます。

```mermaid
flowchart LR
  subgraph APP["crates/app（アプリ本体）"]
    SHELL["shell/<br>画面（GPUI のビュー）"]
    LOGIC["src/*.rs<br>純ロジック"]
  end
  CORE["crates/app-core<br>ファイルと中身のロジック"]
  WEB["crates/web-pane<br>埋め込みブラウザ"]
  FOLDER[("開いたフォルダ<br>Markdown / JSON")]
  STATE[("state.json<br>画面の並び")]
  PROFILE[("ブラウザの<br>プロファイル")]
  NET(("Web"))
  CRED[("Windows の<br>資格情報マネージャー")]
  POSTIZ(("ユーザーの<br>Postiz"))

  SHELL --> LOGIC
  SHELL --> CORE
  SHELL --> WEB
  LOGIC --> CORE
  CORE --> FOLDER
  LOGIC --> STATE
  WEB --> PROFILE
  WEB --> NET
  LOGIC -. "publish/: 押したときだけ" .-> POSTIZ
  LOGIC --> CRED
```

読み方:

- **ファイルに触るのは `app-core` だけ。** 開いたフォルダの外には出ません。
- **通信するのは 2 か所。** `web-pane` は、ユーザーが開いたページを表示するためだけ。`app` の `publish/http.rs` は、ユーザー自身の Postiz へ、ユーザーがそのためのボタンを押したときだけ（投稿を送るときは、何がどこへいつ出るかの確認を進めたあと）。
- **`app` の中は 2 層。** 窓が無くてもテストできる純ロジック（`src/*.rs`）と、それを画面にする薄いビュー（`src/shell/`）。

## リポジトリの中

```
marketr/
├─ crates/
│   ├─ app/            アプリ本体（実行ファイル `app`）
│   ├─ app-core/       ファイルの読み書きと、メモ・クリップ・板のロジック
│   └─ web-pane/       WebView2 を GPUI のペインに埋め込む部品
├─ docs/
│   ├─ guide/          使う人向け（はじめる、使い方、キー、ファイル）
│   ├─ architecture.md このページ
│   ├─ map/            作る人向けの地図（方向、見た目、作り方、機能の設計、指示書）
│   ├─ research/       調査メモ
│   └─ screenshots/    画面の記録
├─ site/               紹介用のウェブサイト（ビルドなしの静的ページ）
├─ tools/ui-check/     画面を実際に動かして確かめるスクリプト
├─ memory/             決めたこと（decisions.md）と、引き継ぎ（next_session.md）
├─ spikes/             試作（WebView の埋め込みの検証）
├─ README.md           いまの状態: 何が動くか
├─ REQUIREMENTS.md     要件
├─ CONTRIBUTING.md     開発に加わる人へ
└─ CLAUDE.md / AGENTS.md   AI の作業者への規則
```

`Dummy-project/`（試し用のフォルダ）と `refs/`（参考に読む他のプロジェクト）は、中身を Git に入れていません。

## 3 つのクレート

| クレート | 役割 | 守ること |
|---|---|---|
| [`crates/app-core`](../crates/app-core) | ファイルの読み書きと、その中身の純ロジック | GPUI を知らない。窓なしでテストできる。開いたフォルダの外に出ない |
| [`crates/web-pane`](../crates/web-pane) | 埋め込みブラウザ（WebView2）の部品 | ページとアプリの間の安全の規則を持つ。アプリが使うのは Windows でだけ |
| [`crates/app`](../crates/app) | アプリ本体。殻、ビュー、コマンド、保存 | 見た目の値は `src/ui.rs`、製品名は `src/branding.rs` からだけ読む |

依存は一方向です: `app` → `app-core`、`app` → `web-pane`。`app-core` と `web-pane` は、互いを知りません。

外のクレートは少なく保っています。主なものは、描画の `gpui-kit`、ファイル監視の `notify`、無視規則の `ignore`、ごみ箱の `trash`、WebView の `lb-wry` と `webview2-com`、JSON の `serde_json`、Windows 自身の HTTP クライアント（WinHTTP）・資格情報マネージャー・ffmpeg をアプリと一緒に終わらせる Job Object の `windows-sys` です（どれも、MIT、Apache-2.0、CC0 のような緩いライセンス）。Convert / Compress の大きさとエンコーダーの決まりは Flect（Apache-2.0）から写したもので、その 4 ファイルは、そのライセンスと告知を保ちます（[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)）。ffmpeg そのものはアプリに含まれず、ユーザーが入れたものを動かします。

## `app-core`: ファイルと、その中身

| ファイル | 中身 |
|---|---|
| `workspace.rs` | `Workspace`: 開いたフォルダ。一覧、作成、改名、移動、複製、ごみ箱、監視。全部フォルダの中に閉じる |
| `text_file.rs` | 文字コードと改行を保って読み書きする。`FileStamp` で「前に見たときから変わっていないか」を確かめてから置き換える |
| `path.rs`、`name.rs`、`rules.rs` | フォルダ内の相対パス（`RelPath`）、名前の検査、ツリーが薄く出すものの規則 |
| `watch.rs` | ディスクの変化の監視 |
| `notes/` | メモの解析（frontmatter、`[[リンク]]`）、索引（リンク、逆リンク、タグ）、検索、グラフ |
| `clips.rs` | クリップ: URL の掃除、Markdown への書き出しと読み戻し、上書きしない保存。`clips/post.rs`: SNS のページの投稿 1 つを、`author:` と `posted:` を持つクリップのメモにする（ページの Clip ボタンが送ったものを、大事な所は厳しく読む: アドレスは X の投稿でなければ断る。全体と各欄に大きさの上限）。同じ投稿のクリップを探して、1 度だけ保存する |
| `extract.rs`、`extract/` | ページの抜き出し: ページのスクリプトが返す JSON を寛容に読み、クリップと同じエスケープと URL の掃除で Markdown（本文、リンク、表、選んだ項目）にする。1MB で切る。`extract:` 付きのクリップとして保存 |
| `boards.rs`、`boards/` | 板: 項目、当たり判定、取り消しの履歴、JSON の形式 |
| `posts.rs`、`posts/` | 投稿（`posts/` の Markdown）: 元の文と媒体ごとの版、最初のリプライ、キャンペーン・添えるファイル・元にしたもの、変わった所だけを書き戻す、媒体ごとの文字数の数え方。`links.rs`（リンクの共有の印、キャンペーンのタグ）、`compose.rs`（各媒体の公式の投稿画面。1 つの表）、`checks.rs`（出す前に見ること）、`review.rs`（Ask for review が `exports/review/` に書くファイル）、`sent.rs`（投稿がどこへ出たか: `scheduled:` と `postiz:`。Postiz が受け付けたあとにだけ書く） |

ここにあるものは、ファイルの形式そのものです。形式については [フォルダとファイル](guide/files.ja.md) を読んでください。

## `app`: アプリ本体

### 純ロジック（`crates/app/src/*.rs`）

| ファイル | 中身 |
|---|---|
| `panes.rs`、`panes/arrange.rs` | `PaneKind`（ビューの種類: id、名前、アイコン、説明、動くかどうか、ほかのビューの横で読みやすく保てる幅）と `PaneTree`（タイル分割の木）。新しいペインの置き場（`plan`: まず横に、各ビューが快適な幅を保てるところ。次に縦に。最後に最小の幅まで細くして横に）と、手で選ぶ並び（Columns、Rows、Grid、Turn Split、Even Out）。並びは木の形と分割の比率だけを変え、ペインの id は変えない |
| `sections.rs`、`tabs.rs`、`docks.rs`、`nav.rs` | セクション、ペインの中のタブ、パネル、ナビゲーション |
| `commands.rs` | **コマンドの登録簿。** メニュー、キー、コマンドパレットは、全部ここから作られる |
| `ui.rs` | **見た目の値。** 大きさ、隙間、角の丸み、色、動きの時間 |
| `branding.rs` | 製品名、版、識別子 |
| `persist.rs`、`store.rs` | 保存する並びの形（読みは寛容、書きは安定）と、`state.json` の読み書き |
| `start.rs` | 起動時の引数（`--fresh`、`--folder`、`--run` など） |
| `note_io.rs` | メモを書く専用のスレッド（`NoteWriter`） |
| `tree_model.rs`、`tree_io.rs` | ファイルツリーの状態と、ディスクとのやりとり |
| `board_tools.rs`、`board_viewport.rs`、`board_io.rs`、`board_outline.rs`、`board_cards.rs` | 板の道具の状態機械（図形、取っ手）、表示範囲、読み書きと複数の板、線の輪郭の作り置き、付箋に出す中身 |
| `clip_io.rs`、`clip_list.rs` | クリップの保存（投稿ごとのボタンからの投稿も。1 つにつき 1 度）と、Clips の一覧 |
| `extract_io.rs` | 抜き出したものをクリップのメモとして保存することと、ステータスバーと Log の文言 |
| `asset_library.rs`、`thumbnail.rs` | 素材の一覧・検索・並び、サムネイルの縮小と置き場。画像を展開するときの上限（板の画像もここを通る） |
| `post_plan.rs` | 投稿の下書きとカレンダーが見せるもの: 媒体の表、検索、日付と数の読み方、カレンダーの 1 日に入る数 |
| `post_flow.rs` | 投稿を出すまで: フォルダのキャンペーンとその絞り込み、共有の印と「出す前に見ること」の文、投稿画面を開いたあとのステータスバーの文、出す前に確認するかどうか |
| `publish.rs`、`publish/` | ユーザー自身の Postiz から出す: どのチャンネルへ、媒体のどの設定で出すか（公開範囲は推測しない）、ユーザーの時計での時刻、1 時間の上限をアプリで数える、確認の一覧、送る・取り消す・動かす・状態を読む。どれも `Postiz` のトレイト越し（テストは偽物）。`api.rs`（公開 API の要求と答えの型）、`http.rs`（WinHTTP: このコンピューターの中を除いて HTTPS だけ、時間と大きさの上限、リダイレクトはたどらない、キーは `Authorization` にだけ）、`key.rs`（アドレスとキーを資格情報マネージャーに置く。`--fresh` と `--state-file` ではメモリだけ） |
| `convert.rs`、`convert_size.rs`、`convert_encoder.rs`、`convert_run.rs`、`tied_child.rs` | Convert / Compress: プリセット、ffprobe の答え、ファイルと行き先からの計画、試しごとの ffmpeg の正確な引数（配列で渡し、シェルを通さない。メタデータは落とす）、`exports/` の空いている名前、ffmpeg の進み具合の行、キュー（`convert.rs`）。大きさに収める: ビットレート、絵の大きさとコマ数、試しの順番（`convert_size.rs`）。どの H.264 エンコーダーか、GPU か CPU か（`convert_encoder.rs`）。大きさとエンコーダーの決まりは Flect から写した。`convert_run.rs` は、ユーザーの ffprobe と ffmpeg（`PATH` の `.exe`）を、`exports/` の中のジョブ専用の作業フォルダで動かし、取り消し、残す試しを空いている名前で移す。`tied_child.rs` は子プロセスを 1 つずつ Job Object に入れ、アプリと一緒に終わらせる |
| `extensions.rs` | ユーザー自身の拡張機能のフォルダ（Developer mode）: 保存する一覧（パスとスイッチだけ）、同じフォルダの二重登録を断る、行が何と言うか（ブラウザから読み直したことだけ）、ブラウザを拡張機能つきで始めるか（Developer mode が ON で、ON のフォルダがあるとき）、`manifest.json` があるフォルダを探す |
| `social.rs`、`viewer.rs` | SNS のサイトの表と、ペインがどの列を見せるか（並びの始まり、両側のチップ、狭いセルに残すもの）、ファイルの種類の判定 |
| `fuzzy.rs`、`graph_layout.rs`、`applog.rs` | あいまい一致、グラフの配置、ログ |

### 画面（`crates/app/src/shell/`）

| ファイル | 中身 |
|---|---|
| `mod.rs` | `Shell`: 全体の状態と、画面の組み立て |
| `actions.rs` | コマンドの実行（`Shell::run`）、キーの割り当て、メニュー |
| `chrome.rs`、`nav_rail.rs`、`sidebar.rs`、`section_row.rs`、`dock_view.rs` | タイトルバーとステータスバー、ナビゲーション、ツリーの枠、セクションの帯、パネル |
| `arrange.rs` | 画面の側の並べ替え: いまのセクションに Columns、Rows、Grid、Turn Split、Even Out をかけ、変わった分割に大きさを与え、断ったときはステータスバーに理由を出す。ステータスバーのペイン数（Arrange のメニューを開くボタン） |
| `tiles.rs` | ペインのカード、タブの帯、ドラッグと落とす先。ビューの中身を種類で選ぶ所（`render_pane`） |
| `new_tab.rs`、`settings.rs`、`overlays.rs` | 新しいタブの選ぶ画面、設定、パレット・ダイアログ・通知 |
| `file_tree/`、`notes.rs`、`index.rs`、`graph_view.rs` | ツリー、メモ、メモの索引、グラフ |
| `browser.rs`、`social.rs`、`social_deck.rs` | ブラウザと SNS の列（`web-pane` を使う側）。`social_deck.rs` は、SNS Columns のペインの上の 1 行（列の見出しがその列のタブ）と、その More メニューを描く |
| `board/`、`storyboard.rs` | 描く板と、Storyboard のタブ |
| `clips.rs`、`asset_library.rs` | Clips と Asset Library のビュー |
| `converter.rs` | Convert / Compress と Convert Queue のパネル: 選んだファイル、行き先、キュー（1 度に 1 本、専用のスレッドで） |
| `post_draft.rs`、`post_doc.rs`、`post_doc/flow.rs`、`calendar.rs` | Post Draft（一覧と、開いている 1 つの投稿。出すまでの部分: キャンペーン、ファイル、リプライ、リンク、チェック、手で出す行、レビュー、Plan again）と Content Calendar |
| `publish.rs`、`publish_view.rs` | Postiz から出す画面: 共有の状態（`Publishing`、グローバル）、Post now・Schedule...・Unschedule・Refresh・カレンダーで動かすときの動き、投稿の Postiz の行、確認、予約の欄、Settings → Posting |
| `extensions.rs`、`extension_page.rs` | 設定の Extensions のかたまり（Developer mode が ON のときだけ）: 最初のフォルダの前の説明、足す、切り替える、Remove（確認してから）、Reload Pages、閲覧用のプロファイルに何を読み込むかを伝える。拡張機能のポップアップや options のページを出す小さな窓 |
| `saving.rs` | 並びの保存 |

## `web-pane`: 埋め込みブラウザ

WebView2 を、GPUI のペインの中の決まった矩形に置く部品です。ツールバー（アドレス欄、戻る、再読み込み、Clip、Extract）、プロファイル、寿命の管理を持ちます。

知っておくこと:

- **WebView は、アプリの描画の上に重なる別の窓です。** だから、通知やダイアログが出ている間、ページは静止画に替わります（ページがダイアログを覆わないため）。うまくいった知らせを通知で出さないのは、これが理由です。
- **ページから来た文字列は信用しません。** タイトル、選んだ文章、URL は、ファイル名やメモに入れる前に無害にします。
- **Extract は、読むだけの決まったスクリプト**（`src/extract/*.js`）を、ユーザーがいま見ているページで、頼まれたときだけ走らせます。ページを書き換えず、何も取りに行かず、Cookie や保存領域を読みません。答えは JSON で、大きさの上限をページの中と Rust の側の 2 度かけ、データとして扱います。Pick similar items はユーザーのクリックを待つので、DevTools プロトコルの `Runtime.evaluate`（呼ぶのはこの 1 つだけ）で走らせます。ページからアプリへメッセージを送る道は、今も閉じたままです。
- **X の投稿ごとの Clip ボタン**（`src/post_clip.rs`。ページに入れるスクリプトは `src/post_clip/`: どのサイトにも共通の `core.js`、サイトごとのアダプタ（`x.js` など）、始める `start.js`）。スクリプトは、設定が ON の間だけ、x.com と twitter.com の新しい文書にだけ、DevTools のプロトコル（`Page.addScriptToEvaluateOnNewDocument`）で専用の隔離ワールドに入れます。ページの要素は見えますが、ページのスクリプトからはこちらのコードが見えません。することは、自分の投稿を読むことと、投稿ごとにボタンを 1 つ（閉じたシャドウルートの中に）足すことだけ。押下は、文書が読み込まれたあとにそのワールドにだけ出すバインディング（`Runtime.addBinding` をワールドのコンテキストに）で戻るので、ページのスクリプトは呼べません。送るのはボタンへの本物のクリック（`isTrusted`）だけで、1 回の押下に 1 回。アプリは同じワールドに答えます。Page ドメインはスクリプトを初めて足すときに有効にし、それより前はしません。Runtime ドメインは有効にしません。届くものは JSON で、大きさの上限はページと Rust の 2 か所、連打の制限があり、app-core がデータとして読みます。分かっていて受け入れた限界: ページがボタンの上に、クリックを素通しする何かを重ねられる（`memory/decisions.md` の 2026-12-04）。
- **Preview**（動画・音声・PDF）も同じ部品で表示しますが、開いているフォルダのファイルしか出せず、ネットワークにつながらず、スクリプトも動かしません。
- **プロファイル**（ログインと Cookie）は、このアプリ専用の場所に置きます。`--fresh` で起動したときは、使い捨てのプロファイルを使います。
- **ユーザー自身の拡張機能**（決まりは `src/extension.rs`、WebView2 の呼び出しは `src/ext_native.rs`）は、閲覧用のプロファイル（Browser のタブと SNS の列）にだけ、Developer mode が ON で、一覧のフォルダが ON のときだけ読み込みます。ブラウザが拡張機能を動かすかどうかは、環境を作るときに決まる（WebView2 の `AreBrowserExtensionsEnabled`）ので、変えるには再起動が要ります。それ以外のときは、この機能が無いときとまったく同じにブラウザが始まります。各フォルダの manifest は、WebView2 に頼む前に UI スレッドの外で確かめます。一覧に出す状態は、変更のあとに WebView2 から読み直したものだけです（入れ直した拡張機能は、止まったままなのに ON と答えるため）。ローカルのファイルのプレビュー用のプロファイルは拡張機能を動かさず、ローカルのファイルのビューは拡張機能を動かすプロファイルを断ります。拡張機能自身のページは、その拡張機能のために作った小さな窓でだけ開き、ほかのビューは `chrome-extension://` のアドレスを断ります。`--fresh` の起動では、`--extension <フォルダ>` でその起動だけ名指ししない限り、何も読み込みません。

## データの流れ

### メモを打ってから、ディスクに書かれるまで

```mermaid
sequenceDiagram
  participant U as 人
  participant V as Notes のビュー<br>(shell/notes.rs)
  participant W as NoteWriter<br>(別スレッド)
  participant C as app-core<br>(text_file.rs)
  participant D as ディスク
  U->>V: 打つ
  Note over V: 打ち終えて 0.8 秒待つ
  V->>W: このメモを書いて
  W->>C: write_text(パス, 中身, 前に見た印)
  C->>D: 一時ファイルに書いて、置き換える
  W-->>V: 書けた（または、書けなかった理由）
  Note over V: 索引を更新し、逆リンクとグラフに反映する
```

ほかのアプリが先にそのファイルを変えていたら、「前に見た印」（`FileStamp`）が合わないので書かずに戻り、画面に「どちらを残すか」の帯が出ます。ほかのアプリによる変更は、監視（`watch.rs`）が知らせます。

### Clip を押してから、ファイルになるまで

```mermaid
sequenceDiagram
  participant P as ページ<br>(WebView2)
  participant B as web-pane
  participant S as Shell<br>(shell/browser.rs)
  participant C as app-core<br>(clips.rs)
  participant D as ディスク
  P->>B: 選んだ文章、タイトル、URL
  B->>S: クリップの材料
  S->>C: Clip を作る（URL を掃除し、文字を無害にする）
  C->>D: clips/日付 タイトル.md（同じ名前は上書きしない）
  S-->>S: ステータスバーに 5 秒、Log に 1 行
```

Extract も同じ道を通ります。web-pane が選ばれた読むだけのスクリプトをページで走らせ、その JSON を、ユーザーが見ていたときの URL とタイトルと一緒に渡します。`extract_io.rs` が別スレッドでそれを `Extract`（app-core の `extract.rs`）にし、クリップと同じやり方で `clips/` に保存します。メモはページの隣で開きます。その種類のものが無いとき、ページが読み込めていないときは、何も書きません。

投稿ごとの Clip ボタンは、同じ道を反対の端から通ります。押下はバインディングの呼び出しとして web-pane に届き（`BrowserEvent::PostPressed`）、`clip_io.rs` がそれを `PostClip`（app-core の `clips/post.rs`）に読み、別スレッドで `clips/` に保存します（その投稿のクリップがもうあれば書きません）。ボタンに結果を返し、ステータスバーに出します。

### 画面の並び

セクション、ペイン、大きさ、開いていたタブなどは、変更から約 0.2 秒後に、別スレッドで `state.json` に書きます（一時ファイルに書いてから置き換える）。読み込みは失敗しません。壊れていたら、壊れた部分だけ既定に戻して起動します。古い版が知らない部分（SNS Columns のペインごとの行の始まり `social_runs` など）は、古い版が読むときに読み飛ばされます。

## スレッド

UI スレッドは、ディスクにも重い計算にも触りません。

| 仕事 | どこで |
|---|---|
| 描画、入力、状態の更新 | UI スレッド |
| ツリーの一覧、作成・改名・ごみ箱、監視 | バックグラウンド |
| メモの読み書き | `NoteWriter` の専用スレッド（順番に実行する） |
| 並びの保存 | 別スレッド |
| 素材の走査、サムネイルの縮小（同時に 2 枚） | 別スレッド。ペインが出ている間だけ |
| ページの表示 | WebView2 のプロセス |
| Postiz への要求、そのキーの読み書き | バックグラウンドで 1 つずつ。押したあとだけ |
| ffmpeg を探す、ffprobe、変換 | バックグラウンド。変換は、専用のスレッドから ffmpeg を子プロセスとして動かす。1 度に 1 本 |

裏の仕事の結果が戻ってきたときは、まだ同じ対象を見ているかを確かめてから反映します（フォルダを替えたあとに、前のフォルダの一覧が画面に出ない、ということです）。

## 設計の決まり

短く言うと、次の 7 つです。理由と手本は [`map/build.md`](map/build.md) にあります。

1. **ロジックは窓の外に。** 純ロジックは普通のモジュールに書いてテストし、ビューは薄くする。
2. **値は 1 か所。** 大きさと色は `ui.rs`、名前は `branding.rs`、コマンドとキーは `commands.rs`。
3. **ファイルが正。** アプリの中の状態は、ファイルから作り直せる。索引はメモリの上にあり、フォルダを開くたびに作る。
4. **ユーザーのファイルを壊さない。** 上書きしない、消さずにごみ箱へ、読めないものは触らない、知らない項目は消さずに書き戻す。
5. **見える分だけ描く。** 長い一覧（ツリー、Clips、素材）は、画面に入る行だけを描く。
6. **id は変えない。** ビューの `id`、コマンドの `id` は保存した並びに入っているので、一度決めたら変えない。
7. **勝手に通信しない。** 通信するのは 2 つ: ユーザーが開いたページを表示するブラウザと、ユーザー自身の Postiz から出す機能。後者は、ユーザーが押して確認したものだけを渡す（起動時、時間ごと、裏では何もしない）。キーは Windows の資格情報マネージャーに置き、ファイルにも Log にも書かない。外部のプログラムは、ユーザーが自分で入れたものだけを呼ぶ。

## 何かを足すときの入口

| 足すもの | 触る所 | 手本 |
|---|---|---|
| コマンド（メニュー、キー、パレットに出るもの） | `commands.rs` に登録し、`shell/actions.rs` で実行する | `map/build.md` の型 B |
| ビュー | `panes.rs` の `PaneKind`、`shell/<名前>.rs`、`shell/tiles.rs` の `render_pane` | 型 A（Storyboard が手本） |
| パネル | `docks.rs` の `PANELS` に 1 行（コマンドとメニューは自動で増える） | Log |
| 設定の項目 | `shell/settings.rs` と、保存する形 `persist.rs` | 型 C |
| ファイルの形式 | `app-core` に、往復のテストと一緒に | 型 D（板の JSON が手本） |
| 見た目の値 | `ui.rs` に、名前つきの定数として | [`map/design.md`](map/design.md) |
| SNS のサイト | `social.rs` の表 | |
| 起動時の引数 | `start.rs` | |

## テストと、画面の確かめ

```powershell
cargo test -p app -p app-core -p web-pane   # 純ロジック、ディスク、ブラウザ部品
cargo check -p app                          # 警告を増やさない
```

- テストは、窓もネットワークも外のプログラムも使いません。ディスクの試験は一時フォルダで行います。WinHTTP のクライアントのテストは、テスト自身が `127.0.0.1` に立てた受け口と話します。本物の資格情報マネージャーに触るテストは、頼んだときだけ走ります（`cargo test -p app -- --ignored credential_manager`）。
- 画面は、[`tools/ui-check/post.ps1`](../tools/ui-check/post.ps1) で確かめます。アプリの窓にだけクリックとキーを送るので、使っている人のマウスとキーボードは動きません。必ず `--fresh` と `--folder` を付けて、試験用のフォルダで行います。
- ウェブサイトは、[`tools/ui-check/site-shot.mjs`](../tools/ui-check/site-shot.mjs)（ヘッドレスの Edge）で撮って確かめます。

手順は [CONTRIBUTING](../CONTRIBUTING.ja.md) に、細かい決まりは [`map/build.md`](map/build.md) の 4 節にあります。
