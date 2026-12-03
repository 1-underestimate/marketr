# 枝の状態と、進める順番

作業を回す人、取り込む人が読む。枝の作り方と取り込みの手順は `build.md` の 5〜6 節。ここは「いま何が走っていて、次に何を、どの順で出すか」。**枝を出したら・取り込んだら、この表を直す。**

## 1. いまの枝（2026-12-03 13:30 時点）

本線は v0.3.30（`5365be4`）。枝はどれもそこから切った。作業用の複製は `.worktrees/<名前>/`、ブランチは `lane/<名前>`、指示書は `briefs/<名前>.md`。

| 枝 | 中身 | 作り手 | 状態 |
|---|---|---|---|
| `fix1` | 小さい直し 11 件（`briefs/fix-1-small.md`） | Claude Opus（`main` の枠） | 取り込み済み（2026-12-03、v0.3.33-beta。複製は消してよい） |
| `clips` | どこからでも Clip、URL の掃除、Clips の一覧 | Claude Opus | 取り込み済み（2026-12-03、v0.3.32-beta。複製は消してよい） |
| `assets` | Asset Library | Claude Opus | 取り込み済み（2026-12-03、v0.3.34-beta。複製は消してよい） |
| `posts` | Post Draft と Content Calendar | Claude Opus | 取り込み済み（2026-12-03、v0.3.36-beta。複製は消してよい） |
| `board2` | 板の図形、大きさ変更、画像とメモのカード、複数の板 | Claude Opus | 取り込み済み（2026-12-03、v0.3.39-beta。複製は消してよい） |
| `convert` | Convert / Compress（ffmpeg） | Claude Opus | 作業中 |
| `docs` | 使う人向けのガイド（`docs/guide/`）、構造（`docs/architecture.md`）、`CONTRIBUTING.md`、README の冒頭（指示書は無い。持ち主がその場で頼んだ） | Claude Fable | 取り込み済み（2026-12-03、v0.3.38-beta） |
| `site` | ウェブサイトのランディング（写真）、裂け目、めくれる板。`site/` だけを触る（指示書は無い。持ち主がその場で頼んだ） | Claude Fable | 取り込み済み（2026-12-03、v0.3.35-beta。動きは持ち主にまだ見てもらっていない。直しが続くので複製は残す） |

作業者は commit しない。終わった枝の成果は、複製の中に未コミットで残っている。**取り込む前に、まず枝に保存して push する**（`git -C .worktrees/<名前> add -A && git -C .worktrees/<名前> commit` → `git push origin lane/<名前>`）。これで、複製が消えても成果は残る。

## 2. 取り込みの順番

1 度に 1 本。前の枝を取り込んで本線のテストが通ってから、次へ。

実際には `clips` が先に終わったので、`fix1` より先に取り込んだ（2026-12-03）。`fix1` は v0.3.33-beta で取り込んだ。ぶつかったのは `open_browser` の SNS の列の腕の 1 か所だけ（両方の行を残した）。本線はいま v0.3.33-beta で、残りの枝（`assets`、`posts`、`board2`、`convert`）は v0.3.30 から切ったまま。取り込むときは、`fix1` と `clips` の変更に会う: `drop_on_pane` の入れ替え（`swap_clips`、`strips.swap`）、`overlays::confirm` の題と説明が文字列を受けるようになったこと、`close_section` が `shell/section_close.rs` に移ったこと。

`assets` は v0.3.34-beta で取り込んだ。ぶつかったのは `panes.rs` の `is_built`、`shell/mod.rs` の `drop_on_pane` と `render` の同期の列、`views.rs` の「殻が描くビュー」の腕の 3 か所で、どれも両方を残した。本線はいま v0.3.34-beta。残りの枝（`posts`、`board2`、`convert`）は、`assets` の変更にも会う: `drop_on_pane` の入れ替えに `swap_asset_views`、`render` に `sync_assets`、`viewer.rs` の `FileKind` に `Pdf` が増えた（PDF を `Other` として扱っていたコードは `Pdf` を見る）、`crates/app/Cargo.toml` に `image`（自前で画像を展開するなら、`thumbnail.rs` の `decode` と同じく、展開する前に `total_bytes()` で大きさを確かめる。BMP や WebP などはヘッダーの寸法のまま確保するので、小さな壊れたファイルで何 GB も取りにいく）。

`posts` は v0.3.36-beta で取り込んだ（その前に、別のセッションが `site` を v0.3.35-beta で入れていた）。ぶつかったのは `panes.rs` の `is_built` とテストの 2 つの一覧、`ui.rs` の定数のかたまり、`views.rs` の「殻が描くビュー」の腕と下絵の削除、`shell/tiles.rs` の `render_pane`、`shell/mod.rs` の欄・同期・ディスクの変化・入れ替え、`shell/chrome.rs` のステータスバー、`app-core/src/lib.rs` の説明、`crates/app/Cargo.toml`、`Cargo.lock`。どれも両方を残した。ステータスバーの知らせだけは作りの重なりで、`posts` の自前の知らせを消して `clips` の `status_note`（`show_status`）に寄せた。本線はいま v0.3.36-beta。残りの枝（`convert`、`board2`）は、`posts` の変更にも会う: `drop_on_pane` の入れ替えの最後に `swap_posts`、`render` の同期の `sync_assets` のあとに `sync_posts`、`FileTreeEvent` の `Renamed` / `Trashed` / `DiskChanged` に `posts_*` の行、`on_app_quit` に `save_posts`、`crates/app/Cargo.toml` に `jiff`、`ui.rs` に `POST_` と `CALENDAR_` のかたまり、`panes.rs` の `PostEditor` と `Calendar` が動くビューに移ったこと。うまくいった知らせは `show_status` で出す（Log は呼ぶ側が書く）。

