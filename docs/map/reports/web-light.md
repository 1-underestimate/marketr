# レーン web-light の報告（2026-12-04）

隠れているページの WebView2 に、隠した瞬間に「メモリを低く」（`MemoryUsageTargetLevel` = LOW）を頼み、表示に戻すときは描く前に通常へ戻すようにした。停止（`TrySuspend`）は今のまま。断られたら、あきらめずに間をあけて試し直す。停止と拒否は Log パネルに 1 行ずつ、サイト名だけで書く。測るためのスクリプト `tools/dev/web-memory.ps1` を足した。

## 数字（同じ場面を変更前と変更後で 1 回ずつ）

場面: 自分のコピー（`--fresh`、スクラッチの `--folder`、`.lane/tmp` の `-Temp`、exe 名を `wl-before.exe` / `wl-after.exe` に変えて区別）。Story セクションの Browser ペインにタブ 3 枚。YouTube のトップ（表示）、TikTok の explore（隠す）、X の公開ポスト `x.com/jack/status/20`（隠す）。ログインなし。数字は `web-memory.ps1` で 10 秒ごとに取ったもの（単位 MB、そのコピーの msedgewebview2 だけ。どちらも 9 プロセス）。

| 時点 | 変更前 WS / private WS / private bytes | 変更後 WS / private WS / private bytes |
| --- | --- | --- |
| 読み込み直後（3 枚読み込み、2 枚を隠して 7〜15 秒） | 1,192 / 590 / 757 | 775 / 407 / 731 |
| 隠して 1 分 | 1,143 / 546 / 714 | 787 / 408 / 730 |
| 停止の時間（Browser タブは 300 秒）を過ぎた後 | 669 / 257 / 698 | 548 / 215 / 686 |
| 戻した後（TikTok のタブを表示） | 864 / 407 / 729（7 秒後） | 687 / 338 / 790（3 秒後）、628 / 280 / 687（14 秒後） |

- private WS はタスクマネージャーの「メモリ」の列と同じもの。隠して 1 分の時点で、WS が 356 MB（31%）、private WS が 138 MB（25%）減った。今までは 5 分たって停止するまで減らなかった分が、隠した直後に減る。renderer だけで見ると、WS 706 → 361、private WS 413 → 275。
- private bytes（確保済みのメモリ）は、LOW でも停止でもほとんど変わらない（どちらの回も 686〜790）。LOW と停止は、メモリを RAM の外（スタンバイやページファイル）へ出すだけで、解放はしない。本当に減らすにはページを閉じるしかない（下の「次に軽くするなら」）。
- アプリ本体は、変更前 WS 80 / private bytes 84、変更後 WS 91〜92 / private bytes 84。WS の差はコードの差ではなく、その時の空きメモリの差と見ている（下の注意）。
- 注意: 別のレーンのビルドが同時に走っていて、空きメモリは 0.4〜3.5 GB の間で動いた。WS は空きが少ないと Windows に削られるので揺れる。private bytes は揺れにくい。各 1 回の計測。
- 元データ: `.lane/scratch/scene-before/memory.txt`、`.lane/scratch/scene-after/memory.txt`（種類ごとの内訳つき）。手順の時刻は同じフォルダの `steps.txt`。場面のスクリプトは `.lane/scratch/scene.ps1`。

## 停止が断られる頻度と理由

このマシン（WebView2 158.0.4370.45）では、一度も断られなかった。

- アプリの場面: 隠した 2 枚とも 1 回目で停止（Log に x.com と tiktok.com の 2 行）。
- example の `light` 場面（`cargo run -p web-pane --example browser -- --scenario light`、記録は `crates/web-pane/out/light/run.log`）: 静かなページ 3/3、音を鳴らしているページ（ビューを消音）2/2、音を鳴らしているページ（消音しない。30 Hz、-54 dBFS で人には聞こえない音）1/1。すべて 1 回目で停止した。`IsDocumentPlayingAudio` が true のままでも断られなかった。
- このため、断られたときの試し直しは、実機ではまだ一度も走っていない。単体テストだけで確かめた。Microsoft の説明では、断る条件は Edge のスリープタブの条件による（WebRTC などが当たるはず。試していない）。

## 隠れたタブやカラムで音が鳴っているとき（今の動きで、変えていない）

