# 枝の状態と、進める順番

作業を回す人、取り込む人が読む。枝の作り方と取り込みの手順は `build.md` の 5〜6 節。ここは「いま何が走っていて、次に何を、どの順で出すか」。**枝を出したら・取り込んだら、この表を直す。**

## 1. いまの枝（2026-12-04 13:00 時点）

本線は v0.3.60-beta（v0.3.60 で `post-clip` を取り込んだ。v0.3.59 は指示書だけ（`web-light`）。v0.3.58 で `extensions` を取り込んだ。v0.3.57 は指示書だけ（`search`、`motion`、`settings`）。v0.3.56 で `arrange` を取り込んだ。v0.3.55 はウェブサイト（`site`）だけ。v0.3.54 で `guide` を取り込んだ。v0.3.53 は指示書だけ（`arrange`）。v0.3.52 で `social-deck` を取り込んだ。v0.3.51 は指示書だけ。v0.3.50 で `convert` を、v0.3.49 で `publish` を、v0.3.48 で `post-flow` を取り込んだ。v0.3.47 は `extract` の画面の確かめの記録だけ）。作業用の複製は `.worktrees/<名前>/`、ブランチは `lane/<名前>`、指示書は `briefs/<名前>.md`。

**取り込みを待っている枝は無い**（`extract` は v0.3.46-beta、`post-flow` は v0.3.48-beta、`publish` は v0.3.49-beta、`convert` は v0.3.50-beta で取り込んだ）。次は 3 節の波。作業役の報告は [`reports/`](reports/) に写してある（複製の `.lane/report.md` と同じもの）。

| 枝 | 中身 | 作り手 | 状態 |
|---|---|---|---|
| `fix1` | 小さい直し 11 件（`briefs/fix-1-small.md`） | Claude Opus（`main` の枠） | 取り込み済み（2026-12-03、v0.3.33-beta。複製は消してよい） |
| `clips` | どこからでも Clip、URL の掃除、Clips の一覧 | Claude Opus | 取り込み済み（2026-12-03、v0.3.32-beta。複製は消してよい） |
| `assets` | Asset Library | Claude Opus | 取り込み済み（2026-12-03、v0.3.34-beta。複製は消してよい） |
| `posts` | Post Draft と Content Calendar | Claude Opus | 取り込み済み（2026-12-03、v0.3.36-beta。複製は消してよい） |
| `board2` | 板の図形、大きさ変更、画像とメモのカード、複数の板 | Claude Opus | 取り込み済み（2026-12-03、v0.3.39-beta。複製は消してよい） |
| `convert` | Convert / Compress（ffmpeg。Flect の大きさと画質の決まり、個人情報のメタデータを落とす、アプリが落ちても ffmpeg を残さない） | Claude Opus | 取り込み済み（2026-12-04、v0.3.50-beta。v0.3.30 から切った枝。別の複製 `integrate-convert`（ブランチ `lane/integrate-convert`）でマージ。ぶつかったのは予告どおりの 6 ファイルと `crates/app/Cargo.toml` で、どれも両方を残した（`windows-sys` は 1 つにして機能の和）。直したのは: `50%d.jpg` のような名前の画像が別のファイル（`500.jpg`）として読まれていた、PATH の `ffmpeg.bat`/`.cmd` を cmd.exe 経由で動かしうる、画面にメタデータを落とすことを書く、など。記録は `memory/decisions.md`。ブランチ `lane/convert` は残す） |
| `extract` | 開いているページから、本文・リンク・表・似た並びを抜き出してメモにする | Claude Opus | 取り込み済み（2026-12-04、v0.3.46-beta。別の複製 `integrate/extract` でマージした。ぶつかった所は無し。ブランチ `lane/extract` は残す） |
| `devtools` | 枝を回すスクリプト（`tools/lane/`、`tools/dev/`）、`post.ps1` の追加 | Claude Opus | 取り込み済み（2026-12-04、v0.3.42-beta。`rust-toolchain.toml` は外した: 持ち主の判断待ち。複製は消してよい） |
| `post-flow` | 投稿の流れ: キャンペーン、添えるファイル、最初のリプライ、リンクの印の掃除と UTM、出す前のチェック、レビュー、もう一度計画 | Claude Opus | 取り込み済み（2026-12-04、v0.3.48-beta。別の複製 `integrate-post-flow`（ブランチ `lane/integrate-post-flow`）でマージ。ぶつかった所は無し。直したのは 1 つ: 秘密を持つリンクのある文は投稿画面のアドレスに入れない。作業役が見ていなかった Open all、承認の確認、SNS の列で開く経路は画面で見た。ブランチ `lane/post-flow` は残す） |
| `publish` | Postiz へ渡して、いますぐ・決めた時刻に出す | Claude Opus | 取り込み済み（2026-12-04、v0.3.49-beta。別の複製 `integrate-publish`（ブランチ `lane/integrate-publish`）でマージ。ぶつかったのは予告どおりの 4 ファイルで、どれも両方を残した。直したのは: 承認の設定を `Post now` と `Schedule...` にも効かせた、確認に「Before it goes out」と「送らないファイルとリプライ」を出した、確認の高さ、リダイレクトを止められなければ送らない、など。**本物の Postiz では誰も確かめていない**。ブランチ `lane/publish` は残す） |
| `docs` | 使う人向けのガイド（`docs/guide/`）、構造（`docs/architecture.md`）、`CONTRIBUTING.md`、README の冒頭（指示書は無い。持ち主がその場で頼んだ） | Claude Fable | 取り込み済み（2026-12-03、v0.3.38-beta） |
| `site` | ウェブサイトのランディング（写真）、裂け目、めくれる板。`site/` だけを触る（指示書は無い。持ち主がその場で頼んだ） | Claude Fable | 取り込み済み（2026-12-03、v0.3.35-beta。動きは持ち主にまだ見てもらっていない。直しが続くので複製は残す） |

