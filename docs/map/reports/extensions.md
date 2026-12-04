# レーン extensions の報告（2026-12-04）

## 持ち主が X Score を使う手順

1. Settings（歯車、または Ctrl+,）で Developer mode を ON にする（既存の注意を読んで Turn On）。
2. Settings のいちばん下に出る Extensions の `Add Folder...` を押す。最初の 1 つの前だけ、拡張機能が何をできるかの注意が出る。`Choose a Folder...` で進む。
3. フォルダの選択で `C:\Users\Spla2\OneDrive\BACKUP\Downloads\x-score-extension-master` を選ぶ（外側でも内側でもよい。外側を選ぶと、manifest.json がある内側が登録される）。
4. 行に `Takes effect after restart` と出る（起動時の SNS の列で、ブラウザが拡張なしで始まっているため）。アプリを閉じて開き直す。
5. 次の起動から、X の列と Browser のタブで X Score が動く。設定は行の `Open` で、X Score のポップアップが小さな窓で開く。

誰もまだ見ていないもの: ログインした X のタイムラインに付くバッジ、フィルターで投稿が隠れること（「読み込まない」と「折りたたむ」の両方）、network.js がタイムラインの通信を書き換えること、SNS の列（Social セクション）の中での X Score。どれも同じプロファイルなので動くはずだが、確かめたのはログインなしの投稿ページだけ。

## 1. 足したファイルと変えたファイル

足したもの（新しいファイル）:
- `crates/web-pane/src/extension.rs` … 純ロジック。manifest の読み取りと検査（名前・版・popup・options・minimum_chrome_version）、エラーの言葉、拡張ページの URL と、それを開いてよいビューの判定、ライブの変更の計画（`plan_live`）、テスト 14 本。
- `crates/web-pane/src/ext_native.rs` … WebView2 の呼び出し（AddBrowserExtension、GetBrowserExtensions、Enable、Remove）。起動時の読み込みと、動いている間の変更。
- `crates/app/src/extensions.rs` … 一覧のモデル（重複の拒否、保存する形、行が何と言うか、パスの中略、内側のフォルダを探す）、テスト 10 本。
- `crates/app/src/shell/extensions.rs` … Settings の Extensions グループ、追加・切り替え・削除・Reload Pages・Open、ブラウザへの伝達。
- `crates/app/src/shell/extension_page.rs` … 拡張のポップアップを出す小さな窓（Windows のみ）。

変えたもの（★は共有ファイル）:
- `crates/web-pane/src/profile.rs` … `Profile.extensions`（起動時に固定の設定。違う値で同じフォルダを開くと既存の LaunchMismatch で拒否）、`ProfileTable::launch_of`、テスト。
- `crates/web-pane/src/native.rs` … 環境の作成で `AreBrowserExtensionsEnabled` を launch から設定（今まで false 固定）。ビューごとの「開いてよい拡張」(`extension_scope`)、`NativeWeb::extension_profile`。
- `crates/web-pane/src/registry.rs` … プロファイルごとの拡張の状態（望む一覧、最初の読み込み、変更の順番待ち、最後の報告）。公開関数 `set_profile_extensions`、`profile_runs_extensions`、`extension_report`。
- `crates/web-pane/src/view.rs` … `BrowserOptions.extension_page`、`BrowserEvent::ExtensionsLoaded`。拡張を動かすプロファイルでは、最初のページを開く前に拡張の読み込みを待つ（最長 15 秒）。ローカルファイル用（施錠）のビューは、拡張を動かすプロファイルでは作らない。
- `crates/web-pane/src/lib.rs` … モジュールと公開名の追加のみ。
- ★`crates/app/src/shell/mod.rs` … モジュール宣言 2 行、`Shell.extensions` の欄、Layout の分解に 1 語、起動時に `init_extensions`。
- ★`crates/app/src/ui.rs` … 「Extensions」の定数ブロックを 1 つ（`EXTRACT_LIST_ICON` の後）。`SETTINGS_CHROME_HEIGHT` もそこ。
- ★`crates/app/src/persist.rs` … `extensions` キーの追加（SavedState、Layout、LayoutView、capture、parse）とテスト 2 本。空のときは書かない。
- `crates/app/src/shell/browser.rs` … 閲覧用プロファイルを作る所を `browsing_profile()` に置き換え（拡張の設定を付けるため）、アクセサ 3 つ、`ExtensionsLoaded` の受け取り 1 行。
- `crates/app/src/shell/settings.rs` … Extensions グループを 1 行で差し込み。設定の中身を窓の高さでスクロールさせた（`.id().max_h().overflow_y_scroll()`。一覧が伸びると下が切れたため）。開くときにフォルダを再検査。
- `crates/app/src/shell/developer.rs` … OFF にしたときの言葉（拡張が動いていたら止めたと言う）、ON/OFF をブラウザに伝える 1 行。
- `crates/app/src/shell/saving.rs`、`crates/app/src/store.rs`（テストの LayoutView に 1 欄）、`crates/app/src/main.rs`（`mod extensions;` と `--extension` の処理 1 行）、`crates/app/src/start.rs`（`--extension <folder>`、繰り返し可、テスト）。

