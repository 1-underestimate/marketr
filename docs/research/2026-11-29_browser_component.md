# ブラウザ部品（crates/web-pane）の報告（2026-11-29）

対象: `crates/web-pane`（ライブラリ `web_pane`）と、自走する例 `crates/web-pane/examples/browser.rs`。殻（`crates/app`）にはまだ組み込んでいない。前提は [2026-11-28_webview_spike.md](2026-11-28_webview_spike.md)。

この報告は 3 段でできている。最初の作成、別の担当のレビュー（**【訂正】**、**【追加】**）、レビュー指摘の修正（**【修正】**）。各段の中身は末尾の「レビューでの訂正」と「レビュー指摘への対応」にある。本文の表は修正後の状態を書いている。

## 結論

**条件付きで使える。** WebView2 のページを GPUI のペインに置き、ツールバー、プロファイル、隠す・戻す、オーバーレイ・ガード、設定までを 1 つの部品にまとめた。**【修正】** レビューで見つかった、ページから起こせる不具合 3 つとライフサイクルの不具合 4 つは、すべて直してシナリオで確かめた（「レビュー指摘への対応」）。13 のシナリオはすべて自分で終了し（終了コード 0、待ちのタイムアウト 0 件）、どのエラーの経路でも UI は止まらなかった。hold は人が操作するためのもので、ウィンドウを前面に出してフォーカスを取るため、作業中のマシンでは今回も動かしていない（**【訂正】** 最初の報告の hold の画像は `--hold 3` で、人の操作は入っていない）。

条件は 6 つ。

1. 殻は、ウィンドウごとに `WebLayer` を 1 つ作り、`layer.tracker()` を毎フレーム描かれる場所（ルート）に 1 回置く。これがないと、描かれなくなったページが自動では隠れず、描かれなくなったビューのメニューも閉じない。
2. ページに重なる GPUI のメニュー、ダイアログ、パレットは、すべて `layer.begin_overlay` / `end_overlay` を通す。gpui-kit が内部で開くポップアップ（ツールチップ、Select、Popover、タイトルバーの dropdown_menu）は通らないので、ラップするか、ページの近くでは使わない。
3. `BrowserView` を `AnyView::cached` の中に置かない（キャッシュされたフレームでは描画が走らず、隠されてしまう）。
4. Windows だけ。Windows 以外では純ロジックのモジュールだけが入る作りにしたが、macOS でのビルドは試していない。
5. ページにフォーカスがあるときのショートカット中継は、実際のキーで確かめていない（合成入力を禁止しているため）。`--scenario hold` で人が確かめる必要がある。
6. **【修正】** 残るものは 2 つ。どちらもこの部品の中では直せない。①lb-wry は作成の途中で 1 回、期限なしで同期の待ちをする（ソースで確認、再現はしていない）。この間は `create_timeout` も効かない。直すにはワークスペースのルートで lb-wry にパッチを当てる必要がある。②新しいページは一度 100% のズームで描かれ、そのあとサイトのズームに変わる。WebView2 がズームをページに渡すのが、ページの最初のスクリプトより後になるため（下の表の「ズーム」）。

## 試した環境

- Windows 11 Pro 10.0.26200、拡大率 100%、表示言語 en-GB。作業中のマシン。
- WebView2 Runtime 158.0.4370.45、gpui-kit 0.11.0、lb-wry 0.53.3、webview2-com 0.38.2。
- debug ビルド（ワークスペースの `opt-level = 1`）。ウィンドウ 1400×860。
- 撮影は、例の中から自分のウィンドウだけを `PrintWindow(PW_RENDERFULLCONTENT)` で撮った。マウスとキーの合成入力は一切送っていない。ログインも、Cookie バナーの承諾もしていない。

## できたこと

