# はじめる

[English](getting-started.md) | **日本語**

ソースからビルドして起動し、最初のメモとクリップを作るまで。

[ドキュメントの目次](../README.ja.md) ・ 次: [使い方](usage.ja.md)

## 要るもの

| もの | 補足 |
|---|---|
| Windows 10 / 11（64 ビット） | ほかの OS では確かめていない。ブラウザ、SNS の列、動画・音声・PDF の表示は Windows でだけ動く |
| Rust | [rustup](https://rustup.rs/) で入れる。edition 2024 を使うので 1.85 以降（開発は 1.98 で確かめている）。Windows では、rustup が案内する Visual Studio の C++ ビルドツールも要る |
| WebView2 ランタイム | Browser と SNS の列が使う。Windows 11 には最初から入っている。Windows 10 でページが出ないときは、Microsoft の配布ページから入れる |
| Git | ソースを取るため |

Node.js は、アプリには要りません（試し用のフォルダを作るスクリプトと、ウェブサイトの道具だけが使います）。

## ビルドと起動

```powershell
git clone https://github.com/1-underestimate/marketr.git
cd marketr
cargo run -p app
```

- 初回のビルドは数分かかります（描画の土台の GPUI を作るため）。2 回目からは速くなります。
- 速い実行ファイルが要るときは `cargo run -p app --release`。
- 版は、ステータスバーの右と、Help → About に出ます。

### 試し用のフォルダで開く

中身の入った画面をすぐ見たいときは、試し用のフォルダを作って開きます（このドキュメントの写真のフォルダです）。

```powershell
node site/tools/shots/make-ws.mjs $env:TEMP\Sample-project
cargo run -p app -- --fresh --section 2 --folder $env:TEMP\Sample-project --open-file notes/Hooks.md
```

- `--fresh` は、保存した並びを読まず、保存もしません。試すだけのときに付けます。
- `--section 2` は、Story セクションで開きます。付けないと最初に Social セクションが出て、SNS の 3 サイトを読み込みます。
- スクリプトは、空でないフォルダには書きません（`--force` を付けたときだけ、中身を消して作り直します）。

## 最初の 5 分

### 1. フォルダを開く

<kbd>Ctrl</kbd>+<kbd>O</kbd>、または左のツリーの「Open Folder」。新しい空のフォルダでも、いま使っている Obsidian の保管庫でも開けます。アプリが `.obsidian` を書き換えることはありません。

開いたフォルダは覚えていて、次の起動でも同じフォルダが開きます。

### 2. メモを書く

<kbd>Ctrl</kbd>+<kbd>N</kbd> で新しいメモ（`Untitled.md`）ができて、そのまま打てます。打ち終えて 0.8 秒で自動保存されます。

ほかのメモへは `[[メモの名前]]` と書くとつながります。まだ無い名前なら、プレビューでクリックしたときに作られます。編集とプレビューは <kbd>Ctrl</kbd>+<kbd>E</kbd> で切り替えます。

### 3. ページを見て、クリップする

<kbd>Ctrl</kbd>+<kbd>6</kbd> で Browser を開き、アドレス欄に URL か検索語を入れます。残したい文章を選んで、ツールバーの **Clip**（<kbd>Ctrl</kbd>+<kbd>D</kbd>）を押すと、選んだ文章とページへのリンクが `clips/2026-12-03 ページのタイトル.md` というメモになります。

クリップはふつうのメモなので、検索にもグラフにも出て、`[[...]]` でつなげます。

### 4. 絵コンテを描く

<kbd>Ctrl</kbd>+<kbd>2</kbd> で Storyboard。描く板とテキスト欄が並びます（広いペインでは左右、狭いペインでは上下）。<kbd>P</kbd> でペン、<kbd>T</kbd> で文字、<kbd>V</kbd> で選んで動かします。

### 5. 迷ったら、コマンドパレット

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> で、できることが全部並びます。文字を打って絞り、<kbd>Enter</kbd> で実行。各行の右に、そのコマンドのキーが出ます。

![コマンドパレット](../../site/assets/shots/palette.png)

## うまくいかないとき

| 起きたこと | 見る所 |
|---|---|
| Browser や SNS の列に何も出ない | WebView2 ランタイムが入っているか |
| 何が起きたか分からない | <kbd>Ctrl</kbd>+<kbd>J</kbd> で下のパネルを出し、**Log** のタブ。アプリがしたことと問題が新しい順に出る |
| 並びがおかしくなった | `cargo run -p app -- --fresh` で既定の並びを見る。保存した並びは `%APPDATA%\marktr\state.json`（[フォルダとファイル](files.ja.md)） |
| メモリを多く使う | Social セクションの SNS の列は、1 列が 1 つのブラウザ。使わない列はタブの × で閉じる |

## 次に読むもの

- [使い方](usage.ja.md): 画面の見方と、ビューごとの操作。
- [キーの一覧](shortcuts.ja.md)
- [フォルダとファイル](files.ja.md): 何がどこに保存されるか。
- [Postiz で投稿する](postiz.ja.md): 自分の Postiz をつないで、アプリから投稿する。

アプリの中では、<kbd>F1</kbd>、Help → Guide、ナビゲーションのいちばん下の `?` で、このページが開きます。
