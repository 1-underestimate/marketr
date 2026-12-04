# Marktr (provisional name)

**English** | [日本語](docs/README.ja.md)

A desktop app for carrying what you looked up, by hand, to the shape of a post. Social feeds, a browser, Markdown notes and a storyboard sit side by side in one window, and everything you make is a file in a folder of your own.

![The Story section: a storyboard on the left, a note on the right](site/assets/shots/story.png)

| | What you can do |
| --- | --- |
| **See** | Put real sites such as Instagram, X and TikTok side by side. Open pages in the built-in browser. You log in and you act |
| **Keep** | Press Clip and the selected text and the page's link become Markdown in `clips/`. Press Extract and the page's article, its links, its tables or one list on it become a note the same way. A file of the same name is never replaced |
| **Compose** | Link notes with `[[links]]` and see them as backlinks and a graph. Draw a storyboard (lines, shapes, text), place clips and images on it as note cards and pictures, and write the script beside it |
| **Send out** | Write a post once, fit a version and its length to each platform, and choose its day on a month. Post it by hand from each platform's own page, or hand it to your own Postiz, now or at a set time, after a confirmation of what goes where and when |
| **Keep it yours** | What you make is Markdown and JSON in the folder you opened. The same folder works in Obsidian and in Git as it is. The app does not talk to the network unless you press something |
| **Light** | A native app in Rust and GPUI. The web part (a WebView) is used only for the browser and the social columns |