| 項目 | 結果 | 根拠 |
| --- | --- | --- |
| ページの表示 | example.com、wikipedia.org、excalidraw.com、x.com（ログイン前の画面）が出た | `docs/screenshots/2026-11-29_browser-basic.png`、`-overlay-restored.png`、`-hide-back.png` |
| 作成は最初のフレームの後、非同期 | lb-wry の非同期の作成（`build_as_child_async`）と、自前の環境作成（エラーも必ず返すハンドラ）を使った。**【修正】** 修正後の 13 シナリオでは、最初のフレームはプロセス開始から 510〜664 ms、新しいフォルダでの作成は 369〜604 ms（604 ms はモーダルを開いたまま作った回）、作成中の UI の最大停止は 70〜140 ms（140 ms はプロファイル 2 つを同時に作った回。10 ms ごとのタイマーの遅れで測った）。スパイクの同期作成は 425〜1708 ms 止まっていた。値は回ごとにばらつく（作業中のマシン）。最初の作成時とレビュー時の値は末尾の表 | `crates/web-pane/out/<シナリオ>/run.log` の `first frame` と `ui stall` 行 |
| 作成の失敗で止まらない | ①同じフォルダを別のプロキシで開く: 型付きのエラー `LaunchMismatch` が 45 ms で返る（作成は始めない）。**【修正】** 同じフォルダの別の書き方 5 つ（`\\?\C:\...`、末尾の `.`、末尾の空白、大文字、`\\localhost\C$\...`）も、`check_profile` と作成の両方で同じ `LaunchMismatch` になった（44〜90 ms）。②別のプロセスが同じフォルダを使用中: 95 ms でエラー、UI の最大停止 10.4 ms。③**【修正】** データフォルダの場所がファイル: WebView2 を起動する前に、44 ms で `ProfileError::DataDir` のエラー（以前は 30 秒のタイムアウトで、ブラウザのプロセスがアプリの終了後も残った）。全シナリオの後、例のフォルダを使う msedgewebview2 は 0 だった | `out/profiles/run.log`、`out/basic-share2/run.log`、`2026-11-29_browser-profiles.png`（右のペイン） |
| ツールバー | 戻る、進む、再読み込み／中止、アドレス欄（URL か検索か）、鍵／「Not secure」／「Local」、プロファイル名、Clip、メニュー。読み込み中は上端に動く線が出る。アイコンは部品の中の SVG なので、殻のアイコン集に依存しない。**【修正】** 鍵はスキームだけでなく証明書エラーも見る。証明書エラーのページ（wrong.host、expired、self-signed の各 badssl.com）では「Not secure」になり、example.com では鍵に戻った | `2026-11-29_browser-basic.png`、`-certerr.png`、`out/certerr/run.log` |
| 戻る・進む・再読み込み | API から example.com → wikipedia → 戻る → 進む → 再読み込みが通った | `out/nav/run.log` |
| http と https 以外を拒否 | 入力した `file:///C:/Windows/win.ini` と `javascript:alert(1)`、ページが自分で飛ぼうとした `mailto:` を拒否し、黄色い帯で理由を出した。**【追加】**（レビュー）302 のリダイレクトとページのスクリプトから 9 種類（`file:`、`data:`、`edge://`、`chrome://`、`about:config`、`view-source:`、`ms-settings:`、`javascript:`、`filesystem:`）と、同じオリジンの `blob:` を試した。開いたものは 0。ただし帯が出たのは、この部品の規則まで届いた `chrome:`、`ms-settings:`、`blob:`、`about:blank#blocked` だけ。残りは Chromium 自身が止め、帯は出ない（リダイレクトは `web error status 15` のエラーページ、スクリプトは何も起きない）。`javascript:` の URL はページの中で実行された（ページ自身の権限で、アプリには届かない） | `2026-11-29_browser-nav.png`、`out/review-hostile/run.log` |
| 新しいウィンドウ | クリックなしの `window.open` はポップアップとして拒否。ブロックを切ると同じビューで開いた。殻が新しいペインで開けるよう、`NewWindowAction::HostOpens` とイベントを用意した。**【修正】** URL なしの `window.open()`（WebView2 からは `about:blank`）は、どの設定でも開かない（`Refusal::BlankWindow`、帯を出す）。ブロックを切った状態で試し、ページは元のまま残った。300 回連続のポップアップは 300 件の拒否になり、そのあともビューが持つタスクは 3 つ（UI の最大停止 62.9 ms） | `out/nav/run.log` |
| ダウンロード | 既定は拒否。**【修正】**「フォルダへ保存」（`SaveInto`）は、保存先に同じ名前があれば `名前 (1).拡張子` にする（空のファイルを先に作って名前を押さえる）。保存するのは、ユーザーかホストが始めたもの（そのナビゲーションの `IsUserInitiated`）で、実行できる種類（`.exe` など約 60 種）でないものだけ。ページのスクリプトが始めたものと実行できる種類は「聞く」になる。相対パスの保存先は使わない（設定の読み込みで拒否に戻す）。ホストの答えの「保存」にも同じ規則を使う。結果: 既存の `victim.txt` はそのままで `victim (1).txt` に保存。スクリプトが始めた `notes.md` は「聞く」になり、`notes.md` は変わらず、ホストが保存と答えると `notes (1).md`。`setup.exe` は「聞く」になり、答えなしで 2 秒後に拒否（ファイルなし）。同じ名前を 2 回で `report.txt` と `report (1).txt`。名前の整形は WebView2 も先にしている（`..\..\escape.txt` → `escape.txt` など。レビューの観察） | `out/downloads/run.log`、`out/settings/run.log` |
| 権限 | 位置情報と通知の要求を既定で拒否。位置情報を「聞く」にすると、ホストに要求が届き、ホストの答え（拒否）が反映された。決定はプロファイルに保存しない。答えがないときの拒否は、待ち時間 2 秒で試して 2.0 秒後にページへ拒否が届いた（レビュー） | `out/settings/run.log`、`out/review-downloads/run.log` |
| プロファイルの分離 | A で設定した Cookie は A だけが送り、B は送らない。A の Cookie を消すと A も送らなくなった。B はそのまま | `2026-11-29_browser-profiles.png`、`out/profiles/run.log` |
| 言語 | プロファイルに `ja-JP` を指定。システムは en-GB だが、サーバーが受けた Accept-Language は `ja,en;q=0.9,en-GB;...` | `2026-11-29_browser-settings.png` |
| オーバーレイ: くり抜き | ビューのメニューを開くと、メニューの矩形だけページの窓から抜かれ、ページは表示されたまま（`page visible=true`）。**【修正】** メニューを開いたままビューが描かれなくなる（セクションの切り替え）と、そのフレームの後にメニューを閉じる。ビューが閉じられたときも閉じる。どちらも、ほかのビューの窓にリージョンは残らなかった | `2026-11-29_browser-overlay.png`、`-menu-section-switch.png`、`-menu-after-drop.png`、`out/menu/run.log` |
| オーバーレイ: スナップショット | パレット（モーダル）を開くと、2 枚のページが画像に替わって隠れ、暗い背景とパレットがページの上に出た。今回は 90 ms で隠れ、52 ms で戻った（以前は 137〜143 ms と 41〜54 ms）。**【修正】** モーダルを開いている間に足したビューは、作られて位置も合うが、モーダルを閉じるまで表示しない。画像は縮めずに等倍で左上に置くので、モーダル中にレイアウトが変わっても上下に帯は出ない（はみ出しは切れる） | `-overlay-modal.png`、`-overlay-restored.png`、`-modal-added-view.png`、`-modal-added-view-2.png`、`-modal-closed.png`、`out/modal/run.log` |
| 描かれなくなったら隠す | セクションを切り替えると、ホストは何も呼ばずに 46 ms で隠れた（40 ms 刻みで確認）。表示中のビューは 0 枚。戻すと 46 ms で表示 | `2026-11-29_browser-hide.png`、`-hide-back.png`、`out/hide/run.log` |
| 隠して一定時間で停止 | 2 秒に設定して、隠してから 2.0 秒で `TrySuspend` が true。戻したら再開した | `out/hide/run.log` |
| ページの領域は四角く内側に | 角の半径 10、枠 1 なら内側 4 px（`min_inset`）。ページの下には GPUI でページの背景色を塗る | 各スクリーンショット |
| 設定の適用 | 14 項目すべて、ランタイム 158 で WebView2 がエラーなく受けた（修正後の 13 シナリオで 29 回 × 14 = 406 件、エラー 0）。ダークモードと 125% ズームはページで確認した | `out/*/run.log` の `setting ... -> ok` |
| ズーム | 読み込みのたびに実際の値を読み、設定と違えば合わせ直す。**【修正】【訂正】** レビューの「ページは一度前のズームで描かれる」は本当だった。提案どおりナビゲーションの開始で合わせても、コミット直後（`ContentLoading`）にもう一度合わせても、別のサイトから移ったページの最初のスクリプトは `dpr=1` を見て、そのあと 1.5 への resize を受けた（再読み込みでは間に合った回が 4 回中 1 回）。`ContentLoading` の時点で WebView2 の `ZoomFactor` はすでに 1.5 で、再読み込みでも値は戻っていなかった。つまり「再読み込みでズームが 1.0 に戻る」という最初の報告は、値が戻るのではなく、ページへの反映が遅れる現象だった。ホストから直せないので、試した変更は戻した（開始で合わせると、離れる前のページが一瞬拡大縮小するため）。`RasterizationScale` で拡大する案は未検証 | `2026-11-29_browser-sitezoom.png`、`out/sitezoom/run.log`、`2026-11-29_browser-settings.png` の左のログ |
| クリップ | 選択文字列、タイトル、URL、プロファイル名を受け取った。日本語も通った。選択だけをページから読み、タイトルと URL は WebView2 の値を使う | `2026-11-29_browser-basic-clip.png` |
| IPC の露出 | ページからは `window.ipc` と `window.chrome.webview` が見える（wry が入れる）。`postMessage` は例外を出さない。この部品は受け手を一切登録せず、`IsWebMessageEnabled=false` も設定する | `out/basic/run.log` の `ipc probe` |
| **【修正】** ページの `window.close()` | ビューの最初のページが呼ぶと（wry がホストの窓を壊す）、ビューはネイティブの部分を捨てて `ViewState::Closed` になり、`BrowserEvent::Closed` を出し、ペインに「The page closed itself.」とボタンを出す（192 ms 後、窓の数 0）。アドレスを開くと新しく作り直す（402 ms で作成、example.com が出た）。`reopen()` でも作り直せる。履歴のあるページの `window.close()` は WebView2 が無視し、状態は Ready のまま | `2026-11-29_browser-close.png`、`-close-reopened.png`、`out/close/run.log` |
| **【修正】** 作成中に閉じる・打ち切る | 作成中のビューを閉じたとき（5 つの時点で試した）、作成が失敗したとき、タイムアウトしたときに、lb-wry が作りかけた非表示の窓（`WRY_WEBVIEW`）を消す。どの回も 50 ms 以内に窓の数が 0 になった。ふつうに閉じたビューも 0 | `out/lifecycle/run.log` |
| テスト | 45 本が通る（純ロジック 42 本、Windows だけのもの 3 本）。`cargo build`、`cargo test`、`cargo clippy --all-targets` の警告は 0 | — |

## できなかったこと、確かめていないこと

- **キーの中継の実地確認。** `AcceleratorKeyPressed` のハンドラは登録でき（エラーなし）、判定は純関数でテストした。実際にキーを押して、予約キーが GPUI のアクションになり、ほかのキーがページに届くかは未確認。
- **くり抜いた穴のクリック。** メニューの上のクリックが GPUI に届くか、メニューの外のページをクリックしたときメニューが閉じるかは未確認。後者は、クリックが WebView2 のプロセスに行くので閉じない見込み。
- **gpui-kit が内部で開くポップアップ。** ガードを通らない。ツールバーのボタンにツールチップを付けなかったのはこのため。
- **ユーザー操作のズームの記憶。** Ctrl+ホイールの変化を `ZoomFactorChanged` で拾って保存する作りにしたが、プログラムからズームを変えたときにこのイベントは来なかった。ユーザーの操作で来るかは未確認。
- **見た目で確かめていない設定。** ステータスバー、パスワード保存、自動入力、ピンチ、スワイプ、DevTools、トラッキング防止、SmartScreen、ミュート。API はエラーなく受けたが、効き目は見ていない。
- **カメラ、マイク、クリップボードの権限。** 試していない（位置情報と通知だけ）。
- **作成中の同期の待ち（残るリスク）。** lb-wry の `init_webview` は、wry の IPC スクリプト（`window.ipc`）の登録を `wait_for_async_operation` で同期に待つ（メッセージは回る）。この待ちには期限がなく、`create_timeout` もこの間は効かない（同じスレッドの同期の待ちの中にいるため）。ソースで確かめた。再現はしていない。直すには lb-wry にパッチを当てて登録を非同期にするしかなく、ワークスペースのルートの `Cargo.toml` に `[patch]` が要るので、この作業では直していない。`BrowserOptions::create_timeout` の説明に書いた。
- **【追加】残りの孤児プロセス。** 直したのは再現した経路（データフォルダの場所がファイル）だけ。ほかの理由で WebView2 の環境の作成が返らないままタイムアウトした場合に、起動したブラウザのプロセスを止める処理はない（自分のプロセスのものを確実に見分ける方法を持っていない）。
- **【追加】クリックで始まるダウンロード。** ナビゲーションを伴わないダウンロード（`download` 属性のリンクなど）は、ユーザーが始めたかどうかが分からないので、`SaveInto` でも「聞く」になる見込み。クリックが要るので試していない。ホスト（API）からのナビゲーションは WebView2 がユーザーの操作として扱い、保存された。
- **【追加】途中で切れたダウンロード。** 接続が途中で切れるダウンロードでは、WebView2 は 5 秒（前の回は 40 秒）たっても中断を知らせず、同じ URL のダウンロードをもう 1 回始めた（それは「聞く」になり、答えなしで拒否された）。先に作った空のファイルは、中断の通知で消すほか、ビューを閉じたときにも消す。今回は閉じたときに消えた。
- **【追加】証明書の警告を越えて進んだとき。** WebView2 のエラーページには「Advanced」がある。越えて進んだ場合に備え、証明書エラーが出たオリジンはビューを閉じるまで「Not secure」にする作りにしたが、進むにはクリックが要るので試していない。
- **レイアウト変更直後の 1 フレーム。** スパイクの K2 と同じ（古い内容が一瞬見える）。ページの下を背景色で塗る対策だけ。
- 拡大率 125% と 150%、モニタをまたぐ移動、macOS、ログイン後の動き、重いタイムラインを長時間動かしたときのメモリ。
- AltGr（Ctrl+Alt）を予約キーにすると、その組み合わせで打つ文字（例: ドイツ語配列の @）がページに届かなくなる。予約キーに Ctrl+Alt の組み合わせを使わないこと。Esc はページが使うので予約しない。

