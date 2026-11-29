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

枠組み（殻）と、ファイルツリーがある。GPUI（GPUI Kit 経由）のネイティブアプリで、メニューバー、セクションのタブ、左のナビゲーション（広げると名前も出る）、ファイルツリー（開いたフォルダを `crates/app-core` で読む）、タイル分割のペイン、下と右のドック、コマンドパレット、ステータスバーが動く。並びと開いたフォルダは終了後も残る（レイアウトの保存）。ペインとドックのパネルの中身はまだ無く、タイトルと枠だけのプレースホルダー。

![殻の画面](docs/screenshots/2026-11-29_shell.png)

動かし方（初回のビルドは数分かかる）:

```powershell
cargo run -p app      # 起動（前回の並びを読む）
cargo run -p app -- --fresh   # 既定の並びで起動し、保存もしない（自動の撮影・試験は必ずこれ）
cargo run -p app -- --fresh --section 2 --nav-expanded --dock-bottom --dock-right
cargo run -p app -- --fresh --palette   # コマンドパレットを開いて起動
cargo run -p app -- --fresh --folder target/tree-fixture --expand assets --select notes/hooks.md   # フォルダを開いて起動
cargo test -p app -p app-core   # 純ロジックとディスクのテスト（タイル分割・セクション・ドック・保存・パレットの照合・配色・ファイルツリー）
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
- 起動引数（どれも画面を入力なしで撮るためのもの。知らない引数は無視する）:
  - `--fresh`: 保存した並びを読まず、保存もしない。既定の並びで起動する。自動で起動するとき（撮影、試験）は必ず付ける。ユーザーの保存を上書きしないため。
  - `--state-file <path>`: 既定の保存ファイルの代わりに、このファイルを読み書きする。`--fresh` があればそちらが勝つ。
  - `--section <N>`（1 から数える）: 最初に開くセクション。範囲外や数字でない値は無視する。
  - `--nav-expanded`: ナビゲーションを広げて起動する。
  - `--dock-bottom` / `--dock-right`: 下／右のドックを出して起動する。
  - `--palette`: コマンドパレットを開いて起動する。
  - `--run <command id>`（何度でも）: 登録したコマンドを起動時に順に実行する。例 `--run app.about`（About を開く）、`--run dock.show.log`、`--run file.rename`。id は `crates/app/src/commands.rs` にある。ファイルのコマンド（`file.*`）は、フォルダが開いて一覧がそろってから実行する。
  - `--folder <path>`: ファイルツリーでこのフォルダを開く（その回だけ。絶対パスにして持つ）。
  - `--expand <相対パス>`（何度でも）: `--folder` で開いたあと、このフォルダ（と上のフォルダ）を開く。
  - `--select <相対パス>`: `--folder` で開いたあと、このエントリを選ぶ（上のフォルダは開く）。
  - `--section`、`--nav-expanded`、`--dock-*`、`--palette`、`--run`、`--folder`、`--expand`、`--select` は読み込んだ並びをその回だけ上書きする。それだけでは保存しない（ほかの変更があれば、その時の画面どおりに保存する）。

![下と右のドックを出した画面（右は AI／Collab、下は Terminal／Convert Queue／Log）](docs/screenshots/2026-11-28_docks.png)

- ドック（Zed と同じ考え方）: 右のドックに AI と Collab、下のドックに Terminal、Convert Queue、Log のパネルがある（中身はプレースホルダー）。ドックの上の段にパネルのタブと、隠すボタン（×）がある。ドックの内側の端（隙間）をドラッグして大きさを変える。ドックはセクションを切り替えても変わらない。右のドックは上から下まで、下のドックはツリーと右のドックの間に入る。ペインの領域は残りの部分で、分割の判定はその実寸を使う。
- ドックの出し入れ: ステータスバーの右端のボタン（出ている間は灰色に塗られる）、View メニューの「Toggle Bottom Dock」「Toggle Right Dock」、`Ctrl+J`（下）、`Ctrl+Alt+B`（右）。View メニューの「Show AI」などで、そのパネルをドックごと出す。`Ctrl+B` はこれまでどおりツリー。
- パネルを足すときは、`crates/app/src/docks.rs` の `PANELS` に 1 行足す。コマンド（「Show …」）とメニュー項目は自動で増える。

![コマンドパレット（各行の右にキー）](docs/screenshots/2026-11-28_palette.png)

- コマンドパレット: `Ctrl+Shift+P`（View メニューの「Command Palette」でも）で、画面の上寄り中央に開く。文字を打つと、あいまい一致（大文字小文字を区別しない、順番どおりに含む文字。単語の頭と連続した文字を優先）で絞り込む。`↑`／`↓` で選び、`Enter` で実行、`Esc` か外側のクリックで閉じる。各行の右にキーが出る。ビューを開く、ペインを閉じる、セクションの操作と「Switch to <セクション名>」、ツリー・ナビゲーション・ドックの切り替え、各パネルの表示、About、Quit がある。コマンドの id（例 `dock.show.ai`）でも引ける。
- コマンドは `crates/app/src/commands.rs` の 1 か所に登録してある。メニュー、キー、パレットは、すべてここから作る。キーの一覧もここにある。
- Help > About で、アプリ名とバージョン（ステータスバーと同じ）を出す。

![ファイルツリー（--fresh --folder target/tree-fixture --expand assets --expand projects/launch-video --select notes/hooks.md。無視・隠しのエントリは薄い）](docs/screenshots/2026-11-28_filetree.png)

- ファイルツリー: フォルダを開いていない間は、短い文と「Open Folder」ボタンだけを出す。File > Open Folder...（`Ctrl+O`）か、そのボタンで OS のフォルダ選択を開く。開いたフォルダは保存され、次の起動で開く。無くなっていたら何も言わずに空の状態に戻る（フォルダは覚えたまま）。自分で選んだフォルダが開けないときは、短い通知を出して前のフォルダのままにする。
- 見出しにはフォルダの名前（パス全体ではない）と、New File、New Folder、Refresh、Collapse All の小さなボタンがある。
- 読み込みは遅延: 開いた時はルートだけを読み、フォルダは初めて開いた時に読む。ディスクに触る処理（一覧、監視の開始、作成・名前の変更・複製・ごみ箱・場所の確認）はすべてバックグラウンドで行い、UI スレッドを止めない。古い結果（閉じたフォルダ、別のフォルダに替えた後の結果、追い越された一覧）は捨てる。
- 行は平坦なリストで、見えている行だけを描く（1 万行でも描くのは画面に入る数十行）。行はフォルダ（開閉でアイコンが変わる）、ファイル、リンクのアイコンと名前。`.gitignore` などで無視されたもの、隠しファイルは薄く出す。並び順は app-core（フォルダが先、自然順）。
- 監視: 開いたフォルダを監視し、変わったフォルダのうち読み込み済みのものだけを読み直す（取りこぼしの合図が来たら、読み込み済みを全部）。開いたフォルダ、選択、スクロールの位置は保つ。フォルダを替えるか、終了すると止める。
- 操作: クリックで選び、フォルダは開閉、ファイルは開く（いまはステータスバーに相対パスを出すだけ。ビューアーはまだ無い）。キーはツリーにフォーカスがある時: `↑`／`↓` で移動、`→` で開く／最初の子へ、`←` で閉じる／親へ、`Enter` で開閉（ファイルは開く）、`F2` で名前の変更、`Delete` でごみ箱へ。
- 右クリックのメニュー（パレットにも同じコマンドがある）: New File、New Folder（選んだフォルダの中か、選んだファイルの隣。何も選んでいなければルート。行の下の空白をクリックすると選択が外れる）、Rename、Duplicate、Move to Trash、Copy Relative Path（`/` 区切り）、Reveal in File Explorer。完全に消す操作は無い。
- 名前の入力は行の中に出る。`Enter` で確定、`Esc` で取り消し（ほかの行をクリックしても取り消し）。名前は打つたびに app-core の規則で確かめ、使えない理由を欄の下に出す。同じ名前がある時なども、欄を開いたまま理由を出す。ほかの操作のエラーは、自動で消える短い通知で出す。
- レイアウトの保存: セクション（名前、ペインの並び、分割の比率、フォーカス中のペイン）、いまのセクション、ナビゲーションの広さ、ツリーの表示と幅、両ドック（表示、大きさ、出ているパネル）、ウィンドウの位置と大きさ（最大化を含む）、最後に開いたワークスペースのフォルダを、1 つの JSON に保存する。場所は `%APPDATA%\marktr\state.json`（フォルダ名は `branding.rs` の `APP_ID`）。変更から約 200 ms 後に、別スレッドで、一時ファイルに書いてから置き換える形で書く。終了時（メニューの Quit、ウィンドウを閉じる）にも書き出す。
- 読み込みは失敗しない。ファイルが無い、JSON でない、知らないビュー、範囲外の番号、新しい版のファイル、のどれでも起動できる。壊れた部分だけ既定に戻す。使えないファイル（読めない、JSON でない、新しい版）は、最初の 1 回だけ `state.json.bak` に写してから読む。

![保存ファイルから読み込んだ画面（--state-file。名前を変えたセクション、分割の比率、広げたナビゲーション、両ドック）](docs/screenshots/2026-11-28_state-restore.png)

![ナビゲーションを広げた画面（アイコンと名前の行、塗りつぶしたセクションのタブ）](docs/screenshots/2026-11-28_nav-expanded.png)

- ファイルツリーでファイルを開くと、Markdown とテキストは Notes のペインに、画像などは Preview のペインに出る。`--open-file <相対パス>` で起動時に開ける。
- Browser のペインは本物のブラウザ（WebView2、Windows のみ）。アドレス欄に URL か検索語を入れる。タブにはページのタイトルが出る。Clip は、選んだ文章とページへのリンクを Markdown でクリップボードに入れる。ログインや Cookie は `%LOCALAPPDATA%\marktr\browser\profiles\main` に残る（`--fresh` の起動は一時フォルダの別プロファイルを使う）。`--browse <url>` で、起動時にその URL の Browser ペインを開く。

![Browser のペイン（--fresh --browse https://example.com/ のあと、アドレス欄に wikipedia.org と入力）](docs/screenshots/2026-11-29_shell-browser.png)

- SNS Columns のペインは、Instagram、X、TikTok の本物のサイトを横に並べて同時に見る（それぞれが 1 つのブラウザ。ログインと操作は自分の手で行う）。1 列は最低 340px で、ペインの幅に入る数だけ出る。入らない列は出さず、動かさない。ペインを広げると増える。ログインは Browser のペインと共通。

![SNS Columns のペイン（--fresh --section 3 --run view.toggle-file-tree。幅に入る 2 列が出ている）](docs/screenshots/2026-11-29_shell-sns-columns.png)

- Help メニューの「Toggle Developer Mode」で Developer mode を切り替える（既定は OFF。ON にする前に、起きうることの説明が出る）。ON の間は、右のドックの Developer パネルに外部ツール（いまは `xsh`）と、入っているかどうかが出る。ツールは同梱せず、アプリが入れることも起動することもまだ無い。`--developer` で、説明なしに ON で起動できる（撮影用）。
- View メニューの「Stretch or Compact Sections」で、セクションのチップを帯いっぱいに伸ばすか詰めるかを切り替える。Notes の見出しのボタン（Ctrl+G）でグラフに切り替える。
- アプリ名は `crates/app/src/branding.rs` の 1 か所にある。
- 見た目（サイズ、角の丸み、隙間、色、ナビゲーションの幅、タブのグラデーション・斜線・ハイライトの強さ、ドックとパレットの大きさ）は `crates/app/src/ui.rs` の 1 か所にまとめてある。数字を変えてビルドし直すと反映される。
- 殻のコードは `crates/app/src/shell/` に分けてある（`mod.rs` が状態と並べ方、ほかは部品ごと: `chrome`、`nav_rail`、`sidebar`（ツリーのカード）、`section_row`、`tiles`、`dock_view`、`file_tree`（ファイルツリーのビュー。`mod.rs` が状態とディスクの仕事の振り分け、`render.rs` が描画）、`overlays`（パレット、About、通知。オーバーレイを開け閉めするのはここだけ）、`actions`、`saving`）。GPUI を使わない純ロジックは `panes`、`sections`、`nav`、`docks`、`commands`、`fuzzy`、`persist`、`store`、`start`、`tree_model`（ツリーの行・選択・古い結果の判定）にあり、それぞれテストがある。`tree_io` は app-core の呼び出しをまとめたもので、一時フォルダで試す。

Claude Code で始めるとき:

```powershell
cd C:\Users\Spla2\minecraft_geek_hacking\GeekEd\AgentFarm\projects\Market-Editor
claude
```

最初の一言の例: 「CLAUDE.md と REQUIREMENTS.md を読んで、M1（殻と Markdown メモ）の続きを小さく進めて。有料 API やキーは足さないで」

GitHub へのリモート作成と push は、ユーザーの指示があるまで行わない。