1. 隠した直後から停止の時間まで（タブは 300 秒、SNS カラムは 30 秒）は鳴り続ける。メモリ LOW でも止まらない（隠して LOW の間も再生位置が進んだ）。
2. 停止の時間がくると、WebView2 は音を理由に断らずに停止する。音はそこで止まる（再生位置が止まり、`IsDocumentPlayingAudio` が false になる）。
3. ページを表示に戻しても再生は再開しない（`paused` が true のまま）。ユーザーがもう一度再生を押す必要がある。

つまり、隠したタブで音楽を流していると 5 分で止まる。これを変えるかどうかは決めていない。

## 1. 足したファイル、変えたファイル

- 追加: `tools/dev/web-memory.ps1`（`-SelfTest` でコマンドラインの読み取りを試す）、`crates/app/src/page_rest.rs`（Log の 1 行を作る純ロジックとテスト）。
- 変更（web-pane）:
  - `src/lifecycle.rs`: `Rest`（隠した時刻、LOW、停止を頼んだか、連続の拒否回数、次に試す時刻）、`Ask`、`retry_after`、テスト 4 本。
  - `src/layer.rs`: `Slot` の `hidden_since` と `suspended` を `rest: Cell<Rest>` に置き換えた。`sync` と `maybe_suspend` がこれを使う。`suspend_refused` と `wake_after` を足した。
  - `src/native.rs`: `set_memory_low` と `is_memory_low` の 2 つだけ（`resume` の後ろ）。並べ替えはしていない。
  - `src/view.rs`: `Suspended` の受け口（1 行）、`set_visible`（2 行）、問い合わせ 3 つ（`is_memory_low`、`suspend_refusals`、`next_suspend_try`）。`use` の行には触れていない。
  - `examples/browser.rs` に `light` の場面、`examples/support/mod.rs` に `/light` のページ。
- 変更（app）: `src/shell/browser.rs`（`on_browser_event` に `Suspended` の腕を 1 つ）、`src/main.rs`（`mod page_rest;` の 1 行）。
- rules の「共有ファイル」（panes.rs、ui.rs、commands.rs、views.rs、shell/mod.rs、shell/tiles.rs、app-core の lib.rs）には触れていない。

## 2. ユーザーにとって変わること

- 見えていないページ（別のタブ、別のセクション、隠したカラム）が、隠した直後から使う RAM が減る。
- 停止が断られても、あきらめずに後で試し直す（間隔は停止の時間、その 2 倍、4 倍……、上限は 10 分）。
- Log パネルに「A hidden page (tiktok.com) was suspended to free its memory.」、断られたときは「… was not suspended: it is playing sound. Its memory target stays low; trying again in 30 s.」と出る。アドレスはサイト名だけ。ステータスバーには出さない。
- 表示中のページは何も変わらない。戻るときの速さも変わらない（下）。

## 3. brief で決まっていなかったこと（各 1 行）

- Microsoft の説明は「`TrySuspend`/`Resume` と `MemoryUsageTargetLevel` は混ぜないほうがよい」と言っている。brief は両方を求めている。順番は「LOW → TrySuspend（自分でも LOW にする）→ Resume（自分で通常に戻す）→ 通常（何もしない）」で、停止中には設定しない（停止中の設定は WebView2 が無視する）。害は見えず、効果は測れた。続けるかは持ち主かまとめ役の判断に任せる。
- 停止を切っている（`suspend_after_secs` = 0）ページも LOW にする。LOW ではスクリプトが止まらないので。
- モーダル（パレットなど）の画像で一時的に隠れたページは LOW にしない。すぐ戻るので、戻りで RAM へ読み戻す手間を避ける。
- モーダルが閉じたときにまだ描かれていないページ、作られたまま一度も表示されなかったページも休ませる（前は止まらないままだった）。
- ホストが `set_visible(false)` で隠したビューにも停止のタイマーを付けた（前は付いていなかった）。
- Log は Info。ファイルのプレビューは「A hidden file preview」、サイトのないページは「A hidden page」と書く。
- 測定用のコピーは exe 名を変えて区別した（他のレーンのコピーも `app.exe` のため）。`web-memory.ps1` は、exe 名が 1 つのプロセスに決まらないときは止まって `-Id` を求める。
- 参考にしたもの: Edge のスリープタブと Chrome のタブのフリーズ・破棄（次の候補の考え方）。コードは写していない。

## 4. テスト