## 設定の一覧表

「いま」は今回実装したもの。「後で」は API はあるが未実装。

| 項目 | 使えるか | 使う API | いま実装したか |
| --- | --- | --- | --- |
| 既定のズーム | 可 | `Controller::SetZoomFactor` | いま（`default_zoom`。読み込みごとに実値と合わせる。新しいページは一度 100% で描かれる） |
| サイトごとのズーム | 可（表は自前） | 同上 + ホストごとの表 | いま（`site_zoom`、`remember_site_zoom`）。ユーザー操作での記憶は未確認 |
| Ctrl+ホイールのズーム | 可 | `Settings::IsZoomControlEnabled` | いま（`zoom_keys`） |
| パスワードの保存 | 可 | `Settings4::IsPasswordAutosaveEnabled` | いま（既定オフ） |
| 自動入力 | 可 | `Settings4::IsGeneralAutofillEnabled` | いま（既定オン） |
| DevTools | 可 | `Settings::AreDevToolsEnabled`、`OpenDevToolsWindow` | いま（既定オフ。オンならメニューに出る） |
| ステータスバー（リンク先の表示） | 可 | `Settings::IsStatusBarEnabled` | いま（既定オン） |
| ピンチズーム | 可 | `Settings5::IsPinchZoomEnabled` | いま |
| スワイプで戻る・進む | 可 | `Settings6::IsSwipeNavigationEnabled` | いま |
| ページの右クリックメニュー | 可 | `Settings::AreDefaultContextMenusEnabled` | いま |
| トラッキング防止の強さ | 可 | `Profile3::PreferredTrackingPreventionLevel` | いま（既定 Balanced） |
| SmartScreen | 可 | `Settings8::IsReputationCheckingRequired` | いま（既定オン。閲覧 URL が Microsoft に送られる） |
| ダウンロードの既定動作 | 可 | `DownloadStarting`（Cancel、ResultFilePath、Handled、Deferral）、`DownloadOperation::StateChanged` | いま（拒否／毎回聞く／指定フォルダに保存。既定は拒否。**【修正】** 指定フォルダに保存は既存のファイルを置き換えず、スクリプトが始めたものと実行できる種類は聞く） |
| 閲覧データの消去 | 可 | `Profile2::ClearBrowsingData` | いま（Cookie／キャッシュ／すべて） |
| データの場所の表示 | 可 | `Environment7::UserDataFolder` | いま（メニューと `data_folder()`） |
| 言語、Accept-Language | 可（プロファイルの起動時に固定） | `EnvironmentOptions::Language` | いま（`Profile.language`） |
| ダークモードの希望 | 可 | `Profile::PreferredColorScheme` | いま |
| ポップアップのブロック | 可（判定は自前） | `NewWindowRequested::IsUserInitiated` | いま（クリックなしは拒否。既定オン。URL なしは常に開かない） |
| 権限（カメラ、マイク、通知、位置、クリップボードなど） | 可 | `PermissionRequested` + Deferral、`Args3::SavesInProfile` | いま（既定はすべて拒否。種類ごとに「聞く」） |
| 検索エンジン | 可（自前） | — | いま（`search_template`、`{query}` 入り） |
| ホームページ | 可（自前） | — | いま（`home_page`） |
| ミュート | 可 | `ICoreWebView2_8::IsMuted` | いま |
| 固定プロキシ | 可（起動時に固定） | 起動引数 `--proxy-server` | いま（`Profile.proxy`、http と socks5。認証なし） |
| 外部アプリの起動（mailto: など） | 可 | `ICoreWebView2_18::LaunchingExternalUriScheme` | いま（常に拒否） |
| 隠したビューの停止 | 可 | `ICoreWebView2_3::TrySuspend` | いま（`suspend_after_secs`、既定 300 秒） |
| ページ内検索 | 可 | `ICoreWebView2Find`（Ctrl+F の組み込みバーもある） | 後で（組み込みの Ctrl+F は有効のまま） |
| 印刷、PDF 保存 | 可 | `ICoreWebView2_16::ShowPrintUI`、`PrintToPdf` | 後で |
| ファビコン | 可 | `ICoreWebView2_15::FaviconChanged`、`GetFavicon` | 後で（タブのアイコン用） |
| 自動再生 | 可（起動時の引数） | `--autoplay-policy` | 後で（Chromium の既定のまま） |
| スクロールバーの見た目 | 可（起動時） | `EnvironmentOptions4::ScrollBarStyle` | 後で |
| ゲスト（InPrivate） | 可 | `ControllerOptions::IsInPrivateModeEnabled` | 後で |
| 既定のダウンロード先 | 可 | `Profile::DefaultDownloadFolderPath` | 後で（今は「指定フォルダに保存」で代わりになる） |
| JavaScript のオフ | 可 | `Settings::IsScriptEnabled` | 後で |
| 証明書エラーの扱い | 可 | `ICoreWebView2_14::ServerCertificateErrorDetected` | **【修正】** 表示だけいま（イベントを見て「Not secure」にする。動作は既定のエラーページのまま。自動で許可はしない） |
| ベーシック認証 | 可 | `ICoreWebView2_10::BasicAuthenticationRequested` | 後で |
| ブラウザの組み込みショートカット | 可 | `Settings3::AreBrowserAcceleratorKeysEnabled` | 既定のまま（オン） |
| メモリの節約レベル | 可 | `ICoreWebView2_19::MemoryUsageTargetLevel` | 後で |
| 拡張機能 | 可 | `EnvironmentOptions6::AreBrowserExtensionsEnabled` | 使わない（オフで固定） |
| ユーザーエージェント | 技術的には可 | `Settings2::UserAgent` | 使わない（偽装しない方針） |
| 最小フォントサイズ、既定のフォント | 不可（API なし） | — | — |
| スペルチェックの切り替え | 不可（API なし） | — | — |
| サードパーティ Cookie だけの遮断、Do Not Track | 不可（個別の API なし。トラッキング防止の Strict が近い） | — | — |
| プロキシの認証 | 未確認（`ProxyEndpoint` に欄がない） | — | — |

`BrowserSettings` は serde で JSON にでき、欠けた項目は既定値で補い、壊れた値（範囲外のズーム、http(s) でない検索 URL やホームページ、**【修正】** 相対パスの保存先）は既定値に戻す。

## 殻に組み込むときの手順と注意

