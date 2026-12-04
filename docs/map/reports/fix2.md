# Lane fix2 報告 — 打った・開いたものが失われないこと

前のワーカーが使用量制限で切れた続きです。コードは WIP コミット（13d9083）に揃っており、私は
`pwsh tools/dev/check.ps1 -Lane fix2` を回し、失敗があれば直す、という指示に沿って確認しました。
**コードは変更していません**（直すべき失敗はコード側には無かった。下の「環境依存の 1 件」参照）。

## 1. 追加・変更したファイル

- 追加: `crates/app/src/pane_state.rs`（ペイン移動で状態を付け替える純ロジック＋テスト）
- 変更（共有ファイルに **`crates/app/src/shell/mod.rs`**）:
  - `shell/mod.rs`（**共有**）: `drop_on_section` で移動先へ各状態を付け替え、`first_frame` で初回を mark_saved
  - `main.rs`（`load_checked`、読めないレイアウトの通知配線）、`note_io.rs`（`Closed`・`unsaved_name`・`keep_copy`・`close`）、
    `sections.rs`（`move_pane` が `Option<u32>` を返す）、`store.rs`（`load_checked`、時刻付きバックアップ、5 世代保持）、
    `tree_model.rs`（`displaced`/`trashed`）
  - `shell/notes.rs`、`shell/saving.rs`、`shell/browser.rs`、`shell/file_tree/mod.rs`、`shell/file_tree/render.rs`、
    `shell/asset_library.rs`、`shell/clips.rs`、`shell/guide_view.rs`、`shell/posts.rs`、`shell/social.rs`、
    `shell/social_deck.rs`、`shell/storyboard.rs`
- `crates/app-core` は変更なし（形式や app-core を変える必要は無かった）。

## 2. ユーザーができるようになったこと（短いリスト）

- ペインを別セクションのチップへドラッグしても、ブラウザのタブ・ページ・開始 URL、Notes のタブと開いたノート（未保存テキスト込み）、
  メディア、ボード、SNS 列、ガイド、ポストがそのまま付いてくる（再読み込みされない）。
- 保存できないノート（ディスク上で変更・削除・保存失敗）を閉じても、本文が隣に `<名前> (unsaved 2026-12-03 1530).md` として残る。
  Log と通知で場所を言う。終了時は書き終わるまで待つ。同名は作らない（番号を足す）。
- 未保存のまま開いているノートがあるファイル/フォルダをゴミ箱へ移す前に、まず保存し、待つ。保存できなければゴミ箱へ移さず理由を通知する。
- ディスク上で変わったノートの再読み込み中に打った文字は、読み込み結果で上書きされない（「ディスク上で変更」バーになる）。
- 保存レイアウトが今読めない（他プロセスが掴んでいる・権限なし）ときは既定で起動し、その回は保存しない（本物を壊さない）。
  使えない/新しすぎるファイルのバックアップは時刻付きで、上書きせず、新しい 5 個を残す。
- レイアウトの開いていたノートは、フォルダが開けるまで待って復元し、存在確認は UI スレッド外で行う。起動フラグ（--developer 等）だけでは保存レイアウトを書き換えない。
- ツリーのコンテキストメニューは、右クリックした行に対して動く。その行が消えていれば何もせずそう言う。ディスク監視で選択が滑った行は、選び直すまで Rename/Duplicate/Trash を受けない。

## 3. 各項目の状態（brief の順）

1. **A2 ペイン移動で中身が付いてくる** — 済み。`Sections::move_pane` が新 id を返し、`drop_on_section` が
   `move_browsers/notes/storyboards/clips/asset_views/posts/guides/column_runs` で移す前に再キーする。純ロジックは
   `pane_state.rs` のテストと `sections.rs` の「返り値が着地点の id」テストで担保。
2. **A3 保存できないノートを閉じても本文を残す** — 済み。`NoteDoc::close_as` → writer の `close` が create-new で
   `unsaved_name` の新ファイルに書く（隣→フォルダ直下→アプリ領域の順、決して上書きしない）。Log＋通知、終了時は flush が待つ。
   名前・上書き禁止・バックアップ先・flush 待ちは `note_io.rs` のテスト群で担保。