**コミットの番号について**: 2026-12-04 に、全コミットの名義を `1-underestimate` に書き換えた（持ち主の指示）。それより前に書かれた文書（`memory/decisions.md`、古い報告）に出てくる番号は、もう存在しない。コミットは、タグ（`v0.3.39-beta`）、ブランチ名、メッセージで探す。この表の番号は書き換え後のもの。

作業者は commit しない。終わった枝の成果は、複製の中に未コミットで残っている。**取り込む前に、まず枝に保存して push する**（`git -C .worktrees/<名前> add -A && git -C .worktrees/<名前> commit` → `git push origin lane/<名前>`）。これで、複製が消えても成果は残る。

### いま出している枝（2026-12-04 午後。持ち主が Social を触って出した指摘から）

| 枝 | 中身 | 指示書 | 状態 |
|---|---|---|---|
| `social-deck` | SNS の列の上の 2 行（タブの帯と列ごとの見出し）を 1 行にまとめる。タブが列の見出しになる。見えていない列は端のチップ | `briefs/social-deck.md` | 取り込み済み（2026-12-04、v0.3.52-beta。別の複製 `integrate-social-deck`（ブランチ `lane/integrate-social-deck`）でマージ。ぶつかった所は無し。直したのは: 古いレイアウトを起動しただけで書き直さない（行の始まりは、自分の始まりを持つペインだけ保存）、チップの名前がポインタで伸びなかった（GPUI の group_hover で幅を変えるには id が要る）、チップを灰色に（ポインタでサイトの色）、`tiles.rs` の使われなくなった SNS の分岐。記録は `memory/decisions.md`、報告は `reports/social-deck.md`。ブランチ `lane/social-deck` は残す） |
| `guide` | ガイド（`docs/guide/`）をアプリの中で読む。左バーのいちばん下から開く。Postiz の使い方のページを書く | `briefs/guide.md` | 取り込み済み（2026-12-04、v0.3.54-beta。v0.3.51 から切った枝。別の複製 `integrate-guide`（ブランチ `lane/integrate-guide`）でマージ。ぶつかったのは `commands.rs`（テスト）と `ui.rs`（定数のかたまり）で、どちらも両方を残した。`social-deck` と同じ一覧・保存の欄に足していたが、ビルドとテストで意味のぶつかりも無かった。直したのは: Postiz の文書に合わせて、アプリの説明のキーの場所を「Settings, Developers」に、自前の Postiz のアドレスを `https://<your domain>/api/public/v1` の形に（Postiz のページも）、HTML の画像と参照の形の画像をガイドのページに書けないテスト。記録は `memory/decisions.md`、報告は `reports/guide.md`。ブランチ `lane/guide` は残す） |
| `post-clip` | ページの中の投稿ごとに Clip ボタン（まず X）。開かずに 1 回で取る | `briefs/post-clip.md` | 取り込み済み（2026-12-04、v0.3.60-beta。v0.3.54 から切った枝。別の複製 `integrate-post-clip`（ブランチ `lane/integrate-post-clip`）でマージ。ぶつかったのは `native.rs`・`view.rs`（`extensions` の欄と並べて両方）と `persist.rs`（テスト）。取り込み役が足した攻撃（ボタンの上にクリックを素通しする囮）は通った。ブラウザの判定（IntersectionObserver v2）は X 自身の空の層に負けて全部の押下を断るので使わず、**分かっていて受け入れた限界**として書いた（`check.ps1` では KNOWN）。直したのは: ボタンをどの状態でも同じ大きさに（`Clipped` の文字で X の数が詰まった）、Page ドメインはスクリプトを初めて足すときだけ、`post.ps1` の `drag` のあとの手順が飛ぶ、新しいクライアントに `<time>` が無いこと（`posted` は番号から）をフィクスチャに。記録は `memory/decisions.md`、報告は `reports/post-clip.md`。ブランチ `lane/post-clip` は残す） |
| `extensions` | ユーザー自身の拡張機能のフォルダを読み込む（Developer mode の中）。最初の 1 つは持ち主の X Score | `briefs/extensions.md` | 取り込み済み（2026-12-04、v0.3.58-beta。v0.3.51 から切った枝。別の複製 `integrate-extensions`（ブランチ `lane/integrate-extensions`）でマージ。ぶつかったのは `persist.rs`（`use` と関数 2 つ）と `ui.rs`（定数のかたまり）で、どちらも両方を残した。直したのは: ON のフォルダが無ければブラウザを拡張機能なしで始め、OFF のフォルダは読み込まない、`--extension` で ON にした Developer mode を保存しない、`Remove` の前の確認（保存した設定が消えるかを言う）、拡張機能の読み込み待ちをビューを作る期限の外へ。ついでに左バーのビューの列をスクロールに。記録は `memory/decisions.md`、報告は `reports/extensions.md`。ブランチ `lane/extensions` は残す） |