1. `crates/app/Cargo.toml` に `[target.'cfg(windows)'.dependencies] web-pane = { path = "../web-pane" }` を足す。ブラウザを使うコードは `#[cfg(windows)]` で囲む。
2. 起動時に `web_pane::init(cx)` を 1 回呼ぶ（ツールバーにフォーカスがあるときの Ctrl+L、F5、Alt+←/→）。
3. ウィンドウごとに `WebLayer::new()` を作り、殻のルートの `render` で `.child(layer.tracker())` を 1 回置く。
4. プロファイルのフォルダは殻が決める。たとえば `dirs::data_local_dir()` の下に、`branding.rs` の識別子とプロファイル名をつなげる。部品は製品名もフォルダも決めない。フォルダは部品が作成の前に作り、フォルダでなければすぐエラーにする。1 プロファイル = 1 フォルダ = ブラウザのプロセス群 1 組。プロキシや言語を変えるときは、そのプロファイルのビューをすべて閉じてから `release_profile` する（**【修正】** ビューが残っている間は false を返して何もしない。`profile_views` で数を見られる）。作る前に `check_profile` で衝突を確かめられる。
5. ペインごとに `cx.new(|cx| BrowserView::new(&layer, options, window, cx))`。`options.card_radius` と `card_border` はペインのカードに合わせ、`page_background` はテーマの地の色にする。ビューは最初に描かれたフレームの後で作られる（一度も描かれないペインは作られない）。
6. `cx.subscribe` で `BrowserEvent` を受ける。タブの名前は `TitleChanged`（または `title()`）。`Clipped` をボードのカードにする。`SettingsChanged` で設定を保存する。`NewWindowRequested`（`HostOpens` のとき）で新しいペインを開く。`DownloadRequested { Asking }` と `PermissionRequested { asking: true }` は殻のダイアログで聞き、`answer_download` / `answer_permission` で答える（答えなければ 60 秒で拒否）。**【修正】**「フォルダへ保存」の設定でも、スクリプトが始めたダウンロードと実行できる種類は `Asking` で届くので、殻は必ず聞くダイアログを持つ。`DownloadRequest.user_initiated` で出どころが分かる。`Closed`（ページが自分の窓を閉じた）では、ポップアップ用に開いたペインなら閉じ、そうでなければ `reopen` かアドレスの入力で作り直せる。`CertificateError` は記録用（表示はツールバーが出す）。
7. コマンド一覧のキー（Ctrl+Shift+P、Ctrl+W、Ctrl+Tab、Alt+1〜9 など）を、殻のキー割り当てと同じアクションで `BrowserOptions.reserved` に渡す。ページにフォーカスがあっても、そのアクションが殻に届く。
8. ページに重なる UI は全部ガードを通す。コマンドパレットとダイアログは `begin_overlay(OverlayKind::Modal, …)`。メニューは `begin_overlay(OverlayKind::Popup, None, …)` で始め、メニューの中の `canvas` の prepaint で `update_overlay(token, bounds)` を呼ぶ（同じフレームで穴が開く）。閉じたら必ず `end_overlay`。ダウンロードや権限を聞くダイアログもモーダルとして通す。モーダルの間に開いたペインは、モーダルを閉じるまで表示されない。
9. `BrowserView` を `.cached()` のビューに入れない。殻が意図して隠すときは `set_visible(false)`。
10. ブラウザ部品の中のメニューは、殻のポップアップと同じ見た目に後でそろえる。

## 人の手で確かめる必要があること

`cargo run -p web-pane --example browser -- --scenario hold --hold 120` を開き、左の手順どおりに操作する。結果は `crates/web-pane/out/hold/run.log` に出る。

1. ページをクリックしてから Ctrl+Shift+P: パレットがページの上に開く。もう一度で閉じる。
2. Ctrl+W、Ctrl+Tab: 左に `APP ACTION` が出て、ページには届かない。
3. Alt+2: 空のネイティブのセクションになり、ページが消える。Alt+1 で戻る。
4. Ctrl+L: アドレス欄にカーソルが移る。F5、Alt+←/→ がページで効く。
5. ページの入力欄に普通に文字を打つ: 届く。日本語入力（IME）も届く。
6. メニューを開いた状態で、メニューの項目をクリックする（穴の部分のクリックが GPUI に届くか）。ページ側をクリックしたときの挙動。
7. Ctrl+ホイールでズームし、別のページから戻ったときに、そのサイトのズームが残るか。
8. リンクにマウスを乗せたときのステータスバー、パスワード保存の確認、DevTools のウィンドウ。
9. **【追加】** 証明書エラーのページで「Advanced」から先に進んだとき、鍵が出ずに「Not secure」のままか。
10. **【追加】** `download` 属性のリンクをクリックしたダウンロードが、「フォルダへ保存」の設定でどうなるか（今の作りでは「聞く」になる見込み）。

## 再現手順

```
cd C:/Users/Spla2/minecraft_geek_hacking/GeekEd/AgentFarm/projects/Market-Editor
set CARGO_TARGET_DIR=target/web-pane
cargo build -p web-pane --examples
cargo test -p web-pane
target/web-pane/debug/examples/browser.exe --scenario basic      # 表示、作成時間、クリップ、IPC の見え方
target/web-pane/debug/examples/browser.exe --scenario nav        # 戻る・進む・再読み込み、拒否、ポップアップ、URL なしの window.open、300 回のポップアップ
target/web-pane/debug/examples/browser.exe --scenario profiles   # Cookie の分離、フォルダの衝突と別の書き方、ファイルのフォルダ、タイムアウトしても放さない
target/web-pane/debug/examples/browser.exe --scenario overlay    # くり抜きとスナップショット
target/web-pane/debug/examples/browser.exe --scenario hide       # セクション切り替えで隠す、停止、戻す
target/web-pane/debug/examples/browser.exe --scenario settings   # 設定、ダウンロード、権限、消去
target/web-pane/debug/examples/browser.exe --scenario downloads  # 既存ファイルを置き換えない、スクリプトと .exe は聞く、切れたダウンロード
target/web-pane/debug/examples/browser.exe --scenario modal      # モーダル中に足したビューは出ない、スナップショットは等倍
target/web-pane/debug/examples/browser.exe --scenario menu       # メニューを開いたまま切り替える・閉じる
target/web-pane/debug/examples/browser.exe --scenario close      # 最初のページの window.close() と作り直し
target/web-pane/debug/examples/browser.exe --scenario lifecycle  # 作成中に閉じる、タイムアウト、ふつうに閉じる（WRY_WEBVIEW の数）
target/web-pane/debug/examples/browser.exe --scenario certerr    # 証明書エラーの鍵（badssl.com に接続する）
target/web-pane/debug/examples/browser.exe --scenario sitezoom   # サイトのズームとページが見る dpr
target/web-pane/debug/examples/browser.exe --scenario hold --hold 120   # 人の手で試す（前面に出てフォーカスを取る）
# 2 つのプロセスで同じフォルダ（2 つ目がエラーで終わること）
browser.exe --scenario basic --profile-dir <フォルダ> --tag share1   # 先に起動
browser.exe --scenario basic --profile-dir <フォルダ> --tag share2   # 4 秒後に起動
```

修正後は 13 シナリオを撮影つきで一度ずつ動かし、最後のコードの変更（作成の締め切りを先に見る、証明書エラーのオリジンを覚える、エラー文）の後に、`--tag final` で全部をもう一度動かした（`out/<シナリオ>-final/`）。どれも終了コード 0、待ちのタイムアウト 0、設定のエラー 0 で、結果は本文と同じだった（違いは上のズームの再読み込みだけ）。

ログは `crates/web-pane/out/<シナリオ>[-<tag>]/run.log`（`out/` は Git の対象外）。行の形式は `[起動からの ms] [epoch ms] 内容`。画像は `docs/screenshots/2026-11-29_browser-<ラベル>.png`（`--tag` を付けた回は `out/` の中）。どのシナリオも 150 秒（hold は指定秒 + 60 秒）を超えると見張り役が終了させる。`windows <ラベル>` の行は、例の窓の中の `WRY_WEBVIEW` の数、表示、リージョンの有無（none は全体表示）を出す。

## 部品の中身

- 純ロジック（全 OS でビルド、テストあり）: `address.rs`（URL か検索か）、`policy.rs`（http/https だけ、ポップアップ、URL なしの窓、ダウンロードの計画と名前の予約、安全なファイル名、セキュリティ表示とその追跡 `PageSecurity`）、`keys.rs`（予約キーの解析と判定）、`lifecycle.rs`（表示の規則、停止の規則、内側の余白、窓のリージョン）、`profile.rs`（フォルダごとに起動引数は 1 つ。キーは呼び出し側が渡す）、`settings.rs`、`clip.rs`、`overlay.rs`。
- Windows だけ: `native.rs`（WebView2 の呼び出しとイベント、フォルダのファイル ID、作りかけの窓を消す `ContainerGuard`）、`registry.rs`（開いているプロファイルの一覧と、ビューごとの保持。GPUI のグローバル）、`layer.rs`（WebLayer、描かれなかったビューを隠し、そのメニューを閉じる見回り、ガード）、`element.rs`（位置合わせの要素）、`view.rs`（BrowserView とツールバー）、`icons.rs`。
- gpui-webview は使わず、lb-wry を直接使った。窓のリージョンを設定する場所を `NativeWeb::apply_region` の 1 か所にするため。
- 依存: `raw-window-handle` 0.6.2（MIT OR Apache-2.0 OR Zlib）、lb-wry 0.53.3（Apache-2.0 OR MIT）、webview2-com 0.38.2（MIT）、windows 0.61.3（MIT OR Apache-2.0）、serde、serde_json、url、futures、log、thiserror（いずれも MIT OR Apache-2.0）、例だけの png 0.18.1（MIT OR Apache-2.0）。**【修正】** 今回は `windows` のフィーチャー `Win32_Storage_FileSystem` を 1 つ足しただけで、クレートは増えていない（`Cargo.lock` は変わらない）。

## レビューでの訂正（2026-11-29）