3. **A4 ゴミ箱の前に開いているノートを保存** — 済み。`FileTreeEvent::Trashing` → `Shell::trash_when_saved` が待ってから
   `trash_saved`、失敗なら `trash_refused` で何も移さず通知。`notes.rs` の `save_first` が土台。
4. **A6 再読み込み中に打った文字を残す** — 済み。`applies_reload` と `loaded` が、編集があれば適用せず
   ChangedOnDisk/Missing の trouble にする。テスト `a_reload_does_not_replace_text_typed_while_it_was_read`。
5. **A8 今読めない状態ファイルを置き換えない** — 済み。`store::load_checked` が読み取りエラーで既定＋「保存しない」を返し、
   `main.rs` が saver 無しにする。バックアップは `state.json.<時刻>.bak`、重複は `_2`、新しい 5 個保持。
   `load_checked`／バックアップ名／共有違反（Windows ロック）／5 世代のテストあり。
6. **A9/A10 遅い/無いフォルダでも復元、起動フラグを保存しない** — 済み。フォルダが開けるまで `restore` を保持し、
   存在確認は `background_spawn` で UI 外。`first_frame` と `layout_unchanged` で起動フラグの保存を防ぐ。
7. **A13 コンテキストメニューはクリックした行に効く** — 済み。`run_on(command, path)` が選び直し、消えていれば何もせず通知。
   `tree_model` の `displaced`/`trashed` で、滑った選択を守る。`tree_model.rs` にテスト 3 本。

## 4. テスト結果と cargo check

**注（環境依存の 1 件）**: レーンの `TEMP`/`TMP` がこのワークツリー内（git リポジトリ内）を指すため、
`review_fixes::parent_rules_without_a_repository` だけが「上にリポジトリがある」と誤認して落ちます。
`TEMP`/`TMP` を OS のテンポラリ（リポジトリ外）にすると通り、コード側の不具合ではありません。
`crates/app` の外なので本レーンでは直せません。

`TEMP`/`TMP` をリポジトリ外にして回した結果（`pwsh tools/dev/check.ps1 -Lane fix2`）:

- `cargo test -p app-core`: src/lib.rs 204 passed / confinement 4 / listing 11 / notes_load 5 / notes_perf 1 /
  ops 14 / perf 2 / regressions 3 / review_fixes 20 / text_files 10 / watch 6 / doctests 0 — すべて ok
- `cargo test -p app`: 531 passed; 3 ignored — ok
- `cargo check -p app`: ok、warnings: 0（新規警告なし）

## 5. スクリーンショット

前のワーカーが撮った 6 枚（`.lane/shots/`）。今回の実行のモデルは画像入力に非対応のため、私は中身を目視できていません。
ファイル名と残っている検証用フォルダから、意図した場面は次のとおりです:

- `m-before.png` / `m-after.png` — 3 タブの Browser ペインを別セクションのチップへドラッグする前/後
- `c-conflict.png` / `c-closed.png` / `c-layout.png` — 未保存のまま外部からノートを書き換えて作った衝突、閉じた後の `(unsaved 2026-12-04 1848).md`
  （実体: `.lane/scratch/conflict/idea (unsaved 2026-12-04 1848).md` に `Mine typed in the app`、元 `idea.md` は `made outside the app` のまま）
- `t-refused.png` — 打ち込んだ直後にツリーからゴミ箱へ移そうとしたときの、保存してから移す／止める通知

画面で確認できなかったこと: 上記 6 場面の見た目そのもの（画像を読めないため）。指示どおり、今回の修正が画面確認を要するものでなかったので新規撮影はしていません。
テスト用ブラウザの残骸は無し（`No leftover test browsers.`）。

## 6. 弱い/未完成な点、止めた場所

- 画面の目視確認は前ワーカー分を引き継げていません（この実行では画像を読めない）。動作はテストで担保していますが、見た目の最終確認は coordinator 側でお願いします。
- 起動フラグ（A9/A10）と、ゴミ箱前保存（A4）の待ち合わせはウィンドウ依存のため、単体テストではなくロジックの読解と既存の保存テストで担保しています。
- レーンの `TEMP` がリポジトリ内にあることが原因の 1 テスト失敗は、app-core 側のテスト環境の前提によるもので、本レーン（crates/app のみ）では対処していません。
- どこも途中では止めていません。