| `arrange` | ペインは横並びを先に。並べ方（Columns / Rows / Grid、Turn Split、Even Out）を自分で選べる。持ち主: 「4 分割して 2x2 にすると正方形になって見づらい」 | `briefs/arrange.md` | 取り込み済み（2026-12-04、v0.3.56-beta。v0.3.51 から切った枝。別の複製 `integrate-arrange`（ブランチ `lane/integrate-arrange`）でマージ。文字の上でぶつかった所は無し。意味の上で合わせたのは: v0.3.54 の `Guide` を読むビュー（快適な幅 320）に入れ、テストの一覧にも。直したのは: 快適な幅でも上下でも割れないとき、前の版どおり最小の幅で横に割る（前の版が開けた所で、置き換えも断りもしない）、自動でできた 2 列 × 2 段を Grid と呼び、Grid でペインが入れ替わらないように。記録は `memory/decisions.md`、報告は `reports/arrange.md`。ブランチ `lane/arrange` は残す） |

| `search` | 1 つの箱で全部を探す（メモ、クリップ、投稿、板、ファイル名、コマンド、ガイド、開いているページ）。`Ctrl+K`。持ち主: 「Alt+Space で全体検索もできるようになってる？」 | `briefs/search.md` | 取り込み済み（次の版へ。別の複製 `integrate-search`（ブランチ `lane/integrate-search`）でマージ。ぶつかった所は無し。直したのは: 選んだ結果が検索のあとで動かされた・消されたときは何も開かずステータスバーに 1 文、2 つ目のキー（`Alt+Space`）を先に束ねてメニューに `Ctrl+K` を出す、箱を開いた瞬間に前回の結果を消す、全角・半角とかなの扱いのテスト、ビルドが通らなかったテストの `&'static str`。文書（`usage` / `shortcuts`、英日）、README、報告 `reports/search.md`。版はまだ上げていない） |
| `fix2` | 打った・開いたものが失われないこと（A2 ペイン移動の中身、A3 保存できないメモの本文、A4 ごみ箱前の保存、A6 再読み込み中の入力、A8 読めない状態ファイル、A9/A10 遅いフォルダと起動フラグ、A13 右クリックの行） | `briefs/fix-2-data.md` | 取り込み済み（次の版へ。v0.3.59（`a52ce46`）から切った枝。別の複製 `integrate-fix2`（ブランチ `lane/integrate-fix2`）でマージ。ぶつかったのは `shell/notes.rs`（`reveal_line` の追加と `reload` の説明）と `shell/guide_view.rs`（`open_guide_page` と `move_guides`）で、どちらも両方を残した。直したのは特になし（他の枝と合わさってビルド・テストが通った）。文書（`usage` 英日、README）、報告 `reports/fix2.md`。**画面では誰も見ていない**（この回はメモリが足りず画面確認なし）。ブランチ `lane/fix2` は残す） |
| `motion` | ファイルツリー、ドック、並べ替えたペインが滑って動く。持ち主: 「スムーズなアニメーションつけてほしい。ヌルって入っていく感じで」 | `briefs/motion.md` | 次に出す（`arrange` が入ったので出せる） |
| `settings` | 設定を横長のポップアップ（分類と検索）に作り直す。Keys のページで全コマンドのキーを変えられる。持ち主: 「key bind も設定から変更できる？設定が質素なので pop up で横長に」 | `briefs/settings.md` | あとで出す（`extensions`、`post-clip`、`motion` が設定に行を足すので、その後に） |

