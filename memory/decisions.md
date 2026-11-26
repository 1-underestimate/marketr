# Decisions

Market-Editor で決めたこと。日付と理由を短く残す。却下した案も書く。

## 2026-11-26

- 作業場所を `C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor` にした（映像・制作の AgentFarm 配下）。
- 楔は「調べる → ボードにクリップする → 短い動画／ブランドの脚本・絵コンテに落とす」を一画面で完結させること。
- ローカル優先の軽いデスクトップ（Tauri 2 を第一候補）。内蔵ブラウザは WebView のサイドパネル＋クリップに留め、本格エンジンは作らない（Kosmik 終了と Arc のセキュリティ負担を踏まえる）。
- ホワイトボードの既定は Excalidraw（MIT、ウォーターマークなし、フォントは同梱）。tldraw は開発中の評価はできるが、本番配布には trial / hobby / commercial のキーが必要。hobby には「made with tldraw」表示義務がある。採用前に再確認する。
- SNS 予約、本格的な画像・動画編集、AI エージェント基盤は自作しない。後で Typefully / Postiz / Buffer、Remotion / ffmpeg、Claude Code / MCP と連携する。
- Notion Creator OS や AI 動画の全自動生成とは戦わない。
- 検証は x-brand でのドッグフードと、X での build-in-public。
- この日はドキュメントと Git 初期化のみ。アプリ本体の足場と `npm` インストールはまだしない。リモート作成と push もまだしない。