別の担当が、報告、ソース、全ログ、引用した画像を確かめた。6 つの自走シナリオは `--tag rv` を付けて再実行した（`crates/web-pane/out/<シナリオ>-rv/`）。hold は窓を前面に出してフォーカスを取る作りなので、作業中のマシンでは実行していない。加えて、使い捨ての自走プローブ（`examples/review_probe.rs`、終わってから削除）で、悪意のあるページと異常系を試した。ログと画像は `crates/web-pane/out/review-*/`（Git の対象外）、要の 4 枚は `docs/screenshots/2026-11-29_browser-review-*.png` に写した（修正前の状態の記録として残す）。合成入力、ログイン、Cookie バナーの承諾はしていない。

レビューの指摘は 17 件（ページから起こせる不具合 3、ライフサイクルの不具合 4、ほかの不具合 2、リスク 2、隙間 1、報告の誤り 4、細かい点 2）。対応は次の節。レビュー時点の主な観察:

- ページのスクリプトだけで、「フォルダへ保存」の保存先にある `notes.md` が書き換わった（`out/review-downloads/run.log`）。
- URL なしの `window.open()` が `about:blank` として通り、`OpenHere` で今のページを置き換えた（`out/review-hostile/run.log`）。
- 最初のページの `window.close()` で、ペインが白いまま状態は `Ready`、イベントなし（`2026-11-29_browser-review-window-close.png`）。
- モーダルを開いてから 400 ms より後に作られたビューが、モーダルの上に出た（`2026-11-29_browser-review-modal-added-view.png`）。
- メニューを開いたビューが描かれなくなる・閉じられると、ほかのビューに穴が残った（`2026-11-29_browser-review-menu-hole-after-drop.png`）。
- データフォルダの場所がファイルのとき、30 秒のタイムアウトの後、msedgewebview2 のブラウザのプロセスがアプリの終了後も残った（作成者の回は 12 分以上、レビューの回は 3 分以上）。
- タイムアウトで、生きているビューがあるのにプロファイルを放した。フォルダの別の書き方で型付きのエラーをすり抜けた。作成中に閉じると非表示の窓が 1 つ残った。鍵がスキームだけで出た（`2026-11-29_browser-review-cert-error.png`）。

レビュー時点の再実行の値（修正前）:

| 項目 | 最初の報告 | レビューの再実行 | 修正後（今回） |
| --- | --- | --- | --- |
| 最初のフレーム（プロセス開始から） | 718〜994 ms | 507〜1008 ms | 510〜664 ms（13 シナリオ） |
| 新しいフォルダでの作成 | 549〜1429 ms | 395〜1673 ms | 369〜604 ms |
| 作成中の最大停止 | 131〜261 ms | 152〜299 ms | 70〜140 ms |
| モーダルで画像に替わる／戻る | 137〜143／41〜54 ms | 136／55 ms | 90／52 ms |
| セクション切り替えで隠れる／戻る | 44〜46／45〜47 ms | 45／115 ms（停止から戻した回） | 46／46 ms |
| `TrySuspend`（2 秒の設定） | 約 2 秒で true | 2.0 秒で true | 2.0 秒で true |
| 別のプロセスが使用中 | 148 ms（古いビルドのログ） | 83〜85 ms | 95 ms |
| データフォルダの場所がファイル | 3.1〜6.1 秒、1 回は 30 秒 | 30 秒（2 回中 2 回）、プロセスが残る | 44 ms でエラー、プロセスは起動しない |
| 設定 14 項目 | エラーなし | エラーなし（5 回 × 14） | エラーなし（29 回 × 14） |
| テストと警告 | 35 本、警告 0 | 35 本、警告 0 | 45 本、警告 0 |

**【訂正】**（レビュー）最初の報告の「別のプロセスが使用中: 148 ms」は、今のコードより前のビルドのログだった（エラー文が違う）。「フォルダがファイルで 3〜6 秒でエラー」は、前の回の残りのプロセスがフォルダを握っていたせいである可能性が高い（推測）。hold の画像は人の操作なしで撮った。

## レビュー指摘への対応（2026-11-29、修正）

指摘ごとに、まず実際に起きるかを確かめてから直した。全部が実在した。提案された直し方が効かなかったものは、そう書いた。