| `web-light` | 画面に出ていないページのメモリを絞る（WebView2 の低メモリの指定、休止の断られ方を調べる、数字を測る）。持ち主: 「edge browser を使ってるって出てるが、重くなるくね？」 | `briefs/web-light.md` | 取り込み済み（v0.3.63-beta） |

同時に走らせるのは 2 本まで（16 GB の機械で、持ち主が使っている。SNS のページは重い）。取り込みの順は `social-deck` → `guide` → `post-clip` → `extensions`。ぶつかりそうな所: `shell/browser.rs`（`social-deck` は列の見出し、`post-clip` はクリップの受け口）、`shell/settings.rs`（`guide`、`post-clip`、`extensions` がそれぞれ 1 か所足す）、`crates/web-pane/src/native.rs`（`post-clip` と `extensions`）、`panes.rs` と `views.rs`（`guide` がビューを 1 つ足す）。

## 2. 取り込みの順番

1 度に 1 本。前の枝を取り込んで本線のテストが通ってから、次へ。

実際には `clips` が先に終わったので、`fix1` より先に取り込んだ（2026-12-03）。`fix1` は v0.3.33-beta で取り込んだ。ぶつかったのは `open_browser` の SNS の列の腕の 1 か所だけ（両方の行を残した）。本線はいま v0.3.33-beta で、残りの枝（`assets`、`posts`、`board2`、`convert`）は v0.3.30 から切ったまま。取り込むときは、`fix1` と `clips` の変更に会う: `drop_on_pane` の入れ替え（`swap_clips`、`strips.swap`）、`overlays::confirm` の題と説明が文字列を受けるようになったこと、`close_section` が `shell/section_close.rs` に移ったこと。

`assets` は v0.3.34-beta で取り込んだ。ぶつかったのは `panes.rs` の `is_built`、`shell/mod.rs` の `drop_on_pane` と `render` の同期の列、`views.rs` の「殻が描くビュー」の腕の 3 か所で、どれも両方を残した。本線はいま v0.3.34-beta。残りの枝（`posts`、`board2`、`convert`）は、`assets` の変更にも会う: `drop_on_pane` の入れ替えに `swap_asset_views`、`render` に `sync_assets`、`viewer.rs` の `FileKind` に `Pdf` が増えた（PDF を `Other` として扱っていたコードは `Pdf` を見る）、`crates/app/Cargo.toml` に `image`（自前で画像を展開するなら、`thumbnail.rs` の `decode` と同じく、展開する前に `total_bytes()` で大きさを確かめる。BMP や WebP などはヘッダーの寸法のまま確保するので、小さな壊れたファイルで何 GB も取りにいく）。

`posts` は v0.3.36-beta で取り込んだ（その前に、別のセッションが `site` を v0.3.35-beta で入れていた）。ぶつかったのは `panes.rs` の `is_built` とテストの 2 つの一覧、`ui.rs` の定数のかたまり、`views.rs` の「殻が描くビュー」の腕と下絵の削除、`shell/tiles.rs` の `render_pane`、`shell/mod.rs` の欄・同期・ディスクの変化・入れ替え、`shell/chrome.rs` のステータスバー、`app-core/src/lib.rs` の説明、`crates/app/Cargo.toml`、`Cargo.lock`。どれも両方を残した。ステータスバーの知らせだけは作りの重なりで、`posts` の自前の知らせを消して `clips` の `status_note`（`show_status`）に寄せた。本線はいま v0.3.36-beta。残りの枝（`convert`、`board2`）は、`posts` の変更にも会う: `drop_on_pane` の入れ替えの最後に `swap_posts`、`render` の同期の `sync_assets` のあとに `sync_posts`、`FileTreeEvent` の `Renamed` / `Trashed` / `DiskChanged` に `posts_*` の行、`on_app_quit` に `save_posts`、`crates/app/Cargo.toml` に `jiff`、`ui.rs` に `POST_` と `CALENDAR_` のかたまり、`panes.rs` の `PostEditor` と `Calendar` が動くビューに移ったこと。うまくいった知らせは `show_status` で出す（Log は呼ぶ側が書く）。

`board2` は v0.3.39-beta で取り込んだ（その前に、別のセッションが `docs` を v0.3.38-beta で入れていた）。ぶつかったのは `crates/app/Cargo.toml`（本線の `image` と `jiff`、枝の `tiny-skia-path`）と `ui.rs` の定数のかたまりだけで、どちらも両方を残した（板の定数は Storyboard の定数のすぐ後）。`Cargo.lock` は辺が 1 本増えただけ。残りの枝は、`board2` の変更にも会う: `ui.rs` に `BOARD_` のかたまり（`BOARD_IMAGE_MAX_SIDE` を含む）、`crates/app/Cargo.toml` に `tiny-skia-path`、`thumbnail.rs` に `decode_whole`（画像を丸ごと展開するときは、これか `decode` を通す。GPUI の `ImageAssetLoader` は大きさを確かめずに展開する）、登録簿のキーはどこでも効くので、ビューの中のキーに同じキーを使わない（板の中のキーはテストが登録簿と比べる）。

