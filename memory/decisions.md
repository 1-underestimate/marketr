# Decisions

このアプリ（仮称 Marktr、作業フォルダ `Market-Editor`）で決めたこと。日付と理由を短く残す。却下した案も書く。

## 2026-11-26

- 作業場所を `C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor` にした（映像・制作の AgentFarm 配下）。
- 楔は「調べる → ボードにクリップする → 短い動画／ブランドの脚本・絵コンテに落とす」を一画面で完結させること。
- ローカル優先の軽いデスクトップ（Tauri 2 を第一候補）。内蔵ブラウザは WebView のサイドパネル＋クリップに留め、本格エンジンは作らない（Kosmik 終了と Arc のセキュリティ負担を踏まえる）。
- ホワイトボードの既定は Excalidraw（MIT、ウォーターマークなし、フォントは同梱）。tldraw は開発中の評価はできるが、本番配布には trial / hobby / commercial のキーが必要。hobby には「made with tldraw」表示義務がある。採用前に再確認する。
- SNS 予約、本格的な画像・動画編集、AI エージェント基盤は自作しない。後で Typefully / Postiz / Buffer、Remotion / ffmpeg、Claude Code / MCP と連携する。
- Notion Creator OS や AI 動画の全自動生成とは戦わない。
- 検証は x-brand でのドッグフードと、X での build-in-public。
- この日はドキュメントと Git 初期化のみ。アプリ本体の足場と `npm` インストールはまだしない。リモート作成と push もまだしない。

## 2026-11-28

- x-brand を検証先・優先度の根拠から外した。Market-Editor は特定の案件に縛られない汎用のマーケティングアプリとして作る（ユーザー指示: 「純粋に良い marketing app を作るためのプロジェクト」）。検証は実際のマーケ作業でのドッグフードに変え、X での build-in-public は続ける。上の 2026-11-26 の「検証は x-brand でのドッグフード」はこれで置き換える。
- アプリ名を仮に **Marktr** とした（ユーザー指示。後で変える前提）。表示名と識別子は設定の 1 か所にまとめ、直書きしない。作業フォルダ名 `Market-Editor` とパスは変えない。
- GitHub の private リポジトリ `1-underestimate/marketr` を作り、アカウント `1-underestimate` で push する（ユーザー指示）。
- 圧縮・変換ツール（F1）は Flect（https://github.com/Ko7ayuki/Flect 、Apache-2.0、Copyright 2026 Konayukiw、タグ `flect-1.2` = コミット `9caf61b`）を参考にし、ほぼ移植する方針（ユーザー指示、仮）。C# のロジック（Video/Compress の Draft・Bitrate・Profile・Pipeline、Encoder/Hardware の GPU 検出、Image/Compress）を Rust の純関数に書き直す。移植したファイルには出典と改変の旨を書き、THIRD_PARTY_NOTICES に Flect の LICENSE を入れる。Flect が取得する ffmpeg（gyan.dev essentials）は GPLv3 なので、配布するなら LGPL ビルドに替え、CPU のフォールバックを libx264 以外にする。画像は Magick.NET の代わりを選ぶ（libimagequant は GPL/商用なので避ける）。
- 配布は当面しない（自分用）。そのため ffmpeg は Flect と同じ gyan.dev の GPL ビルドを使う。配ると決めた時点で LGPL ビルドに切り替える。移植するコードは、どちらのビルドでも動くようにしておく。
- 内蔵ブラウザの範囲を広げる。M2 はサイドパネル 1 枚で始め、M5 でプロファイル（1 プロファイル ＝ 自分の 1 アカウント、3〜4 個まで）、手動閲覧用の固定プロキシ（手元の v2rayN など）、IG / X / TikTok の縦列を足す。上の 2026-11-26 の「サイドパネル＋クリップに留め」はこれで置き換える。自動投稿と、アカウントを別人に見せる運用は、これまでどおり作らない。
- X API は使わない。従量課金しかないため。X の数字は CSV 書き出しで代わりに取る。
- まだ決めていないこと: 技術の土台（Tauri / Electron / それ以外。ユーザーから「なぜ Zed のようなネイティブで作れないのか」の質問あり）、Zed の参考の仕方、AI に許す書き込みの範囲、予約の受け渡し先（M4 で決める）。