| # | 指摘 | 確かめたこと | 直したこと | 確かめ方（テスト・シナリオ）と結果 |
| --- | --- | --- | --- | --- |
| 1 | 「フォルダへ保存」が既存のファイルを黙って上書きする（スクリプトだけで起きる）。`.exe` も黙って保存。`SaveInto` に相対パスが通る | コードどおり。`download_target` は存在を見ず、WebView2 は指定の場所の既存ファイルを置き換える（レビューのログ） | 名前は `reserve_download_target` で空のファイルを `create_new` で作って押さえ、あれば `名前 (1).拡張子`（999 まで、`.tar.gz` は 1 つの拡張子として扱う）。`download_plan`: ナビゲーションの `IsUserInitiated` が true のものだけ保存、スクリプトが始めたもの・出どころの分からないもの・実行できる種類は「聞く」、相対パスは拒否。`sanitized()` で相対パスの `SaveInto` を既定（拒否）に戻す。ホストの答えにも同じ予約を使う。中断の通知か、ビューを閉じたときに、書かれなかった空のファイルを消す。`DownloadRequest.user_initiated` と `DownloadOutcome::Failed` を足した | テスト: `saving_needs_a_click_and_a_harmless_file`、`reserving_keeps_existing_files`、`candidates_never_reuse_a_name`、`download_folders_must_be_absolute`。シナリオ `downloads`: 上の表のとおり。`victim.txt` は `ORIGINAL USER FILE` のまま、`notes.md` は `USER NOTES` のまま |
| 2 | モーダルを開いた 400 ms より後に作ったビューがモーダルの上に出る | コードどおり。`cover_all` のタイマーの時点で登録済みのスロットしか覆わない | モーダル中に登録されたスロットは最初から覆う。`cover_all` は、表示中でないスロット（作成中、別のセクション）をすぐ覆う。覆われて画像がないときも位置合わせの要素は描き、作成と位置は続けて窓だけ隠す | シナリオ `modal`: モーダルの 1 秒後に足したビューも、表示中のビューの後で足したビューも `native_visible=false`、`WRY_WEBVIEW` は visible=false。閉じると 46〜48 ms で表示。`2026-11-29_browser-modal-added-view.png`、`-2.png`、`-modal-closed.png` |
| 3 | メニューを開いたままビューが描かれなくなる・閉じられると、ほかのビューに穴が残る | コードどおり。メニューのトークンを終える場所がなかった | トークンをスロットに置いた。ビュー全体が描かれたフレームを記録し、見回りで描かれなかったビューのメニューを終える。`BrowserView` の `Drop` でメニューを終え、ネイティブの部分もすぐ捨てる | シナリオ `menu`: 切り替え後 `menu open=false`、`open_holes=0`、B の窓は region=none。A を閉じた直後に窓は 1 つ（A の窓はすぐ消えた）、穴 0。`-menu-section-switch.png`、`-menu-after-drop.png` に穴はない |
| 4 | 最初のページの `window.close()` で、ビューが黙って死ぬ | lb-wry の `WindowCloseRequested` ハンドラが `DestroyWindow` するのをソースで確認。レビューのログどおり | 自分でも `WindowCloseRequested` を購読し、ネイティブの部分を捨てて `ViewState::Closed` と `BrowserEvent::Closed`。ペインに文とボタン。アドレスを開く・`reopen()` で作り直す | シナリオ `close`: 192 ms で `Closed`、窓 0、`load_url` で 402 ms 後に作成、表示。履歴ありは無視され Ready のまま。`-close.png`、`-close-reopened.png` |
| 5 | URL なしの `window.open()` が `about:blank` として通り、ページが消える | `screen_new_window("about:blank", …)` が Ok を返すのを確認 | 空と `about:blank` の新しいウィンドウは `Refusal::BlankWindow` で常に開かない（イベントは `NavigationRefused`） | テスト: `windows_without_an_address_never_open`（クリックの有無、ブロックの有無の 4 通り）。シナリオ `nav`: ブロックを切った状態で拒否され、ページは `blank popup test` のまま |
| 6 | タイムアウトで打ち切ると msedgewebview2 が残り、フォルダを握る | 再現条件（フォルダの場所がファイル）をレビューのログで確認 | 作成の前に `create_dir_all` し、フォルダでなければ WebView2 を起動せずに `ProfileError::DataDir` | シナリオ `profiles`: 44 ms でエラー。全シナリオの後、例のフォルダを使う msedgewebview2 は 0（`Get-CimInstance` で数えた）。ほかの理由のハングで残るプロセスは対処していない（上の「確かめていないこと」） |
| 7 | 報告の②148 ms は古いビルドのログ、③は残りのプロセスのせい | レビューの指摘どおり | 報告を直した | 今回の値: ②95 ms（`out/basic-share2/run.log`）、③44 ms |
| 8 | 数値の幅が狭すぎる。hold は人の操作なし | レビューの指摘どおり | 報告を直した。修正後の値を足した | 上の表 |
| 9 | 同じフォルダを別の書き方で渡すと `LaunchMismatch` をすり抜ける | 純関数で 4 つともすり抜けるのを確認 | 存在するフォルダはファイル ID（ボリュームのシリアル番号とファイル番号）で比べる。存在しないフォルダの `dir_key` も、`\\?\` と UNC の接頭辞、末尾の `.` と空白をそろえる。`ProfileTable` はキーを受け取る形にした | テスト: `every_spelling_of_a_folder_has_one_key`（実フォルダ。`\\localhost\C$\...` もこのマシンで開けて同じ ID）、`folder_spellings_are_one_folder`。シナリオ `profiles`: 5 つの書き方すべてで `check_profile` も作成も `LaunchMismatch`（44〜90 ms、UI の最大停止 8.6 ms） |
| 10 | 作成がタイムアウトすると、ほかのビューが生きていてもフォルダを放す | コードどおり | ビューごとにフォルダを保持（`ProfileHold`）。作成の失敗で放すのは、ブラウザ（環境）自体が答えなかったときで、ほかに保持するビューがないときだけ。`release_profile` はビューが残っていれば false。締め切りは作成より先に見る（同じ起床で両方終わっていたら締め切りを取る。最初は 1 ms の締め切りでも作成が勝つ回があった） | シナリオ `profiles`: A の 2 つ目のビューを 1 ms で打ち切った後、`is_profile_open=true`、ビュー 1、`check_profile(A + プロキシ)` は `LaunchMismatch`、`release_profile` は false、A は動いたまま |
| 11 | 鍵はスキームだけで決めている | コードどおり。レビューの画像どおり | `ServerCertificateErrorDetected`（動作は既定のまま）と `NavigationCompleted` の状態 1〜5 を `PageSecurity` で追い、証明書エラーなら「Not secure」。エラーの出たオリジンはビューの間ずっと「Not secure」 | テスト: `certificate_errors_follow_the_page`、`security_hint`。シナリオ `certerr`: wrong.host（状態 1）、expired（2）、self-signed（5）で `CertificateError`、example.com で `Secure`。`-certerr.png` に「Not secure」 |
| 12 | 作成中に閉じると非表示の `WRY_WEBVIEW` が 1 つ残る | lb-wry は窓を最初に作り、完成したビューからしか消さない（エラーで返るときも消さない）のをソースで確認 | `ContainerGuard`: 最初の poll で増えた `WRY_WEBVIEW` を覚え、ビューができなければ（失敗、打ち切り、破棄）消す | シナリオ `lifecycle`: 作成中に 5 回閉じて、閉じる前 1 → 50 ms 後 0。150 ms のタイムアウトでも 0 |
| 13 | lb-wry の作成中の同期の待ちに期限がない | ソースで確認（`init_webview` → `attach_ipc_handler` → `add_script_to_execute_on_document_created` → `wait_for_async_operation`）。再現はしていない | 直していない。lb-wry へのパッチはルートの `Cargo.toml` の `[patch]` が要り、この作業の範囲外。`create_timeout` の説明と、この報告に残るリスクとして書いた | — |
| 14 | 「拒否し、帯で理由を見せる」は全部の場合ではない | レビューの【追加】どおり | 本文の表はレビューの【追加】のまま（正しい） | — |
| 15 | 通知や拒否のたびに Task を積み、消さない | コードどおり | 通知のタイマーは 1 本（新しい通知で前のを取り消す）。拒否のタイマーは id ごとに持ち、答えたら消す。作成のタスクも 1 つ | シナリオ `nav`: 300 件の拒否の後 `tasks=3` |
| 16 | サイトごとのズームは読み込みの後に合わせる。スナップショットが縮んで帯が出る | ズーム: 本当。スナップショット: `img` の既定が contain だった | ズーム: 直せなかった。提案の NavigationStarting（と ContentLoading）で合わせても、ページの最初のスクリプトは `dpr=1` を見た（上の表の「ズーム」）。変更は戻した。スナップショット: PNG の大きさから等倍で左上に置き、はみ出しは切る | シナリオ `sitezoom`（変更を試した回を含めて 4 回）: 別のサイトから移ると、4 回とも `parse dpr=1 load dpr=1 resize dpr=1.5`。再読み込みは回によって違い、最初のスクリプトの時点で 1.5 だったのは 4 回中 1 回（最後の確認の回）。間に合うかどうかはタイミング次第。シナリオ `modal`: `-modal-added-view-2.png` の左のスナップショットに帯はない |
| 17 | `safe_file_name` が `CON .txt`、`COM¹.txt`、`CONIN$` を予約名として扱わない。例の文に製品名 | コードどおり | 予約名の判定を、末尾の空白とドット、上付きの数字、`CONIN$`・`CONOUT$` に広げ、`COM`・`LPT` の後ろは 1 文字だけ（以前は `COMA` も予約名扱い）。bidi と幅ゼロの文字も `_` に、`desktop.ini`・`autorun.inf` には `_` を付ける。**【追加】** 長い名前を 150 文字で切ると拡張子が落ちていたのを、拡張子を残すようにした（テストを書いていて見つけた）。例の文から製品名を外した | テスト: `device_names_are_renamed`、`file_names_stay_in_their_folder` |

公開 API の変更（殻はまだ使っていない）: `ViewState::Closed`、`BrowserEvent::Closed`、`BrowserEvent::CertificateError`、`BrowserView::reopen`、`BrowserView::security`、`Security::CertificateError`、`Refusal::BlankWindow`、`DownloadRequest.user_initiated`、`DownloadOutcome::Failed`、`ProfileError::DataDir`、`profile_views`、`release_profile` の戻り値（bool）、`ProfileTable` の各メソッドがキーを受け取る形、`security_of` の引数。

## ローカルのメディアを見せる施錠ビュー（2026-11-29 追加）

ユーザーのフォルダ 1 つの動画・音声・画像・PDF だけをペインで見せるための機能。ホストは `BrowserOptions::local` にフォルダと仮想ホスト名を渡し、`BrowserView::show_local("clips/day 1.mp4", cx)` で開く。殻（`crates/app`）には組み込んでいない（殻は新しい web-pane で `cargo check` が通ることだけ確かめた）。

### 結論

**使える。** 許可した 4 種類（動画、音声、画像、PDF）は WebView2 の組み込みのプレーヤーとビューアーで表示され、開いた時点では止まっていて音は出ない。html・svg・txt、フォルダの外へのパス、ほかのサイトは開かない。施錠したビューはネットワークから切り離してあり、試験用のスクリプトで http の要求 8 種類、WebSocket、WebRTC、ページの移動、フォームの送信を試しても、外には何も届かなかった（32 回中 32 回）。通常のビューからは、同じプロファイルでも仮想ホストに届かない。

条件は 4 つ。

1. **フォルダのファイルは、ビュー自身のオリジンからは読める。** 仮想ホストへの要求は WebResourceRequested を通らない（WebView2 が先に返す）ため、拡張子で絞れるのはトップレベルのナビゲーションだけ。試験用のスクリプトからは `/notes.txt` も `/page.html` も 200 で読めた。施錠したビューはページのスクリプトを動かさないので、表示したファイル自身が読むことはできない。ホストはユーザーのメディアのフォルダだけを渡すこと。
2. **ネットワークの切断は DevTools プロトコルに頼っている。** WebView2 の公開 API（`CallDevToolsProtocolMethod`）で `Network.emulateNetworkConditions`（offline）を送る。WebResourceRequested の 403 だけでは止まらなかったため（下の表）。将来のランタイムがこのメソッドを受けなくなったら、ビューは作成に失敗する（ネットワークにつながったまま表示はしない）。
3. **動画と音声の読み込みは `LoadingFinished { ok: false, error: None }` で終わる。** プレーヤーが文書の読み込みを引き取るため（WebView2 は取り消しとして報告し、この部品は 9・14 を誤りにしない）。ホストはこれを失敗として扱わないこと。
4. **`.mov` と `.aac` は許可していない。** 仮想ホストはこの 2 つの MIME タイプを Windows のレジストリから取り、このマシンでは `.mov` は登録なし（`application/octet-stream`）、`.aac` は `audio/vnd.dlna.adts` で、どちらもダウンロードになった（施錠したビューでは拒否）。マシンによって再生できたりできなかったりするので外した。`mkv` は再生できたので残した。

### 試した環境

- 前の節と同じマシン。WebView2 Runtime 158.0.4370.45、debug ビルド、ウィンドウ 1400×860。
- 試験用の媒体はシナリオが毎回作る（`crates/web-pane/out/media/media-files/`、Git の対象外）。WAV（440 Hz、振幅 0.1、と無音）、PNG、PDF 2 つはコードで、ほかは PATH にあった ffmpeg 8.1 で作った（testsrc の映像と sine の音）。`Dummy-project/` のファイルは使っていない（読みもしていない）。
- 施錠したビューは試験の間ずっと消音の設定にした（このマシンで音を出さないため）。`IsDocumentPlayingAudio` は消音でも再生中なら true を返すので、再生の有無はこれで見た。消音の設定を切った状態の確認には無音の WAV を使った。
- 合成入力は送っていない。再生ボタンは押していない（下の「確かめていないこと」）。

### できたこと

| 項目 | 結果 | 根拠 |
| --- | --- | --- |
| 動画の表示 | `clip.mp4` を開いて 42〜56 ms で読み込みが終わり、先頭のフレーム（数字の 0）とコントロール（0:00 / 0:06、再生ボタン）が出た。+0.3 秒と +1.2 秒で `paused: true, t: 0`、`IsDocumentPlayingAudio=false` | `docs/screenshots/2026-11-29_browser-media-video.png`、`out/media/run.log` の `VIDEO probe` |
| 再生が進むか | 試験用のフック（`run_script_for_test`）で `play()` を呼ぶと、1.5 秒後に `t: 1.44`、さらに 1 秒後に `t: 2.45`、`IsDocumentPlayingAudio=true`。画面の数字は 2 になった | `2026-11-29_browser-media-video-playing.png`、`VIDEO play()` の行 |
| 自動再生を止める | **【修正前】** 組み込みのプレーヤーは `autoplay` 付きで、WebView2 は許可を聞かずに音つきで再生した（動画は +1.2 秒で `t: 0.76`、WAV は +0.3 秒で `t: 0.27`、どちらも `IsDocumentPlayingAudio=true`、`PermissionRequested` は 0 件）。**【修正後】** 施錠したビューは、ナビゲーションの開始で WebView2 ごと消音し、完了で固定の短いスクリプトを `ExecuteScript` で流して全メディアを `pause()`（HTML の仕様で自動再生の権利も消える）、先頭に戻し、止まったのを確かめてから消音を設定の値に戻す。止められなければ消音のまま。動画と音声の 13 ファイル（10 種類の型）すべてで、開いた後 `paused: true, t: 0` | `out/media/run.log` の `page_muted=true`（`LoadingStarted` と `LoadingFinished` の時点）、`QUIET`（消音の設定を切った状態で、読み込み中は消音、`open_local` が戻った時点で解除済み、止まったまま） |
| 音声の表示 | `tone.wav` でコントロール（0:00 / 0:04）が出て、止まったまま | `2026-11-29_browser-media-audio.png`、`AUDIO probe` |
| 画像の表示 | `still.png` が等倍で出た | `2026-11-29_browser-media-image.png` |
| 日本語、空白、`#`、`%` の名前 | `テスト 動画 #1 100%.mp4` が `https://media.example/%E3%83%86...%20%231%20100%25.mp4` になって再生でき、タブの名前もファイル名になった | `2026-11-29_browser-media-name.png`、`NAME probe` |
| PDF | 組み込みのビューアーで表示された（ページのスクリプトは切ったまま） | `2026-11-29_browser-media-pdf.png` |
| 型ごとの再生 | 再生・表示できた: mp4、m4v、webm、mkv（H.264/AAC と VP9/Opus）、mp3、m4a、flac、ogg、opus、wav、png、jpg、gif、webp、bmp、avif、pdf。仮想ホストの MIME はレジストリではなく Chromium の表から来ていた（mkv はレジストリが `video/x-matroska`、実際は `video/matroska`）。mov と aac はダウンロードになったので外した | `FORMAT` の行。mov と aac は一時的に許可リストに戻して記録した `out/media-movaac/run.log`（`mime_type: "application/octet-stream"`、`"audio/vnd.dlna.adts"`、どちらも `Refused`、ページは前のファイルのまま） |
| html、svg、txt を開かない | `show_local`、`load_url`、ページのスクリプトからのナビゲーション（WebView2 の NavigationStarting を通る）のどれでも `NotMedia` で拒否、帯に理由。`page.html` の中のスクリプトがサーバーに送るはずの要求は 0 件 | `2026-11-29_browser-media-refused-html.png`、`REFUSED` |
| フォルダの外へのパス | `../outside/outside.png`、`..\outside\outside.png`、`C:\Windows\...`、`C:/...`、`\\localhost\C$\...`、`\\?\C:\...`、`/outside.png`、`still.png:hidden.png`、`still.png.`、`CON.mp4` を `show_local` が `BadPath` で拒否。符号化した `..%2F`、`..%5C`、`C%3A%5C` は `load_url` でもページのスクリプトのナビゲーションでも拒否。`%2e%2e/outside/outside.png` は URL の解析で `/outside/outside.png`（フォルダの中）になり、そのファイルはないので WebView2 のエラーページ | `2026-11-29_browser-media-refused-path.png`、`TRAVERSAL` |
| WebView2 自身の対応づけ | 同じホストへの要求はこの部品の網を通らないので、試験用のスクリプトから直接試した。`..%2F`、`..%5C`、`%2e%2e%5C`、二重符号化 `..%255C`、`%5C..%5C`、`C:%5C`、`C%3A%5C`、`%5C%5Clocalhost%5CC%24%5C` はすべて失敗（TypeError）。`/STILL.PNG`、`/still.png.`、`/still.png%20`、`/still.png::%24DATA` は同じファイルを返した（Windows の名前の正規化。フォルダの中） | `SAME HOST fetch results` |
| ほかのサイトを開かない | `load_url("https://example.com/")`、アドレスとして `www.wikipedia.org`、`http://media.example/...` を `OtherSite` で拒否。`navigate` は拒否したとき `AddressAction::Refuse` を返す | `2026-11-29_browser-media-refused-site.png`、`SITE` |
| 新しいウィンドウ、ダウンロード、権限 | `window.open` は `Local(NewWindow)` で拒否。`<a download>` のクリックは `DownloadRequested ... Refused`。権限は設定にかかわらず拒否、DevTools は常にオフ | `LEAK guard`、`DOWNLOAD guard`、テスト `locked_views_save_and_grant_nothing` |
| ページのスクリプトは動かない | 施錠したビューで、試験用のフックが足した `<script>` とインラインの `onerror` は実行されなかった。通常のビューでは同じ `<script>` が実行された | `SCRIPT OFF`、`SCRIPT ON in a normal view (control)` |
| 外に何も出ない | 下の表 | `out/mediablock-*/run.log`、`out/media/run.log` |
| 悪意のある PDF | 開いたときに `app.launchURL`、`this.submitForm`（JavaScript）と URI を実行するよう書いた PDF。サーバーへの要求 0、新しいウィンドウ 0、ナビゲーション 0（ネットワークを切る前の回でも 0） | `PDF hostile` |
| 別のビューから届かない | 通常のビューを、施錠したビューと**同じプロファイル**と別のプロファイルに 1 つずつ。どちらも `https://media.example/still.png` と `http://` で `web error status 13`（名前解決できない）。通常のページの fetch（cors と no-cors）と `<img>` も失敗。WebView2 の文書は「Service Worker では全ビューの対応づけを合算する」と書くので、同じプロファイルの通常のページの Service Worker からも試し、3 つとも TypeError。キャッシュからも返らなかった（仮想ホストの応答は `content-type` と `last-modified` だけで、`cache-control` はない） | `2026-11-29_browser-media-isolation.png`、`ISOLATION` |
| メモリ | 施錠したビュー 1 つ（専用のプロファイル）で動画を開いた状態: プロセス 7 つ、作業セット 390.6〜404.9 MB、プライベート 324.3〜340.3 MB（ログを読んだ 6 回）。内訳は最後の回で、ブラウザ 112.9／33.0 MB、GPU 127.7／252.6 MB、レンダラー 62.3／24.7 MB（作業セット／プライベート）。ネットワークを切る前後で差はない | `MEMORY` |
| 作成の時間 | 436〜560 ms（5 回）、最後の回は 1128 ms。作成中の UI の最大停止 27.7〜166.1 ms | `locked view created`、`ui stall` |
| 回帰 | `basic`、`nav`、`settings`、`downloads` を `--tag regress`、`basic`、`nav` を `--tag final` で再実行。どれも終了コード 0、待ちのタイムアウト 0、設定のエラー 0、結果は前の節と同じ。実行の後、例のフォルダを使う msedgewebview2 は 0 | `out/<シナリオ>-regress/`、`-final/` |
| テスト | 52 本が通る（追加 7 本）。`cargo build --examples`、`cargo clippy --all-targets` の警告 0 | — |