取り込み済み: `fix1`、`clips`、`assets`、`posts`、`board2`、`devtools`、`extract`、`post-flow`、`publish`、`convert`（と、別のセッションの `site`、`docs`）。**2 節で待っている枝は、もう無い。次は 3 節。**

`extract` は v0.3.46-beta で取り込んだ（2026-12-04）。v0.3.34 から切った枝だったが、文字の上でも意味の上でもぶつからなかった（ビルド、テスト、画面で確かめた。記録は `memory/decisions.md`）。残りの枝は、`extract` の変更にも会う: `crates/app-core/src/clips.rs` の `head_markdown` と `save_in_clips`（クリップのメモの頭と、上書きしない保存を、抜き出しと共用にした）と、`escape`・`clean_text`・`one_line`・`is_web_url` が `pub(crate)` になったこと、`commands.rs` の `Command::Extract(kind)` と Browser メニューの 4 行（Clip Page のすぐ後）、`ui.rs` の `EXTRACT_` のかたまり（Clips の定数のすぐ後）、`crates/web-pane` の `extract` と `BrowserView` の `extract`・`cancel_pick`・`CancelPick`（Browser の範囲の `escape`）、`crates/web-pane/Cargo.toml` の `serde_json` の `raw_value`。

`post-flow` は v0.3.48-beta で取り込んだ（2026-12-04）。v0.3.37 から切った枝だったが、文字の上でもビルドとテストでもぶつからなかった。取り込みで 1 つ直した（秘密を持つリンクのある文は、投稿画面のアドレスに入れない。`posts/compose.rs` の `ComposeLink::secret`、`PostEvent::Open` の `secret`、`PostEvent::OpenAll` の `held`）。記録は `memory/decisions.md`。

`publish` は v0.3.49-beta で取り込んだ（2026-12-04）。v0.3.37 から切った枝で、`post-flow` の入った本線に会った。ぶつかったのは予告どおり `posts.rs`（`mod` の行、`Scheduled` の説明、`ALL`）、`posts/tests.rs`（知らない状態の例は本線の `queued`）、`shell/posts.rs`（`Scheduled` の色は本線の青）、`ui.rs`（定数のかたまり。Post flow のあとに Postiz）で、どれも両方を残した（`Scheduled` は 1 つ）。取り込みで直したことと、Postiz の文書と照らした結果は `memory/decisions.md`。**残りの `convert` は、`publish` の変更にも会う**: `crates/app/Cargo.toml` の `[target.'cfg(windows)'.dependencies]` に `windows-sys = 0.61.2`（機能は `Win32_Foundation`、`Win32_Networking_WinHttp`、`Win32_Security_Credentials`。`convert` が足す機能と和を取る。`Cargo.lock` の `app` の依存に `windows-sys 0.61.2` の 1 行）、`main.rs` の `mod publish;`、`shell/mod.rs` の `mod publish;` `mod publish_view;` と `init_publishing`、`ui.rs` の `PUBLISH_` のかたまり（Post flow のかたまりのすぐ後）、`overlays.rs` の `confirm_with`・`open_form`・`close_form`、`settings.rs` の `group` と `row` が `pub(super)` になり、Posting のかたまりが Layout と Posts の間に入ったこと、`post_doc/flow.rs` の `asking_first` が `pub(in crate::shell)` になり `finding_lines` が増えたこと、`post_doc.rs` の `to_picker`・`from_picker` が `pub(super)` になったこと。

`convert` は v0.3.50-beta で取り込んだ（2026-12-04）。v0.3.30 から切った最も古い枝で、ぶつかったのは予告どおり `crates/app/Cargo.toml`、`main.rs`、`panes.rs`、`shell/mod.rs`、`shell/tiles.rs`、`ui.rs`、`views.rs`。どれも両方を残した（`windows-sys` は本線の場所と版で 1 つにし、機能は本線の 3 つと枝の 3 つの和。`Cargo.lock` は本線と同じで、パッケージは増えていない）。文字の上でぶつからなかったファイルも、そのままビルドとテストが通った（枝は `show_status` も `overlays::confirm` も使っていなかった）。直したことと画面で確かめたことは `memory/decisions.md`。

**取り込みの順番（記録として残す。2026-12-04 に全部終わった）:**（`devtools` は v0.3.42-beta で取り込んだ。ぶつかった所は無かった。Rust を触らないので、ビルドは要らなかった。） それぞれで気を付けたこと:

1. （`convert` は v0.3.50-beta で取り込み済み。以下は取り込む前に書いた注意。）**`convert`**: いちばん古い所（v0.3.30）から切ってあるので、上の段落に書いた変更の全部に会う。`crates/app/Cargo.toml` に `windows-sys` が足されている（持ち主は了承済み）。`THIRD_PARTY_NOTICES.md` が新しく入る（Flect の決まりを写した出どころ）。ffmpeg はユーザーが自分で入れたものを呼ぶ（同梱しない）。
2. （`extract` は v0.3.46-beta で取り込み済み。）
3. （`devtools` は取り込み済み。）
4. （`post-flow` は v0.3.48-beta で取り込み済み。）
5. （`publish` は v0.3.49-beta で取り込み済み。以下は取り込む前に書いた注意で、記録として残す。）**`publish`**: v0.3.37 から切った枝で、`post-flow` が入った本線に会う。重なる所と、`post-flow` が入れたもの:
   - `crates/app-core/src/posts.rs`: `PostStatus` に `Review` と `Scheduled` が入っている（`ALL` は 6 つ、表示の順は idea、draft、review、ready、scheduled、posted）。`publish` も `Scheduled` を足しているので、**1 つにする**（`id` は `"scheduled"`、`label` は `"Scheduled"`）。`Post` に `campaign`、`assets`、`from`、`replies`、`review` の欄、`Key` に `Campaign`・`Assets`・`From`（新しいファイルが書く順は title、status、date、platforms、campaign、assets、from）。`publish` が frontmatter に `scheduled:` と `postiz:` を足すなら、`Key::ALL` の最後に足し、`same` と `line` の腕も足す。`normalized` は `pub(crate)`。本文は `section_platforms` と `section_block` で書く（版とリプライ）。`## Review` は読むだけ。
   - `posts/tests.rs`: `a_status_or_date_this_version_can_not_read_is_kept_until_set` の知らない状態は `scheduled` から `queued` に変えてある（`scheduled` は知っている状態になったので）。`publish` が同じテストを触っていれば合わせる。`Post { .. }` を全部の欄で書くテストは `..Post::default()` が要る。
   - `shell/post_doc.rs`: `PostEvent` に `Note`、`Failed`、`Open { platform, url, copy, secret }`、`OpenAll { pages, copy, held }`、`Planned` が増えた。`PostDoc` に欄 `way`（`post_doc/flow.rs` の `Way`）、`open`/`new_draft` に引数 `shared: Shared`。媒体のタブの下のボタンは `flow.rs` の `render_hand_row`（Copy text → Open X → Copy reply → Show files → Mark as posted）、投稿全体の行は `render_post_row`（Open all、Ask for review / Approve、Plan again...）。`publish` の `Post now` と `Schedule...` は `render_post_row` に足すのが自然。`render_statuses` は `Scheduled` をその状態の投稿でだけ出す。`Mark as posted` は `mark_posted_button` を通る（承認の設定で確認が出る）。
   - `shell/posts.rs`: `Posts` は `Posts::new(need_approval)` で作る（`Default` のままではない）。欄 `need_approval` と `facts`（`Rc<PostFacts>`）、`refresh_post_facts`、`set_posts_need_approval`、`post_clipboard`（`--fresh` では書かない）、`campaign_filter`。`status_colour` は `status_colour_in`（テーマを受ける）に分けた。`Scheduled` の色は `theme.blue`、`Review` は `theme.magenta`。
   - `shell/settings.rs`: 「Posts」のかたまりに「Posts need approval before they go out」の 1 行。`publish` の Postiz の設定は同じかたまりに足してよい。`persist.rs` の `posts_need_approval` が型 C の手本。
   - `shell/mod.rs`: `posts::Posts::new(posts_need_approval)`（2 行）。`shell/calendar.rs`: 月の横にキャンペーンの絞り込み（`by_day` と `undated` は反復子を受ける）。`ui.rs`: `POST_` の「Post flow」のかたまり（`POST_CAMPAIGN_WIDTH` から `POST_ROW_GAP` まで、`CALENDAR_DOT` のすぐ後）。
   - 決まり: 投稿画面のアドレスに入れる文は、秘密を持つリンクがあれば入れない（`compose_link`）。Postiz に渡す文も、同じ `links::find_links(..).secret` で確かめ、確認の画面で知らせるとよい。
   - そのほか（前からのもの）: `windows-sys` は `convert` の分と機能（features）の和を取る。`overlays.rs` に `confirm_with`、`open_form`、`close_form` が増える。キーは Windows の資格情報にだけ置く: 差分に、キーをファイル・ログ・エラー文へ書く経路が無いことを確かめる。**本物の Postiz では誰も確かめていない**ので、README には「まだ本物で確かめていない」と書き、持ち主に最初の手順（接続のテスト → 遠い日時に 1 チャンネルだけ予約 → Refresh → Unschedule → そのあと Post now）を渡す。