## 2. ユーザーができるようになったこと

- Developer mode の中で、自分の展開済み拡張フォルダを足す（最初の 1 つの前に注意を確認）。同じフォルダの二重登録は文で断る。
- 一覧で、名前・版・フォルダ（中略）・状態を見る。状態は本当のことだけ: Running / Off / Takes effect after restart / Loads with the first page / Applying... / Not loaded（理由の文つき）/ The folder is missing。
- スイッチで止める・動かす（拡張の設定は残る）。`Remove` で一覧から外す（フォルダは消さない。ブラウザからは外れ、拡張の保存データも消える）。
- ブラウザが拡張つきで動いている間は、足す・切り替える・外すがその場で効く。開いているページには `Reload Pages` で反映。
- `Open` で拡張のポップアップ（無ければ options ページ）を小さな窓で開き、設定を変える。両方ある拡張には `Options` も出る。
- Developer mode を OFF にすると、動いている拡張はその場で全部止まり、一覧は残る。次の起動からは拡張なしでブラウザが始まる。
- 壊れたフォルダ・消えたフォルダがあってもアプリは普通に起動し、行に理由が出る。WebView2 が古すぎるとき（拡張の機能が無い、または manifest の minimum_chrome_version より古い）は、そう言う。

## 3. 指示書が決めていなかったこと（1 行ずつ）

- ブラウザを拡張つきで始めるのは「Developer mode が ON で、一覧に 1 つ以上あるとき」。Developer mode だけでは付けない。
- 起動時は、一覧の検査を通ったフォルダを毎回すべて Add し直す（ID を知るため、ファイルを読み直すため）。OFF のものは Add してから止める（設定を残すため）。Add し直しても chrome.storage は残ることを確かめた。
- プロファイルに入っているが一覧に無い拡張（外したもの、消えたフォルダのもの）は、起動時に「止める」だけで消さない。
- 再起動のボタンは出さない。同じフォルダを違う設定で開き直すには、古いブラウザのプロセスが終わるのを待つ必要があり、安全に作れないと判断した。一覧は「閉じて開き直す」と言う。
- ポップアップは Browser のタブではなく、同じプロファイルの小さな窓（440×640）にした。ペインを乱さず、ポップアップの大きさに近いため。同じページの窓は 1 つ（もう一度押すと前に出る）。
- 注意は「一覧が空のときに Add を押したら毎回」出す（見たかどうかは保存しない）。
- 外側のフォルダを選んだとき、manifest.json を持つ子が 1 つだけならそれを登録する（ZIP を展開すると二重になることが多い。持ち主のフォルダもそう）。
- `--extension <folder>` は、その起動だけ Developer mode を ON にする（パネルは開かない）。行に「For this run only」と出て、保存されない。保存済みの一覧にあるフォルダは変えない。
- 保存ファイルで `on` が欠けた項目は OFF として読む。
- manifest の popup/options が素直な相対パスでないときは `Open` を出さない（押しても何も起きないボタンを作らない）。
- ほかのアプリからのアイデア: Chrome の「パッケージ化されていない拡張機能を読み込む」と、Zed の「ユーザーが入れたものを呼ぶだけ」の考え方。コードの流用は無し（2026-11-29 の wip/extensions は読んで学んだだけ。HRESULT の対応、予約名 `_`、組み込み拡張の ID、ページ URL の検査は書き直した）。

WebView2 158 で分かったこと（decisions に残す価値あり）:
- 一度 Enable(false) した拡張を AddBrowserExtension し直すと、返ってくる IsEnabled は true なのに実際は止まったまま（GetBrowserExtensions では false）。そのため、Add の後に必ず一覧を読み直し、違えば Enable し、もう一度読んだ状態を報告にしている。これを直す前は、テスト拡張が「Running」と表示されながら動いていなかった。
- Remove すると拡張の chrome.storage も消える。Add し直し・Enable の切り替えでは残る。
- MAIN ワールドの content script（X Score の network.js）も動く。ポップアップのページは、その拡張だけを許したビューに `chrome-extension://<id>/popup.html` を開けば動き、chrome.storage は content script と共有される。

## 4. テスト