`board2` は v0.3.39-beta で取り込んだ（その前に、別のセッションが `docs` を v0.3.38-beta で入れていた）。ぶつかったのは `crates/app/Cargo.toml`（本線の `image` と `jiff`、枝の `tiny-skia-path`）と `ui.rs` の定数のかたまりだけで、どちらも両方を残した（板の定数は Storyboard の定数のすぐ後）。`Cargo.lock` は辺が 1 本増えただけ。残りの枝は、`board2` の変更にも会う: `ui.rs` に `BOARD_` のかたまり（`BOARD_IMAGE_MAX_SIDE` を含む）、`crates/app/Cargo.toml` に `tiny-skia-path`、`thumbnail.rs` に `decode_whole`（画像を丸ごと展開するときは、これか `decode` を通す。GPUI の `ImageAssetLoader` は大きさを確かめずに展開する）、登録簿のキーはどこでも効くので、ビューの中のキーに同じキーを使わない（板の中のキーはテストが登録簿と比べる）。

1. `fix1`: 小さく、ほかの枝の土台になる。（取り込み済み）
2. `clips`: ビューの種類を 1 つ足す（`panes.rs` の一覧が変わる）ので早めに。（取り込み済み）
3. `assets`（取り込み済み）
4. `posts`（取り込み済み）
5. `convert`
6. `board2`: 自分のファイルが中心なので、最後でもぶつかりにくい。（`convert` より先に終わったので先に取り込んだ）

ぶつかる所の見当: `panes.rs` の `is_built` と、その 2 つの一覧を名指しするテスト（どの枝も 1〜2 個の種類を動かす）、`ui.rs` の定数のかたまり、`views.rs` の下絵の削除、`shell/tiles.rs` の `render_pane`、`shell/mod.rs` の欄。どれも「両方を残す」で解ける（`build.md` の 5 節）。`shell/browser.rs` は `fix1` と `clips` の両方が触る（別の関数）。

## 3. 次に出す枝

前の波が取り込まれてから出す。同じ行の枝は同時に走らせてよい。指示書は `briefs/`、設計は `features.md`。

| 波 | 枝 | 同時に走らせない相手 |
|---|---|---|
| 2 | `fix2`（消えるのを止める）、`extract`（抜き出す） | `fix2` と `fix3` は同じファイルを触る |
| 3 | `fix3`（手触り）、`carry`（運ぶ）、結果と Analytics、手で投稿する流れ | `carry` は `board2`・`clips`・`assets`・`posts` が入ってから |
| 4 | `first-run`（初回と言葉、メニュー）、板のひな形、玄関 | `first-run` は `commands.rs` を広く触る。コマンドを足す枝と分ける |
| 5 | `design-pass`（見た目の段） | **単独で**。ほぼ全部の画面ファイルを触る |
| 6 | 日本語 | 言葉が落ち着いてから。単独で |

## 4. 時間と枠の見積もり（2026-12-03 に立てたもの）

前提: Claude のサブスクリプションは 2026-12-04 の 10 時ごろまで。残りは約 20 時間。

- **律速は取り込み**。1 本の枝は、実装に 1.5〜2.5 時間、取り込み（レビュー、テスト、画面、解決、リリース）に 20〜40 分。実装は並列にできるが、取り込みは 1 本ずつ。6 本の波なら、取り込みだけで 2〜3 時間。
- **枠**: `work`（Max）はトークンに余裕があり、時間のほうが先に尽きる。`main`（Pro）は 5 時間枠に大きい枝が 1 本。波の合間に残りを見て、`work` の 5 時間枠が 8 割を超えたら、その波の本数を減らす。
- **到達の見込み**（人が付いている間）: 今日中に波 1 と波 2。夜のあいだも回せれば、明朝までに波 3 と波 4、うまくいけば `design-pass`。日本語は、サブスクリプションの後になる見込み。
- 夜のあいだ無人で回すには、道具の実行に確認が出ない設定と、セッションが生きていることが要る。

## 5. Claude の枠が無くなったあと

地図と指示書は、どの道具・どのモデルでも使えるように書いてある。回し方は同じ。

1. 複製を作り、決まりと指示書を置く（`build.md` の 5 節のコマンド）。
2. 作業者を、その複製を作業フォルダにして、画面なしで起動する。渡す言葉は 1 行:
   `Read .lane/rules.md, then .lane/brief.md, and carry out the brief from start to finish. Finish with the report the rules ask for.`
   - Grok: `grok -p "<上の 1 行>" --cwd .worktrees/<名前> --permission-mode acceptEdits`（先に `grok login`）
   - Claude Code（別のモデルの口でも）: 作業フォルダをその複製にして、同じ 1 行。
   - ほかの道具（opencode、codex など）も、非対話のモードで同じ 1 行。
   - どの道具でも、cargo を呼ぶシェルに `CARGO_TARGET_DIR=<本線>/target` を渡す。
3. 取り込む役（いちばん判断力のあるモデルを当てる）が、`build.md` の 6〜7 節で取り込む。

力の弱いモデルに出すときの順番: まず `fix` の束（小さく、テストで確かめられる）。次に、自分のファイルが中心の機能（`convert`、板のひな形）。共有ファイルを広く触るもの（`first-run`、`design-pass`、日本語）と、ファイルの形式や安全に関わるもの（`extract`、`fix2`）は、力のあるモデルに。取り込みは、弱いモデルに任せきりにしない。