- `pwsh tools/dev/check.ps1 -Lane web-light`: app-core の全結果行 ok（lib 204 passed ほか）、`[src\main.rs] test result: ok. 500 passed; 0 failed; 3 ignored`、`cargo check -p app` ok、warnings: 0。
- `cargo test -p web-pane`: `test result: ok. 63 passed; 0 failed`。新しいテストは `lifecycle::tests::a_hidden_page_rests_and_comes_back`、`a_refused_suspend_is_tried_again_later`、`retries_wait_longer_up_to_a_limit`、`a_modal_snapshot_keeps_the_page_awake`。
- `cargo test -p app page_rest`: 3 passed。
- `pwsh tools/dev/web-memory.ps1 -SelfTest`: 11 項目すべて ok（自分のコピーの 2 つのプロファイルと各種プロセス、クラッシュレポーターは見つかる。持ち主の app-live、同じ exe 名の別のコピー、別のアプリ、Edge 本体は数えない）。

## 5. 画面と example で見たこと（スクリーンショット 4 枚）

- `.lane/shots/explore-layout.png`: 変更前のコピーで、座標を取るための配置。
- `.lane/shots/before-scene.png`: 変更前のコピー。3 枚が読み込まれ、YouTube を表示。
- `.lane/shots/after-back.png`: 変更後のコピー。5.5 分隠した（LOW のあと停止）TikTok のタブに戻ったところ。ページは出ていて、アドレスもそのまま。
- `.lane/shots/after-log.png`: Log パネルに 2 行「A hidden page (x.com) was suspended to free its memory.」「A hidden page (tiktok.com) …」。
- example の `light`（同じライフサイクルのコードで、スクリプトで状態を作って読む）: 隠して 100 ms で `memory_low=true`、表示に戻すと `false`。戻りは表示まで 43〜47 ms、最初のアニメーションフレームまで 44〜47 ms（停止のあと 3 回、LOW だけ 3 回、音のあと 2 回）。2026-11-28 のスパイクでは 47〜50 ms だったので、速さは今までどおり。スクロール位置（1234）、途中まで入れた文字（「half-typ」、キャレット 8）、止めた動画（0.92 秒、readyState 4）、ページの印（再読み込みすると変わる値）は、戻った 5 回ともそのままだった。
- 片付け: 自分のコピーは 0 個、そのコピーの msedgewebview2 も 0 個、`stop-test-browsers.ps1` は `No leftover test browsers.`。使い捨てのプロファイル（`.lane/tmp/before`、`after`、example の profiles）は消した。

## 6. 弱いところ、確かめていないこと

- 拒否の経路と、拒否の Log の行は、実機で一度も出ていない（単体テストだけ）。
- アプリの中では、スクロール、入力途中の文字、止めた動画は確かめていない（送ったクリックやキーはページに届かない）。example で確かめた。
- 音はスピーカーで聞いていない。440 Hz は消音のビューで鳴らし、消音しない回は 30 Hz・-54 dBFS にした。持ち主のマシンで音を出さないため。
- `ICoreWebView2_19` のない古い WebView2 では、呼び出しが失敗し debug のログだけ残るはず（このマシンは 158 で試せない）。
- SNS カラム（30 秒）はアプリでは測っていない（ログインが要るサイトのため）。コードの経路はタブと同じ。
- 計測は各 1 回で、ほかのビルドによるメモリの圧迫がかかっていた。長時間、タブが多いときは見ていない。
- 測ったコピーは、最後の見た目だけの手直し（browser.rs の書き方、view.rs のコメント）の前のビルド。動きは同じ。

## 次に軽くするなら（それぞれユーザーが払うもの）

1. 長く隠れたページを閉じる（たとえば 30 分）。アドレスとタイトルだけ残し、表示するときに読み直す。private bytes（重いページで 1 枚 130〜250 MB）とプロセスが本当に減る。払うもの: 戻るときの読み込み（1〜3 秒）。スクロール、入力途中の文字、動画の位置は消える（戻す工夫をしない限り）。サイトによってはログインや同意をもう一度求める。
2. 生きているページの数に上限を付け、古いものから閉じる。メモリに天井ができる。払うもの: 1 と同じことが一番古いページに起きる。
3. Browser タブの停止を 300 秒から 60 秒にする。払うもの: 裏で流している音楽や動画が早く止まり、戻っても止まったまま。チャットの通知などのタイマーも早く止まる。LOW で RAM はもう大きく減っているので、得は小さい。
4. WebView2 のプロセスを減らす起動オプション（renderer の数の上限など）。払うもの: 1 枚が落ちると同じプロセスのページも落ちる。サイト同士の隔離が弱くなる。
5. Developer mode にページごとのメモリを出す。それだけでは軽くならないが、何が重いかを持ち主が見て選べる。払うものは画面の場所だけ。