**試しのマージの結果**（2026-12-04、v0.3.42 の本線に対して `git merge-tree` で見ただけ。ビルドはしていない）:

| 枝 | 文字の上でぶつかるファイル |
|---|---|
| `extract` | 無し |
| `post-flow` | 無し |
| `publish`（単独なら） | 無し |
| `post-flow` のあとの `publish` | `crates/app-core/src/posts.rs`、`crates/app-core/src/posts/tests.rs`、`crates/app/src/shell/posts.rs`、`crates/app/src/ui.rs` |
| `convert` | `crates/app/src/main.rs`、`panes.rs`、`shell/mod.rs`、`shell/tiles.rs`、`ui.rs`、`views.rs` |

文字の上でぶつからなくても、意味がぶつかることはある（同じ一覧に両方が足した、片方が名前を変えた）。必ずビルドとテストで確かめる。順番は変えてよい: ぶつからない `extract` と `post-flow` を先に入れ、古くて大きい `convert` を落ち着いてやる、でもよい（`publish` は `post-flow` のあと）。

4 本を入れ終えた（2026-12-04、v0.3.50-beta）。次は 3 節の波。

ぶつかる所の見当: `panes.rs` の `is_built` と、その 2 つの一覧を名指しするテスト（どの枝も 1〜2 個の種類を動かす）、`ui.rs` の定数のかたまり、`views.rs` の下絵の削除、`shell/tiles.rs` の `render_pane`、`shell/mod.rs` の欄。どれも「両方を残す」で解ける（`build.md` の 5 節）。`shell/browser.rs` は `fix1` と `clips` の両方が触る（別の関数）。

## 3. 次に出す枝

前の波が取り込まれてから出す。同じ行の枝は同時に走らせてよい。指示書は `briefs/`、設計は `features.md`。

| 波 | 枝 | 同時に走らせない相手 |
|---|---|---|
| 2 | `fix2`（消えるのを止める。`briefs/fix-2-data.md`。**取り込み済み（v0.3.62-beta）**）。`extract` は v0.3.46-beta で取り込み済み | `fix2` と `fix3` は同じファイルを触る |
| 3 | `fix3`（手触り）、`carry`（運ぶ）、結果と Analytics（手で数字を書く、CSV で出す。`briefs/results.md`。`post-flow` と `publish` が入ってから） | `carry` は 2 節の 4 本が入ってから。手で投稿する流れは `post-flow` で実装済み |
| 4 | `first-run`（初回と言葉、メニュー）、板のひな形、玄関 | `first-run` は `commands.rs` を広く触る。コマンドを足す枝と分ける |
| 5 | `design-pass`（見た目の段） | **単独で**。ほぼ全部の画面ファイルを触る |
| 6 | 日本語 | 言葉が落ち着いてから。単独で |

## 4. 実際にかかった時間（2026-12-03 〜 04）

- **律速は取り込み**だった。1 本の枝は、実装に 1.5〜2.5 時間、取り込み（レビュー、テスト、画面、解決、リリース）に 30〜60 分。実装は並列にできるが、取り込みは 1 本ずつ。
- 2026-12-03 のうちに入ったのは `clips`、`fix1`、`assets`、`posts`、`board2`（v0.3.32 〜 v0.3.39）。実装まで終わって取り込めなかったのが、2 節の 5 本。
- 止まった理由: 夜、作業役が利用の 5 時間枠の上限に当たって止まり、無人のあいだは取り込み役を出せなかった。同じ晩に、確認用の Edge が閉じ残ってメモリを 14 GB 使い、眠り止めの裏処理がシステムに止められた（v0.3.40 で直した。5 節の「PC の世話」）。
- 学んだこと: 無人で回すなら、同時に走らせる作業役は 2〜3 本まで。枠の残りを見てから次を出す。作業役の報告は 4,900 文字あたりで切れて届くので、長い報告はファイルに書かせる。

## 5. Claude の枠が無くなったあと

地図と指示書は、どの道具・どのモデルでも使えるように書いてある。回し方は同じ。

