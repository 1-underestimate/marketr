# WebView スパイク（使い捨て）

GPUI（gpui-kit 0.11）のタイル分割ペインに、WebView2 のページを埋め込めるかを確かめるための試作です。本体の `crates/app` とは独立した cargo プロジェクトで、`Cargo.toml` に空の `[workspace]` があるため、本体のワークスペースには入りません。ビルド結果は `./target` に出ます。

結果の報告: [../../docs/research/2026-11-28_webview_spike.md](../../docs/research/2026-11-28_webview_spike.md)

## 依存

- `gpui-kit = "0.11"`（バックエンドは既定の gpui-pre）
- `gpui-webview = "0.11"`（中身は wry のフォーク `lb-wry 0.53.3`）
- `webview2-com 0.38`、`windows 0.61`（wry が包んでいない WebView2 API と Win32 呼び出し用）
- 実行には WebView2 ランタイムが必要です（Windows 11 には最初から入っています）。

## ビルド

```
cd spikes/webview
cargo build --release
```

初回は GPUI をゼロからビルドするため、10 分ほどかかります（この環境では 9 分 15 秒）。

## 実行

どのシナリオも、タイマーで自動的に進み、終わると自分で終了します。マウスやキーの合成入力は送りません。

```
target/release/webview-spike.exe --scenario <name> [--dcomp-on] [--tag <t>] [--hold <秒>]
```

ログは `out/<name>[-<tag>]/run.log`、画像は同じフォルダに出ます。`out/` と `target/` は `.gitignore` で除外しています。

| シナリオ | 見るもの | 所要 |
| --- | --- | --- |
| `embed` | K1・K9・K10。ネイティブのペイン 1 枚と、公開ページ 4 枚（既定は example.com、excalidraw.com、x.com、tiktok.com）。`--urls a,b,c,d` で差し替え | 約 17 秒 |
| `layout` | K2・K5。プローブページ 2 枚で、分割比、ペインの追加と削除、サイドバー、ウィンドウサイズを変え、毎回連続キャプチャして位置ずれを測る。最後に分割のドラッグとウィンドウのドラッグを再現 | 約 35 秒 |
| `drag` | 分割のドラッグだけ。全フレームを `out/drag/burst/` に保存 | 約 8 秒 |
| `transient` | K2・K4（レビューで追加）。分割比とサイドバーを変えた直後のフレームを、PrintWindow と画面（BitBlt）の両方で連続して撮る。変更から 0〜40 ms の決まった遅れでも 1 枚ずつ撮る（`out/transient/delay/`）。くり抜きメニューを開いた直後も同じように撮る。ウィンドウはその間ずっと最前面になる | 約 30 秒 |
| `sections` | K3。セクション切り替え（hide しない場合とする場合）、隠したページのタイマー、`TrySuspend`、メモリ目標の Low | 約 21 秒 |
| `overlay` | K4。ポップアップメニュー、ダイアログ、通知を Web ペインに重ねる。回避策（隠す、スナップショット、リージョンのくり抜き、別ウィンドウ）も順に試す | 約 22 秒 |
| `cutout` | リージョンのくり抜きだけ（最前面化をしない短い版） | 約 7 秒 |
| `popup` | 別ウィンドウ（`WindowKind::PopUp`）のメニューだけ | 約 6 秒 |
| `isolation` | K6・K7。プロファイル A/B/C（C はローカルのプロキシ経由）、localStorage と Cookie の分離、リモートページからの IPC、JS の結果取得 | 約 16 秒 |
| `proxyclash` | 同じデータフォルダに別のプロキシで WebView を作ると固まるかどうか。20 秒で見張り役がプロセスを終了する（終了コード 3） | 約 25 秒 |
| `focus` | K8。`webview.focus()` と `focus_parent()` の前後で、Win32 のフォーカスがどこにあるかを記録 | 約 7 秒 |
| `startup` | K9。`--web 0` か `--web 4`。`--defer` を付けると、最初のフレームの後に WebView を作る | 約 12 秒 |
| `manual` | `embed` と同じ配置のまま 1 時間開いておく（手で触る確認用） | 手で閉じる |

オプション:

- `--dcomp-on`: `GPUI_DISABLE_DIRECT_COMPOSITION` を設定しません（GPUI の既定の描画経路）。付けないときは、gpui-webview の例に合わせて、この環境変数を `true` にします。
- `--tag <t>`: 出力フォルダを `out/<name>-<t>` に分けます。
- `--hold <秒>`: シナリオの後、その秒数だけ開いたままにします。たとえば `--scenario focus --hold 60` で開き、ページをクリックして `Ctrl+Shift+P` を押すと、どちらに届いたか（`gpui key_down` / `gpui action` / `accelerator`）がログに出ます。

## 測り方

- 画面は、アプリの中から `PrintWindow(PW_RENDERFULLCONTENT)` で自分のウィンドウだけを撮ります。ほかのウィンドウに隠れていても撮れます。重なりの検証が必要な場面だけ、ウィンドウを一時的に最前面にして、画面から `BitBlt` で撮ります（`*-screen.png`）。両者が一致することは `embed` と `layout` で確認しました。
- プローブページ（`spike://localhost/probe`、Windows では `http://spike.localhost/probe`）は、自分のビューポートの縁に 4px のマゼンタの枠を描きます。アプリはその外側に 2px の緑の枠を描き、WebView2 の背景色を黄色にします。キャプチャの中央の行と列を走査して、ページの縁がペインの縁と一致しているか、古いフレームが見えていないかを判定します。
- ページは resize と visibilitychange を `window.ipc` でアプリに送り、`Date.now()` で時刻を付けます。アプリのログも同じ壁時計の時刻を持つので、遅れを引き算で出せます。
- プロセス数とメモリは、自分のプロセスとその子孫（WebView2 のブラウザ、レンダラー、GPU など）を Toolhelp で集計します。WS の合計は共有ページを重複して数えるので、Private の合計を主に見ます。

## 注意

- ログインはしません。Cookie のバナーも押しません。公開ページを開くだけです。
- `isolation` と `proxyclash` は、`out/<name>/profiles/` を毎回消してから作り直します。
- コードの中に製品名は書いていません。