Not built: the app driving a web page to post for you, automated operation of an account, serious image or video editing, an AI agent. Where those are needed it works beside existing tools (Postiz, Remotion / ffmpeg, Claude Code and the like). The app sends a post only to a Postiz you connected yourself, and only when you press Post now or Schedule... and confirm. **That path has not yet been checked against a real Postiz by anyone**: see [the usage guide](docs/guide/usage.md#posting-through-your-own-postiz) for the first steps to try.

**Status**: beta. It runs on Windows only so far. There is no installer yet: you build it from source. The name is provisional, and the repository (`1-underestimate/marketr`) is private. It is licensed under MIT or Apache-2.0, at your option ([License](#license)).

## Try it

```powershell
cargo run -p app                 # start (the first build takes several minutes)
cargo run -p app -- --fresh      # start with the default layout and save nothing
```

What you need (Windows, Rust, the WebView2 Runtime) and the first five minutes are in [Getting started](docs/guide/getting-started.md).

## Documentation

| To learn | Read |
| --- | --- |
| How to get it running, and the first five minutes | [Getting started](docs/guide/getting-started.md) |
| How the screen is laid out, and what each view does | [Usage](docs/guide/usage.md) |
| The keyboard | [Keys](docs/guide/shortcuts.md) |
| What is saved where | [Folders and files](docs/guide/files.md) |
| How the code is divided, and how data flows | [Architecture](docs/architecture.md) |
| How to join the work | [CONTRIBUTING](CONTRIBUTING.md) |

The index is [docs/README.md](docs/README.md). Every page has a Japanese version beside it (`*.ja.md`).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.

Third parties:

- The size and encoder rules of Convert / Compress are ported from [Flect](https://github.com/Ko7ayuki/Flect) (Apache-2.0, Copyright 2026 Konayukiw). The four files that carry them stay under Apache-2.0, each with a notice at its top; the list and the licence text are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). The app runs the ffmpeg you installed yourself; ffmpeg is not part of this repository.
- The icons are [Lucide](https://lucide.dev) (ISC License). The marks of the social sites are from [Simple Icons](https://simpleicons.org) (CC0 1.0).
- Instagram, X, TikTok, Threads and YouTube are trademarks of their owners, shown only to say which sites the app can display.
- The crates this is built on are under permissive licences (MIT, Apache-2.0, BSD, ISC, Zlib, CC0, Unicode), and a few, used unmodified, under MPL-2.0. No binary is distributed yet; when one is, it needs a list of these licences with it.

---

> From here down, this file is the project's working record, in Japanese: where the work happens, what to read first, and 「今の状態」, the detailed list of what works and what does not, updated with every release.

## ここが作業場所

`C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor`

特定の案件に縛られない汎用のマーケティングアプリとして作る。実際のマーケ作業で自分用に使いながら（ドッグフード）、X で制作過程を公開して反応を見る。

## まず読むもの

- 必要機能の一覧と進み具合: [REQUIREMENTS.md](REQUIREMENTS.md)
- Claude Code 向けの進め方: [CLAUDE.md](CLAUDE.md)
- 決めたこと（日付と理由つき）: [memory/decisions.md](memory/decisions.md)
- あとでやる案: [docs/ideas_backlog.md](docs/ideas_backlog.md)
- 前のセッションからの引き継ぎ（返事待ちのこと、次の候補、作業のしかた）: [memory/next_session.md](memory/next_session.md)
- プロダクトの概要: [docs/2026-11-28_product_brief.md](docs/2026-11-28_product_brief.md)（長い版は `_full`、レビューは `docs/2026-11-29_product_brief_review.md`）
- 調査メモ（`docs/research/`）:
  - 需要と競合（2026-11-26）: [agent_creative_suite](docs/research/2026-11-26_agent_creative_suite.md)、[creator_workspace_demand_x](docs/research/2026-11-26_creator_workspace_demand_x.md)
  - 6 機能の構想の検討とプラン案（2026-11-28）: [idea_review](docs/research/2026-11-28_idea_review.md)
  - Zed の作りの分析（2026-11-28）: [zed_analysis](docs/research/2026-11-28_zed_analysis.md)
  - WebView を GPUI に埋め込む試作（2026-11-28）: [webview_spike](docs/research/2026-11-28_webview_spike.md)
  - ブラウザ部品の設計と検証（2026-11-29）: [browser_component](docs/research/2026-11-29_browser_component.md)

## 今の状態

GPUI（GPUI Kit 経由）のネイティブアプリ。殻、ファイルツリー、メモ、ブラウザ、SNS の列、メディアの表示、Storyboard（自前の描く板とテキスト欄。図形、画像、メモの付箋、いくつもの板）、クリップ（Browser と SNS の列から。一覧は Clips のビュー）、ページからの抜き出し（Browser の Extract。本文・リンク・表・似た並びをメモに）、Asset Library（フォルダの画像・動画・音声・PDF のサムネイルの一覧）、Post Draft と Content Calendar（投稿を 1 度書いて媒体ごとに合わせ、出す日を月の表で決める。各媒体の公式の投稿画面を文面入りで開き、Post を押すのは人。または、自分でつないだ Postiz に、押して確認した投稿を渡す）、Convert / Compress（自分で入れた ffmpeg で、動画・音声・画像を行き先に合わせて小さくする・形式を変える。結果は `exports/`）が動く。クリップしたページは、付箋として板に置ける。構造化した脚本・絵コンテはまだ無い（2026-12-04、v0.3.60-beta。v0.3.60 で、X の投稿 1 つ 1 つに Clip ボタンが付いた: x.com では、Browser でも SNS の列でも、投稿の操作の列の最後に Clip があり、投稿を開かずに 1 回押すと、その投稿（本文、書いた人、時刻、画像のアドレス、引用、数）が `clips/` のメモになる。同じ投稿は 1 度だけ。Settings → Browser の Clip button on posts で切れる。**ログインしたタイムラインでは、まだ誰も押していない**（下の「クリップと Clips のビュー」）。v0.3.59 は文書だけ（画面に出ていないページを軽くする指示書）。v0.3.58 で、自分のブラウザ拡張機能を、Developer mode の中でアプリのブラウザ（Browser のタブと SNS の列）で動かせるようになった: Settings の Extensions で、展開済みの拡張機能のフォルダを足す。最初の 1 つの前に、拡張機能が何をできるかの説明が出る。アプリは拡張機能を取りに行かず、入れず、更新せず、フォルダも消さない。持ち主の X Score は、ログインなしの投稿のページでバッジが出るところまで確かめた（下の「自分のブラウザ拡張機能」）。左のナビゲーションは、窓が低いと入りきらないビューのボタンがスクロールするようになった（いちばん下の Guide はいつも押せる）。v0.3.57 は文書だけ（全部を探す、動き、キーを変えられる Settings の指示書）。v0.3.56 で、ペインは横並びが先になった: 広い窓で 4 つ開くと 2×2 の正方形ではなく 4 列になる。並べ方も自分で選べる: ステータスバーのペイン数（`Story · 4 panes`）、Window → Arrange、パレットから Columns、Rows、Grid、Turn Split（`Ctrl+Alt+R`）、Even Out（下の「ナビゲーション、セクション、ペイン」）。v0.3.55 はウェブサイト（`site/`）だけ: 上の帯と Install、ウォークスルーへは粒子の帯で入る、背景の板を静かに（下の「ウェブサイト」）。v0.3.54 で、ガイド（`docs/guide/`）をアプリの中で読めるようになった: 左のナビゲーションのいちばん下の `?`、`F1`、Help → Guide、パレット。ページはアプリに組み込みなので、使っている版と食い違わず、フォルダも通信も要らない。新しいページ「Postiz で投稿する」に、Postiz の用意、キーの場所、つなぎ方、安全な試し方、出る文の意味を書いた。Settings → Posting の説明は、Postiz の文書に合わせて、キーの場所を「Settings, Developers」に、自前の Postiz のアドレスを `https://<your domain>/api/public/v1` の形にした（下の「ガイド」）。v0.3.53 は文書だけ（ペインの並べ方の指示書）。v0.3.52 で、SNS の列の上が 1 行になった: 列の見出しがその列のタブで、セルは列のすぐ上に同じ幅で並ぶ。入りきらない列は、行の端の灰色のマーク（チップ）で、その列がある側に出る。`⋯` のメニューに Clip Page、Move Left、Move Right、Reload、Close Column。ペインごとの行の始まりはレイアウトと一緒に保存される（下の「SNS の列」）。v0.3.51 は文書だけ: 持ち主が Social を触って出した指摘から、4 つの指示書（列の上を 1 行に、投稿ごとの Clip、自分の拡張機能、アプリの中のガイド）を書いた。v0.3.50 で、Convert / Compress が動くようになった: ファイルを選び、行き先（Discord、X、Instagram Reel、TikTok、GIF、MP3、WebP、JPEG、Custom）を選び、Add to Queue。大きさとエンコーダーの決まりは Flect から写した。結果に元のメタデータを残さない。アプリが落ちても ffmpeg は残らない（下の「Convert / Compress」）。取り込み待ちの枝は無くなった。v0.3.49 で、自分の Postiz から出せるようになった: Settings → Posting でつなぎ、投稿の Postiz の行から `Post now` と `Schedule...`、予約の `Unschedule` と `Refresh`、カレンダーの時計の印とドラッグで動かす（下の「自分の Postiz から出す」）。**本物の Postiz では、まだ誰も確かめていない**（代役でだけ）。v0.3.48 で、投稿の流れが入った: キャンペーン、添えるファイル、最初のリプライ、リンクの共有の印の掃除と UTM、出す前のチェック、媒体ごとの手順の行（Copy text → Open X → Copy reply → Show files → Mark as posted）、Open all、Ask for review と Approve、設定「Posts need approval before they go out」、Plan again（下の「Post Draft と Content Calendar」）。v0.3.47 は記録だけ: Extract の「似たものを選ぶ」を、ページの上のクリックまで画面で確かめた。v0.3.46 で、Browser のツールバーに Extract が入った: 見ているページの本文、リンク、表、似た並びを、`clips/` のメモにする（下の「ページからの抜き出し」）。v0.3.45 は記録だけ: コミットの名義を 1-underestimate にした（履歴も書き換えた。古いコミット番号は使えない）。v0.3.43 は文書だけ（「結果と Analytics」の指示書、取り込み待ちの枝がどこでぶつかるかの表）。v0.3.42 は道具だけ: 枝を回すスクリプト（`tools/lane/`、`tools/dev/`。説明は `tools/README.md`）。状態と続け方は `docs/map/lanes.md`。v0.3.41 は文書だけ。v0.3.40 は道具だけ: 確認用の Edge を閉じ残さない。v0.3.39 で板に図形・大きさ変更・画像と付箋・いくつもの板が入った。v0.3.38 は文書だけ、v0.3.36 で Post Draft と Content Calendar が本物になった。これからの方向と作り方は `docs/map/README.md`）。

| 部分 | 状態 |
| --- | --- |
| 殻（メニューバー、セクション、ナビゲーション、タイル分割のペイン（横並びが先。Columns / Rows / Grid、Turn Split、Even Out で並べ替え）、ドック、コマンドパレット、ステータスバー、レイアウトの保存） | 動く |
| ファイルツリー | 動く（作成、名前の変更、複製、ごみ箱、監視） |
| メモ（Notes） | 動く（プレビューと編集、自動保存、`[[リンク]]`、逆リンク、クイックオープン、全文検索、グラフ） |
| ブラウザ（Browser） | 動く（Windows のみ。タブあり。Clip は `clips/` にメモとして保存する。Extract は本文・リンク・表・似た並びを同じ所にメモとして保存する。X では投稿ごとに Clip ボタン） |
| SNS の列（SNS Columns） | 動く（Windows のみ。列の上は 1 行で、列の見出しがタブ。Clip は `⋯` のメニューと `Ctrl+D`。X の列では投稿ごとに Clip ボタン。列の中ではまだ誰も押していない） |
| クリップの一覧（Clips） | 動く（新しい順、検索、メモとページを開く、リンクをコピー） |
| 画像、動画、音声、PDF（Preview） | 動く（動画、音声、PDF は Windows のみ） |
| Asset Library | 動く（サムネイルの格子、検索、種類の絞り込み、並べ替え、3 つの大きさ、Preview で開く、パスと Markdown のコピー） |
| ガイド（Guide。`docs/guide/` の 5 ページ、英語と日本語） | 動く（F1、ナビゲーションのいちばん下、Help → Guide。アプリに組み込み、オフラインで読める） |
| Log パネル | 動く |
| テーマ（オレンジの白と、オレンジの黒） | 動く（切り替えは保存される） |
| Developer mode | 外部ツールが入っているかを見る。自分のブラウザ拡張機能を足して動かす |
| 自分のブラウザ拡張機能（Developer mode の中。Settings → Extensions） | 動く（Windows のみ。展開済みのフォルダだけ。ストア、取得、更新は無い）。ログインした SNS の中では、まだ誰も見ていない |
| Storyboard（描く板: ペン、四角・楕円・直線・矢印、文字、選択と移動と大きさ変更、消しゴム、取り消し、拡大縮小、画像とメモの付箋、いくつもの板。横にテキスト欄） | 動く |
| Post Draft（`posts/` の投稿、媒体ごとの版、文字数とハッシュタグの数、Copy、自動保存。キャンペーン、添えるファイル、最初のリプライ、リンクの掃除と UTM、出す前のチェック、手で出す行、Open all、レビュー、Plan again） | 動く（アプリは自分から投稿しない。公式の投稿画面を開くか Copy して、Post は人が押す） |
| 自分の Postiz から出す（Settings → Posting、Test connection、投稿の Postiz の行、Post now、Schedule...、Unschedule、Refresh、カレンダーで予約を動かす） | 動く。ただし**本物の Postiz では誰も確かめていない**（127.0.0.1 の代役とテストだけ）。添えるファイルと最初のリプライは、まだ Postiz に渡らない |
| Content Calendar（月の表、チップのドラッグで日付を変える、日付の無い投稿、キャンペーンの絞り込み、予約の時計の印） | 動く |
| Convert / Compress と Convert Queue のパネル（ffmpeg で小さくする・形式を変える。9 つの行き先、1 本ずつのキュー、Cancel、結果は `exports/`） | 動く（ffmpeg は自分で入れる。アプリは同梱も取得もしない） |
| Analytics のビュー。AI、Collab、Terminal のパネル | 枠だけ（プレースホルダー） |
| 構造化した脚本・絵コンテ、板の書き出し | まだ無い |

Search Everything（`Ctrl+K`、2 つ目のキーは `Alt+Space`）が動く: 1 つの箱で、メモ、クリップ、投稿、板、ファイル名、コマンド、ガイド、開いているページを探して、そこへ行く。`--run search.everything` と File メニューで箱を開いた画面で、打つ・選ぶ・チップ（`Tab`）・`>` でコマンドだけ・合った行へ行くところを見た。人の手でまだ押していないキーと操作: `Ctrl+K` と `Alt+Space` そのもの（修飾キーは送れない。この機械では Flow Launcher が `Alt+Space` を握っている）、`Esc`、`Shift+Tab`、チップと行のクリック、板・ガイド・セクション・Browser のページ・ファイルへ行くこと、フォルダの無い画面、Web ページの上で開くこと、行が多いときのスクロール。板に描いた文字はまだ探さない（板の名前と横のテキストは探す）。

打ったもの・開いたものが消えないための直し（`fix2`）が入った: ペインを別のセクションのチップへドラッグすると、Browser のタブとページ（読み込み直さない）、Notes のタブと開いているメモ（未保存の文字込み）、ほかのビューも中身ごと付いてくる。保存できないメモ（ディスク上で変わった・消えた・保存失敗）を閉じても、隣に `<名前> (unsaved 日時).md` として本文を残す（何も上書きしない。Log と知らせで場所を言う）。ツリーからごみ箱へ移す前に、その下の開いているメモを保存し、できなければ何も移さず理由を知らせる。保存した並びがいま読めないときは既定で起動し、その回は保存しない（読めたが使えない並びは時刻つきのバックアップに残し、新しい 5 個まで保つ）。

![殻の画面](docs/screenshots/2026-11-29_shell.png)

### 動かし方

初回のビルドは数分かかる。

```powershell
cargo run -p app      # 起動（前回の並びを読む）
cargo run -p app -- --fresh   # 既定の並びで起動し、保存もしない（自動の撮影・試験は必ずこれ）
cargo run -p app -- --fresh --section 2 --nav-expanded --dock-bottom --dock-right
cargo run -p app -- --fresh --palette   # コマンドパレットを開いて起動
cargo run -p app -- --fresh --folder Dummy-project --open-file README.md   # フォルダとメモを開いて起動
cargo run -p app -- --fresh --browse https://example.com/   # Browser のペインを開いて起動
cargo test -p app -p app-core -p web-pane   # 純ロジック、ディスク、ブラウザ部品のテスト
```

起動引数の一覧は、下の「起動引数」にある。

### テーマ（オレンジの白と黒）

ふつうの無彩色の白・黒ではなく、地の色からオレンジに寄せた 2 つのテーマがある。

![オレンジの黒（メモ、ブラウザ、ログを開いた画面）](docs/screenshots/2026-11-29_theme-orange-dark.png)

![オレンジの白（同じ画面）](docs/screenshots/2026-11-29_theme-orange-light.png)

- オレンジの黒: 深い焦げたオレンジの黒の地に、少し明るいカード。文字は暖かい白。
- オレンジの白: 桃色がかったクリームの地に、暖かい白のカード。文字は焦げ茶。
- 切り替えは、View メニューの「Toggle Light or Dark Theme」か、コマンドパレット。選んだほうは保存され、次の起動でも同じ。既定は黒。
- 色は `crates/app/src/ui.rs` の `DARK_SURFACES`、`LIGHT_SURFACES`（地、カード、線、塗り、文字）と `DARK_ACCENT`、`LIGHT_ACCENT`（オレンジ）にある。どちらのテーマも、文字と地・カードのコントラストをテストで確かめている（文字 7:1 以上、補助の文字 4.5:1 以上）。
- Browser と SNS の列のページは、開いたときのテーマに合わせて明るい／暗い配色を選ぶ。切り替える前に開いていたページは、開き直すまで前の配色のまま。
- SNS の列のセルのマークは、オレンジの白ではコントラストが足りない色（白の X と Threads、Instagram のピンク、TikTok のシアン）を文字の色で描く。列の上の行は、どちらのテーマでもテーマの色（選んでいる列のセルはカード、ほかは帯の色）で、サイトごとの地色は使わない。

### Storyboard（描く板とテキスト欄）

- Storyboard のタブは、自前の描く板と、その横のテキスト欄。WebView も外部のライブラリも使わず、通信は起きない。
- 板の左上のバーに、道具（選択 `V`、ペン `P`、四角 `R`、楕円 `O`、直線 `L`、矢印 `A`、文字 `T`、消しゴム `E`）、画像と付箋（メモのカード）を置くボタン、5 色、塗りの切り替え、3 つの太さ（文字の大きさも兼ねる）、取り消しとやり直し。
  - 選択: クリックで選び、ドラッグで動かす。何もない所からドラッグすると、囲んだものを選ぶ。`Shift` で足す。`Delete` か `Backspace` で消す。文字はダブルクリックで直す。`Ctrl+A` で全部選ぶ。矢印キーで 1 px、`Shift` つきで 10 px ずらす。`Ctrl+Shift+D` で複製（`Ctrl+D` はどこでも Clip Page）、`Ctrl+C` と `Ctrl+V` でアプリの中のコピーと貼り付け（別の板にも貼れる）。
  - 大きさを変える: 選ぶと枠の角と辺の中ほどに取っ手が出る。ドラッグで大きさが変わる（`Shift` で縦横の比を保つ）。文字と画像は比を保ち、角の取っ手だけ。文字は大きさが変わり、文は変わらない。いくつか選ぶと、まとめた枠で一緒に変わる。直線と矢印は両端の取っ手で端を動かす。1 回のドラッグが 1 段の取り消し。付箋は大きさが変わらない。
  - ペン: ドラッグで線。クリックだけなら点。
  - 四角、楕円、直線、矢印: ドラッグで描く。`Shift` で正方形、円、45 度刻み。小さすぎるドラッグは何も描かない。塗りを入れると、新しい四角と楕円の中を同じ色で薄く塗る。描いたあとも同じ道具のまま。
  - 文字: クリックした所に置いて、その場で打つ。`Enter` は改行、`Esc` か外側のクリックで確定。空のままなら消える。
  - 消しゴム: ドラッグで触れた項目を丸ごと消す。
  - `Ctrl+Z` で取り消し、`Ctrl+Shift+Z` か `Ctrl+Y` でやり直し（200 段まで）。
- 画像: ボタンで、開いたフォルダの画像の一覧が板の上に開く（名前で探せる）。選ぶと、見えている所の真ん中に置く（元の大きさ、大きければ見えている所の 6 割に収める）。ファイルは写さず、フォルダの中のパスで指す（`..`、`C:`、`/` で始まるパスは読まない）。見えている画像だけを、UI の外で読む。読むときは Asset Library のサムネイルと同じ上限（ディスクで 64MB、展開して 256MB）を守り、長い辺を 2048px までに縮めて持つ（一度読んだ絵は終了まで持つ）。ファイルが無い、読めない、大きすぎるときは、パスを書いた静かな枠を出す。
- 付箋: もう一つのボタンで、メモの一覧から選ぶ。メモの題と最初の数行を出し、クリップなら元のサイトも出す。ダブルクリックで、そのメモを Notes のペインで開く。調べたページをクリップしたら、これで板に載せる。
- ファイルツリーからのドラッグでは置けない（ツリーの行はまだドラッグできない）。
- 動かし方: ホイールで上下（`Shift` で左右）、`Ctrl` + ホイールでポインタの所を中心に拡大縮小（10 %〜400 %）、中ボタンのドラッグか `Space` を押しながらのドラッグで移動。左下に拡大率（クリックで 100 % に戻る）と、全体を収めるボタン。
  - 手描きの線は、線の形（輪郭）を一度だけ作って覚え、動かすときは位置と大きさを合わせるだけにしている（`board_outline.rs`）。輪郭は拡大率の 2 倍ごとの段で作り直す。500 本の線で、描く前の計算が 1 フレームあたり約 17 ms から約 9 ms になった（開発ビルドのテストでの値。`cargo test -p app time_500_strokes -- --ignored --nocapture` で測れる）。
- 最初の色（ink）はテーマの文字の色で描くので、暗いテーマで描いた板が明るいテーマでも読める。
- 板はいくつでも持てる。フォルダの `boards/*.json` がそれぞれ 1 枚の板で、ファイル名が板の名前。横のテキスト欄は同じ名前の `boards/<名前>.md`。タブの帯の左（タブの右隣）に今の板の名前があり、押すと板の一覧が開く。ほかの板に切り替える、`New board...`（名前を聞く。ファイル名と同じ決まりで確かめる）、`Rename...`（板とテキスト欄のファイルを一緒に改名し、上書きはしない）。
- どの板を出すかはペインごとに、アプリを開いている間だけ覚える。次に起動すると、`storyboard` があればそれ、無ければ名前の順で最初の板を出す（並びの保存に入れていない）。
- 変更から約 0.5 秒後と終了時に保存する。何か描くか書くまで、フォルダもファイルも作らない（新しい板も最初の項目でできる）。Storyboard のタブをいくつ開いても、同じ名前の板は同じ板（拡大率と位置はタブごと）。
- アプリの外で板のファイルの名前が変わると、中身が同じファイルを探して、ペインがその名前についていく（保存していない分もそのまま）。消されたときは、保存していない分があればそれを書き戻し、無ければほかの板に切り替える。
- 読めないファイル（JSON でない、板でない）は開かず、上書きもしない。新しい版のファイルは見るだけで、変更できない。この版が知らない項目は、消さずにそのまま書き戻す。図形、画像、付箋は版 1 への追加なので、前の版はそれらを知らない項目として残す。
- ペインが広いと左右（板が左、約 3 分の 2）、狭いと上下に並ぶ。境目はドラッグで動かせる。タブの帯の右端のボタンで、テキスト欄を出し入れする。
- まだ無いもの: 書き出し、画像のファイルが変わったときの読み直し（起動中は最初に読んだ絵のまま）、どの板を出していたかの保存。
- 人の手でまだ確かめていないこと: ホイールと `Ctrl` + ホイール、`Space` と中ボタンの移動、`Ctrl` つきのキー（`Ctrl+Shift+D`、`Ctrl+C`、`Ctrl+V` を含む）と `Delete`、`Shift` つきの描画と大きさ変え、矢印キー、板の上での日本語入力、アプリの外で板のファイルを改名・削除したときの追従（テストと作業者の画面だけ）。v0.3.39 の取り込みでは、図形、塗り、大きさ変え、画像と付箋の配置、付箋のダブルクリック、新しい板と改名と切り替え、起動し直して戻ること、明るいテーマ、狭いペインを、送った入力で画面で見た。

### ナビゲーション、セクション、ペイン

- 新しいタブ: `Ctrl+T`、左のナビゲーションの「+」（New Tab）、Window メニューの「New Tab」で、空のタブが 1 つ出る。中は 2 段: 上に、いま動くビュー（Notes、Storyboard、Browser、SNS Columns、Asset Library、Clips）のタイル（名前、1 行の説明、開くキー）。下に「Coming later」として、まだ下絵のビュー（Content Calendar、Post Draft、Analytics、Convert / Compress）の小さいチップ。どちらも押すとそのタブがそのビューになる。下絵のビューは、開くとタイトルの横に「Sketch」の印が出る。どれが動くかは `panes.rs` の `PaneKind::is_built` の 1 か所で決まる。空のタブがすでにあれば、新しく作らずそこへ移る。ペインが 8 枚あるとき、またはどのペインも左右にも上下にも半分にできないとき（半分が 320×220 を下回る）は、作らずに右上に知らせが出る（開いているビューは潰さない）。
- 空のタブがあるセクションでビューを開くと（ナビゲーション、メニュー、`Ctrl+数字`、ツリーからファイルを開く、ほかのセクションからタブを移す）、そのビューは空のタブに入る。空のセクションは、空のタブ 1 つだけを持つ。
- 左のナビゲーション、またはメニューからもビューを開ける。空のタブが無ければ、開くたびにペインが 1 枚半分に割れる。**横並びが先**（`panes.rs` の `PaneTree::plan`）: (1) フォーカス中のペインを左右に、割った両側がそれぞれのビューの「快適な幅」を保てるなら。(2) だめなら、そう割れるいちばん広いペイン。(3) どのペインにも列の余地が無いときだけ上下に（フォーカス中、だめならいちばん高いペイン。半分が 220 の高さを保てること）。(4) それもだめなら、幅 320 まで細くして左右に（前の版でも割れた所は、今も割れる。置き換えも断りも増やさない）。快適な幅は、上から下へ読むビュー（Browser、SNS Columns、Notes、Clips、Post Draft、Preview、Guide、空のタブ）が 320、横の広さが要るビュー（Storyboard、Content Calendar、Asset Library、Convert / Compress、Analytics）が 520（`ui::WIDE_VIEW_MIN_WIDTH`）。最大化した窓（ツリーなし、約 1700×950）で読むビューを 4 つ開くと幅 425 の 4 列、1050×900 なら 2 枚横のあと 2 枚を縦に積んで 2×2。フォーカス中のペインのビューはオレンジになる（空のタブにいる間は New Tab がオレンジ）。ナビゲーションのビューのボタンは、設定の「View buttons in the navigation rail」で消せる（消すと Files と New Tab だけになる）。
- ナビゲーションのいちばん上のボタンで、列を広げる／たたむ。たたむとアイコンだけで、名前はポインタを載せると出る。広げると、各項目がアイコンと名前の行になる（アイコンの位置は変わらない）。View メニューの「Expand Navigation」（広げた後は「Collapse Navigation」）でも切り替えられる。
- ナビゲーションの先頭の「Files」で、ワークスペースのツリーを出し入れする。`Ctrl+B` と View メニューの「Toggle File Tree」も同じ。ツリーが出ている間、Files は灰色で塗られる。
- `Ctrl+1`〜`Ctrl+9` でビューを開く。`Ctrl+W` でペインを閉じる。閉じ始めた瞬間にフォーカスが隣のペインへ移るので、続けて押すと次のペインが閉じる。閉じかけのペイン（約 0.18 秒）は、タブを落とす先にも、ドラッグの元にもならない。
- 3 つ目を閉じて、横長の場所に上下 2 つが残ったときは、左右に並び直す（両方が快適な幅を保てるときだけ。Calendar が 520 を割るなら上下のまま）。並び直すのは閉じた直後だけで、自分で選んだ形（Rows、Turn Split）と、保存から読んだ並びはそのまま。
- 並べ方を選ぶ（Arrange）: ステータスバーの左の「Story · 4 panes」がボタンで、押すと上にメニューが開く（見出し Arrange、Columns / Rows / Grid、区切り、Turn Split、Even Out）。同じ 5 つが Window → Arrange ▸ とコマンドパレット（「Arrange: Columns」など）にもある。Columns は全部のペインを読む順に横一列・等幅、Rows は縦一列・等高、Grid は列が先で行と列がなるべくそろう（4 枚は 2×2、3 枚は上 2・下 1、5 枚は 3/2、7 枚は 3/2/2）。ステータスバーのメニューは、いまの並びが 3 つのどれかなら印を付ける（2 枚の横並びは Columns）。Turn Split（`Ctrl+Alt+R`）はフォーカス中のペインを含む分割を回す（比率はそのまま）。Even Out はセクションの分割を全部等分に（`A | (B | C)` なら 1/3 と 1/2 で、3 枚が同じ幅）。動くのは木の形と比率だけで、ペインの id、ビュー、タブ、ページ、フォーカスは変わらない（ページは読み込み直さない）。手で選んだ並びは自動の幅より細くてよいが、1 枚 240×160 まで（`ui::ARRANGE_MIN_WIDTH` / `ARRANGE_MIN_HEIGHT`）。それを割るときは何も変えず、ステータスバーとログに 1 文（例「Four columns need a wider window. Widen it or close a pane.」）。ペインが 1 枚なら「This section has one pane. Open another view first.」。保存の形式は変わっていない。
- 並べ方でまだ無いもの: 並べ替えの動き（すぐ変わる）、ペインを別のペインの端へドラッグしてそこに付ける操作、Window メニューの今の並びの印。スクロールを要素の状態で持つビュー（メモのプレビュー、Calendar、空のタブの選ぶ画面）は、Columns・Rows・Grid のあと先頭に戻る（割る・閉じるときと同じ。前から）。
- 狭い窓で自動にできた 2 列 × 2 段も Grid と呼ぶ（メニューに印）。Grid を押しても、どのペインも場所を変えない（列に積んだペインを行ごとに読む）。
- v0.3.54 からの変化: 保存された上下 2 枚は、広い窓で起動しても左右に回さない（前は最初のフレームで回していた）。回すなら Turn Split。
- 並べ方で人の手でまだ確かめていないこと: SNS Columns のペインを並べ替えたときのページ（コードの上では Browser と同じくペインの id で持つので作り直されない）、`Ctrl+Alt+R` のキーそのもの（同じコマンドを `--run pane.turn-split` で見た）、持ち主の保存したレイアウトでの見え方。
- ペインを開くと、隣のペインが場所を空けながら新しいペインがフェードインする。閉じると、フェードアウトしながら隣が場所を詰める（開くのに 0.2 秒、閉じるのに 0.15 秒）。
- ツリーの右、ペインの上にあるセクションのタブ（`1 Social` / `2 Story` / `3 Contents` / `4 Research`）で作業場所を切り替える。セクションのタブは塗りつぶした丸いチップで、いまのセクションはオレンジ、ほかは灰色（ポインタで明るくなる）。カードにつながったペインのタブとは形も色も違うので、2 つの段を取り違えない。セクションごとにペインの並びと大きさを持つ。`+` でセクションを足す（9 個まで）。収まらないときはチップが縮んで名前が省略され、最後は番号だけになる。
- セクションは作業場所で、並びに決まった流れは無い。既定では Social が先頭で、起動するとまず SNS の列が出る。チップをドラッグして別のチップに落とすと、その位置へ並べ替わる。番号、`Alt+数字`、次／前、`--section N` は位置に従う。並びは保存される（前から使っている人の保存済みの並びは、既定を変えても変わらない）。
- `Alt+1`〜`Alt+9` でセクションを切り替える。`Ctrl+Tab` / `Ctrl+Shift+Tab` で次／前のセクション。Window メニューにも次／前、新規、閉じるがある。
- セクションを閉じる（Close Section）とき、ビューが入っていれば先に確認が出る。確認には、一緒に閉じるビューの名前と、Browser のペインなら開いているページの数（`Browser (pages: 3)`）が出る。フォルダの中のファイルは消えない。空のタブ 1 つだけのセクションは、聞かずに閉じる。最後の 1 つのセクションは閉じない。
- View メニューの「Stretch or Compact Sections」か、設定の「Stretch section tabs」で、セクションのチップを帯いっぱいに伸ばすか詰めるかを切り替える。保存される。
- ペインのタブをドラッグして別のセクションのタブに落とすと、そのセクションへ移る。ドラッグ中は、落とせるセクションのチップの外側にオレンジの輪が出る。移った先のビューは消えない（ペインが 8 枚あるセクションには移せない）。同じセクションの別のペインに落とすと、2 つが入れ替わる。入れ替えても、ページ、メモのタブ、Preview の再生、Clips の検索語、Asset Library の検索・絞り込み・選択はそのままついていき、タブの帯に相手のタブの残像は出ない。
- フォーカス中のペインは、オレンジの枠と、上がオレンジに光るタブで分かる。ほかのタブは沈んでいて、ポインタを載せると文字が明るくなる。閉じるボタン（×）は、フォーカス中のタブと、ポインタを載せたタブにだけ出る。
- ペインのタブを中クリック（ホイールを押す）すると、そのペインを閉じる。× と同じで、フォーカス中かどうかに関係なく押したタブのペインが閉じる。セクションに 1 つだけ残った空のタブは閉じない（× も出ない）。ほかのペインと並んだ空のタブは、ふつうのタブと同じに閉じる。空のタブはドラッグできない。セクションのタブは中クリックでは閉じない。
- 設定: タイトルバーの右、製品名の隣の歯車ボタン、`Ctrl+,`、File メニューの「Settings...」で開く。テーマ（Dark / Light）、セクションのチップを伸ばすか、ナビゲーションに名前を出すか、ナビゲーションにビューのボタンを出すか、Developer mode（ON にするときは確認が出る）を切り替える。どれも保存される。`Esc` か外側のクリックで閉じる。

![ナビゲーションを広げた画面（アイコンと名前の行、塗りつぶしたセクションのタブ）](docs/screenshots/2026-11-28_nav-expanded.png)

### ペインの中のタブ

Browser と Notes のペインは、タブの帯に複数のタブ（ページ、メモ）を持つ。SNS Columns のペインはタブの帯を持たず、列の上の 1 行のセルが列のタブになる（下の「SNS の列」）。

- `Ctrl+PageDown` / `Ctrl+PageUp` で、フォーカスのあるペインのタブ（ページ、メモ）を順に切り替える。SNS Columns のペインでは、次 / 前の列を選ぶ。
- タブの帯の中のタブ（Browser のページ、メモ）は、ドラッグして同じ帯の別のタブに落とすと、その位置へ並べ替わる。
- タブの帯の中のタブ（Browser のページ、メモ）も、足すと幅が開きながらフェードインし、閉じると縮みながら消えて、隣のタブが詰める。
- 開いていたメモのタブと Browser のタブは、次の起動で元に戻る（同じフォルダを開いたとき。Browser のタブは、初めて表示したときに読み込む）。一度も表示しなかった Browser のタブも、保存し直しで消えず、タブの名前にはサイトの名前（`example.org` など）が出る。

### ファイルツリー

![ファイルツリー（--fresh --folder target/tree-fixture --expand assets --expand projects/launch-video --select notes/hooks.md。無視・隠しのエントリは薄い）](docs/screenshots/2026-11-28_filetree.png)

- ファイルツリー: フォルダを開いていない間は、短い文と「Open Folder」ボタンだけを出す。File > Open Folder...（`Ctrl+O`）か、そのボタンで OS のフォルダ選択を開く。開いたフォルダは保存され、次の起動で開く。無くなっていたら何も言わずに空の状態に戻る（フォルダは覚えたまま）。自分で選んだフォルダが開けないときは、短い通知を出して前のフォルダのままにする。
- 見出しにはフォルダの名前（パス全体ではない）と、New File、New Folder、Refresh、Collapse All の小さなボタンがある。
- ファイルツリーは、見出しの右端のボタン、左のバーの Files、`Ctrl+B` のどれでも隠せる。出すときは Files か `Ctrl+B`。
- 読み込みは遅延: 開いた時はルートだけを読み、フォルダは初めて開いた時に読む。ディスクに触る処理（一覧、監視の開始、作成・名前の変更・複製・ごみ箱・場所の確認）はすべてバックグラウンドで行い、UI スレッドを止めない。古い結果（閉じたフォルダ、別のフォルダに替えた後の結果、追い越された一覧）は捨てる。
- 行は平坦なリストで、見えている行だけを描く（1 万行でも描くのは画面に入る数十行）。行はフォルダ（開閉でアイコンが変わる）、ファイル、リンクのアイコンと名前。`.gitignore` などで無視されたもの、隠しファイルは薄く出す。並び順は app-core（フォルダが先、自然順）。
- 監視: 開いたフォルダを監視し、変わったフォルダのうち読み込み済みのものだけを読み直す（取りこぼしの合図が来たら、読み込み済みを全部）。開いたフォルダ、選択、スクロールの位置は保つ。フォルダを替えるか、終了すると止める。
- 操作: クリックで選び、フォルダは開閉、ファイルは開く（Markdown とテキストは Notes のペイン、画像・動画・音声・PDF は Preview のペイン）。キーはツリーにフォーカスがある時: `↑`／`↓` で移動、`→` で開く／最初の子へ、`←` で閉じる／親へ、`Enter` で開閉（ファイルは開く）、`F2` で名前の変更、`Delete` でごみ箱へ。
- 右クリックのメニュー（パレットにも同じコマンドがある）: New File、New Folder（選んだフォルダの中か、選んだファイルの隣。何も選んでいなければルート。行の下の空白をクリックすると選択が外れる）、Rename、Duplicate、Move to Trash、Copy Relative Path（`/` 区切り）、Reveal in File Explorer。完全に消す操作は無い。
- New File で作ったファイルは、作るとすぐ開く（Markdown とテキストは Notes、ほかは Preview）。拡張子は付け足さないので、メモにするなら `plan.md` のように打つ。New Folder はツリーに出るだけ。
- 名前の入力は行の中に出る。`Enter` で確定、`Esc` で取り消し（ほかの行をクリックしても取り消し）。名前は打つたびに app-core の規則で確かめ、使えない理由を欄の下に出す。同じ名前がある時なども、欄を開いたまま理由を出す。ほかの操作のエラーは、自動で消える短い通知で出す。

### メモ（Notes）

- ファイルツリーで Markdown やテキストのファイルを開くと、Notes のペインにメモとして開く（ペインのタブの帯に、開いているメモがタブで並ぶ。`+` は空のタブ）。画像などは Preview のペインに出る。`--open-file <相対パス>` で起動時に開ける。
- メモは、整形した表示（プレビュー）と Markdown の編集を `Ctrl+E`（タブの帯の右のボタン）で切り替える。中身のあるメモはプレビューで、空のメモは編集で開く。プレビューのチェックボックスはクリックで切り替わり、ファイルに書き込まれる。`Ctrl+N` で新しいメモ（`Untitled.md`）を、開いているメモと同じフォルダに作る。新しいメモは、読み込みが済むと編集欄にカーソルが入り、クリックせずに打てる（リンクやクイックオープンから作ったメモも同じ）。
- メモは自動で保存する（打ち終えて 0.8 秒後。`Ctrl+S` ですぐ保存）。保存は一時ファイルに書いてから置き換えるので、途中で落ちても元のメモは壊れない。改行コード（LF / CRLF）と BOM は元のファイルのまま保つ。ほかのアプリがファイルを変えたとき、未保存の文字が無ければ読み直し、あれば上書きせずに「ファイルを読み込む」か「自分のを残す」かを選ぶ帯を出す。1MB を超えるファイルは開かない。
- メモどうしは `[[メモ名]]`（`[[メモ名|表示名]]`、`[[メモ名#見出し]]`）でつなぐ。Obsidian と同じ書き方で、同じフォルダをそのまま Obsidian でも開ける。プレビューでリンクをクリックするとそのメモが開き、まだ無いメモなら同じフォルダに作って開く。Web のリンクはアプリ内の Browser で開く。メモの下に、そのメモへリンクしているメモ（逆リンク）が、リンクのある行つきで出る。先頭の `---` で囲んだ frontmatter（title、tags、aliases）はプレビューに出さない。
- `Ctrl+P` でメモの名前から開く（クイックオープン。空なら最近変えたメモ。無い名前を打つと、その名前で作る行が出る）。`Ctrl+Shift+F` で全部のメモの本文を検索する（`tag:名前`、`path:文字`、`"語句"` が使える）。
- `Ctrl+G`（タブの帯の右のボタン）でグラフ表示。メモが点、リンクが線で、点をクリックするとそのメモが開く。リンク先がまだ無いものは薄く出る。メモが 60 個を超えると、リンクの多いメモだけ名前を出し、ほかはポインタを乗せると出る。
- ファイルツリーで名前を変えたり移動したりしたメモは、開いたまま追従して新しい場所に保存し続ける。ほかのアプリの変更との食い違いの帯が出ているメモは、名前を変えても帯が残り、相手の変更を上書きしない。ごみ箱へ送ったメモのタブは閉じる。別のフォルダを開くと、前のフォルダのメモは保存して閉じる。

### ブラウザ（Browser）

- Browser のペインは本物のブラウザ（WebView2、Windows のみ）。アドレス欄に URL か検索語を入れる。タブにはページのタイトルが出る。Clip は、選んだ文章とページへのリンクを、開いているフォルダの `clips/` に Markdown のメモとして保存する（`clips/2026-11-29 ページのタイトル.md`。先頭の frontmatter に `type: clip`、`url`、`title`、`clipped`（現地時間）、本文に引用とリンク）。同じ名前があれば上書きせず、`… copy.md` にする。同じ内容を Markdown でクリップボードにも入れる。保存したクリップはふつうのメモなので、検索、`[[リンク]]`、グラフに出る。フォルダを開いていないときは、クリップボードに入れるだけ。http / https 以外のページは保存しない。クリップの詳しいことは下の「クリップと Clips のビュー」。ログインや Cookie は `%LOCALAPPDATA%\marktr\browser\profiles\main` に残る（`--fresh` の起動は一時フォルダの別プロファイルを使う）。`--browse <url>` で、起動時にその URL の Browser ペインを開く。

![Browser のペイン（--fresh --browse https://example.com/ のあと、アドレス欄に wikipedia.org と入力）](docs/screenshots/2026-11-29_shell-browser.png)

- Browser のペインにはタブがある。タブの帯の `+`（Browser メニューとコマンドパレットの「New Browser Tab」も同じ。キーは無い: `Ctrl+T` は空のタブを出す）で新しいタブを開き、タブをクリックして切り替え、`×` か中クリックで閉じる。`Ctrl+W` は、タブが複数あれば表示中のタブを閉じ、最後の 1 枚ならペインを閉じる。ページが「新しいウィンドウで開く」リンクは、隣の新しいタブで開く。タブは 1 ペインに 20 枚まで。開いたことのないタブはページを読み込まない。
- 自分のブラウザ拡張機能（展開済みのフォルダ）を、Developer mode の中で足せる（下の「自分のブラウザ拡張機能」）。ストアからは入れられない。

### SNS の列（SNS Columns）

- SNS Columns のペインは、Instagram、X、TikTok などの本物のサイトを横に並べて同時に見る（それぞれが 1 つのブラウザ。ログインと操作は自分の手で行う）。1 列は最低 340px で、ペインの幅に入る数だけ出る。
- ペインの上は 1 行だけ（v0.3.52 から。前はタブの帯と列ごとの見出しの 2 段だった）。見えている列ごとに、その列のすぐ上に同じ幅のセルがあり、これが列のタブ。セルには、サイトのマークと名前、戻る、再読み込み（読み込み中は止める）、ホーム、`⋯`、`×`（列を閉じる）。列と列の間の細い線は、行の中まで通っている。
- 選んでいる列: フォーカスのあるペインでは、そのセルの上辺にオレンジの線と光が出る（ほかのペインでは、地がカードの色になるだけ）。`Ctrl+D`、再読み込み、列のコマンドはこの列に働く。セル（またはセルの中のボタン）か列のページを押すとその列が選ばれ、何も動かない。
- 入りきらない列は、サイトのマークだけの小さいチップで、その列がある側の端に並ぶ（左にある列は最初のセルの左端、右にある列は最後のセルの右端。セル自身の部分とは細い線で区切る）。チップはふだん灰色（控えめな文字の色）で、ポインタを乗せるとサイトの色になり、名前が伸びて出る。押すと、並びが最小限だけずれてその列が見え、選ばれる（左のチップなら最初の列に、右のチップなら最後の列になる）。
- `⋯` のメニュー（ページの上に開く。Extract と同じ道）: Clip Page（`Ctrl+D` を横に表示）、Move Left、Move Right、Reload、Close Column。セルが狭い（260px 未満、または入りきらない）ときは、戻る・再読み込み・ホームもこのメニューに入る。名前はボタンより先に消える。
- セルやチップを別のセルやチップへドラッグすると並べ替わり、動かした列が選ばれる。セルを中クリックすると、その列を閉じる。
- 最後のセルの右端に、`+`（列を足す: Instagram、X、TikTok、Threads、YouTube。6 列まで）と、ペインを閉じるボタン。列が 1 つも無いときは、ペインはふつうの「SNS Columns」の 1 枚のタブになり、中に用途の 1 文と Add Column のボタンが出る。
- コマンドパレットに Social: Next Column / Previous Column / Move Column Left / Move Column Right / Close Column（キーなし）。`Ctrl+PageDown` / `Ctrl+PageUp` は、フォーカスのある SNS のペインで次 / 前の列を選ぶ。
- 保存: 列の並びと、ペインごとの行の始まり（`state.json` の `social_runs`。どの列から見えているか）がレイアウトと一緒に保存され、次の起動で同じ列から始まる（選んでいる列そのものは保存しない。起動時は、いまのセクションのペインの行の最初の列を選ぶ）。`social_runs` が無い古いファイルは、今までどおり読める。古い版は `social_runs` を読み飛ばす。
- 列のページが「新しいウィンドウで開く」リンクは、列を置き換えず、同じセクションの Browser のペインの新しいタブで開く（Browser のペインが無ければ作る）。ログインは Browser のペインと共通。ほかのセクションを見ていて列が隠れると、30 秒で WebView2 が列を休ませてよいことにしている（Browser のタブは 300 秒のまま。3 列で約 419 MB が、1 分後に約 14 MB になった）。セルとチップには、そのサイトのマーク（Instagram、X、TikTok、Threads、YouTube）が出る。マークは Simple Icons（CC0）のもので、名前とロゴは各社の商標。配布の前に各社のブランドガイドラインを確認する。
- 行のボタンとチップにはツールチップが無い（ページの下に開いて見えないため）。何をするかは `⋯` のメニューとパレットの名前で読める。キーボードでセルやチップにフォーカスを移す手段もまだ無い。
- ペインが 2 つあるとき: 選んでいる列は全部のペインで共通で、どのペインもその列が見えるように並びをずらす。1 列しか入らないペインが 2 つあると、両方が同じ列を見せる（前からそう）。
- 画面で確かめたこと（v0.3.52 の取り込み、`--fresh`）: 4 列で 2 列が見え両側にチップ、左のチップを押す、チップのポインタ（色と名前）、`⋯` のメニューと Clip Page（ステータスバーに保存先）、セルをチップへドラッグ、セルの中クリックで閉じる、セルを押して選ぶ、パレットのコマンド（起動の `--run` で）、明るいテーマ、約 404px の小さいペイン、ペイン 2 つ、列 0。人の手でまだ確かめていないこと: `Ctrl+D` と `Ctrl+PageDown/Up`（修飾キーは送れない）、次の起動で行の始まりが戻ること（`--fresh` は保存しない。テストだけ）、ページを押すとその列が選ばれること（ページの中へは入力を送れない）、狭いセルで畳まれたメニュー（5 列以上で起きる）、ログインした状態。

![SNS Columns のペイン（列の上が 1 行。X と TikTok が見え、左に Instagram、右に Threads のチップ）](docs/screenshots/2026-12-04_sns-deck.png)

### クリップと Clips のビュー

- どこからでもクリップできる: Browser のツールバーの Clip、SNS の列の `⋯` のメニューの Clip Page、コマンド「Clip Page」（`Ctrl+D`。Browser メニューとパレットにもある）。`Ctrl+D` は、Browser のペインでは表示中のタブを、SNS Columns のペインでは選んでいる列（セルにオレンジの線がある列。ページを押すとその列が選ばれる）を、1 列だけクリップする。ほかのペインでは、ステータスバーに「クリップするページがない」と出る。ページにキーボードがあっても効く。
- 保存できたことは、ステータスバー（5 秒）と Log パネルで知らせる。通知を出さないので、ページが静止画に替わらない。失敗は今までどおり通知。
- 選んだ文章が 1 万字で切れたときは、知らせにそう出し、メモの引用の最後に `> [The selection was cut here.]` の行が入る。
- 保存する前に、URL から持っていてはいけない部分を消す: `user:pass@`、トークンなどのフラグメント（`#見出し` と `#t=1m30s` は残す）、名前で決めたクエリ（`token`、`access_token`、`code`、`key`、`sig`、`session`、`password` など、大文字小文字を問わない。`X-Amz-*`、`X-Goog-*` も）、追跡用のクエリ（`utm_*`、`fbclid`、`gclid`、`igshid`）。消したときは、知らせに「The link was cleaned …」と出る。クリップボードに入れる版も同じ URL。
- 引用の各行は、ページの文字をそのまま文字として書く: `\ [ ] < # |` の前にバックスラッシュを付けるので、ページの文章がメモに画像、リンク、HTML、`[[リンク]]`、タグ、表を足すことはない（Obsidian ではもとの文字どおりに見える）。
- Clips のビュー（新しいタブの選ぶ画面のタイル、左のナビゲーションのいちばん下、Browser メニューの「Open Clips」。キーは無い）: 開いたフォルダの `clips/` のクリップを新しい順に並べる。行は、題、サイト、日（Today、Yesterday、Nov 29 など）、引用の最初の 2 行。上の欄で、題・サイト・引用を絞り込む（語はすべて含むもの）。行をクリックするとメモが開く。行の右のボタンで、ページを Browser で開く、リンクを Markdown でコピー。保存・名前の変更・ごみ箱に、その場でついていく。見えている行だけ描く。`clips/` の直下の `.md` だけを読み、1MB を超えるものは読まない。Clips のペインが無い間は読まない。
- 空の画面: フォルダを開いていない（Open Folder のボタン）、クリップがまだ無い、検索に合うものが無い。
- 人の手でまだ確かめていないこと: `Ctrl+D`（修飾キーは自動で送れない）、文章を選んでからの Clip と、1 万字で切れたときの知らせと印、SNS の列の「新しいウィンドウ」のリンク、行の「リンクをコピー」（確かめる人のクリップボードを上書きするので押していない）、名前の変更・ごみ箱への追従（テストでは確かめた）。

**X の投稿ごとの Clip ボタン（v0.3.60）**:

- x.com（twitter.com も）のページでは、Browser でも SNS の列でも、投稿ごとの操作の列（返信、リポスト、いいね、表示、ブックマーク、共有）の最後に Clip ボタンが出る。色は列のアイコンと同じ灰色、ポインタを乗せるとオレンジ。押すと `clips/2026-12-04 名前 (@handle) 本文の書き出し.md` ができ、ボタンはオレンジのチェックになる（大きさは変わらない）。ステータスバーに `Clipped @handle's post to clips/….md.`、Clips にすぐ並ぶ。
- メモの形: いつものクリップに `author`（名前とハンドル）と `posted`（投稿された時刻）が増える。本文（改行も、`t.co` は本当のアドレスで）、画像のアドレス、動画があるか、引用している投稿、リポストした人、押したときの数（`Counts when clipped: …`）。「さらに表示」で切れていれば、そう書く。詳しくは `docs/guide/files.ja.md`。`posted` は、X の新しいクライアントのページに時刻の印が無いので、投稿の番号から出す（2010 年 11 月より前の投稿には無い）。
- 同じ投稿は 1 度だけ。もう一度押すと `@handle's post is already in the clips: …` と出て、ファイルは増えない。投稿のクリップはクリップボードに入れない。
- 切るには Settings → Browser → **Clip button on posts**（既定 ON、保存される）。切ったあとに開いた・読み込み直したページには出ない。
- 仕組みと安全: ページのスクリプトはボタンを呼べず、押下を偽造できず、アプリから何も読めない（専用の隔離ワールドと、そのワールドにだけ出すバインディング。`docs/architecture.ja.md`）。ボタンは自分の投稿を読み、ボタンを 1 つ足すだけで、押す・打つ・スクロール・通信・Cookie はしない。分かっていて受け入れた限界: ページがボタンの上にクリックを素通しする何かを重ねれば、それを押したつもりの押下がボタンに届く。起きうるのは、そのページの投稿のクリップが 1 つできることだけ（`memory/decisions.md` の 2026-12-04）。
- 画面で確かめたこと（ログインなしの `https://x.com/jack/status/20`、持ち主の X Score と一緒に）: X Score のバッジの右に Clip が並び、重ならない。押す、2 回目、明るいテーマ、約 335px の狭いペイン、設定を切る・入れ直す（再読み込みで消える・戻る）。
- **まだ誰も見ていないもの**: ログインしたタイムライン、長いスクロール（投稿が足され、古いものが消えていく）、SNS の列の中での押下、Enter や Space での押下、X の古い方のクライアントの本物のページ。
- **持ち主にまず試してほしいこと**: ① SNS の X の列（ログインした状態）でホームを長めにスクロールし、いろいろな投稿で Clip を押す（リンク入り、引用、リポストされたもの、画像つき、「さらに表示」で切られた長い投稿、動画つき）。② できた `clips/` のメモで、本文・リンクの本当のアドレス・引用・画像・数・`posted` が合っているか見る。③ 同じ投稿でもう一度押す（ファイルが増えない）。④ Settings で切って列を再読み込み（ボタンが消える）、入れ直して再読み込み（戻る）。⑤ Clips からボードへドラッグ。

### ページからの抜き出し（Extract）

- Browser のツールバーの Clip の隣に `Extract`。メニューは Text（記事の本文を、見出し・段落・リスト・引用・コード・表の Markdown に。本文の中のリンクはアドレスつき）、Links（見えているリンクを、アドレスごとに 1 つ、ページの順に）、Table（ページの表を Markdown の表に。文字を選んでいれば、その表かいちばん近い表だけ）、Pick similar items（並びの 1 件を指すと、それが実線、同じ形の項目が点線で囲まれ、クリックでまとめて保存。`Esc` かツールバーの `Cancel pick` でやめる。選んでいる間、クリックはページに届かない）。同じ 4 つが Browser メニューとパレットにある（Extract Text、Extract Links、Extract Table、Pick Similar Items。キーは無い。フォーカスのある Browser のペインを読む）。
- 保存先は `clips/`。クリップと同じ名前・同じ形で、frontmatter に `extract: text | links | table | list` が 1 行増える。同じ名前があれば `… copy.md`（上書きしない）。保存したら、ステータスバーと Log に 1 行（通知は出さない）、ページの隣の Notes でメモが開く。Clips の一覧では、引用の代わりに「Extracted links」などと出る。
- 読むのは、いま見ているページだけ。ページの中で動くのは読むだけの決まったスクリプト（`crates/web-pane/src/extract/*.js`）で、ページを書き換えない・押さない・通信しない・Cookie や保存領域を読まない。似たものを選ぶ間だけ、ページの上に自前の囲みを 1 つ重ね、終われば消す。ページから来た文字はクリップと同じエスケープ、アドレスは同じ掃除。大きさの上限はページの中と Rust の側の 2 度、メモは 1MB までで、超えたら切って `[The extract was cut here.]`。
- 抜き出すものが無いとき（表が無いなど）と、読み込めなかったページでは、そう言って何も保存しない。フォルダを開いていなければ「Open a folder to save what you extract.」。
- 画面で確かめたこと（v0.3.46 の取り込みで、試験用のフォルダと Wikipedia の記事で）: メニュー、Text・Links・Table の保存と隣で開くメモ、Pick の開始（ページの上の案内と、ボタンが `Cancel pick` に替わる）と、`Esc` と `Cancel pick` のボタンでの取りやめ（案内が消え、何も作られない）、Hacker News での Pick（ポインタの下の 1 件が実線、残り 29 件が点線、題のリンクの上でクリックすると「Saved 30 items」、ページは移動せず、囲みは消える。ページにキーボードがあるときの `Esc` でもやめられる）、読み込めなかったページ（何も作られない）、明るいテーマ、約 320×220 のペイン（ツールバーが収まり、メニューは窓の端で上へ寄る）、Clips の一覧での見え方、隣の Clip がそのまま動くこと。
- 人の手でまだ確かめていないこと: ログインしたページでの抜き出し、とても大きいページで 1MB で切れるとき（テストでは確かめた）、本物のマウスとキーボードでの Pick（上の確かめは、アプリのコピーのページの窓に送ったメッセージ）。

### 画像、動画、音声、PDF（Preview）

- 動画（mp4、m4v、webm、mkv）、音声（mp3、wav、m4a、flac、ogg、opus）、PDF は、ファイルツリーでクリックすると Preview のペインの中で再生・表示する（Windows のみ）。開いた時点では止まっていて、音は出ない。再生ボタンで再生する。画像は前と同じくそのまま描く。mov と aac は、いまは「既定のアプリで開く」ボタンになる。種類の分からないファイルは「This kind of file is not shown here yet.」と、同じボタン。この表示用の画面は、開いているフォルダのファイルしか出せず、ネットワークにつながらず、ページのスクリプトも動かさない。

### Asset Library（フォルダの画像、動画、音声、PDF）

- Asset Library のビュー（新しいタブの選ぶ画面のタイル、左のナビゲーション、View メニュー、パレット）: 開いたフォルダの画像・動画・音声・PDF を、サムネイルの格子で並べる。格子はペインの幅いっぱいで、見えている行だけ描く。画像はそのものの縮小（中央の正方形）、動画・音声・PDF と読めない画像は、種類のアイコンと拡張子。タイルの下にファイルの名前（長ければ末尾を `…`）。
- 上の段: 名前とフォルダでの検索（打つたびに絞る。語はすべて含むもの。`\` は `/` と同じ）、並べ替え（Newest / Name）、サムネイルの大きさ（小・中・大）。その下に種類の絞り込み（All、Images、Video、Audio、PDF）と、検索に合う件数。検索・絞り込み・並び・大きさはペインごとで、保存しない。
- クリックで選ぶと、下の行にフォルダの中のパス、大きさ、更新日時。何も選んでいなければ件数（`12 files of 45`）。ダブルクリックか `Enter` で Preview のペインに開く。矢印キーで選択が格子の中を動く（ペインにフォーカスがある間）。検索欄で `Enter` を押すと、選んでいるファイルが見えていればそれを開き、無ければ最初のタイルを選んで格子に移る。
- 右クリックのメニュー: Open、Reveal in File Explorer、Copy Relative Path、Copy as Markdown（画像は `![](パス)`、ほかは `[名前](パス)`。パスの空白・括弧・`%#?|"<>` は `%20` などにする。日本語はそのまま）。
- 拾うもの: ファイルツリーと同じ判定の画像（png、jpg、gif、webp、bmp、svg、ico、avif）、動画、音声、PDF。入らないもの: 名前が `.` で始まるもの（`.git`、`.obsidian` など）、Windows の隠し属性、`node_modules`、`CACHEDIR.TAG` のある `target`（ふつうの `target` という名前のフォルダは拾う）、リンクとジャンクションの先。`.gitignore` は効かせない（ツリーと同じく、無視されたファイルも自分のファイル）。ファイルは読むだけで、書き込みも作成もしない。
- 大きいフォルダ: 2 万項目を見るか 5,000 ファイルを集めたところで止め、格子の上に「This folder is too large to list in full …」と出す。走査は別スレッドで、Asset Library のペインが出ている間だけ（起動時には走らない）。追加・改名・削除は、変化が 0.7 秒止んでから走査し直して反映する（ペインが隠れている間の変化は、次に出たとき）。
- サムネイル: 見えているタイルの画像だけを、別スレッドで 2 枚ずつ縮める。スクロールで通り過ぎたものは縮めない。持っておく縮小はメモリで 64MB まで（古く見たものから捨てる）。ディスクで 64MB を超える画像、展開すると 256MB を超える画像（約 8,500 万画素）、壊れた画像は、種類のアイコンになる。SVG はアプリのアイコンと同じ描き方で描く。
- 空の画面: フォルダを開いていない（Open Folder のボタン）、メディアが無い（「Put images or videos in this folder and they show here.」）、検索に合うものが無い。
- まだ無いもの: 動画のサムネイル、タグ、名前の中央の省略、ペインごとの設定の保存、Asset Library の操作のコマンド（パレットとキー）。
- 人の手でまだ確かめていないこと: Reveal in File Explorer、2 つの Copy（確かめる人のクリップボードを上書きするので押していない。文面はテストで確かめた）、ホイールでのスクロール（矢印キーで下りて確かめた）、検索欄での日本語入力。

### Convert / Compress（変換と圧縮）

- Convert / Compress のビュー（新しいタブのタイル、左のナビゲーション、`Ctrl+9`、パレット）: 開いたフォルダの動画・音声・画像を、行き先に収まる形にする。仕事をするのは**ユーザーが自分で入れた ffmpeg**（`PATH` の `ffmpeg.exe` と `ffprobe.exe`。`.bat` や `.cmd` は使わない）。アプリは同梱も取得もせず、通信もしない。無ければ「ffmpeg is not installed」と入れ方（`winget install Gyan.FFmpeg` か ffmpeg.org）、`Check Again`、`Get ffmpeg`（ffmpeg.org を自分のブラウザで開くだけ）。
- ファイルを選ぶ: `Choose Files...`（システムの選び画面。いくつでも）、エクスプローラーからのドロップ、Preview で開いているファイルの `Add <名前>`。ファイルごとに、ffprobe が読んだこと（長さ、縦横、大きさ）と計画（例「1080p, about 8.7 MB, MP4」。about は見積もり）。収まらないものは理由を言う（長すぎる、静止画、音が無い、もう小さい）。
- 行き先: Discord（10 MB 未満）、X、Instagram Reel、TikTok、GIF、MP3、WebP、JPEG、Custom（MB、長い辺、形式）。MP4 には「Encode on」で CPU（入っている ffmpeg の H.264。libx264 → OpenH264 → Media Foundation → MPEG-4 の順）か、この PC で試しのエンコードが通った GPU（NVENC、Quick Sync、AMF）。GPU で失敗したら同じ段を CPU でやり直す。大きさの決まりとエンコーダーの選び方は Flect（Apache-2.0）から写した（`THIRD_PARTY_NOTICES.md`）。
- `Add to Queue`: 1 本ずつ、進み具合のバーつき。`Cancel` で ffmpeg を止め、書きかけを消す。終わったら本当の大きさと減った割合、`Show in Folder`、`Open`。目標を超えたら警告の色。どうなったかはステータスバーと Log にも出る。下のドックの Convert Queue にも同じ一覧。
- 結果: 開いたフォルダの `exports/<元の名前> <行き先>.<拡張子>`（`clip discord.mp4`。GIF・MP3・WebP・JPEG は行き先を付けない）。名前が使われていれば番号（`photo exif 2.webp`）。上書きしない。元のファイルは読むだけ。作っている間は `exports/.convert-…/` の中で作り、できたものだけを名前を付けて移す。
- **結果に元のメタデータを残さない**（場所、機種、日時、題、コメント、チャプター、写真の EXIF。写すのは絵と最初の音声だけ）。画面の行き先の下にもそう書いてある。回転と色の情報は絵の一部なので残る。
- アプリを閉じると、走っているジョブは止まり、書いた物は消える。アプリが強制終了しても、Windows が ffmpeg も止める（Job Object）。そのとき `exports/.convert-…/` が残り、そのフォルダで次に走るジョブが 1 時間後に消す。
- 画面で確かめたこと（v0.3.50 の取り込み。`--fresh`、試験用のフォルダ、自分で作った素材。ffmpeg 8.1、この PC は RTX 3050）: ファイルの事実と計画、8 秒・1080p・105.7 MB のノイズ入りの動画 → Discord で `noise clip discord.mp4` 9,240,810 バイト（目標 10,000,000、最後までデコードできる、元の題・場所・機種・日時・チャプターの文字列は 0 件）、EXIF（機種、GPS、日時、向き 6）つきの JPEG → WebP（正立の 1200x1600、EXIF も XMP の塊も無い）、名前が `-` で始まり空白・引用符・`%`・日本語を含む動画 → GIF（640x360、15 fps）、もう一度 WebP で `photo exif 2.webp`（元の結果はハッシュが同じ）、`50%d.jpg` という名前の画像が隣の `500.jpg` でなく自分として読まれること、20 秒の動画を 62% で Cancel（ffmpeg は次の見回りで消え、結果も作業フォルダも残らない）、変換中にアプリを強制終了（ffmpeg は 0.4 秒以内に消えた）と、窓を閉じる（ffmpeg が止まり、作業フォルダも消えた）、ffmpeg の無い `PATH` で起動（ペインとパネルの両方に入れ方）、明るいテーマ、約 335×220 のペイン（折り返し、ホイールで最後まで届く）、Storyboard と Notes と Preview の横、Convert Queue のパネル、ステータスバーと Log の行。撮った画像は全部読んだ。
- 人の手でまだ確かめていないこと: `Choose Files...`（システムの選び画面）、エクスプローラーからのドロップ、`Show in Folder`、`Open`、`Get ffmpeg`、ffmpeg を入れたあとの `Check Again`、MP3・X・Instagram Reel・TikTok・JPEG・Custom の実行（取り込みでは走らせていない。作業役は Flect に合わせる前の版で全部を走らせた。いまの引数はテストだけ）、GPU（NVENC）での実行、Quick Sync と AMF（この PC に無い。テストだけ）、OpenH264 と Media Foundation だけの LGPL 版の ffmpeg、回転のメタデータを持つスマートフォンの動画。
- まだ無いもの: 操作のコマンド（`Choose Files...`、`Add to Queue` はボタンだけ）、GIF・WebP・JPEG の大きさの見積もり、選んだファイルとキューの保存。表示の「MB」（1,048,576 バイト）と目標の「10 MB」（1,000,000 バイト）の単位がそろっていない。コピーの段は、元が目標よりはるかに大きくても試す（Flect と同じ）。

### Post Draft と Content Calendar（投稿の下書きと計画）

- 投稿は、開いたフォルダの `posts/` にある Markdown のファイル。frontmatter に `type: post`、`title`、`status`（`idea` / `draft` / `review` / `ready` / `scheduled` / `posted`）、`date`（`YYYY-MM-DD`）、`platforms`（`[x, instagram]`）、任意で `campaign`、`assets`（フォルダの中のパスの一覧）、`from`（元にしたメモやクリップ）。本文の最初の媒体の見出し（か `## Review`）までが元の文で、`## X`、`## Instagram` などの見出しの下が、その媒体の版。媒体の見出しの下の `### Reply` からが、その媒体の最初のリプライ。`## Review` は見た人のメモで、アプリは読むだけ。版の無い媒体は元の文を使う。Obsidian でもそのまま読み書きできる。形の詳細は `docs/guide/files.md`。
- **アプリは自分から投稿しない。** Copy で文をクリップボードに入れるか、Open で各媒体の公式の投稿画面を開き（X・Threads・Bluesky は文面入り）、Post はユーザーが押す。アプリはページに文字を打たず、ボタンを押さず、媒体の API を呼ばない。開くのはユーザーが Open を押したときだけ。もう 1 つの道は、ユーザーが自分でつないだ Postiz に渡すこと（下の「自分の Postiz から出す」）。これも、ユーザーが押して、何がどこへいつ出るかの確認を進めたときだけ。
- Post Draft のビュー（新しいタブの選ぶ画面、左のナビゲーション、Post メニュー、パレット。Content Calendar は Post メニューと View メニュー）: 左に投稿の一覧（変更の新しい順、状態の点、日付）、検索（題・本文・ファイル名）、New draft。右に選んだ投稿: 題、状態の 4 つのボタン、日付（日付ピッカー、月曜始まり。× で日付を外す）、媒体の切り替え（Instagram、X、TikTok、Threads、YouTube）、元の文と、オンにした媒体ごとのタブ。版の無い媒体のタブは元の文を灰色で見せ、「Write a version for X」で元の文から版を作る。版があれば「Use the base text」で版を消して元の文に戻す（消した版はその回の間だけ覚えていて、もう一度 Write を押すと戻る）。
- 文の下に、文字数と上限（`397 / 280`）とハッシュタグの数。超えると警告の色になり、タブに点が付く。切らず、止めない。数え方: X は重みつき（漢字・かな・全角は 2、URL は長さによらず 23、絵文字は 2）で 280、Instagram は 2,200 字とタグ 30、TikTok は 2,200、Threads は 500、YouTube は 1 行目を題（100）、残りを説明（5,000）。文字は人が見る 1 文字（書記素）で数える。上限は `crates/app-core/src/posts/count.rs` の表にあり、各サービスが変えたら手で直す。
- Copy: いま見ているタブの最終の文をクリップボードへ入れ、ステータスバー（5 秒）と Log パネルで知らせる。Mark as posted: 状態を posted にし、日付が無ければ今日にする。
- 投稿の流れ（v0.3.48、枝 `post-flow`）:
  - キャンペーン: 日付の横の欄。`⌄` でフォルダで使っている名前から選ぶ。投稿の一覧とカレンダーの上のタグのボタンで、1 つのキャンペーンに絞る（キャンペーンのある投稿ができると出る）。
  - Files: `Add...` でフォルダの画像・動画・音声・PDF を選んで添える（コピーしない。画像はサムネイル）。`×` で外す。フォルダに無いファイルは警告の色。
  - 媒体のタブの「Reply」: 最初のリプライ（文字数つき）。
  - リンク: 共有ボタンが付ける印（`igshid`、`si`、`fbclid`、`gclid`、X の `s`・`t` など 17 種）があると、文の下に「This link carries a mark that tells Instagram who shared it.」と出て、`Clean` で印だけを外す（Ctrl+Z で戻る）。キャンペーンのある投稿では、媒体のタブに `Add UTM`: リンクごとに前と後を見せ、「Add the tags」でその媒体の文とリプライにだけ `utm_source=<媒体>&utm_medium=social&utm_campaign=<名前>` を付ける（`utm_` が既にあるリンクはそのまま）。
  - 「Before it goes out」: 上限超え、日付なし、フォルダに無いファイル、印のあるリンク、パスワード・キー・トークンを持つリンク、30 日以内に同じ媒体へ出した同じ文。止めない。Ready にすると件数をステータスバーで知らせる。
  - 媒体のタブの行: `Copy text` → `Open X`（セクションに SNS の列があれば、その媒体の列を前に出して投稿画面へ。無ければ Browser のタブ）→ `Copy reply` → `Show files`（最初のファイルを選んでエクスプローラー）→ `Mark as posted`。`Open all`: 選んだ媒体ぜんぶの投稿画面を Browser のタブで開き、最初の媒体の文をクリップボードへ。X・Threads・Bluesky は文面をアドレスに入れて開く。Instagram はトップ、TikTok と YouTube はアップロードの画面。長すぎる文と、秘密を持つリンクのある文はアドレスに入れず、クリップボードへ（`--fresh` ではクリップボードに書かない）。
  - `Ask for review`: 状態を review にし、`exports/review/<投稿の名前>.md` を書く（上書きしない。番号を足す）。`Approve` で ready。投稿の `## Review` は読み取り専用で出る。設定「Posts need approval before they go out」（既定オフ、保存される）をオンにすると、Ready でない投稿の `Open all`、`Mark as posted`、`Post now`、`Schedule...` の前に確認が出る（v0.3.49 から Postiz の 2 つも）。
  - posted の投稿の `Plan again...`: 日を選び（最初は 7 日後）、同じ文・リプライ・ファイル・キャンペーンで新しい下書き（`from:` が元を指す）を作って開く。
  - 状態の色: review は紫、scheduled は青（scheduled のボタンは、その状態の投稿でだけ出る。付けるのは Postiz から予約したとき）。
- 自分の Postiz から出す（v0.3.49、枝 `publish`）。**本物の Postiz では、まだ誰も確かめていない。** Postiz の公開 API の文書（2026-12-03 に作業役、2026-12-04 に取り込み役が読んだ）から作り、127.0.0.1 で待ち受ける代役とテストでだけ確かめた。持ち主が最初に試す順番:
  1. Settings → Posting にアドレス（クラウドは `https://api.postiz.com/public/v1`、自前は `https://<ドメイン>/api/public/v1`）とキー（Postiz の Settings → Developers の Your API key）を入れ、`Connect...` → 説明を読んで `Connect`。続けて `Test connection` で自分のチャンネルが並ぶかを見る。
  2. 媒体を 1 つだけ（X だけなど）にした投稿で `Schedule...` → 来月など遠い日時 → 確認の `Schedule for ...`。Postiz のカレンダーで、時刻・文・アカウントが正しいかを見る。
  3. アプリで `Refresh` →「waiting for its time」と出るか。
  4. `Unschedule` → Postiz から消えたかを Postiz で見る。
  5. ここまで通ってから `Post now`。
  - つなぐ: Settings → Posting（アドレス、キーはパスワードの欄。最初のキーの前に、何が起きるかの説明を確認する。保存後は「Set」と `Remove` だけ）。アドレスとキーは Windows の資格情報マネージャー（汎用の資格情報 `Marktr Postiz`）にだけ置き、ファイル・`state.json`・Log には書かない。`--fresh` と `--state-file` の起動では資格情報マネージャーに書かず、メモリにだけ持つ。
  - 投稿の Postiz の行（つないでいるときだけ。手で出す行の上）: 媒体ごとに使うチャンネル（同じ媒体に複数あればクリックで次へ）、アプリが知らない媒体のチャンネル（Bluesky など。クリックでその投稿に足す）、送らない媒体とその理由（チャンネルが無い、画像か動画が要る、「needs options set in Postiz」）。`Post now` と `Schedule...`（日と時刻。過去は不可）は、チャンネルごとの文字数、いつ、「Before it goes out」が見つけたこと（件数と文）、「Not included」（送らない媒体、添えるファイル、最初のリプライ）を並べた確認を通してから送る。ボタンは「Post to 3 channels now」「Schedule for Dec 15, 12:00」。
  - 受け付けられたものだけをファイルに書く: 状態（posted か scheduled）、`date`、`scheduled:`、`postiz: [...]`。拒否されたチャンネルは理由つきで行の下に出て、ほかは出る。前に出した投稿は送り直す前に聞く。予約済みの投稿は送り直さない（Unschedule か、カレンダーで動かす）。
  - `Refresh`: チャンネルごとに out / waiting for its time / 媒体が拒否（理由）/ Postiz に無い。全部出ていれば posted にする。`Unschedule`: 聞いてから Postiz で消し、記録を消して ready に戻す（Postiz に既に無いものは消えたとみなす）。カレンダー: 予約済みの投稿のチップに時計の印。別の日へドラッグすると「Move it in Postiz too?」と聞き、先に新しい時刻で作り、古いものを消す。どちらかが失敗したら作ったものを消して戻す。つないでいなければ動かさない。
  - 送らないもの: Instagram（投稿かストーリーか）、YouTube（公開範囲）、TikTok（見られる人など）、Reddit・Pinterest など、アプリが埋められない必須の設定を持つ媒体。公開範囲は推測しない。X には Postiz が必須にしている「Replies: everyone」を付ける（確認に出る）。**投稿に添えたファイルと最初のリプライは、まだ Postiz に渡らない**（確認の「Not included」に出る）。
  - 通信: Windows の WinHTTP。HTTPS だけ（HTTP は localhost と 127.0.0.1 だけ）、時間の上限（30 秒、アップロードは 300 秒）、答えは 4 MB まで、リダイレクトはたどらない（止められなければ送らない）、UI スレッドの外。起きるのは `Test connection`・`Load channels`・確認を進めた送信・`Unschedule`・`Refresh`・カレンダーで動かす確認のときだけ（起動時、時間ごと、投稿を開いたときには何もしない）。Postiz の上限（1 時間 30 回。文書の 2 つの数の少ないほう）をアプリで数え、足りなければ送らずに次の時刻を言う。Log にはキーも投稿の文も書かない。
  - 画面で確かめたこと（v0.3.49 の取り込み。`--fresh`、試験用のフォルダ、127.0.0.1 の代役）: 最初のキーの前の説明、`Test connection` の 7 チャンネル（無効なもの、投稿ごとに選ぶものの印）、投稿の行、Reddit を足すと「needs options set in Postiz」、3 チャンネルへの `Post now` の確認と、Threads だけ拒否された結果（ほかは出て、ファイルには受け付けた 2 つの id だけ）、送り直しの確認、`Refresh`（out / waiting for its time）、`Schedule...` の欄と確認、予約、`Unschedule`（Postiz に既に無いものも）、カレンダーの時計の印とドラッグで動かす（作る → 古いのを消す、ファイルは新しい日と id）、承認の設定で `Post now` と `Schedule...` の前に `Open all` と同じ確認、確認の中の「Before it goes out」（秘密のリンク、フォルダに無いファイル）と「Not included」（ファイル、X のリプライ）、明るいテーマ、約 315×245 のペイン（行が折り返し、ホイールで届く）、つないでいないとき（行が無い、手で出す行、カレンダーで普通の投稿は動き、予約済みは動かない）。代役が受け取ったもの: `Authorization` はキーそのもの（`Bearer` なし）で、キーはほかのどこにも無い。本文は確認に出た文と同じ。
  - 誰も確かめていないこと: 本物の Postiz（クラウドも自前も）、HTTPS の経路と証明書、本物の資格情報マネージャーへの保存（試験は `--fresh` なので書かない。保存・読み出し・削除の往復は `--ignored` のテストだけ）、プロキシ越しの通信、ファイルのアップロード（つないでいないので、まだ使われない）、回数の上限に当たったときの知らせ、`Remove`、夏時間のある時間帯での予約（テストだけ）。
- 保存: 変更の 0.5 秒後と、終了時に自動で保存する。変わった行だけを書き換え、知らないキー、ほかの見出し、ユーザーの文、改行の種類と BOM はそのまま残す。`type: post` でないファイルは一覧に出さず、書かない。未保存が無いときに外でファイルが変わると読み直す。未保存があるときは帯で「Load the file」と「Keep mine」を選ぶ（黙って上書きしない）。ツリーでの改名・移動・ごみ箱についていく。
- 新しい下書きは、題か本文を打つまでファイルを作らない（日付・状態・媒体の切り替えだけでは作らない）。ファイルを作るのは、題の欄を離れたとき・Enter のとき、または本文を打って 0.5 秒後。ファイル名は題から（`Launch teaser.md`、重なれば `Launch teaser 2.md`、題が無ければ `Untitled post.md`）。あとで題を変えても、ファイル名は変わらない（ツリーで改名できる）。
- 狭いペイン（幅 600 未満）では、一覧と編集のどちらかを出し、「Posts」のボタンで一覧に戻る。一覧は見えている行だけ描く。
- Content Calendar のビュー: 月の格子（月曜始まり、今日に印）と、Previous / Today / Next。日ごとの投稿をチップ（題、状態の色、媒体のマーク）で出す。チップのクリックで、そのセクションの Post Draft のペイン（フォーカス中のもの、無ければ最初のもの、それも無ければ新しく開く）に開く。日の空いた所のクリックで、その日付の新しい下書き。チップを別の日へドラッグすると、その投稿の `date` の行だけを書き換えて保存する（Post Draft で開いている投稿は、その編集欄を通して変える）。日付の無い投稿は格子の横（幅 620 未満では下）の「No date」に並ぶ。そこから日へドラッグでき、チップを「No date」に落とすと日付が外れる。日付は Post Draft の日付ピッカーでも変えられる（ドラッグだけの機能ではない）。Post Draft で打った変更は、すぐに格子にも出る。
- 小さいペインでは 7 列のまま、チップを点と数（`+2`）に縮める。入りきらない日は「+n more」と出る。
- 状態の色はテーマの色: idea は灰、draft は黄、review は紫、ready は水色、scheduled は青、posted は緑。
- 空の画面: フォルダを開いていない（Open Folder のボタン）、投稿がまだ無い、検索に合うものが無い。
- まだ無いもの: 「+n more」を押して残りを見ること、カレンダーの週の表示、題を変えたときのファイル名の追従、ペインの月と選んだ投稿の保存、投稿のコマンド（パレットとキー。Open all、Ask for review なども、いまはボタンだけ）。
- 画面で確かめたこと（v0.3.36、取り込みのとき）: 一覧と編集、X のタブの上限超え（`397 / 280`）、新しい下書きを打って出来たファイル、チップのドラッグ（ファイルは `date` の行だけ変わった）、Previous / Next / Today、検索と合うもの無し、明るいテーマ、小さいペイン（約 400×270）、空の画面 3 つ、ペインの入れ替え、終了の 0.4 秒前に打った文が終了時に保存されること。
- 画面で確かめたこと（v0.3.48、`post-flow` の取り込みのとき。`--fresh`、試験用のフォルダ）: キャンペーン・ファイルのサムネイル・フォルダに無いファイル、`igshid` の行と `Clean`（ファイルは印だけが消えた）、`Add UTM` の前と後と適用（X の文とリプライにだけ付いた）、「Before it goes out」、X のタブの手順の行、承認の設定をオンにして `Open all` → 確認が出る → Esc で何も開かない → 確認を進めると X と Threads が Browser の 2 つのタブで開く（ログイン画面。ログインはしていない）、SNS の列があるセクションで `Open X` → X の列が前に出て投稿画面へ、トークン入りのリンクのある投稿で `Open X` → 文面なしで開き、ステータスバーが理由を言う、`Ask for review` と書かれたファイル、`Approve` と件数の知らせ、`## Review` のメモ、`Plan again...` → 新しい下書き（`from:` 付き）と「同じ文を 11/25 に出した」の指摘、`Add...` の選び画面と追加、カレンダーのキャンペーンの絞り込みとチップのドラッグ（`date` の行だけ変わった）、明るいテーマ、約 325×220 のペイン（スクロールで全部届く）、v0.3.46 の形のファイルを開いても書き換わらない（ハッシュが同じ）。
- 人の手でまだ確かめていないこと: Copy、Copy text、Copy reply とステータスバーの知らせ（確かめる人のクリップボードを上書きするので押していない）、`Show files`（エクスプローラーが開く）、承認の設定での `Mark as posted` の確認（`Open all` と同じ関数）、ログインした状態での投稿画面（文面がアドレスから入るか）、Instagram・TikTok・YouTube の画面、Use the base text、Load the file と Keep mine の押下、「Missing」の帯、「No date」へのドラッグ、ホイールでのスクロール（小さいペインの編集欄とカレンダー。送れないので見ていない）、日付ピッカーでの日付の変更、検索欄と本文での日本語入力、ツリーでの改名・ごみ箱への追従（テストと読んだコードだけ）。

### ドックとログ

![下と右のドックを出した画面（右は AI／Collab、下は Terminal／Convert Queue／Log）](docs/screenshots/2026-11-28_docks.png)

- ドック（Zed と同じ考え方）: 右のドックに AI、Collab、Developer、下のドックに Terminal、Convert Queue、Log のパネルがある（中身があるのは Log、Developer、Convert Queue。ほかはプレースホルダー）。ドックの上の段にパネルのタブと、隠すボタン（×）がある。ドックの内側の端（隙間）をドラッグして大きさを変える。ドックはセクションを切り替えても変わらない。右のドックは上から下まで、下のドックはツリーと右のドックの間に入る。ペインの領域は残りの部分で、分割の判定はその実寸を使う。
- ドックの出し入れ: ステータスバーの右端のボタン（出ている間は灰色に塗られる）、View メニューの「Toggle Bottom Dock」「Toggle Right Dock」、`Ctrl+J`（下）、`Ctrl+Alt+B`（右）。View メニューの「Show AI」などで、そのパネルをドックごと出す。`Ctrl+B` はこれまでどおりツリー。
- 下のドックの Log パネルに、アプリがしたことと問題が新しい順に出る（開いたフォルダ、保存した並びの修復、保存できなかったメモ、ファイルと食い違ったメモ、ブラウザが拒否したもの）。
- パネルを足すときは、`crates/app/src/docks.rs` の `PANELS` に 1 行足す。コマンド（「Show …」）とメニュー項目は自動で増える。

### ガイド（Guide）

- 開き方: 左のナビゲーションのいちばん下の `?`（ビューのボタンを Settings で消しても残る。名前を出すと「Guide」）、`F1`、Help → Guide（Help の先頭）、パレットの「Help: Guide」。そのセクションに Guide があればそれにフォーカスを移し、無ければ新しいビューと同じ所に開く（空のタブ → 分割 → フォーカス中のペインと入れ替え）。
- 中身は `docs/guide/` の 5 ページ（はじめる、使い方、Postiz で投稿する、キーの一覧、フォルダとファイル）。アプリに組み込んであるので、版と食い違わず、フォルダを開いていなくても、通信が無くても読める。ユーザーのフォルダは読みも書きもしない。左に一覧、右にページ（メモのプレビューと同じ描き方）。幅 620 未満では、一覧がページの上の選ぶボタンになる。
- 言語: 上の `EN | 日本語`。最初はシステムの UI 言語（日本語なら日本語、ほかは英語）。押すと、その選択を保存する（`state.json` の `guide_language`。`"en"` / `"ja"` / `null`。古い版は読まずに無視し、知らない値はシステムの言語に戻る）。ページの先頭の「English | 日本語」のリンクも同じ。
- リンク: 別のページはこのビューで開き、`Back` で前のページの同じ位置へ戻る。見出しへのリンクはそこまでスクロールする。ウェブのアドレスは、押したときにだけ Browser のタブで開く（それまで何も読み込まない）。リポジトリのほかのファイルへのリンクは普通の文字。画像は代替テキストになる（HTML の画像と参照の形の画像は、ページに書けないようにテストで止めてある）。
- 疑問が出る所から: Settings → Posting の先頭の「How to connect Postiz」（設定が閉じて Postiz のページ）、Convert / Compress で ffmpeg が無いときの「Guide」（使い方の Convert / Compress の見出し）。
- ページを足す・消すときは、`crates/app/src/guide.rs` の表 `PAGES` も直す（表とフォルダが合わないとテストが落ちる。`docs/map/build.md` の 6 節）。
- 画面で確かめたこと（v0.3.54 の取り込み。`--fresh` か使い捨ての state file、フォルダ無しと試験用のフォルダ）: 空のタブで F1、全 5 ページ × 2 言語を開いて最後までスクロール（落ちない）、ページのリンクと `Back`、見出しへのリンク、言語のリンク、ウェブのリンクで Browser が横に開く、Help メニュー、狭いペイン（約 315×226）の選ぶボタンとそのメニュー、明るいテーマ、ナビゲーションに名前を出してビューのボタンを消した形、Settings → Posting からの Postiz のページ、ffmpeg の無い PATH での Convert / Compress の「Guide」、言語の保存、`guide_language` が無いレイアウト（v0.3.53 の形）を読んで書き直さないこと、`42` や `"fr"` を読んで英語に戻ること。
- 確かめていないこと: 日本語の Windows で最初から日本語で開くこと（判定の関数のテストだけ）、片方の言語しか無いページ（今は無い。テストだけ）、キーボードだけで一覧の行を選ぶこと（行はフォーカスを持たない）。

### コマンドパレットとコマンド

![コマンドパレット（各行の右にキー）](docs/screenshots/2026-11-28_palette.png)

- コマンドパレット: `Ctrl+Shift+P`（View メニューの「Command Palette」でも）で、画面の上寄り中央に開く。文字を打つと、あいまい一致（大文字小文字を区別しない、順番どおりに含む文字。単語の頭と連続した文字を優先）で絞り込む。`↑`／`↓` で選び、`Enter` で実行、`Esc` か外側のクリックで閉じる。各行の右にキーが出る。ビューを開く、ペインを閉じる、セクションの操作と「Switch to <セクション名>」、ツリー・ナビゲーション・ドックの切り替え、各パネルの表示、About、Quit がある。メモを作る・名前から開く・検索する、新しいタブ（空のタブ）、Browser の新しいタブ、タブの切り替え、設定、SNS の列を足す・次 / 前の列を選ぶ・左右へ動かす・閉じる、Developer mode の切り替えもここにある。コマンドの id（例 `dock.show.ai`）でも引ける。
- コマンドは `crates/app/src/commands.rs` の 1 か所に登録してある。メニュー、キー、パレットは、すべてここから作る。キーの一覧もここにある。
- Help > About で、アプリ名とバージョン（ステータスバーと同じ）を出す。

### Developer mode

- Help メニューの「Toggle Developer Mode」で Developer mode を切り替える（既定は OFF。ON にする前に、起きうることの説明が出る）。ON の間は、右のドックの Developer パネルに外部ツール（いまは `xsh`）と、入っているかどうかが出る。ツールは同梱せず、アプリが入れることも起動することもまだ無い。`--developer` で、説明なしに ON で起動できる（撮影用）。

### 自分のブラウザ拡張機能（Developer mode の中）

- Developer mode が ON のとき、Settings のいちばん下に Extensions が出る。`Add Folder...` で、展開済みの拡張機能のフォルダ（`manifest.json` があるフォルダ）を足す。最初の 1 つの前に説明が出る: 拡張機能は、このアプリのブラウザのすべてのページ（ログインしているページも）を読み、書き換えられる。アプリは拡張機能が何をするかを確かめない。自分で作ったものか信頼できるものだけを足す。ページを書き換える道具を規約で制限しているサイトもある。
- 拡張機能は閲覧用のプロファイル（Browser のタブと SNS の列）でだけ動く。ファイルのプレビューでは動かない。保存するのはフォルダのパスとスイッチだけ（`state.json` の `extensions`。一覧が空なら書かない）。アプリは拡張機能を取りに行かず、入れず、更新せず、同梱せず、フォルダを消さない。
- 行には、名前、版、フォルダ、スイッチ、状態（Running、Off、Loads with the first page、Takes effect after restart、Applying...、Not loaded と理由、The folder is missing）。状態は、ブラウザから読み直したものだけを出す。`Open` で拡張機能のポップアップが小さな窓で開く。スイッチと `Reload Pages` で、動いたまま止める・動かす。`Remove` は確認してから一覧から外す（ブラウザが動かしていた拡張機能なら、その保存した設定も消える。確認にそう出る）。
- ブラウザが拡張機能を動かすかは起動時に決まる。Developer mode が OFF のとき、または ON のフォルダが無いときは、拡張機能なしで（v0.3.57 とまったく同じに）始まる。そのあと足したり ON にしたりした分は `Takes effect after restart` と出る: アプリを閉じて開き直す。Developer mode を OFF にすると、動いている拡張機能はその場で止まり、一覧は残る。
- 試験用: `--extension <フォルダ>`（何度でも）で、その起動だけ読み込む。Developer mode もその起動だけ ON になり、どちらも保存しない。`--fresh` は、これが無ければ拡張機能を読み込まない。

**X Score（持ち主の拡張機能）を使う手順**:

1. 設定（歯車、`Ctrl+,`）で Developer mode を ON にする（説明を読んで Turn On）。
2. 設定のいちばん下の Extensions で `Add Folder...` を押す。説明が出るので `Choose a Folder...`。
3. `C:\Users\Spla2\OneDrive\BACKUP\Downloads\x-score-extension-master` を選ぶ（外側でも内側でもよい。外側を選ぶと、`manifest.json` がある内側が登録される）。フォルダはその場所のまま使われ、アプリは中を変えない。
4. 行に `Takes effect after restart` と出たら、アプリを閉じて開き直す（起動時に SNS の列がもう拡張機能なしで始まっているため）。
5. 次の起動から、X の列と Browser のタブで X Score が動く。フィルターの設定は、行の `Open` で開く X Score のポップアップで変える。

**誰もまだ見ていないもの**: ログインした X のタイムラインに付くバッジ、フィルターで投稿が隠れること（「読み込まない」と「折りたたむ」の両方）、X の SNS の列の中での X Score（ログインなしの X の列で、試験用の拡張機能が列の中で動くところまでは見た。ログインの画面には投稿が無いので、X Score のバッジは見ていない）、WebView2 が古い機械での表示、拡張機能が自分で開く窓。確かめたのは、ログインなしの `https://x.com/jack/status/20` で X Score のバッジが 4 つ付くこと、ポップアップで「非表示の方法」を変えて開き直すと残っていること。

### レイアウトの保存

- レイアウトの保存: セクション（名前、ペインの並び、分割の比率、フォーカス中のペイン）、いまのセクション、ナビゲーションの広さ、ナビゲーションにビューのボタンを出すか、セクションのチップを伸ばすか、ツリーの表示と幅、両ドック（表示、大きさ、出ているパネル）、ウィンドウの位置と大きさ（最大化を含む）、最後に開いたワークスペースのフォルダ、SNS の列の並びとペインごとの行の始まり、開いていたメモと Browser のタブ、Developer mode の ON / OFF、投稿ごとの Clip ボタンの ON / OFF、自分の拡張機能のフォルダとスイッチを、1 つの JSON に保存する。場所は `%APPDATA%\marktr\state.json`（フォルダ名は `branding.rs` の `APP_ID`）。変更から約 200 ms 後に、別スレッドで、一時ファイルに書いてから置き換える形で書く。終了時（メニューの Quit、ウィンドウを閉じる）にも書き出す。書けなかったときは、その状態を捨てずに持ち、2 秒、10 秒、60 秒後に書き直す（それでも駄目なら、次の変更か終了のときに）。終了時は 0.15 秒おきに 3 回試す。失敗と回復は Log パネルに出る（終了時の失敗だけは、出す場所が無い）。
- 読み込みは失敗しない。ファイルが無い、JSON でない、知らないビュー、範囲外の番号、新しい版のファイル、のどれでも起動できる。壊れた部分だけ既定に戻す。使えないファイル（読めない、JSON でない、新しい版）は、最初の 1 回だけ `state.json.bak` に写してから読む。

![保存ファイルから読み込んだ画面（--state-file。名前を変えたセクション、分割の比率、広げたナビゲーション、両ドック）](docs/screenshots/2026-11-28_state-restore.png)

### 起動引数

どれも画面を入力なしで撮るためのもの。知らない引数は無視する。

- `--fresh`: 保存した並びを読まず、保存もしない。既定の並びで起動する。自動で起動するとき（撮影、試験）は必ず付ける。ユーザーの保存を上書きしないため。
- `--state-file <path>`: 既定の保存ファイルの代わりに、このファイルを読み書きする。`--fresh` があればそちらが勝つ。
- `--section <N>`（1 から数える）: 最初に開くセクション。範囲外や数字でない値は無視する。
- `--nav-expanded`: ナビゲーションを広げて起動する。
- `--dock-bottom` / `--dock-right`: 下／右のドックを出して起動する。
- `--palette`: コマンドパレットを開いて起動する。
- `--run <command id>`（何度でも）: 登録したコマンドを起動時に順に実行する。例 `--run app.about`（About を開く）、`--run dock.show.log`、`--run file.rename`。id は `crates/app/src/commands.rs` にある。ファイルのコマンド（`file.*`）は、フォルダが開いて一覧がそろってから実行する。
- `--folder <path>`: ファイルツリーでこのフォルダを開く（その回だけ。絶対パスにして持つ）。
- `--expand <相対パス>`（何度でも）: `--folder` で開いたあと、このフォルダ（と上のフォルダ）を開く。
- `--select <相対パス>`: `--folder` で開いたあと、このエントリを選ぶ（上のフォルダは開く）。
- `--open-file <相対パス>`: 開いたフォルダの中のファイルを、起動時に開く。
- `--browse <url>`: その URL の Browser ペインを開いて起動する。
- `--developer`: Developer mode を、説明なしに ON にして起動する。
- `--extension <folder>`（何度でも）: その展開済みの拡張機能のフォルダを、その起動だけ読み込む（Developer mode もその起動だけ ON）。フォルダも Developer mode も保存しない。
- `--theme <light|dark>`: その回だけ、そのテーマで起動する。
- `--section`、`--nav-expanded`、`--dock-*`、`--palette`、`--run`、`--folder`、`--expand`、`--select`、`--open-file`、`--browse`、`--developer`、`--theme` は読み込んだ並びをその回だけ上書きする。それだけでは保存しない（ほかの変更があれば、その時の画面どおりに保存する）。

### 見た目とコードの場所

- アプリ名は `crates/app/src/branding.rs` の 1 か所にある。
- 画面を実際にクリックして確かめるスクリプトは `tools/ui-check/` にある（アプリの窓にだけ入力を送るので、使っている人のマウスとキーボードは動かない。使い方は `memory/next_session.md`）。
- 見た目（サイズ、角の丸み、隙間、色、ナビゲーションの幅、タブのグラデーション・斜線・ハイライトの強さ、ドックとパレットの大きさ）は `crates/app/src/ui.rs` の 1 か所にまとめてある。数字を変えてビルドし直すと反映される。
- クレートは 3 つ。`crates/app` がアプリ。`crates/app-core` は GPUI を使わない基盤で、ファイルツリー、ファイルの安全な読み書き、メモのモデル（リンク、逆リンク、タグ、検索、グラフ）、クリップの保存、上限つきのフォルダの走査（`walk`）を持つ。`crates/web-pane` は、WebView2 を GPUI のペインに埋め込むブラウザ部品。
- 殻のコードは `crates/app/src/shell/` に分けてある（`mod.rs` が状態と並べ方、ほかは部品ごと: `chrome`、`nav_rail`、`sidebar`（ツリーのカード）、`section_row`、`tiles`、`dock_view`、`file_tree`（ファイルツリーのビュー。`mod.rs` が状態とディスクの仕事の振り分け、`render.rs` が描画）、`overlays`（パレット、About、通知。オーバーレイを開け閉めするのはここだけ）、`actions`、`saving`）。GPUI を使わない純ロジックは `panes`、`sections`、`nav`、`docks`、`commands`、`fuzzy`、`persist`、`store`、`start`、`tree_model`（ツリーの行・選択・古い結果の判定）にあり、それぞれテストがある。`tree_io` は app-core の呼び出しをまとめたもので、一時フォルダで試す。
- あとから足した部品。`shell/` には `browser`（Browser、SNS の列、Preview の再生）、`notes`（メモのタブと編集）、`index`（メモの索引）、`graph_view`、`log_view`、`social`、`social_deck`（SNS の列の上の 1 行と `⋯` のメニュー）、`developer`、`strip_motion`（タブの出入りの動き）、`clips`（Clips のビュー）、`status_note`（ステータスバーの短い知らせ）、`asset_library`（Asset Library のビュー）、`converter`（Convert / Compress と Convert Queue のパネル）がある。純ロジックは `tabs`、`social`、`note_io`、`note_view`、`graph_layout`、`applog`、`developer`、`viewer`、`clip_io`、`clip_list`、`asset_library`（一覧、検索、並び、矢印、コピーの文）、`thumbnail`（サムネイルの縮小と、メモリの上限つきの置き場）、`convert`・`convert_size`・`convert_encoder`（変換の計画と ffmpeg の引数。大きさとエンコーダーの決まりは Flect から写した）、`convert_run`（ffprobe と ffmpeg を動かす）、`tied_child`（子プロセスを Job Object に入れて、アプリと一緒に終わらせる）で、それぞれテストがある。

### ウェブサイト（`site/`）

紹介用のウェブサイト。ビルド手順は無く、`site/index.html` をブラウザで開くと見られる。まだ公開はしていない。

- ページそのものがアプリの画面。`crates/app` から移した写しで、色とサイズは `ui.rs` から `node site/tools/gen-tokens.mjs` で読み出す（`site/tokens.css`）。
- いちばん上に帯がある（2026-12-04、ユーザー指示: まともなアプリみたいに上の header を、install のような感じで）。名前、版、Docs、GitHub、言語、テーマ、Install。下へスクロールすると引っ込み、上へ戻すと出る。Install は、いまある手順（ソースからビルドするコマンド、要るもの、Getting started への入口）を出すパネル。インストーラーはまだ無いので、そう書いてある。リンク先と「リポジトリは非公開」の表示は `site/brand.js`。
- その下に、写真でできたランディングがある（2026-12-03）。写真は絵ではなく、アプリを試験用のフォルダで起動して撮ったもの（`site/assets/shots/` の 8 枚。`pwsh site/tools/shots.ps1 -Exe <app.exe のコピー> -Work <一時フォルダ>` で撮り直す。撮った版は `site/brand.js`）。見出しの下で 1 枚のカードが画面に残り、スクロールがそれを変えていく: 傾いたカードがドットの並びで現れて平らになる（ポインタを載せると、その下だけドットに戻る）→ 格子に沿って 7 つに割れ、1 つずつめくれてアプリの部品になる（板、コマンドパレット、フォルダ、グラフ、メモ、クリップ、設定。部品の呼び名が付く）。そのあと、8 枚が斜めの壁になって流れる（タイルにポインタを載せると手前に出る）。写真の説明は、左の札から写真の中の場所に線でつないで出す。写真を粒子で次の写真に替える場面は、いったんやめた（2026-12-04、ユーザー。`landing.js` の `SEQ` に名前を足すと戻る）。
- ランディングからウォークスルーへは、粒子で移る（2026-12-04、ユーザー: 真ん中から割れるのは雰囲気に合わなかった。次へ移るのは particle morph がいい）。写しと同じ場所に写真が重なっていて、粒子の帯が左から右へ渡ると、帯の後ろはもう押せる写しになっている。粒子の色は、写真と、写しの最初の画面を小さくした絵（`site/copy-sample.js`。`pwsh site/tools/copy-sample.ps1` で作り直す）から取る。
- ウォークスルーの背景の板は、静かに手に応える（2026-12-04、ユーザー: 後ろが派手すぎ、もっと細かい grid で）。グリッドは 24px、めくれるマスは 48px で、裏は薄いオレンジ。ポインタの下のマスと隣がめくれ、板をクリックすると小さい輪が広がる。窓の下のマスは動かない。
- React、Tailwind、framer-motion は入れていない（ビルド手順が無いサイトなので、スクロールで傾きが戻るカードは素の JS に移した）。点の描画は WebGL（`site/points.js`）。ページをフォルダから開いても動くように、点の色のもとになる小さい写真は `site/shots.js` に data: の形で入れてある。
- **持ち主が見て言ったこと（2026-12-04）は、上の 3 つに反映した。割れて部品になる場面、写真の壁、上の帯については、まだ感想をもらっていない。**
- 最初は平らなアプリ画面で、そのまま触れる（セクション、タブ、View メニューのテーマ切り替え、Browser の Clip、メモ、グラフ）。読み込むと、ばらばらの部品が斜めから組み上がって平らな画面になる。スクロールすると画面が奥に倒れて白いグリッドのボードに載り、層ごとに少しずつ遅れて立ち上がる（ペインは蝶番のように振れ、タブの帯は本体から浮く）。部品ごとに、そのコピーがアプリの横の決まった場所に出て、説明はそのコピーに線でつないで出る（列、Clip でできたファイル、メモのグラフ、フォルダ、もう片方のテーマの画面）。最初のコピーは部品から飛び出し、次からは同じ場所でフェードして入れ替わる。カメラは同じ構図のまま、場面ごとに角度とレンズだけを変える。最後にコピーが戻って、平らな画面になる。平らな間は、触れる場所をオレンジの光が順に示す。
- 流れは「アプリの画面（現場）→ 困りごとを 1 行 → 短いステップ 5 つ（STEP 1 / 5 …）→ 締めのカード 1 枚」。締めは画面を切り替えない: カメラが、いまのセクションのチップのオレンジに突っ込み、そのオレンジが画面いっぱいになって締めのカードの地になる。そこを、画面から見切れる大きさの言葉（並べる、クリップする、つなぐ、手元に残す）が左右から順に横切り、白い立方体が落ちてきて箱のように開き、中から画面より広い名前が出る。名前の下は「ここで、」が動かず、その後ろの 1 語だけが入れ替わる。四隅に印刷のトンボが出る。`Promotion/launch-video-features.md` からランダムに選んだ 8・12・13 番と、4・6・9 番を入れたもの。
- ギャラリーの見出しは画面より広く、スクロールに合わせて横へ流れる。作例のカードは右から左へ流れ続ける帯で、見出しに重なり、高さと傾きをそろえていない。ポインタを載せると止まり、ページをスクロールしている間は速くなる。画面に入っている動画だけ再生する。
- ページの下に「このアプリで作ったもの」のギャラリーがある（縦長のカードが 4 枚）。作例は `site/assets/gallery/` に `post`、`research`、`script`、`storyboard` の名前で動画か画像を置くと出る。無いカードは空の枠になる。このフォルダは Git に入れていない: いまは見え方の確認用に、ほかの会社の動画を仮置きしているため（カードに「仮の映像」と出る）。公開の前に、自分たちの作例に差し替える。
- 試験中のエフェクト（残像、光の筋、縞と楕円）は既定で切ってある。`site/index.html?fx=1` で見られる。
- 文言は `site/i18n.js`（日本語と英語）、名前とバージョンは `site/brand.js`。
- 確認は `tools/ui-check/site-shot.mjs`（専用のヘッドレスの Edge で、スクロール・クリック・撮影をして、ページのエラーを出す）。

### まだ無いもの

- 板の書き出し（画像や PDF）。ファイルツリーから板へのドラッグ（ツリーの行がまだドラッグできない）。
- 構造化した脚本・絵コンテ（シーン、ショットなど）。いまの Storyboard は、描く板とテキスト欄だけ。
- SQLite のインデックス。いまのメモの索引はメモリ上にあり、フォルダを開くたびにファイルから作る。
- AI、Collab、Terminal のパネルの中身。
- 拡張機能のストア、インストール、更新（作らない。足せるのは自分の展開済みのフォルダだけ）。拡張機能が自分で開く窓と、拡張機能が始めるダウンロードの扱い（ダウンロードはアプリの決まりを通らず、WebView2 の既定のフォルダに保存される）。アプリの中からの再起動（拡張機能の変更が再起動を要るときは、手で閉じて開き直す）。
- メモの `[[` の補完、シンタックスハイライト、プレビューへの画像の埋め込み、タグの一覧、見出しの一覧、グラフの拡大と移動。
- SNS の列をアカウントごとのプロファイルに分けること。手動閲覧用の固定プロキシ。mov と aac の再生。設定ファイル。
- Mac 対応。ブラウザ、SNS の列、動画・音声・PDF の表示は、Windows の WebView2 でだけ動く。
- 人の手でまだ確かめていないこと: 日本語入力（IME）、`Ctrl+Z`、ページの中から押すショートカット、文章を選んでからの Clip とクリップボードへのコピー、再生ボタン、ログインした SNS の表示。
- v0.3.33 の直しのうち、画面でまだ確かめていないこと: 食い違いの帯が出ているメモの改名（コードを読んだだけ）、レイアウトの保存に失敗したときの書き直しと Log の行（テストだけ）、閉じかけのペインにタブを落とせないこと、入れ替えたときの Preview の動画の続きの再生、リンクから作ったメモのカーソル、`Ctrl+W` の実キー（`--run pane.close` を 2 回で確かめた）。ページの上に落とすタブのドラッグは、自動で送った入力では入れ替わらなかった（タブの帯の上なら入れ替わる。本物のマウスでは見ていない）。

## Claude Code で始めるとき

```powershell
cd C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor
claude
```

最初の一言の例: 「CLAUDE.md と REQUIREMENTS.md を読んで、M2（ボードとクリップ）を小さく進めて。有料 API やキーは足さないで」

## バージョンと push

リモートは `1-underestimate/marketr`（private）。push するたびに、ルートの `Cargo.toml` の `[workspace.package] version` を上げ、同じ番号のタグ（例 `v0.3.31-beta`）を付ける。push は確認なしで行う。番号はステータスバーにも出る。