1. 複製を作り、決まりと指示書を置く: `pwsh tools/lane/new.ps1 -Name <名前>`（`build.md` の 5 節）。
2. 作業者を、その複製を作業フォルダにして、画面なしで起動する: `pwsh tools/lane/run.ps1 -Name <名前> -Tool <道具> [-Model <id>]`。その枝に生きている作業者がいれば断る。渡す言葉は決まった 1 行:
   `Read .lane/rules.md, then .lane/brief.md, and carry out the brief from start to finish. Finish with the report the rules ask for.`
   `CARGO_TARGET_DIR`（本線の `target`）と `TEMP`/`TMP`（`.lane/tmp`）は `run.ps1` が渡す。出力は `.lane/worker.log`、最後の報告は `.lane/report.md`。道具ごとに `run.ps1` が組み立てるコマンド（2026-12-03、この機械のそれぞれの `--help` から。本物の作業者ではまだ試していない。代役 `-DryRun` でだけ試した）:
   - `-Tool claude`: `claude -p "<1 行>" --model opus --permission-mode acceptEdits --allowedTools Read,Edit,Write,Glob,Grep,Bash,PowerShell --permission-prompts none --output-format stream-json --verbose`。作業フォルダは起動した場所。`-Model` を付けなければ Opus（ワーカーは Opus）。
   - `-Tool grok`: `grok -p "<1 行>" --cwd <複製> --always-approve --output-format plain`（先に `grok login`）。以前ここに書いていた `--permission-mode acceptEdits` は編集しか自動で通さないので、cargo を呼ぶシェルの確認に答える人がいない（見込み。試してはいない）。だから、全部の実行を通す `--always-approve`。
   - `-Tool codex`: `codex exec -C <複製> -s workspace-write --add-dir <本線>/target -o .lane/report.md "<1 行>"`。`exec` は非対話のモードで、確認の設定を持たない（`codex exec --help`）。編集とコマンドは codex の砂場（作業フォルダと `target` だけ書ける）の中。砂場の中でアプリの画面確認まで動くかは、まだ分からない。
   - `-Tool opencode`: `opencode run --dir <複製> --auto "<1 行>"`（`-Model` は `provider/model` の形）。最後の報告だけを分けて出す方法が無いので、`worker.log` を読む。
   - 作業者には、従量課金になる API キー（`ANTHROPIC_API_KEY`、`OPENAI_API_KEY`、`XAI_API_KEY`）を渡さない。どの道具もサインインしたサブスクリプションで動く。
3. 取り込む役（いちばん判断力のあるモデルを当てる）が、`build.md` の 6〜7 節で取り込む（`save.ps1` で枝に保存、`done.ps1` で片付け）。

### 取り込みを、途中で切れても本線が壊れない形でやる

取り込み役が途中で止まる（枠が尽きる、PC が眠る）ことがある。本線の作業フォルダで直接マージすると、半分マージされた状態が残る。別の複製でやり、最後に本線を進めるだけにする。

```
git fetch origin
git worktree add .worktrees/integrate-<名前> -b integrate/<名前> origin/main
cd .worktrees/integrate-<名前>
git merge --no-ff origin/lane/<名前>        # ぶつかった所は「両方を残す」（build.md の 5 節）
$env:CARGO_TARGET_DIR = "<本線>\target"     # 複製には .cargo/config.toml を置く（build.md の 5 節。codegen-units を枝ごとに変える）
cargo test -p app-core; cargo test -p app; cargo check -p app
# 画面の確認、README・decisions・lanes・features の更新、版を 1 つ上げる（briefs/integrate.md）
git commit; git push origin integrate/<名前>
# ここまで通ってから、本線の作業フォルダで:
git merge --ff-only integrate/<名前>; git tag v<版>; git push origin main v<版>
```

複製を作る・作業役を起動する・状態を見る・保存する・片付ける、は `tools/lane/*.ps1`（`tools/README.md`）。テストは `tools/dev/check.ps1`、アプリの複製は `tools/dev/build-copy.ps1`。`run.ps1` は、本物の作業役ではまだ試していない（代役でだけ）。最初の 1 本は様子を見る。

### PC の世話

- **確認用のブラウザの閉じ残り**: `pwsh tools/dev/stop-test-browsers.ps1` で数え、`-Apply` で止める（持ち主の Edge には触らない）。波の合間に 1 回見る。
- **ディスク**: 共有の `target` は枝 1 本ごとに数 GB 増える。空きが 40 GB を切ったら、`pwsh tools/lane/clean-target.ps1` で見て、`-Apply` で消す（ビルドが走っているあいだは断る）。`target/debug/app-live.exe`（持ち主が使っている複製）は消さない。
- **メモリ**: 16 GB の機械で、持ち主のブラウザが 7 GB ほど使っていることがある。空きが 2 GB を切っていたら、ビルドする作業役は 1 本にする。
- **眠り**: 1 時間さわらないと眠る設定。無人で回すあいだは眠らせない（`tools/dev/awake.ps1`。設定は変えない）。

力の弱いモデルに出すときの順番: まず `fix` の束（小さく、テストで確かめられる）。次に、自分のファイルが中心の機能（`convert`、板のひな形）。共有ファイルを広く触るもの（`first-run`、`design-pass`、日本語）と、ファイルの形式や安全に関わるもの（`extract`、`fix2`）は、力のあるモデルに。取り込みは、弱いモデルに任せきりにしない。