### 外に出るかの試験

施錠したビューはページのスクリプトを動かさないので、この試験は「スクリプトの動くものが表示されてしまったら」の想定で、試験用のフック（`ExecuteScript`）から流した。宛先はテストサーバー（127.0.0.1）で、届いた要求をメソッドつきで記録し、同じ番号の UDP ポートで WebRTC の STUN を数えた。同じスクリプトを通常のビューで流すと、http の 8 種類と WebSocket がすべて届き、UDP も 4 個届く（対照）。

| 守り | fetch、XHR | img、CSS、iframe、prefetch、EventSource、beacon | WebSocket | WebRTC（UDP） | トップレベル（location、form）、window.open |
| --- | --- | --- | --- | --- | --- |
| WebResourceRequested の 403 だけ（36 ラウンド） | 36 回とも止まった | 25 ラウンドで一部が届いた（本物の GET と、本文つきの POST）。ハンドラーが 403 を設定して成功を返した要求まで届いた回がある（`out/diag-t1.txt`） | 36 回とも届いた（イベント自体が来ない） | 届いた（`media` の回で 4 個） | 拒否（ナビゲーションの規則） |
| 上に加えて DevTools の offline（30 ラウンド＋`media` 2 回） | 止まった | 0 件 | 0 件 | 0 個（UDP を数えた 20 回） | 拒否 |

