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

枠組み（殻）だけがある。GPUI（GPUI Kit 経由）のネイティブアプリで、メニューバー、セクションのタブ、左のナビゲーション（広げると名前も出る）、ワークスペースのツリー、タイル分割のペイン、ステータスバーが動く。各機能の中身はまだ無く、ペインはタイトルと枠だけのプレースホルダー。

![枠組みの画面（セクションのタブ、オレンジのテーマ、角丸のカード）](docs/screenshots/2026-11-28_tabs-s1.png)

動かし方（初回のビルドは数分かかる）:

```powershell
cargo run -p app      # 起動
cargo run -p app -- --section 2   # 2 番目のセクションを開いて起動
cargo run -p app -- --nav-expanded   # 左のナビゲーションを広げて起動
cargo test -p app     # タイル分割・セクション・配色のテスト
```

- 左のナビゲーション、またはメニューからビューを開く。開くたびに、フォーカス中のペインが半分に割れる。フォーカス中のペインのビューはオレンジになる。
- ナビゲーションのいちばん上のボタンで、列を広げる／たたむ。たたむとアイコンだけで、名前はポインタを載せると出る。広げると、各項目がアイコンと名前の行になる（アイコンの位置は変わらない）。View メニューの「Expand Navigation」（広げた後は「Collapse Navigation」）でも切り替えられる。
- ナビゲーションの先頭の「Files」で、ワークスペースのツリーを出し入れする。`Ctrl+B` と View メニューの「Toggle File Tree」も同じ。ツリーが出ている間、Files は灰色で塗られる。
- `Ctrl+1`〜`Ctrl+9` でビューを開く。`Ctrl+W` でペインを閉じる。
- ツリーの右、ペインの上にあるセクションのタブ（`1 Story` / `2 Contents` / `3 Social` / `4 Research`）で作業場所を切り替える。セクションのタブは塗りつぶした丸いチップで、いまのセクションはオレンジ、ほかは灰色（ポインタで明るくなる）。カードにつながったペインのタブとは形も色も違うので、2 つの段を取り違えない。セクションごとにペインの並びと大きさを持つ。`+` でセクションを足す（9 個まで）。収まらないときはチップが縮んで名前が省略され、最後は番号だけになる。
- `Alt+1`〜`Alt+9` でセクションを切り替える。`Ctrl+Tab` / `Ctrl+Shift+Tab` で次／前のセクション。Window メニューにも次／前、新規、閉じるがある。
- ペインのタブをドラッグして別のセクションのタブに落とすと、そのセクションへ移る。ドラッグ中は、落とせるセクションのチップの外側にオレンジの輪が出る。移った先のビューは消えない（ペインが 8 枚あるセクションには移せない）。同じセクションの別のペインに落とすと、2 つが入れ替わる。
- フォーカス中のペインは、オレンジの枠と、上がオレンジに光るタブで分かる。ほかのタブは沈んでいて、ポインタを載せると文字が明るくなる。閉じるボタン（×）は、フォーカス中のタブと、ポインタを載せたタブにだけ出る。
- ペインのタブを中クリック（ホイールを押す）すると、そのペインを閉じる。× と同じで、フォーカス中かどうかに関係なく押したタブのペインが閉じる。Welcome は閉じない。セクションのタブは中クリックでは閉じない。
- 起動引数 `--section <N>`（1 から数える）で、最初に開くセクションを選べる。範囲外や数字でない値は無視して 1 番目を開く。`--nav-expanded` で、ナビゲーションを広げた状態で起動する。どちらも画面を入力なしで撮るためのもの。

![ナビゲーションを広げた画面（アイコンと名前の行、塗りつぶしたセクションのタブ）](docs/screenshots/2026-11-28_nav-expanded.png)

- アプリ名は `crates/app/src/branding.rs` の 1 か所にある。
- 見た目（サイズ、角の丸み、隙間、色、ナビゲーションの幅、タブのグラデーション・斜線・ハイライトの強さ）は `crates/app/src/ui.rs` の 1 か所にまとめてある。数字を変えてビルドし直すと反映される。

Claude Code で始めるとき:

```powershell
cd C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor
claude
```

最初の一言の例: 「CLAUDE.md と REQUIREMENTS.md を読んで、M1（殻と Markdown メモ）の続きを小さく進めて。有料 API やキーは足さないで」

GitHub へのリモート作成と push は、ユーザーの指示があるまで行わない。