- `cargo test -p app-core`: `test result: ok. 204 passed; 0 failed`
- `cargo test -p app`: `test result: ok. 463 passed; 0 failed; 3 ignored`（拡張関係 17 本を含む）
- `cargo check -p app`: 警告 0（`tools/dev/check.ps1 -Lane extensions` の summary で warnings: 0）
- `cargo test -p web-pane --lib`: `test result: ok. 72 passed; 0 failed`。`cargo check -p web-pane --all-targets` も警告なし。

テストの中身: フォルダの検査（無い、ファイル、manifest 無し、壊れた JSON、UTF-8 でない、予約名、名前の変な文字・制御文字・方向制御・長すぎ、ローカライズ名）、同じフォルダの二重登録（綴り違いも）、保存一覧の往復、v0.3.50 の保存ファイル（キー無し）がそのまま読めて書き戻しても新キーが出ない、知らないキーを無視する（古い版の読み方）、Developer mode OFF のときは何も動かさない、行の状態、ライブの変更計画、`--extension` の読み取り。

## 5. 画面の確認（`.lane/shots/`、すべて `--fresh`、スクラッチの `--folder`、自分の `-Temp`、同時に 1 つ）

1. `1-notice.png` … Developer mode ON、一覧が空で Add Folder を押したときの注意。
2. `2-list.png` … 3 フォルダ: Lane Test Mark（Running）、X Score（Running）、壊れた manifest のフォルダ（Not loaded と JSON の理由）。
3. `3-mark-after-popup.png` … テスト拡張の印が example.com に出ている。ポップアップで選んだ青になっている。
4. `4-open-popup.png` … `Open` で開いたテスト拡張のポップアップ窓。Blue を押して保存した直後。
5. `5-xscore-on-x.png` … ログインなしの `https://x.com/jack/status/20`。元の投稿に X Score のバッジ「X 225.19」、返信にも「X 0.03」。下の帯はテスト拡張の報告: バッジ 4 個、X Score の CSS が効いている、X Score の MAIN ワールドの script が XHR を包んでいる（true）。
6. `6-xscore-popup-kept.png` … X Score のポップアップで「非表示の方法」を「読み込まない」に変え、窓を閉じて開き直したところ。変えた値が残っている（既定は「折りたたむ」）。
7. `7-light-switched-off.png` … ライトのテーマ。Lane Test Mark をその場で OFF にした後: Off になり、`Reload Pages` が出る。
8. `8-restart.png` … 拡張なしで始まった起動中に、本物のフォルダ選択（持ち主のフォルダ）で X Score を足したところ: 行と下に `Takes effect after restart`。

ほかに画面で確かめたこと（`.lane/scratch/explore/` の調査用の画像。調査で 32 枚撮った。上限の 8 枚は最終の組として守ったが、調査の分は超えている）: OFF → Reload Pages でページから印が消える、Remove で行が消えブラウザからも外れる（次の起動でテスト拡張の保存データが初期値に戻った）、Developer mode OFF の通知とグループが消えること、拡張のファイルを書き換えても次の起動で新しい内容が動くこと。フォルダ選択の画面を撮った 2 枚は、持ち主のフォルダ名が写っていたので消した。

画面で確かめていないもの: SNS の列での X Score、保存した一覧での通常の起動（`--fresh` しか使っていない。保存はテストのみ）、WebView2 が古い機械での表示、minimum_chrome_version による拒否、ポップアップが自分で `window.close()` したときに窓が閉じること、ポップアップのリンクが Browser のタブで開くこと。

## 6. 弱いところ・残り

- 拡張が自分で窓を開く場合（`chrome.windows.create`、`openOptionsPage`）の扱いは作っていない。古い作業では、その窓がアプリ終了後もブラウザを生かし続けた。X Score はしない。
- 拡張の service worker が始めるダウンロードは、アプリのダウンロード規則（既定で拒否）を通らず、WebView2 が既定のフォルダに保存する（古い作業の記録）。X Score は downloads 権限を持たない。必要なら、拡張つきのプロファイルの既定ダウンロード先を決める。
- 再起動はユーザーの手で。アプリ内で安全に再起動する方法（古いブラウザプロセスの終了を待つ）は未実装。
- 一覧で外した拡張は、ブラウザが拡張なしで動いていた間に外した場合、プロファイルに「止めた状態」で残る（保存データも残る）。害は無いが消えはしない。
- 最初の 1 回目、テスト拡張の印が 2 回数えられたことがあった（初回インストール時だけ。原因は追っていない）。
- `cargo test -p web-pane` の拡張関係のテストは純ロジックのみ。WebView2 を呼ぶ部分は画面での確認だけ。
- 調査用の `drive.ps1`（`.lane/scratch/`）は post.ps1 に、別窓の撮影・別窓のページへのクリック・自分のフォルダ選択への入力（WM_SETTEXT と IDOK）を足したもの。リポジトリには入れていない。