- 403 の網は二重目として残した。止めた要求は `BrowserEvent::RequestBlocked` で知らせる。
- 403 が効いたり効かなかったりする理由は分からない。ハンドラーは毎回同じに動いていた。
- 試しに `Network.setBlockedURLs`（`ws://*`、`wss://*`）も使ったが、WebSocket は止まらなかったので外した。その回で img なども届いたのは、後で分かったとおり 403 の網がもともと不安定だったため。
- offline の指定はビューの DevTools セッションにつき、ナビゲーションをまたいで続いた（6 ファイルを順に開いても 0 件）。DevTools のウィンドウにはスロットリングの選択があり、offline を外せるので、施錠したビューでは DevTools を常にオフにした。

### 型を絞る理由（スクリプトの動く型を入れない）

フォルダのファイルはビューのオリジン（`https://<host>`）から読めるので、そのオリジンでスクリプトが動くと、フォルダの全ファイルを読める。だからスクリプトの動く型は 1 つも開かない。

- `html`、`htm`（`xhtml`、`shtml`、`mht`、`mhtml` も）: 文書そのものがスクリプトを持てる。
- `svg`、`svgz`: トップレベルで開くと SVG 文書になり、`<script>` とイベント属性が動く（`<img>` の中なら動かないが、ここではトップレベルで開く）。
- `xml`、`xsl`、`xslt`: XSLT で HTML に変わり、スクリプトを持てる。XHTML の名前空間の要素も動く。
- `js`、`mjs`、`wasm`: トップレベルではテキストとして表示されるだけだが、ほかの文書から読み込まれて動く側なので入れない。
- `txt`、`md`、`json` などのテキスト: スクリプトは動かないが、メディアのプレビューの目的に入らないので入れていない。
- 加えて、拡張子だけに頼らない: 施錠したビューはページのスクリプトを切り（`with_javascript_disabled`）、許可した型が何らかの理由で HTML として返っても動かない。

### 公開 API

```rust
// crates/web-pane/src/local.rs（全 OS、純ロジック）
pub struct LocalFolder { pub host: String, pub folder: PathBuf }
impl LocalFolder {
    pub fn new(host: impl Into<String>, folder: impl Into<PathBuf>) -> Self;
    pub fn validate(&self) -> Result<(), LocalFolderError>;          // 予約 TLD、絶対パス、259 文字以内、フォルダがある
    pub fn url_of(&self, relative_path: &str) -> Result<String, LocalRefusal>;
}
pub enum LocalFolderError { BadHost(String), RelativeFolder(PathBuf), TooLong(PathBuf), NotAFolder(PathBuf) }
pub enum LocalRefusal { NoFolder, OtherSite, BadPath, NotMedia(String), NewWindow }
pub enum MediaKind { Video, Audio, Image, Pdf }
pub fn local_url(host: &str, relative_path: &str) -> Result<String, LocalRefusal>;   // パスから URL
pub fn check_local_url(host: &str, url: &str) -> Result<MediaKind, LocalRefusal>;    // 施錠したビューが開いてよいか
pub fn check_local_navigation(host: &str, url: &str) -> Result<(), LocalRefusal>;    // 上 + about:blank
pub fn file_name_of(host: &str, url: &str) -> Option<String>;
pub fn media_kind(file_name: &str) -> Option<MediaKind>;
pub fn extension(file_name: &str) -> String;
pub fn valid_host(host: &str) -> bool;
pub const VIDEO_TYPES, AUDIO_TYPES, IMAGE_TYPES, DOCUMENT_TYPES, RESERVED_TLDS: &[&str];

// Windows
BrowserOptions { pub local: Option<LocalFolder>, .. }                  // 既定 None
BrowserView::show_local(&mut self, relative_path: &str, cx) -> Result<String, Refusal>
BrowserView::local_folder(&self) -> Option<&LocalFolder>
BrowserView::is_playing_audio(&self) -> Option<bool>
BrowserView::is_muted(&self) -> Option<bool>
#[doc(hidden)] BrowserView::run_script_for_test(&self, script: &str) -> Option<oneshot::Receiver<Result<String, String>>>
BrowserEvent::RequestBlocked { url: String, reason: Refusal }
Refusal::Local(LocalRefusal)
```

ほかの変化: 施錠したビューの `security()` は `Local`。`navigate` は施錠したビューが拒否したとき `AddressAction::Refuse` を返す（以前は解析の結果を返した）。施錠したビューは、動画と音声にタイトルがないので、新しい文書に移ったときにファイル名をタイトルにする。依存のクレートとフィーチャーは増やしていない。

### 殻に組み込むときの注意

1. 仮想ホストはフォルダごとに別の名前にする（`media.example` など、`.example`／`.test`／`.invalid` で終わる小文字の名前でないと作成が失敗する）。WebView2 の文書どおり、同じブラウザの中で同じ名前を別のフォルダに使わない。
2. プロファイルは通常のブラウザと同じでもよかった（同じプロファイルの通常のビューから届かないのを確かめた）。分けるとプロセス一式（上のメモリ）が増える。
3. `show_toolbar: false` にして、ファイルの一覧から `show_local` を呼ぶ。`NavigationRefused` で拒否の理由が来る。`LoadingFinished { ok: false, error: None }` は失敗ではない。
4. 作成が `could not cut the network of the local view` で失敗したら、プレビューを出さない（ランタイムが DevTools プロトコルの offline を受けなかった）。

### 確かめていないこと

- **人の手で再生ボタンを押すこと。** 合成入力を使わないため、`play()` は試験用のフックからだけ（ユーザーの操作なし）。消音は `open_local` が戻る時点で解除されているので、押せば音が出る見込み。人の手で確かめる必要がある。
- 大きいファイル、長い動画、シーク、4K。WebView2 の文書は「仮想ホストのメディアの読み込みは遅いことがある」と書いている。試したのは 6 秒・640×360 の動画と小さい画像だけ（読み込みの終わりまで 42〜96 ms）。ユーザーの動画は使っていない。
- PDF のビューアーのボタン（保存はダウンロードとして拒否される見込み、印刷）、PDF の中のリンク、右クリックメニュー（「名前を付けて動画を保存」「新しいタブで開く」「ピクチャー イン ピクチャー」）。クリックが要る。
- WebResourceRequested の 403 が不安定な理由。WebView2 158 以外のランタイム。ほかのマシンのレジストリでの MIME タイプ（mov と aac を外した理由）。
- 同じプロファイルに施錠したビューを複数置いたとき、別のフォルダと別のホスト名で互いに届かないか。
- DNS の先読み（スクリプトがないので起きない見込み、測っていない）。

### 再現手順

```
cd C:/Users/Spla2/minecraft_geek_hacking/GeekEd/AgentFarm/projects/Market-Editor
export CARGO_TARGET_DIR=target/web-pane        # cmd なら set CARGO_TARGET_DIR=target/web-pane
cargo build -p web-pane --examples
cargo test -p web-pane
target/web-pane/debug/examples/browser.exe --scenario media        # 媒体を作り、表示、自動再生、拒否、外への送信、分離、メモリ。約 60 秒
target/web-pane/debug/examples/browser.exe --scenario mediablock   # 外への送信の試験を 6 ファイルで続けて。約 40 秒
```

ffmpeg が PATH にないと、WAV、PNG、PDF だけで動く。ログは `crates/web-pane/out/media/run.log` と `out/mediablock[-<tag>]/run.log`。画像は `docs/screenshots/2026-11-29_browser-media-<ラベル>.png`（`video`、`video-playing`、`audio`、`image`、`name`、`pdf`、`refused-html`、`refused-path`、`refused-site`、`isolation`。どれも生成した試験の媒体だけが写る）。試験のログの行の意味: `page_muted` はイベントが来た時点で WebView2 が消音していたか、`LEAK guard` は 403 で止めた要求と拒否、`server got` はテストサーバーに届いた要求。
