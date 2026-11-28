# Marktr（仮称）

アプリ名は仮。作業フォルダ名は `Market-Editor`、GitHub リポジトリは `1-underestimate/marketr`（private）。

ローカル優先の軽いデスクトップアプリ。調べたページをボードにクリップして、短い動画やブランドコンテンツの脚本・絵コンテに落とす。

Zed のように軽く、Obsidian 互換の Markdown メモ、ホワイトボード、内蔵ブラウザ（WebView のサイドパネル）を一画面にまとめる。SNS 予約投稿や本格的な画像・動画編集、AI エージェントは最初から作らない。必要になったら既存ツール（Typefully / Postiz / Buffer、Remotion / ffmpeg、Claude Code）と連携する。

## ここが作業場所

`C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor`

特定の案件に縛られない汎用のマーケティングアプリとして作る。実際のマーケ作業で自分用に使いながら（ドッグフード）、X で制作過程を公開して反応を見る。

## まず読むもの

- 必要機能の一覧: [REQUIREMENTS.md](REQUIREMENTS.md)
- Claude Code 向けの進め方: [CLAUDE.md](CLAUDE.md)
- 調査メモ（2026-11-26）:
  - [docs/research/2026-11-26_agent_creative_suite.md](docs/research/2026-11-26_agent_creative_suite.md)
  - [docs/research/2026-11-26_creator_workspace_demand_x.md](docs/research/2026-11-26_creator_workspace_demand_x.md)
- 決めたこと: [memory/decisions.md](memory/decisions.md)

## 今の状態

ドキュメントと Git の初期コミットだけ。アプリ本体の足場（`npm` / `cargo` の初期化）はまだ作っていない。

Claude Code で始めるとき:

```powershell
cd C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor
claude
```

最初の一言の例: 「CLAUDE.md と REQUIREMENTS.md を読んで、M1（Tauri の殻と Markdown メモ）から小さく始めて。有料 API やキーは足さないで」

GitHub へのリモート作成と push は、ユーザーの指示があるまで行わない。
