# Marktr（仮称）アイデア検討（作業フォルダ Market-Editor・2026-11-28）

## 1. 結論

- **このアプリは何か**: ソロのクリエイター向けの Windows デスクトップアプリ。ローカルの Markdown/JSON を正とする。「調べる → クリップ → 絵コンテ・脚本 → 投稿の受け渡し → 反応を見る」を一画面で回す。
- **名前**: 仮称は Marktr。表示名と識別子（appId）は設定の 1 か所で持つ（仮に marktr）。本文では識別子を `<appId>` と書く。
- **コアループ**: 見る（内蔵ブラウザ・SNS 列）→ 取る（クリップ・メモ）→ 組む（Excalidraw の絵コンテ）→ 出す（キュー → Buffer/Typefully/Postiz）→ 測る（反応バー・分析）→ 成果を絵コンテとメモに戻す。他との違いはこの往復だけ。予約投稿・列表示・メモは単体ではありふれているので、作り込まない。
- **推奨スタック**: Tauri 2 ＋ React/TypeScript で、Windows から作る。Tauri は 2.12.7 に固定する（profile_identifier を含む 2.13 が出たら再評価）。採用には条件を付ける。スパイクで撤退基準 K1〜K4 を満たせなければ Electron に移る。ロジックは Tauri に依存しない Rust core に置く。
- **最初のマイルストーン**: M1「殻とメモ」。中身はメニュー、アイコンバー、ファイルツリー、Markdown＋[[リンク]]、SQLite 索引。M1 の前に、使い捨てフォルダでスパイクを行う。npm/cargo を使うので、始める前にユーザーの合意が要る。順番は CLAUDE.md と REQUIREMENTS のとおり、M1 殻とメモ → M2 ボードとクリップ → M3 脚本・絵コンテ。
- **やらないこと**: SNS の Web UI の自動操作。アカウントを別人に見せる運用。従量課金の API を無断で使うこと（X API は既定でオフ）。

## 2. 6機能の一覧表

| 機能 | やりたいこと（要約） | 作り方の芯 | 難しさ | 主なリスク | いつ作るか |
|---|---|---|---|---|---|
| F1 ファイルツリーと変換 | Zed 風ツリー、Discord 20MB 圧縮、共有リンク、自動整理 | Rust（notify/ignore/trash）＋仮想化ツリー。ffmpeg は別プロセス | L（MVP は M） | ffmpeg のライセンスと特許、自動整理の誤移動 | ツリーは M1。20MB 変換は M4、宛先別プリセットと汎用変換は M4 の後半。共有リンクと整理は M7 |
| F2 SNS 列・一括投稿・反応バー | IG/X/TikTok の縦列、時刻と本数で一括予約、新着コメント・いいねの帯 | 子 WebView の列、posts/*.md のキュー、外部サービスへの受け渡し | XL | X API は従量課金のみ、TikTok の監査、子 WebView が不安定 | キューは M4、列は M5、反応バーは M6 |
| F3 内蔵ブラウザと統合分析 | プロファイル・プロキシ切替つきのブラウザ、自作の拡張、合算分析、Sankey | プロファイル別 WebView2、ユーザースクリプト、公式 API/CSV のスナップショット、ECharts | XL（MVP は M〜L） | リモートページへの IPC 露出、OAuth の配布、Google ログイン | ブラウザ 1 枚とクリップは M2。プロファイル・プロキシ・サイト別 CSS は M5。分析は M6 |
| F4 Obsidian 風メモ | 人と AI が読み書きする Markdown、リンク、グラフ | CodeMirror 6 ＋ Rust の vault-core ＋ SQLite FTS5 | L | 既存の保管庫を壊す、同時編集 | M1（全体グラフと MCP は M7） |
| F5 即席絵コンテ | プロジェクトごとの 2×3 絵コンテ、撮影テンプレ | Excalidraw のフレーム＝パネル。台本 Markdown が正 | L（MVP は M） | beat とパネルのずれ、Excalidraw の API 変更 | ボードは M2、絵コンテは M3 |
| F6 タイル分割 | 新タブで 1/2 ずつ分割（dwindle） | 自前の二分木と矩形計算、WebView の位置同期 | L（木だけなら M） | 子 WebView が DOM を覆う | 木・dwindle・DOM ペインは M1。Web ペインとオーバーレイ・ガードは、Web ペインを入れる M2 |
| 共通の殻 | Photoshop 風メニュー、アイコンバー、パレット | ネイティブのポップアップメニュー、コマンド登録表 1 つ | 土台全体で L | メニューが WebView の下に隠れる | M1 |

## 3. 機能ごとの検討

### 3.0 共通の殻（メニューバー・アクティビティバー・コマンドパレット）

- **理解**: スケッチの File Edit Image Layer Type Select Filter 3D View Window Help は、Photoshop のメニューの写しと読む。欲しいのは密度とダークな見た目で、Image/Layer/Filter/3D の機能ではない。構成は細いアイコンバー、Zed 風の暗いツリー、大きな作業領域。
- **作り方**:
  - Windows では decorations(false) にする。tauri-plugin-decorum でキャプションボタンと Snap Layout を残す。見出しは HTML の帯に並べる。
  - ドロップダウンは HTML で描かない。見出しのクリックか Alt キーで、Rust から Window::popup_menu_at を呼ぶ。ネイティブメニューは子 WebView の上に出るが、HTML のドロップダウンは子 WebView の下に隠れる（Tauri #15682 と #11124 は未解決）。
  - 項目は、中身のある機能の分だけ出す。最初は File / Edit / View / Window / Help。機能ができたら Post / Board / Browser を足す。
  - コマンド登録表（id、表示名、既定キー、実行先）を 1 つだけ持つ。メニュー、cmdk のパレット、keymap.json はすべてここから作る。Zed のアクション方式は設計だけを参考にする。
  - 既定キー:
    - Ctrl+P: ファイルとノートの検索（Ctrl+O は Obsidian 互換の別名）
    - Ctrl+Shift+P: コマンドパレット
    - Ctrl+Shift+F: 全文検索（3.4）
    - 分割とタブのキー: 3.6
  - パレットは 2 案を比べる。1 つは owner 付きの別 WebviewWindow に出す案（Windows では所有窓が常に上に来る）。もう 1 つは F6 のオーバーレイ・ガードを通す案。
  - アイコンの割り当て案:
    - サイドバー切替 → ツリー
    - 検索 → Ctrl+P
    - git → 変更一覧
    - grid → 絵コンテ
    - calendar → 投稿キュー
    - clips → クリップ一覧
    - terminal → @xterm/xterm（後回し）
    - outline → 見出し一覧
    - ロボット → claude -p
    - tools → 変換
    - export → 書き出し
- **参考 OSS**: tauri-plugin-decorum（MIT、依存）、cmdk（MIT、依存）、muda（Apache-2.0 OR MIT、Tauri 経由）、Zed（GPL、設計のみ）。
- **外部 API**: なし。
- **MVP**: メニューの帯、ネイティブのポップアップ、約 20 コマンドのパレット、アイコンバー。
- **リスク**:
  - Web ペインにフォーカスがあると、キーがサイトに取られる。Windows では WebView2 の AcceleratorKeyPressed で予約キーだけを Handled にし、アプリへ渡す。スクリプトは注入しない。
  - macOS では Window::set_menu が使えない。アプリ全体のメニューに置き換える（後回し）。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - ドロップダウンの見た目。既定は OS ネイティブの見た目。完全な自前デザインが必須なら、開くたびに Web ペインを画像に差し替える方式になる。

### 3.1 F1 ファイルツリーとローカル変換

- **理解**: 4 つの部品に分かれる。
  - Zed 風ツリー: gitignore の対象を薄く表示し、git の状態を色で出す。
  - ローカル変換（Local File convert system）: 中心は「Discord に 20MB で収める」こと。20MB は 2026-08 からの無料プランの上限。宛先別（X/IG/TikTok）のプリセットと、一般の形式変換も含める。
  - 共有リンク: 置き場所（ホスト先）が書かれていない。4 つの中で一番あいまい。
  - 自動整理。
- **作り方（ツリー）**:
  - Rust の list_dir は 1 階層だけを返す（遅延読み込み）。gitignore の判定は ignore crate で行う。
  - 監視は notify で行い、イベントは 100〜300ms ごとにまとめる。Windows でバッファが溢れたら、開いているフォルダを読み直す。
  - あいまい検索は nucleo を使い、Rust 側で計算して上位 50 件だけを返す。呼び出しは Ctrl+P（3.0）から。
  - git の色は、git CLI（`status --porcelain=v2 -z`）が見つかったときだけ出す。後で gix に移す。
  - 改名・移動・複製は Rust の自前コマンドで行う。削除は trash crate でゴミ箱へ送る。完全削除はメニューに出さない。
  - すべての操作を journal（JSONL）に残し、Ctrl+Z で戻せるようにする。リンクが切れる改名では、F4 の索引を使って書き換えを提案する。
  - 表示は TanStack Virtual で仮想スクロールする。ツリー内のドラッグは dnd-kit（Pointer センサー）で作る。理由は、Windows の Tauri では OS からのドロップを受けるハンドラが既定で有効で、その間は HTML5 の DnD が使えないため。
  - OS からの取り込みは DragDropEvent で受ける。アプリの外へ出すときは tauri-plugin-drag を使う。
- **作り方（変換）**:
  - ffmpeg/ffprobe は sidecar（別プロセス）で呼ぶ。入手は 3 段にする。
    1. PATH を探す。
    2. 見つからなければ、確認を取ってから BtbN の lgpl ビルドを取得する（SHA-256 を固定）。
    3. 配布時に同梱する。
  - lgpl ビルドには libx264 がない。起動時に `ffmpeg -encoders` を見て、h264_nvenc → h264_qsv → h264_amf → h264_mf → libopenh264 の順に選ぶ。Discord の MP4 は H264/HEVC/AV1 を受け付けるが、既定は H.264 にする。
  - サイズの合わせ方:
    - 目標サイズは上限 × 0.95。MB と MiB の差と、Discord が上限を実験中であることへの余裕を見る。
    - 映像ビットレート ＝ 目標のビット数 ÷ 尺 − 音声 128kbps − コンテナの分。
    - 足りなければ、HandBrake の Social プリセットと同じ考え方で、解像度と fps を段階的に下げる。
    - 出力サイズを確かめる。超えたら 10% 下げて、最大 3 回までやり直す。それでも収まらなければ、トリムか共有リンクを提案する。
  - 画像は長辺を縮め、品質を二分探索して上限に収める。EXIF の位置情報は既定で消す。
  - 出力は元ファイルの隣に `名前.discord.mp4` で書く。元は上書きしない。プリセットは JSON で持ち、出典 URL と確認日を付ける。
  - プリセットを出す時期:
    - Discord 20MB は M4。
    - X/IG/TikTok 向けは M4 の後半。posts の media を受け渡しの前に検査し、条件から外れたら変換を提案する。
    - 汎用の変換（HEIC/WebP/PNG→JPEG、MOV→MP4、動画→GIF、音声の抜き出し）は、ツリーの右クリックメニューに出す（これも M4 の後半）。IG のフィード画像は JPEG しか受け付けないので、JPEG への変換はここで効く。
- **作り方（共有リンク）**:
  - 段 0: 「ファイルをコピー」（clipboard-win で FileList を置く）と、Discord へのドラッグ。
  - 段 1: LAN リンク。ボタンを押したときだけ HTTP サーバーを立てる。ランダムなトークン、期限 1 時間、QR、停止ボタンを付ける。
  - 段 2: ユーザー自身のクラウド。OneDrive は Graph の createLink（anonymous）、Google Drive は drive.file スコープを使う。
  - Discord の CDN URL は署名付きで期限が切れるので、共有リンクには使わない。
- **作り方（自動整理）**:
  - organize の YAML ルール（filters / actions）の考え方を借りる。actions は move/rename/copy だけにし、delete は語彙に入れない。
  - 流れは「計画 → プレビュー表 → 選んで適用 → journal → バッチ単位の Undo」で固定する。
  - 対象は inbox/ にする。自動での適用は opt-in。.git、.obsidian、node_modules、OneDrive のオンデマンドファイルは対象外にする。

**宛先ごとの上限（プリセットの初期値）**

| 宛先 | 上限・仕様 |
|---|---|
| Discord | 無料 20MB（開発者ドキュメントは 20 MiB）。Nitro Basic は 50MB。Nitro は公式記事で 500MB と 1GB に割れているので、ユーザーが入力する。Boost は L2 で 50MB、L3 で 100MB |
| X | 画像 5MB、GIF 15MB。動画は既定で 8GB・0.5 秒〜20 分。H.264 High、AAC LC、60fps 以下 |
| IG Reels | MP4/MOV、H.264/HEVC、23〜60fps、3 秒〜15 分、300MB まで |
| IG フィード画像 | JPEG、8MB まで、縦横比 4:5〜1.91:1 |
| TikTok | 動画は 4GB まで、API 経由は 10 分まで。画像は 1 枚 20MB まで |

- **参考 OSS**:
  - Zed project_panel（GPL、設計のみ）
  - VS Code の file nesting（MIT、設計）
  - react-arborist（MIT、設計のみ）
  - HandBrake（GPL-2.0-only、数値の考え方だけ）
  - organize（MIT、Rust で書き直す）
  - Czkawka の core（MIT、後で重複検出に使う）
  - LocalSend（Apache-2.0、LAN 共有の設計）
- **外部 API**:
  - Discord: MVP では使わず、ユーザーが手で貼る。後で任意機能として、自分のサーバーへの Webhook（files[n] で添付できる）を足す。self-bot は Discord が禁止している。
  - OneDrive: createLink は Graph の従量課金一覧に載っていない。
  - Google Drive: Standard Tier は無料。Scaled Tier は 2027-04-01 から、無料枠を超えた分が課金される。
- **MVP**:
  - ツリー一式: 遅延読み込み、監視、改名、移動、ゴミ箱、journal、Ctrl+P、薄表示、git の色。
  - 「Discord 無料 20MB に収める」ボタン 1 つ。
  - ファイルのコピーと、ドラッグでの書き出し。
  - 宛先別プリセットと汎用変換は、M4 の後半に入れる。
- **リスク**:
  - ffmpeg のライセンス: BtbN の lgpl ビルドは LGPL-3.0-or-later。同梱するなら、ソースの提供と表記が要る。
  - ffmpeg の特許: H.264/HEVC/AAC の特許は、商用配布で問題になり得る。BtbN の OpenH264 はソースからのビルドなので、Cisco の負担は及ばない。libopenh264 は最後の手段とし、同梱して配布するなら特許を確認する。
  - 画質と精度は GPU とドライバーで変わる。
  - 自動整理での大量の誤移動。
  - Windows の DnD 競合: ツリー、Excalidraw へのドロップ、Web ペインがぶつかる。スパイク（M1 の前）で試す。
  - 秘密ファイルの露出: .env や secrets は索引に入れず、AI にも渡さない。画面録画用に、ファイル名を伏せる表示を用意する。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - 20MB の前提。既定は無料プランの 20MB。Nitro や Boost を使っていれば既定を変える。
  - 共有リンクの範囲。既定は段 0〜1（クリップボード、ドラッグ、LAN）まで。外部の相手に渡すなら、使っているクラウドを教えてほしい。
  - 自動整理の対象と動かし方。既定は inbox/ を対象にした手動ボタン。

### 3.2 F2 SNS 列・一括投稿・反応バー

- **理解**:
  - IG・X・TikTok をスマホ幅の縦列で横に並べる。各列は自分のアカウントにログインしたままにする。
  - 「add scroll?」は、列が画面幅を超えたら横にスクロールすること。
  - 「not for yt」は、YouTube を列に入れないこと（分析は F3 で扱う）。
  - 「Bunch Auto post with time, amount」は、複数の投稿に日時・1 日の本数・間隔を割り当てて、まとめて予約すること。
  - 「with proxy / with profile」は、列ごとに別のプロファイルを持ち、任意で固定プロキシを付けること。
  - 反応バーは、スケッチの「newly coments + likes」の帯のこと。
- **作り方（列）**:
  - 1 列 ＝ 子 WebView 1 つ（Window::add_child、unstable 機能）＝ 1 プロファイル ＝ 自分の 1 アカウント。
  - 幅は 360/390/430 論理 px から選び、set_zoom で縮小表示する。UA は偽装しない。
  - 子 WebView は CSS ではスクロールしない。React で列の矩形を計算し、Rust に set_bounds を送る。画面外の列は hide() する。
  - スクロールの既定は、列単位のページ送りにする。同時に生かす列は 3〜4 本まで。
  - WebView は async command で作る。Windows では、同期ハンドラから作るとデッドロックする既知の問題がある。
  - 列が多いときは、サイドバーの縦タブ（アイコン＋未読数）に畳める。
- **作り方（キュー）**:
  - 正は `posts/**/*.md`。frontmatter に type: post、status（draft/queued/handed_off/published/failed）、targets（account、publish_at、via、remote_id）、media、links を持つ。
  - プラットフォームごとの差分は、本文の `## x` `## instagram` `## tiktok` 見出しに書く。
  - 一括予約の流れ:
    1. 素材を選ぶ（ツリーで複数を選ぶか、CSV を取り込む）。
    2. `queues/*.yaml` のルールで時刻を割り当てる。ルールは開始日時、1 日の本数、最小間隔、時間帯、アカウント。
    3. プレビュー表で確認する。
    4. ユーザーが「受け渡す」を押したときだけ送る。
  - 予約の実行は受け渡し先に任せ、予約サーバーは作らない。こうすると、PC が止まっていても投稿される。
  - アダプタは Rust の trait にする。
    - Postiz: /upload でローカルファイルを送れる。
    - Buffer: GraphQL の createPost に customScheduled と dueAt を渡す。メディアは公開 URL が必須。
    - Typefully v2: X 系のみ。
    - 公式 API への直結: 後回し。
  - 送る前の検査:
    - 同じか酷似した文面を複数の X アカウントに割り当てたら、受け渡しを止める（文面を変えるまで送らない）。判定は、空白・URL・ハッシュタグを除いて正規化した文面の一致から始める。理由は、X の自動化ルールが自分の複数アカウントでの重複投稿・酷似投稿を禁じているため。
    - IG の 24 時間あたりの上限を超えないようにする。
    - TikTok では、プライバシーをユーザーが毎回選ぶ UI を必須にする。
- **作り方（プロファイルとプロキシ）**:
  - profiles.json は app data に置く。プロファイルごとに data_directory を割り当てる。
  - wry は Windows で、プロキシを `--proxy-server` の起動引数として渡す。そのため、プロキシが違えば別のデータフォルダになり、別のブラウザプロセスになる。
  - wry の ProxyEndpoint は host と port だけで、認証の欄がない。MVP では、認証なしのローカル SOCKS/HTTP（例: v2rayN）だけを扱う。後で、WebView2 の BasicAuthenticationRequested（プロキシ認証でも発火する）か、127.0.0.1 の転送プロキシで対応する。
  - プロキシは固定のみとし、列のヘッダに表示する。ProfileManager は F3 と共通にする。
- **作り方（反応バー）**: 下端のティッカーにする。データの出所は 4 段階。
  - T0 ローカル: ページタイトルの未読数と、WebView2 の NotificationReceived。
  - T1 受け渡し先: Postiz の Post Analytics か、Buffer の post metrics（個人用キーに限られる）を、10〜15 分ごとに取る。
  - T2 従量課金の記載がない公式 API（料金は未確認）: IG は自分のメディアの comments と like_count。TikTok は video.list の件数。
  - T3 従量課金: X の Owned Reads は $0.001/件。Activity API は like.create が $0.001、reply と mention が $0.005。ユーザーの承認と月額の上限を付けた opt-in にする。
  - 表示は「リアルタイム」ではなく「数分遅れ」とする。DOM の読み取りや自動クリックはしない。
- **参考 OSS**:
  - Ferdium（Apache-2.0、設計）
  - ferdium-recipes（MIT。DOM から未読数を読む方式は真似しない）
  - Postiz（AGPL、別サービスとして使う）
  - Mixpost（MIT、キューとカレンダーの設計）
  - cmdk、tauri-plugin-decorum
  - Phanpy（MIT、列表示とタブ表示の切り替えの設計）

| 外部 API | 条件 | 費用 |
|---|---|---|
| X API v2 | 開発者 App と、OAuth 2.0 のユーザーコンテキスト | 従量課金のみ。投稿 $0.015、URL 付き $0.200、読み取り $0.005、Owned Reads $0.001。読み取りは月 300 万件まで。無料の投稿枠はない |
| Instagram（Instagram Login） | プロアカウントと Meta アプリ。自分のアカウントなら Standard Access で足りる。ただし Webhooks の comments は Advanced Access が必須 | 料金の記載なし。API 投稿は 100 件/24h（カルーセルの節は 50 件で食い違う）。画像は JPEG のみで、メディアは公開 URL |
| TikTok Content Posting | 監査前は SELF_ONLY、24h に 5 ユーザーまで、アカウントは非公開。監査基準は「自分のアカウント用アップロードツール」を不可としている | 費用は不明。Direct Post はクリエイターあたり 1 日約 15 件 |
| Buffer | 個人用 API キーか OAuth 2.0 PKCE。アップロード口がなく、メディアは公開 URL | Free はチャネル 3・各予約 10、150 回/15 分、600 回/24h。従量ではない |
| Typefully v2 | X/Threads/LinkedIn/Bluesky/Mastodon/Substack。IG と TikTok は不可 | Free は月 10 投稿。有料が必要な操作は 402 を返す |
| Postiz | Cloud は API キー。自前ホストでは各 SNS の開発者アプリが自分持ち（TikTok は監査まで SELF_ONLY、X は従量課金） | Cloud は無料プランなし（7 日試用、Standard US$29/月）。投稿作成は 90 回/時（Cloud は 100） |

- **MVP**:
  - メニューの帯とパレット。
  - 3 列を固定で出す（プロキシなしか、ローカル SOCKS のみ）。ページ送りで動かす。
  - posts/*.md の一括割り当てから、受け渡し先 1 つへ送る。
  - 反応バー v0（タイトルの未読数と、受け渡し先の分析の差分）。
  - 従量課金の API は使わない。
- **リスク**:
  - X は従量課金しかない。
  - TikTok: 自前の開発者アプリでは公開投稿は難しい（監査前は SELF_ONLY。自分用のアップロードツールは監査基準で不可）。公開投稿は、監査済みの受け渡し先（Buffer／Postiz Cloud）経由にする。
  - プロキシ経由のログインで、確認やロックが起きうる。対策は、プロキシを固定 1 つにし、既定はなし、変更時に警告すること。
  - unstable 機能の不具合。
  - プロセスが増えてメモリを食う。
  - IG と Buffer が求める公開 URL が、ローカル優先の設計とぶつかる。
- **port from other project**: 出所は書かれていない。スケッチ（1.png・2.png）のツリーに写る ProxiVPS（v2rayN-windows-64、proxivps-xray.service）を、移植元の候補と読む。v2rayN は手元に認証なしのローカル SOCKS/HTTP を出すので、MVP の「認証なしのローカル SOCKS」に合う。移植するかは、コードとライセンスを読んでから決める。
  - 移せるもの: プロファイルの分離、手動閲覧用の固定プロキシ、キューのデータ形式、公式 API や Postiz 系のクライアント部分。
  - 捨てるもの: UI の自動操作、プロキシやプロファイルを回す処理、人を装う遅延、自動エンゲージメント。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - 受け渡し先は 8章 2、プロキシは 8章 5 を参照。
  - 移植。既定は移植しない。ProxiVPS（v2rayN）を移植元にする場合も、コードとライセンスを読んでから決める。
  - 反応バーの中身。既定は件数だけ。コメント本文まで流すなら、IG は Meta アプリが、X は従量課金が要る。

### 3.3 F3 内蔵ブラウザと統合分析

- **理解**:
  - ペインの中の軽いブラウザ。タブ、アドレスバー、プロファイル切替、任意のプロキシ、自分たち用のカスタマイズを持つ。
  - 全 SNS の分析を合算する（convinde ＝ combined）。オーディエンス（年齢・性別・国）を足し、Sankey で流れを見る。
  - スケッチは、ブラウザで YouTube Studio を開き、その横に Sankey を置く形。
  - F2・F3 の要望は、CLAUDE.md の「WebView のサイドパネルとクリップに留める」と、REQUIREMENTS の「拡張・独自 Cookie JAR はしない」を超える。8章 5 で確認し、承認後に 3 文書（CLAUDE.md・REQUIREMENTS.md・decisions.md）を直す。もとの理由だったセキュリティ負担（Arc の終了理由。Arc は 2026-12-22 に終了予定）は今も有効なので、段階を分けて入れる。
- **作り方（ブラウザ）**:
  - 子 WebView を使い、プロファイル層は F2 と共通にする。M2 では、サイドパネル 1 枚・プロファイル 1・プロキシなしで始める。
  - on_navigation で http/https 以外を拒否する。新しいウィンドウは、同じプロファイルの新タブで開く。ダウンロードは確認してから inbox/ に保存する。
  - カスタマイズの第 1 段（M5）は、サイト別の CSS を initialization_script で注入すること。後で読み取り専用の JS も許す。用途は見た目の調整、要素を隠すこと、クリップ用の読み取りに限る。
  - 第 2 段（M7）は WebView2 拡張。Windows のみで、展開済みフォルダから入れ、実験扱いにする。
- **作り方（セキュリティ）**:
  - Tauri はすべての WebView に `__TAURI_INTERNALS__` と IPC スクリプトを入れる。リモートページからの invoke を止めているのは capability だけ。
  - ブラウザ用 WebView のラベルは、どの capability にも入れない。remote.urls は使わない。
  - 「リモートからの invoke は拒否される」ことを、CI のテストで固定する（M2）。
- **作り方（クリップ）**:
  - アプリ側から eval_with_callback で、選択文字列・title・URL・og 情報を読む。ページからアプリへ押し込む経路は作らない。
  - スクショは with_webview 経由で、WebView2 の CapturePreview を呼ぶ。
  - 保存先は `clips/<日付>-<slug>.md` と `clips/assets/`。受け取った文字列はエスケープしてから Markdown にする。
- **作り方（ログイン）**: SNS へはユーザーが手でログインする。分析の OAuth はシステムブラウザで行う（ループバック＋PKCE）。
- **作り方（分析）**:
  - コネクタは youtube / instagram / tiktok / x（既定オフ）/ postiz / csv・手入力。取得は手動の「更新」ボタンから始める。
  - ディスク上の置き場:
    - `analytics/raw`: API の生レスポンス
    - `analytics/snapshots`: 正規化した JSONL
    - `analytics/imports`: CSV と列の対応表
    - `analytics/dashboards`: *.dash.json
    - `analytics/reports`: 週次メモ
  - SQLite は作り直せる索引にする。指標は platform 付きの名前で持つ（各社の views は定義が違うため）。
  - オーディエンスの取り方:
    - YouTube: ageGroup と gender の viewerPercentage。
    - IG: follower_demographics。フォロワー 100 人未満では返らない。上位 45 件までで、最大 48 時間遅れる。
    - TikTok: Display API には属性がない。API for Business の `/business/get/` に audience_* がある（user.insights スコープ、フォロワー 100 人以上、申請フォームが必要）。
  - Sankey は、ECharts の SankeyChart を echarts/core から必要な分だけ遅延ロードする。DAG が前提なので、段の組み方は固定テンプレにする。
    - 例: YouTube の流入元 → 動画 → 視聴回数。
    - 例: プラットフォーム → 投稿形式 → 反応の内訳。
    - 「閲覧 → いいね」のように足し算が成り立たない流れは描かない。
- **参考 OSS**:
  - wry/Tauri（依存）
  - Min（Apache-2.0、タブの UX と分離の設計）
  - Ferdium（設計）
  - electron-chrome-extensions（MIT、Electron に移るときの比較材料）
  - Postiz（AGPL、API だけ使う）
  - ECharts（Apache-2.0、依存）
  - d3-sankey（BSD-3-Clause、第二候補）
  - Umami（MIT、画面構成）

| 外部 API | 条件 | 費用 |
|---|---|---|
| YouTube Analytics v2 | OAuth が必須で、API キーだけでは使えない。スコープは yt-analytics.readonly。同意画面が Testing のままだと、リフレッシュトークンが 7 日で切れる | 金銭の記載はなく、クォータ制（値は未確認） |
| YouTube Data v3 | 2026-06-01 から、search.list と videos.insert はそれぞれ 1 日 100 回の専用枠。それ以外は 10,000 ユニット/日 | 金銭の記載なし |
| Instagram Insights | instagram_business_basic と manage_insights。トークン交換に client_secret が要るので、配布アプリには埋め込めない。長期トークンは約 60 日 | 料金の記載なし。レート制限は 4800 × インプレッション数 / 24h |
| TikTok Display | user.info.stats、video.list。サンドボックス 5 個、ターゲット 10 アカウント。本番には審査が要る | 不明 |
| X | non_public_metrics は、自分の投稿で作成から 30 日以内のものだけ。代わりに business.x.com から CSV を書き出せる（1 回 30 日分・3,000 投稿まで） | 従量課金なので既定オフ |
| Postiz | `/analytics/:integration`、`/analytics/post/:postId` | 自前ホストならソフト代は要らない |

- **MVP**（Windows のみ。マイルストーンごとに分ける）:
  - M2: 1 ペインのブラウザ（サイドパネル、プロファイル 1、プロキシなし）、ナビゲーション規則、クリップ、リモート invoke 拒否の CI テスト。
  - M5: プロファイル 2〜3、任意のプロキシ（認証なし）、サイト別の CSS。ProfileManager は F2 と共有する。
  - M6:
    - 各アカウントの公式分析ページを、正しいプロファイルで開くブックマーク。
    - CSV・手入力の取り込みと、YouTube Analytics API の 1 本。
    - KPI カード、時系列、Sankey 1 種。
  - MVP に入れないもの: X API、WebView2 拡張（M7）、定期取得、IG と TikTok の API。
- **リスク**:
  - IPC の露出。
  - OAuth の秘密情報とアプリ審査が、配布の壁になる。
  - Google ログイン: Google は 2021 年から、埋め込みフレームワークでのサインインをブロックすると発表している。YouTube Studio に入れるかは実機で確かめる。弾かれたらシステムブラウザで開く。UA の偽装はしない。
  - 指標の定義が変わる（IG の impressions は廃止された）。
  - 拡張: MV3 は読み込めるという利用者の報告がある。ポップアップやサイドパネルは出ない。対応範囲は公式に書かれていないので、実機で確かめる。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - ブラウザの範囲は 8章 5 を参照。
  - 分析の対象。既定は自分のアカウント専用（自分で登録する BYO アプリ）。他の人に配る製品にするなら、OAuth の秘密情報の置き場が要る。
  - 「our own extension」の意味。既定は自前のサイト別 CSS で、Windows 専用。既存の Chrome 拡張を入れたいなら、M7 の実験で扱う。
  - Sankey の流れ。既定は本文の 2 テンプレ（流入元 → 動画 → 視聴回数、プラットフォーム → 投稿形式 → 反応の内訳）。

### 3.4 F4 Obsidian 風の Markdown メモ

- **理解**:
  - スケッチは Obsidian の画面そのもの。タブ、パンくず、本文、重ねたグラフ、「0 backlinks」と文字数を出すステータスバーがある。
  - 「md viewer」は、閲覧だけでなく編集も含む。「linking note」は、[[wikilink]]・バックリンク・グラフのこと。
  - 「for human and AI」は、同じファイルを Claude Code も読み書きできること。
  - 「simple」の範囲は、エディタ、リンク、タグ、Properties、検索、スイッチャー、グラフまで。プラグイン、同期、Publish、Dataview は入れない。
  - 既存の保管庫を壊さずに開けることが必須。
- **作り方（エディタと保存）**:
  - エディタは CodeMirror 6。最初は、ソース表示と閲覧表示の切り替えで出す。
  - ライブプレビューは後で足す。SilverBullet の CM6 実装（MIT）を流用する。
  - WYSIWYG（Milkdown など）は、既存の書式を正規化しうるので採らない。
  - 閲覧表示の HTML は pulldown-cmark（ENABLE_WIKILINKS）で作り、ammonia でサニタイズする。
  - 保存では、改行コード（lineSeparator を固定）と BOM を保つ。一時ファイルに書いてから rename する。保存前に hash/mtime を照合し、外部で変わっていたら上書きせず、差分バナーを出す。
  - frontmatter の編集は eemeli/yaml の Document API で行い、コメントと並び順を保つ。Rust 側の読み取りは yaml-rust2 か saphyr にする（serde_yaml は保守終了）。
  - .obsidian は読むだけにする。ドットで始まるフォルダには書かない。
- **作り方（索引）**:
  - Rust の vault-core で、ignore による走査と、notify ＋ debouncer による監視を行う。
  - rusqlite の bundled ビルドは FTS5 が有効。notes / links / tags / headings / blocks の表を持つ。
  - 全文検索は FTS5 trigram。2 文字以下の語（「動画」「脚本」）は trigram に当たらないので、本文を直接走査する経路に切り替える。
  - 起動時は前回の索引ですぐ画面を出し、mtime+size が変わった分だけ解析し直す。全再構築のコマンドも付ける。
  - リンク解決は Obsidian に合わせる。パスなしのリンクはファイル名で探す。大文字小文字は無視し、NFC に正規化する。エイリアス、#見出し、#^id も扱う。実際の保管庫のコピーで回帰テストを作る。
- **作り方（グラフと AI）**:
  - グラフは sigma ＋ graphology で描き、ForceAtlas2 を Web Worker で回す。既定はローカルグラフ（深さ 1〜2）。
  - ステータスバーに、バックリンク数と文字数を出す。
  - AI 向けの基本は、Claude Code が素のファイルを直接読むこと。
  - 同梱 CLI の `<appId>-vault` を付ける。コマンドは search/read/backlinks/links/tags/neighbors で、JSON を出力する。読み取り専用。
  - 後で `<appId>-vault mcp`（stdio、rmcp）を足す。書き込みは既定でオフ。オンにしても許可フォルダに限り、revision の一致を必須にする。
  - `claude mcp add` のコマンドはアプリが表示するだけで、実行はユーザーがする。
  - 要約やリンク提案は claude -p で行う。起動の規則は 4章「claude -p の起動」にまとめる。
  - Obsidian 公式 CLI（本体の起動が前提）と、Local REST API プラグインには頼らない。
- **参考 OSS**:
  - CodeMirror 6（MIT、依存）
  - SilverBullet（MIT、コード流用）
  - markdown-oxide（Apache-2.0、流用可。serde_yaml の部分は置き換える）
  - Foam（MIT、設計）
  - sigma/graphology（MIT）
  - obsidian-mcp（MIT、設計のみ。Node 22 が前提なので Rust で書き直す）
  - Basic Memory（AGPL、設計のみ）
  - Zettlr（GPL、設計のみ）
- **外部 API**: Claude Code のみで、Pro/Max のサブスクの範囲で使う。上限に達したときに usage credits を有効にすると追加課金になりうる。アプリはこの設定に触れず、設定画面に注意を出す。
- **MVP**:
  - 保管庫を開く（.obsidian には書かない）。
  - ソース編集と閲覧。[[ の補完と、Ctrl+クリックでのリンク移動。
  - バックリンクと発リンク、タグ、アウトライン。
  - Ctrl+P（Ctrl+O でも開く）のスイッチャーと、Ctrl+Shift+F の全文検索。
  - スカラーとリストだけを編集できるプロパティ欄。
  - ステータスバー、ローカルグラフ、読み取り専用の `<appId>-vault`。
- **リスク**:
  - 保管庫を壊す。開いて保存しても差分が出ないことを、往復テストとして CI に入れる。
  - Obsidian、Claude Code、同期ツールとの同時編集。
  - ライブプレビューの細部（表、リスト、IME）。
  - 大きな保管庫での性能。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - Obsidian と同時に開くかは、8章 6 を参照。
  - プラグイン記法。既定では、Dataview などの記法は生テキストのまま表示し、触らない。ノートのおおよその件数を教えてほしい（性能の目標に使う）。
  - ライブプレビュー。既定は後回し（ソース表示と閲覧表示の切り替えで始める）。
  - グラフ。既定は今のノートの周辺を見るローカルグラフ。保管庫全体のグラフは M7。

### 3.5 F5 即席絵コンテとテンプレート

- **理解**:
  - 動画やプロジェクトごとに、絵コンテの場所が 1 つある。
  - ボタン 1 つで 2×3 の枠が出て、各パネルの下に説明を書く線がある。台本があれば、その区切り（フック、シーン、CTA）から自動で並ぶのが理想。
  - 下地は Excalidraw。
  - photography templates は撮影の型（ショットサイズ、アングル、構図ガイド、照明図、商品撮影）と読む。動画のショット指示か、写真撮影か、両方かはまだあいまい。
- **作り方**:
  - Excalidraw（MIT）は 0.18.1 に固定し、1 プロジェクト 1 シーンにする。フレームをパネルにする。キャプションもフレームの中に置き、フレーム単位で書き出したときに説明が入るようにする。
  - ディスク上の置き場は `projects/<日付>_<slug>/`。
    - project.md: aspect などを持つ。
    - script.md: `## B01 フック` の見出しを beat にし、直下に shot/dur/vo の箇条書きを置く。
    - storyboard.excalidraw: files は持たない。customData に panelId と beatId を、link に `<appId>://beat/B01` を入れる。
    - assets/<sha1>: fileId は内容の SHA-1 なので、同じ画像は 1 回だけ保存される。
    - exports/。
  - ⚡生成はルールベースで、オフラインで動く。beat からカードを格子に並べる（16:9 は 3 列、9:16 は 5 列）。台本がなければ 2×3 の空枠を出す。
  - 台本との同期は、追加と更新だけにする。消えた beat のカードは消さず、「孤立」の印を付ける。ユーザーの絵は消さない。差分の計算は純関数にしてテストする。
  - クリップから beat へのリンク: M2 でボードに置いたクリップを beat に結び付ける。script.md の beat の直下に `[[clips/…]]` のリンクを足し、パネルにはクリップの画像を置く。
  - 撮影ライブラリ（.excalidrawlib）は自作して同梱する。中身は縦横比の枠、三分割などのガイド、ショットサイズ別の棒人間、アングル、カメラ移動、照明図、商品撮影の型。棒人間は Stick people（MIT）を著作権表示付きで使える。
  - パネルから台本の見出しへは onLinkOpen で飛ぶ。見出しのサムネからパネルへは scrollToContent で飛ぶ。
  - フォントは dist/prod/fonts を同梱し、EXCALIDRAW_ASSET_PATH をローカルに向ける（既定では CDN から取る）。CJK 用の Xiaolai は仮名を含む。
  - 書き出しは PNG（全体とフレーム単位）と、jsPDF で画像を並べた PDF。MVP では日本語のキャプションを画像に焼き込み、PDF へのフォント埋め込みを避ける。書き出しの処理は adapter 1 ファイルに閉じ込める（master で exportScene への破壊的変更が予定されているため）。
  - AI は後で、opt-in で足す。
    - claude -p に `--output-format json --json-schema` を付けて、beat ごとの計画を作らせる。差分をユーザーが承認してから script.md に書く。
    - 台本は stdin で渡す（上限 10MB）。
    - 起動の規則（空の作業フォルダ、道具と MCP を切る、API キーを外す、`--bare` を使わない）は、4章「claude -p の起動」に従う。
- **参考 OSS**:
  - Excalidraw と excalidraw-libraries（MIT）
  - Storyboarder（ライセンスが不明なので設計のみ）
  - Krita Storyboard Docker（GPL 系、設計のみ）
  - obsidian-excalidraw-plugin（AGPL、形式の互換だけを狙う）
  - jsPDF（MIT）
  - fountain-js（MIT、後で使う）
- **外部 API**: claude -p（サブスク内）。AI 画像生成 API は多くが従量課金なので、MVP には入れない。
- **代わりの案**:
  - tldraw は本番でライセンスキーが要る（キーがないと 5 秒後に描画が止まる）。hobby ライセンスでは透かしが必須。既定にはしない。
  - Konva で専用の UI を作ると、作り直す部分が多い。
- **MVP**:
  - ⚡生成（台本から、または 2×3 の空枠）。16:9 と 9:16 に対応。
  - オフラインで動く Excalidraw と、assets/ への画像の保存。
  - 約 20 アイテムの撮影ライブラリ 1 本。
  - パネルと見出しの相互ジャンプ。クリップから beat へのリンク。
  - PNG と簡単な PDF の書き出し。AI は入れない。
- **リスク**:
  - beat とパネルのずれ。
  - Excalidraw の API の変更。
  - 画像を外に出すと、excalidraw.com などで開いたときに画像が欠ける。画像込みで書き出す機能を別に用意する。
  - 範囲が膨らむ（ペン描画、アニマティック）。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - 縦横比。既定は 16:9 と 9:16 の両方。
  - photography templates の意味。既定では、動画のショット指示と読む。
  - パネルの描き方。既定は手描きと画像貼りの両方。
  - ファイル形式。既定は素の .excalidraw。Obsidian の .excalidraw.md に揃えたいなら教えてほしい。

### 3.6 F6 タイル型のタブ分割

- **理解**:
  - 新しいタブを開くたびに、今のエリアを半分に割る（1/2 → 1/4 → 1/8）。
  - スケッチは、左に縦長が 1 枚あり、右を再帰的に割る dwindle 型（Hyprland）。
  - 暗黙の要求: キーボードで割る・移る・閉じる。境界線をドラッグできる。閉じたら隣が空きを埋める。配置を覚える。小さすぎるペインを作らない。
- **作り方**:
  - TS の純関数で二分木を持つ。分割は `Split{dir, ratio, a, b}`、葉は `Leaf{tabs, activeTabId}`。
  - `layout(root, rect)` で、各ペインの矩形を自前で計算する。DOM ペインはその矩形に absolute で置く。同じ矩形を Rust に送り、WebView も合わせる。ResizeObserver の測定に頼らないので、ずれにくい。
  - 新タブの既定は dwindle。フォーカス中のペインを割り、幅 > 高さなら左右、そうでなければ上下に割る。設定で、交互・最大のペインを割る（Zellij 流）・向き固定を選べる。
  - 最小サイズは DOM ペインが 320×200、Web ペインが 400×300（仮値）。下回るなら分割せず、同じペインのタブに積む。表示するペインは 8、ライブの WebView は 4〜6 まで（仮値、実測で決める）。
  - キー:
    - Ctrl+T: 分割して開く
    - Ctrl+Shift+T: 同じペインにタブで開く
    - Ctrl+W: 閉じる（兄弟のペインが空きを埋める）
    - Alt+矢印: フォーカス移動
    - Alt+Shift+矢印: 5% ずつリサイズ
    - Ctrl+Shift+Enter: ズーム
  - 配置は app data の layout.json に自動保存する。名前付きレイアウトは、opt-in で `.<appId>/layouts/` に書き出す。URL のクエリ、Cookie、トークンは保存しない。
  - プリセット「リサーチ（Web｜ボード｜メモ）」で、楔を 1 キーで出す（M3）。
  - X/IG/TikTok は iframe への埋め込みを拒否するヘッダーを返す（2026-11-28 に確認）。だから Web ペインは子 WebView で作るしかない。矩形は rAF で間引き、1 回の invoke にまとめて送る。
  - オーバーレイ・ガード:
    - メニューと右クリックメニューはネイティブにする。
    - パレットやモーダルを開くときは、重なる Web ペインだけを画像に差し替えて hide し、閉じたら show する。
    - ドラッグ中は、すべての Web ペインを画像にする。
    - 画像は CapturePreview で撮る（Tauri 本体に撮影 API はない）。
  - メモリ: 非表示のペインには TrySuspend（IsVisible=false が条件）。見えているが使っていないペインは MemoryUsageTargetLevel=LOW にする。この 2 つは併用しない。
- **参考 OSS**:
  - Hyprland（BSD-3-Clause）と bspwm（BSD-2-Clause）: 分割規則
  - Zed pane_group（GPL）: 設計のみ
  - Zellij（MIT）
  - Wave Terminal の layoutTree.ts（Apache-2.0、表示を残せば移植可）
  - VS Code splitview（MIT、分割線の移植可）
  - react-mosaic（Apache-2.0、木の形式の比較）
  - dockview（MIT の部分だけ、代わりの案）
- **外部 API**: Tauri の子 WebView API（unstable。#11376 と #10011 が未解決）と、WebView2 の COM API（Windows のみ）。どちらも無料。
- **MVP**:
  - M1: 純関数とユニットテスト。Ctrl+T の dwindle 分割、ペイン内のタブ、分割線のドラッグ、フォーカス移動、ズーム。自動保存。
  - M2: Web ペイン 1 種。オーバーレイ時は、ファビコンとタイトルの代替表示にする（画像は使わない）。
  - M3: 「リサーチ」プリセット。
- **リスク**:
  - DOM が隠れる。
  - 白画面や、最後の子しか描かれない不具合。
  - リサイズ中のずれ。
  - キーを奪われる。
  - ペインが小さくなりすぎる。
- **確認したいこと（既定で進める。違えば教えてほしい）**:
  - 新タブの開き方。既定は常に分割（スケッチどおり）。
  - 分割の向き。既定は縦横比で自動。

## 4. 技術スタックの推奨

**推奨**: Tauri 2 ＋ React/TypeScript ＋ Vite で、Windows から作る。Tauri は 2.12.7 に固定する（profile_identifier を含む 2.13 が出たら再評価）。採用は条件付きで、撤退先は Electron。

**理由**:
- WebView2 は Chromium 系。data_directory、proxy_url、拡張、initialization_script を使えば、F2・F3・F6 に最低限必要な機能が Windows でそろう。
- 殻が軽く、REQUIREMENTS の「Zed のように軽い」と合う。
- Excalidraw と CodeMirror は、どちらのスタックでも同じ Web 資産として使える。
- ブラウザ機能だけを比べると Electron が強い。partition＋setProxy＋'login' で認証付きプロキシを扱え、Win と mac で同じエンジンになり、Ferdium という前例もある。だから撤退基準を先に決めておく。

**分担**:
- Rust の core（Tauri に依存させない）: 走査、監視、frontmatter、索引、リンクグラフ、ファイル操作、ジョブ（ffmpeg、キューの送信、分析の取得）、claude -p の起動（下の規則に従う）。
- WebPaneHost（Rust）: WebView の生成・配置・表示、プロファイルとプロキシ、撮影、キー転送。
- TS/React: 画面のすべて。Rust とは invoke と event だけでつなぐ。
- core を切り離しておけば、Electron に移ったときも stdio JSON-RPC の sidecar として使い回せる。

**claude -p の起動**（AI 機能はすべてこの規則を通す。3.4・3.5 などはここを参照する）:
- cwd は空の一時フォルダにする。-p は作業フォルダの hooks と .mcp.json を読むため。
- `--tools ""` を付けて組み込みツールを切る。ただし、これは MCP ツールには効かない。
- `--strict-mcp-config` と空の `--mcp-config '{"mcpServers":{}}'` を付けて、MCP を読ませない。空のフォルダで起動しても、user スコープ（~/.claude.json）の MCP サーバーは読み込まれるため。
- 子プロセスの環境から ANTHROPIC_API_KEY と ANTHROPIC_AUTH_TOKEN を外す。残っていると、-p がそのキーで動いて従量課金になる。
- `--bare` は使わない。OAuth を読まず、API キーが要るため。
- user 設定の hooks は、これらを付けても動く。挙動はスパイクで確かめる。
- 入力は stdin で渡し（上限 10MB）、出力は `--output-format json --json-schema` で受ける。structured_output がなければ失敗として扱う。
- 毎回ユーザーの操作をきっかけにし、自動では実行しない。

**データの置き場（ファイルが正）**:
- ワークスペース: `notes/` `clips/` `projects/<日付>_<slug>/` `boards/` `posts/` `queues/` `analytics/` `inbox/`。アプリ用の `.<appId>/` は opt-in のときだけ置く。appId は設定の 1 か所で持つ（仮に marktr）。
- app data: `index.sqlite` `layout.json` `profiles.json` `webview-profiles/<uuid>/`（Cookie はここにだけ置く） `journal/` `presets/` `bin/ffmpeg/`。
- 秘密情報は OS の資格情報ストア（keyring crate）に置く。対象は API キー、OAuth トークン、プロキシのパスワード、Webhook の URL。JS 側には渡さない。

**却下した案**

| 案 | 良い点 | 採らない理由 |
|---|---|---|
| Electron | 認証付きプロキシ、Win と mac で同じエンジン、Ferdium の前例 | Chromium と Node を同梱するので重い。撤退先として残す |
| GPUI / Zed の fork | ネイティブで速い | Excalidraw や CodeMirror が使えず、結局 WebView が要る。gpui-webview は Windows でオーバーレイを覆う。zed と workspace の crate は GPL |
| Tauri v3 ＋ CEF | Chromium を同梱し、WebView ごとにプロキシを持てる | tauri-runtime-cef は 3.0.0-alpha.7 で、安定版がない。監視だけにする |
| Wails v3 / Qt WebEngine | — | Wails は Windows で同じ WebView2 の制約を受ける。Qt は、文書上はプロキシがアプリ全体の設定（QNetworkProxy::applicationProxy）で、プロファイル単位の記述がない。React の資産とも合わない |
| dockview / react-mosaic でタイル | 機能がそろっている | WebView の重なりは解決しない。dockview の方向キー移動などは Enterprise 限定。自前の木を推す（dockview の MIT 部分は代わりの案として残す） |

**技術リスクの上位**:
1. 子 WebView が DOM のメニューやモーダルを覆う（#15682）。
2. 複数 WebView が unstable 機能であること。白画面や描画の不具合（#11376、#10011）があり、API も変わりうる。
3. プロキシごとに別の UDF（ユーザーデータフォルダ）になり、プロセスとメモリが増える。プロキシ認証の口もない。
4. リモートページに IPC スクリプトが入る。防御は capability の設定だけ。
5. Windows の DnD 競合。dragDropEnabled と HTML5 の DnD が、ツリー・Excalidraw・Web ペインでぶつかる。
6. 埋め込み WebView での Google ログインのブロックと、macOS との差（proxy は macOS 14 以上、拡張は使えない）。

**Week-1 スパイク（M1 の前）**（使い捨てフォルダで行う。npm/cargo を使うので、ユーザーの合意が先）
- 1 日目: add_child で Web ペインを 4 枚出す。自前の木と矩形を同期し、タブの切り替えで hide/show する。WebView は async で作る。
- 2 日目: data_directory を分け、2 枚に proxy_url を付ける。分離、再起動後もログインが残るか、プロセス数、メモリを記録する。Google・IG・X・TikTok のログインも試す。
- 3 日目: 重なりの回避策を 3 つ比べる（ネイティブのポップアップ、透明なオーバーレイ WebView、スクショ差し替え）。Excalidraw をフォント同梱のオフラインで動かし、CodeMirror のペインも出す。
- 4 日目: eval_with_callback でクリップし、clips/*.md に書く。Excalidraw へのドロップと dragDropEnabled の競合を確かめる。リモートからの invoke が拒否されるテストを書く。claude -p の起動規則（MCP が読まれないか、hooks がどう動くか、キーが外れているか）を試す。
- 5 日目: K1 と K2 を、半日かけて Electron で再現して比べる。結果を decisions.md に記録する。
- **撤退基準**（1 つでも満たせなければ Electron に移る）:
  - K1: 別プロファイルの Web ペイン 4 枚（うち 2 枚はプロキシ付き）を 30 分スクロールしても落ちない。再起動後もログインが残る。Cookie がプロファイル間で漏れない。
  - K2: メニュー、パレット、モーダルが、Web ペインの上で実用になる。
  - K3: 分割線をドラッグしている間、位置のずれが目立たない。
  - K4: クリップと、ボードへのドロップが動く。

## 5. 作らない線と代わりの道

| やらないこと | 代わりにやること |
|---|---|
| IG/X/TikTok の Web UI を自動でクリック・入力して投稿する | posts/*.md で計画し、公式 API か Postiz/Typefully/Buffer に受け渡す |
| 多数のアカウントを、回すプロキシやプロファイルで別人に見せる | 1 プロファイル ＝ 自分の 1 アカウント。プロキシは手動閲覧用で、固定 1 つの任意設定 |
| 同じ文面を複数の X アカウントに流す | 受け渡しの前に止め、文面を変えてもらう |
| 自動 DM・自動いいね・自動フォロー | 反応バーで見るだけ。返信はユーザーが列で手で行う |
| DOM のスクレイピングで反応や数字を取る | 公式 API、受け渡し先の分析、CSV を使う |
| UA の偽装でログインのブロックを回避する | システムブラウザで開き、分析は API で取る |

理由は、X の自動化ルールと TikTok の監査基準が禁じており、アカウント停止のおそれがあるため。

## 6. OSS の参考リスト

| プロジェクト | URL | ライセンス | 何を借りるか | 使い方 | 注意 |
|---|---|---|---|---|---|
| Tauri / wry | github.com/tauri-apps/tauri | Apache-2.0 OR MIT | 殻、子 WebView、proxy_url、sidecar | 依存 | add_child は unstable。2.12.7 に固定（profile_identifier を含む 2.13 が出たら再評価） |
| muda | github.com/tauri-apps/muda | Apache-2.0 OR MIT | ネイティブメニュー | Tauri 経由 | Windows ではアクセラレータに TranslateAcceleratorW が要る |
| Electron | github.com/electron/electron | MIT | 撤退先 | 依存（候補） | `<webview>` タグは公式が非推奨 |
| Excalidraw | github.com/excalidraw/excalidraw | MIT | ボードと絵コンテの本体 | 依存 | 0.18.1 に固定。フォントを同梱する |
| excalidraw-libraries | github.com/excalidraw/excalidraw-libraries | MIT | Stick people などの素材 | コード流用 | 著作権表示を同梱する |
| CodeMirror 6 | codemirror.net | MIT | エディタ | 依存 | GitHub はアーカイブ済み。npm での配布は続いている |
| SilverBullet | github.com/silverbulletmd/silverbullet | MIT | CM6 の wikilink とライブプレビュー | コード流用 | 表示を同梱する |
| markdown-oxide | github.com/Feel-ix-343/markdown-oxide | Apache-2.0 | リンク解析とバックリンク | コード流用 | serde_yaml の部分は置き換える。NOTICE を残す |
| Foam | github.com/foambubble/foam | MIT | リンク解決とグラフの UX | 設計のみ | GitHub の表示は NOASSERTION |
| sigma.js / graphology | github.com/jacomyal/sigma.js | MIT | グラフ描画と FA2 | 依存 | — |
| pulldown-cmark | github.com/pulldown-cmark/pulldown-cmark | MIT | Markdown 解析と wikilink | 依存 | 0.13 以降で使う |
| ammonia | github.com/rust-ammonia/ammonia | MIT OR Apache-2.0 | 閲覧表示の HTML サニタイズ | 依存 | — |
| rusqlite | github.com/rusqlite/rusqlite | MIT | SQLite、FTS5 | 依存 | bundled ビルドで FTS5 が有効 |
| keyring | crates.io/crates/keyring | MIT OR Apache-2.0 | OS の資格情報ストア | 依存 | 秘密情報はファイルに書かない |
| yaml（eemeli） | github.com/eemeli/yaml | ISC | コメントを保つ frontmatter 編集 | 依存 | — |
| saphyr / yaml-rust2 | crates.io/crates/saphyr | MIT OR Apache-2.0 | Rust の YAML 読み取り | 依存 | serde_yaml は保守終了 |
| notify | github.com/notify-rs/notify | CC0-1.0 | ファイル監視 | 依存 | debouncer は MIT OR Apache-2.0 |
| ignore | github.com/BurntSushi/ripgrep | Unlicense OR MIT | 走査と gitignore | 依存 | — |
| nucleo | github.com/helix-editor/nucleo | MPL-2.0 | あいまい検索 | 依存 | — |
| trash | github.com/Byron/trash-rs | MIT | ゴミ箱への移動 | 依存 | — |
| gitoxide | github.com/GitoxideLabs/gitoxide | MIT OR Apache-2.0 | git の状態 | 依存（後で） | fs-monitor は未実装 |
| dnd-kit | github.com/clauderic/dnd-kit | MIT | ツリーの DnD | 依存 | Pointer センサーで使う |
| TanStack Virtual | github.com/TanStack/virtual | MIT | 仮想スクロール | 依存 | — |
| react-arborist | github.com/brimdata/react-arborist | MIT | ツリーの選択モデル | 設計のみ | react-dnd（v4 では peer）が Tauri の DnD とぶつかる |
| cmdk | github.com/pacocoursey/cmdk | MIT | パレット | 依存 | — |
| @xterm/xterm | npmjs.com/package/@xterm/xterm | MIT | ターミナルのペイン | 依存（後で） | — |
| tauri-plugin-decorum | github.com/clearlysid/tauri-plugin-decorum | MIT | Snap Layout を残すタイトルバー | 依存 | — |
| drag-rs | github.com/crabnebula-dev/drag-rs | Apache-2.0 OR MIT | アプリの外へのドラッグ | 依存 | — |
| clipboard-win | github.com/DoumanAsh/clipboard-win | BSL-1.0 | ファイル一覧のコピー | 依存 | 公式の clipboard-manager はファイルを扱えない |
| Apache ECharts | github.com/apache/echarts | Apache-2.0 | Sankey とグラフ | 依存 | echarts/core から必要な分だけ読む |
| d3-sankey | github.com/d3/d3-sankey | BSD-3-Clause | 自前の Sankey レイアウト | 依存（第二候補） | 最終 push は 2023-11 |
| jsPDF | github.com/parallax/jsPDF | MIT | 絵コンテの PDF | 依存 | 日本語は TTF の埋め込みが要る |
| fountain-js | github.com/jonnygreenwald/fountain-js | MIT | Fountain 台本の取り込み | 依存（後で） | — |
| FFmpeg（BtbN lgpl） | github.com/BtbN/FFmpeg-Builds | LGPL-3.0-or-later | 変換・圧縮 | 別プロセス | 同梱するならソースの提供と表記が要る。特許の確認も要る |
| ffmpeg-sidecar | github.com/nathanbabcock/ffmpeg-sidecar | MIT | ffmpeg の制御 | 依存（候補） | 既定の取得先は gyan.dev の GPL ビルドなので差し替える |
| HandBrake | github.com/HandBrake/HandBrake | GPL-2.0-only | Social プリセットの考え方 | 設計のみ | コードは写さない |
| organize | github.com/tfeldmann/organize | MIT | YAML ルールと sim | 設計のみ | Rust で書き直す |
| Czkawka | github.com/qarmin/czkawka | core は MIT | 重複検出 | 依存（後で） | krokiet と cedinia は GPL-3.0-only |
| LocalSend | github.com/localsend/localsend | Apache-2.0 | LAN 共有 | 設計のみ | プロトコル仕様のリポジトリにはライセンスの表示がない |
| Ferdium | github.com/ferdium/ferdium-app | Apache-2.0 | サービスごとのセッションとプロキシ | 設計のみ | 既定の partition はレシピで上書きされうる |
| ferdium-recipes | github.com/ferdium/ferdium-recipes | MIT | 未読表示の作り方 | 設計のみ | レシピごとに LICENSE が違うことがある |
| Min | github.com/minbrowser/min | Apache-2.0 | 軽いブラウザの UX | 設計のみ | Electron 製 |
| electron-chrome-extensions | github.com/samuelmaddock/electron-browser-shell | MIT | 拡張の UI | 設計のみ | Electron に移るときの材料 |
| Postiz | github.com/gitroomhq/postiz-app | AGPL-3.0 | 予約と分析の受け渡し先 | 別サービス（HTTP） | コードは写さない |
| Mixpost | github.com/inovector/mixpost | MIT | キューとカレンダーのモデル | 設計のみ | PHP 製 |
| Phanpy | github.com/cheeaun/phanpy | MIT | 列表示とタブ表示の切り替え | 設計のみ | — |
| Umami | github.com/umami-software/umami | MIT | ダッシュボードの画面構成 | 設計のみ | Plausible は AGPL |
| Zed | github.com/zed-industries/zed | 主に GPL-3.0-or-later | ツリー、ペイン、パレットの UX | 設計のみ | gpui は Apache-2.0 |
| VS Code | github.com/microsoft/vscode | MIT | file nesting、分割線 | 設計 / コード流用 | 表示を残す |
| Hyprland / bspwm | github.com/hyprwm/Hyprland | BSD-3 / BSD-2 | dwindle の規則 | 設計のみ | — |
| Zellij | github.com/zellij-org/zellij | MIT | 最大ペインを割る方式、5% 刻み | 設計のみ | — |
| Wave Terminal | github.com/wavetermdev/waveterm | Apache-2.0 | TS のタイル木の操作 | コード流用 | NOTICE を残す |
| react-mosaic | github.com/nomcopter/react-mosaic | Apache-2.0 | 木の JSON 形式 | 設計のみ | react-dnd に依存する |
| dockview | github.com/mathuo/dockview | core/react は MIT | タブの DnD（代わりの案） | 依存（候補） | dockview-enterprise は商用なので使わない |
| rmcp | github.com/modelcontextprotocol/rust-sdk | Apache-2.0 | `<appId>-vault` の MCP | 依存 | stdio だけで使う |
| obsidian-mcp | github.com/StevenStavrakis/obsidian-mcp | MIT | ツールの分け方、revision | 設計のみ | Node 22 が前提 |
| Basic Memory / Logseq / Zettlr | github.com/basicmachines-co/basic-memory ほか | AGPL / AGPL / GPL | 人と AI のメモ、エディタの UX | 設計のみ | コードは写さない |
| Storyboarder | github.com/wonderunit/storyboarder | 不明（LICENSE なし、EULA） | 絵コンテの UX | 設計のみ | コードは写さない |
| Krita Storyboard Docker | invent.kde.org/graphics/krita | GPL 系 | パネルの項目と書き出しの UI | 設計のみ | — |
| obsidian-excalidraw-plugin | github.com/zsviczian/obsidian-excalidraw-plugin | AGPL-3.0 | .excalidraw.md の形式 | 設計のみ | 形式の互換だけを狙う |
| tldraw | tldraw.dev | 本番はライセンスキー必須 | — | 使わない | キーの強制は回避しない |
| Remotion | github.com/remotion-dev/remotion | Remotion License | 動画の生成（将来） | 確認してから | 従業員 3 人を超える会社は会社ライセンスが要る |

**アプリ自身のライセンス方針**:
- 本体は Apache-2.0 にする（特許条項があるため。MIT でもよい）。リポジトリは private の 1-underestimate/marketr（2026-11-28 に決定）。public にするか、配布するかはユーザーの判断を待つ。
- MIT/Apache/BSD/ISC/CC0/Unlicense/BSL のものは、依存にもコード流用にも使える。THIRD_PARTY_NOTICES を同梱する。Apache-2.0 のコードを写したら NOTICE を残す。MPL-2.0（nucleo）は依存として使う。
- GPL/AGPL のものはコードを写さない。設計の参考か、別プロセス・別サービスとしての利用に限る。ただし注意が 3 つある。
  - 内部データ構造を交わすほど密につなぐと、別プロセスでも一体とみなされうる。
  - AGPL のものを改変してネット越しに提供すると、改変版のソースを出す義務がある。
  - 同梱して配るなら、その部分は元のライセンスの条件を守る。
- ffmpeg は LGPL ビルドを別プロセスで使う。GPL のビルド（gyan.dev、npm の ffmpeg-static）は同梱しない。
- CI で依存ライセンスの一覧を作る。上の表がその元になる。GPL/AGPL や商用限定のパッケージが混ざったら止める。

## 7. マイルストーン案

M1 の前に、Week-1 スパイク（4章）を行う。完了条件は、K1〜K4 の判定と計測値を decisions.md に記録していること。

| M | 目的 | 中身 | 完了条件 |
|---|---|---|---|
| M1 殻とメモ | 毎日開ける土台 | メニュー帯＋ネイティブのポップアップ、アイコンバー、パレット。ファイルツリー（監視、改名、移動、ゴミ箱、journal、Ctrl+P）。F4 の MVP。SQLite 索引。F6 の木・dwindle・DOM ペインの分割 | 既存の保管庫のコピーを開いて保存しても差分がゼロ。全再構築と差分更新で索引が一致する。オフラインで動く |
| M2 ボードとクリップ | 調べたものをボードに置く | Excalidraw のペイン（フォント同梱）。Web ペイン 1 枚（サイドパネル、プロファイル 1、プロキシなし）。ナビゲーション規則。クリップ（clips/*.md とボードへの配置）。簡易オーバーレイ・ガード（ファビコンとタイトルで代替表示）。リモート invoke を拒否する CI テスト | Web ペインで選んだ文とスクショが clips/*.md になり、ボードに置ける。メニューとパレットが Web ペインの下に隠れない。リモートからの invoke が拒否される CI テストが通る |
| M3 脚本・絵コンテ | 楔を完成させる | projects/ の雛形、⚡自動生成、撮影ライブラリ 1 本、パネルと見出しの相互ジャンプ、クリップから beat へのリンク、PNG/PDF、「リサーチ」プリセット | 6 beat の台本から、6 パネルがオフラインで出る。外部で script.md を書き換えても絵が消えない。記事を調べてから絵コンテと脚本の初稿までを、一画面で終えられる。build-in-public 用に、過程と決めたことを記録する（投稿するかはユーザーが決める） |
| M4 出す | 投稿の手前までつなぐ | ffmpeg の検出と「Discord 20MB」、コピーとドラッグでの書き出し、posts/*.md と一括割り当て、受け渡し先 1 つ。後半で X/IG/TikTok のプリセットと汎用変換 | 1 分の動画が 20MB 以下で出て、元のファイルは変わらない。10 本の投稿がルールで予約に入る。従量課金はゼロ |
| M5 プロファイルと SNS 列 | 複数アカウントを手で見る（8章 5 の承認が前提） | ProfileManager（F2・F3 共通）、プロファイル 2〜3 個から、固定プロキシ（認証なし）、サイト別 CSS。IG/X/TikTok の縦列、ページ送り、縦タブへの折りたたみ、キー転送 | 本番コードで K1 を満たす。Cookie が漏れない |
| M6 反応と分析 | 成果を企画に戻す | 反応バー（T0/T1、次に T2）、公式分析ページのブックマーク、YouTube Analytics、CSV の取り込み、IG（BYO アプリ）、スナップショット、KPI・時系列・Sankey | 投稿の成績を project.md から逆引きできる。X は承認がない限り API を使わない |
| M7 周辺機能 | 便利さを足す | 共有リンク（LAN → 自分のクラウド）、自動整理、全体グラフ、MCP、claude -p（要約・ルール案・絵コンテ計画）、WebView2 拡張（実験）、認証付きプロキシ、profile_identifier による統合、自動更新と署名、macOS | 機能ごとに、プレビューと Undo のテストがある |

順番の理由:
- M1〜M3 は、CLAUDE.md と REQUIREMENTS の順（殻とメモ → ボードとクリップ → 脚本）のとおり。
- プロファイルとプロキシを M5 に置くのは、F2 の列と ProfileManager を共有するため。
- M4 は複数プロファイルの WebView に頼らないので、M5 より先に出せる。
- Discord の 20MB 変換は他と独立しているので、急ぐなら M2 と並行して作れる。

## 8. ユーザーに決めてほしいこと

1. **配布と本体のライセンス**
   - 選択肢: 自分用のみ / 無料配布（OSS）/ 販売。
   - 推奨: 当面は自分用。本体は Apache-2.0 にし、リポジトリは今の private（1-underestimate/marketr）のまま持つ。
   - この判断で決まること:
     - ffmpeg を同梱するか（LGPLv3 の義務が生じる）。
     - OAuth の秘密情報をどこに置くか。
     - 署名の費用。Azure Artifact Signing は Basic が月 9.99 USD で、超過分が従量で加わる。
2. **予約の受け渡し先**
   - 選択肢:
     - Buffer: 無料で使える。IG/TikTok/X に対応（要確認）。ただし、メディアは公開 URL が必須。
     - Postiz Cloud: 月 US$29。ローカルファイルを /upload で送れ、分析 API もある。
     - Typefully: X 系のみ。
     - Postiz 自前ホスト: ソフトは無料。ただし、TikTok の監査と X の従量課金は自分持ち。
   - 推奨: メディア投稿が中心なら Postiz Cloud（7 日の試用で M4 を作る）。費用を 0 にしたいなら、Buffer で文字の投稿から始め、メディアの置き場を別に決める。
3. **X API（従量課金）**
   - 選択肢: 使わない / 月額の上限を付けて使う。
   - 推奨: 使わない（上限 0）。X の数字は、business.x.com の CSV と、X の分析画面を開く運用で代える。
4. **スパイクが撤退基準に当たったら、Electron に移ってよいか**
   - 推奨: はい。React の UI はそのまま使い、Rust の core は sidecar にする。
5. **ブラウザの範囲とアカウント・プロキシ**
   - 問い: WebView のまま、プロファイル・固定プロキシ・SNS 列まで広げてよいか（拡張は M7 の実験扱い）。これは CLAUDE.md の「WebView のサイドパネルとクリップに留める」と、REQUIREMENTS の「拡張・独自 Cookie JAR はしない」を超える。
   - あわせて決めること: 同時に開くアカウントの数と、プロキシの種類（なし / 自分の VPN が出す認証なしのローカル SOCKS / ID とパスワード付きの外部プロキシ）。
   - 推奨: はい。承認後に CLAUDE.md・REQUIREMENTS.md・decisions.md を直す。
     - M2 はプロファイル 1・プロキシなしで作る。プロファイルとプロキシは M5 で入れる。
     - プロキシは、なしか、v2rayN のローカル SOCKS（認証なし）だけから始める。
     - プロファイルは 3〜4 個まで。
6. **既存の Obsidian 保管庫と AI の書き込み**
   - 決めること: 同じ保管庫を Obsidian と同時に開くか。AI に許す書き込みの範囲（読むだけ / inbox/ai/ だけ / 全部）。
   - 推奨: 同時に開く前提で作る。AI は読むだけから始め、書き込みは許可フォルダに限る。

## 9. 事実確認の結果

**訂正された事実（本文の数字や計画を変えたもの）**

| 元の記述 | 確認後の事実 |
|---|---|
| BtbN の lgpl ビルドは LGPL-2.1-or-later | `--enable-version3` 付きでビルドされるので LGPL-3.0-or-later。リポジトリ（ビルドスクリプト）自体は MIT |
| TikTok の属性データは第三者の資料にしかない（反証） | 公式の API for Business の `/business/get/` に、audience_genders/countries/ages/cities/activity がある。user.insights スコープが要り、フォロワー 100 人以上が条件で、T+24〜48 時間で更新される。2026-03-20 からは申請フォームが必要 |
| Instagram のレート制限の式は不明 | 4800 × インプレッション数 / 24 時間（アプリとユーザーの組ごと）。Business Discovery と Hashtag Search は別枠 |
| 自分のアカウントなら Standard Access で足りる | 投稿とポーリングは足りる。Webhooks の comments/live_comments は、自分のアカウントでも Advanced Access が要る。Advanced Access には Business Verification が必須 |
| YouTube の videos.insert のコストは 1600 と 100 で食い違う | 2026-06-01 から、search.list と videos.insert はそれぞれ 1 日 100 回の専用枠になった。10,000 ユニット/日は、それ以外の合計枠。今は食い違っていない |
| TikTok v2 の like_count などのフィールド名は未確認 | v2 の Video Object に like_count、comment_count、share_count、view_count がある |
| 各社の分析 CSV 書き出しは不明 | X は business.x.com から CSV を書き出せる（1 回 30 日分・3,000 投稿まで）。YouTube Studio は「Export current view」（500 行まで）。IG と TikTok は未確認のまま |
| WebView2 の MV3 対応は不明 | 公式の対応一覧はない。WebView2 チームは「マニフェストの対応は Edge に合わせる」と回答しており、Edge は 2026-11 に一般向けの MV2 を終えた。MV3 は読み込めるという利用者の報告がある。ポップアップやサイドパネルは出ない。細かい範囲は実機で確かめる |
| Buffer API はサードパーティの OAuth に非対応で、公開ベータ | OAuth 2.0（PKCE）に対応し、他のユーザーのアカウントにもつなげる。App clients は Free 1 / Essentials 3 / Team 5。「公開ベータ」の公式表記はない。2026-05-12 の破壊的変更（assets の型）は事実 |
| Discord の無料 20MB は 2026-08-14 から | 公式 FAQ は「As of August 2026」としか書いていない。告知は 2026-08-13（米国時間）で、日本時間では 8/14 |
| Azure Artifact Signing の金額は不明 | Basic は 9.99 USD/月、Premium は 99.99 USD/月、超過分は 1 署名 0.005 USD。作成時に全額を請求し、日割りはしない |
| clipboard-manager は text/image/html を読み書きできる | HTML は書き込みだけ。ファイル一覧は扱えない |
| react-arborist は react-dnd に依存する | v4 以降は peerDependencies になっており、利用側が自分で入れる |
| gitoxide は Apache-2.0 | MIT OR Apache-2.0。gix-status の fs-monitor は未実装 |

本文の数字や計画に効かない訂正は、末尾の付録 A にまとめた（AFFiNE、blocksuite、Plausible、Kosmik、X のクレジット特典、Typefully の publish_at、Zed の notify、reparent、sidecar の権限、Ferdium の partition、data_store_identifier、CEF のブランチ、Krita、Storyboarder、dockview の項目数など）。

**未確認（実装前か実機で確かめること）**:
- 各サイトが狭い幅でモバイル表示になるか。ページタイトルに未読数を出すか。
- 埋め込み WebView2 で Google ログイン（YouTube Studio）が通るか。
- Instagram と TikTok Studio に、分析の CSV 書き出しがあるか。
- BtbN の lgpl ビルドに実際に入っているエンコーダー（`-encoders` で確認）。
- WebView2 で MV3 拡張がどこまで動くか（公式に対応範囲の記載がない）。
- Buffer と Postiz Cloud の TikTok・X への対応と、TikTok の公開投稿の可否。
- Discord Nitro の上限（公式記事で 500MB と 1GB に割れている）。Instagram の API 投稿上限（100 件と 50 件の記述がある）。
- Instagram API、IG Webhooks、TikTok Display API の料金。YouTube Analytics API のクォータ値。
- X の属性データを API で取る経路。Typefully Creator の価格（年額 US$99 は二次情報）。
- Tauri の各メソッドのプラットフォーム別の対応（proxy_url の macOS の条件と、拡張が Windows のみであることは確認済み）。profile_identifier を含む 2.13 のリリース時期。
- WebView2 の BasicAuthenticationRequested を、Tauri/wry 経由でプロキシ認証に使えるか。プロファイルごとの WebView2 プロセスのメモリ量。
- claude -p の起動規則。`--strict-mcp-config` と空の `--mcp-config` で、user スコープの MCP が読まれなくなるか。user 設定の hooks がどう動くか（スパイクで確認）。
- v2rayN のローカル SOCKS/HTTP が、既定で認証なしか（ユーザーの設定で確認）。

## 付録 A. 事実確認で訂正・保留になった項目（全件）

検討ワークフロー（2026-11-28）の裏取りで、refuted（誤り）または partly（一部訂正）になった項目。本文に効くものは 9章の表に反映済み。

| 判定 | 元の主張 | 確認後の事実 |
|---|---|---|
| partly | [F2] X API は従量課金で、サブスクはない。投稿作成は $0.015/件、URL 付きは $0.200/件、summoned は $0.010/件。無料の投稿枠はない。新規ユーザーには $20 のクレジット特典がある。 | 従量課金でサブスクがないこと、Post 作成の単価（$0.015 / URL 付き $0.200 / summoned $0.010）、公式の料金ページに無料の投稿枠が書かれていないことは、公式ページの記載と合っている。違うのは $20 の部分。新規ユーザー全員がもらえるわけではない。対象は支払い実績のないアカウントで、最初の有効なクレジットカードかデビットカードを登録し、さらに初回のクレジット購入を済ませたときに 1 回だけ付く。2026-10-13 以降は、カードを登録しただけでは付かない。これとは別に、初回の自動チャージ額と同額の特典が上限 $50 まで付き、合計で最大 $70 になる。無料クレジットは付与から 3 か月で失効し、現在は段階的に提供が広がっている途中。 |
| partly | Meta の Standard Access は、アプリに役割を持つユーザーにしか使えない。自分の Instagram プロフェッショナルアカウントだけなら Standard Access で足りる。Advanced Access には App Review と Business Verification が要る。 | 前半は公式文書どおり。Standard Access の権限はアプリに役割を持つユーザーにしか要求できず、「役割を持つ人だけが使うアプリなら Standard Access で足りる」とも書かれている。投稿（Content Publishing）の表にも Standard Access が選択肢として載っている。ただし例外がある。Instagram Webhooks の comments / live_comments 通知は、自分のアカウントだけでも Advanced Access が要る（Webhooks Setup に明記）。また同ページは Advanced Access に Business Verification が必須と書く一方、App Review については、冒頭では「権限・機能ごとに App Review で承認」、本文では「場合によっては追加の App Review が必要」となっていて、書き方が揺れている。 |
| partly | Instagram Platform のレート制限は Business Use Case 制限の対象。具体的な式は二次情報どうしで食い違っており、不明。 | BUC 制限の対象という点は正しい。例外として、Business Discovery と Hashtag Search は Platform Rate Limits の対象で、メッセージング系にはアカウント単位の別の上限がある。式は一次情報に明記されており、「不明」は誤り。メッセージング以外の呼び出しは、アプリとアプリユーザーの組ごとに直近 24 時間のローリング窓で数え、「Calls within 24 hours = 4800 * Number of Impressions」とされている。Impressions は、そのユーザーの Instagram プロフェッショナルアカウントのコンテンツが直近 24 時間に画面に表示された回数。 |
| partly | Typefully API v2 の publish_at には、日時、now、next-free-slot、null を指定できる。予約や公開には PUBLISH 権限のキーが要る。 | 作成（POST /drafts）の publish_at は "now"、"next-free-slot"、タイムゾーン付きの未来の ISO 8601 日時の3つ。省略すると下書きになる。明示的な null が使えるのは更新（PATCH）のときだけで、日付を消して普通の下書きに戻す。PUBLISH はキー単位の権限ではない。文書では「API キーは作成したユーザーの権限を継承する」とあり、予約・即時公開にはそのユーザーがソーシャルセットに PUBLISH アクセスを持っている必要がある。 |
| refuted | [F3] TikTok API for Business でフォロワー属性（audience_countries、audience_genders）が取れるという情報は第三者の資料（Adverity）にしかなく、公式では未確認。 | 公式の TikTok API for Business ドキュメント「Get profile data of a TikTok account」（GET https://business-api.tiktok.com/open_api/v1.3/business/get/）に audience_genders と audience_countries が載っている（ほかに audience_ages、audience_cities、audience_activity もある）。必要なスコープは user.insights で、フォロワー 100 人以上のアカウントに限られ、データは T+24〜48 時間で更新される。なお 2026-03-20 以降、TikTok Accounts のスコープを含むアプリを申請するには Accounts API Access Application Form の提出が必要。 |
| partly | [F3] X・Instagram・TikTok・YouTube の各管理画面に、分析の CSV 書き出しがあるかどうかと、その形式・必要なプランは未確認（不明）。 | X と YouTube は公式ヘルプで確認できた。X は business.x.com の Post/Video Activity Dashboard から .CSV で書き出せる（投稿ごとのデータとパーマリンク、オーガニックとプロモーションの内訳つき、UTC、1 回 30 日分・3,000 投稿まで）。YouTube Studio は分析レポートの「Export current view」から形式を選んで書き出せる（500 行まで。公式ページには CSV や Google スプレッドシートといった形式名は書かれていない）。どちらのページにも必要なプランの記載はない。Instagram（検索結果では Meta One 加入者向けの CSV 書き出しが出てくるが、本文を取得できなかった）と TikTok Studio の分析書き出しは、公式資料では確認できず未確認のまま。 |
| partly | [X2] Meta の Standard Access では、アプリに役割を持つユーザーのデータしか扱えない。他人のアカウントには Advanced Access（App Review）が必要 | Standard Access で権限を要求できるのは、アプリに役割を持つユーザーに限られる（Instagram の概要ページでは、アプリを登録しているビジネスポートフォリオで役割を持つユーザーも含む）。ここまでは正しい。ただし Advanced Access には App Review だけでなく Business Verification も要る。Instagram の概要ページは「App Review と Business Verification が必要」と書いている。Graph API のアクセスレベルのページは、Business Verification を必須とし、App Review は権限や機能によって追加で必要になる場合がある、としている。 |
| partly | TikTok には user.info.stats スコープ（いいね数・フォロワー数などの統計）と video.list スコープ（公開動画の読み取り）があり、/v2/video/list/ で最近の動画のメタデータを取れる。v2 での like_count / comment_count のフィールド名は未確認 | スコープ2つの説明と POST https://open.tiktokapis.com/v2/video/list/（video.list スコープが必要。create_time の降順で公開動画を返し、既定10件、max_count で最大20件）は合っている。「フィールド名は未確認」の部分だけ古い。v2 の Video Object ドキュメントに like_count（int32）、comment_count（int32）、share_count（int32）、view_count（int64）が載っており、名前は確認できる。なお scopes ページの video.list のリンク先は v1 のドキュメントになっている。 |
| partly | YouTube Data API v3 の既定の割り当ては 1 日 10,000 ユニット。videos.insert のコストは公式ページ間で 1600 と 100 が食い違っている | 2026-06-01 から割り当てが方法ごとに分かれた。既定は search.list が 1 日 100 回、videos.insert が 1 日 100 回で、それぞれ専用の枠を持つ。10,000 ユニット/日はそれ以外の全エンドポイントの合計枠。videos.insert は専用枠で 1 回 1 ユニット。determine_quota_cost（2026-11-12 更新）、videos.insert リファレンス（2026-11-23 更新）、getting-started はどれもこの内容で一致しており、1600 と 100 の食い違いは今はない。経緯は改訂履歴にある。2025-12-04 にアップロードのコストが約 1600 から約 100 に下がり、2026-06-01 に専用枠へ移った。 |
| partly | Buffer API はサードパーティの OAuth にまだ対応しておらず、他人の Buffer アカウントにはつなげない（二次情報）。公開ベータで、2026 年 5 月にメディア形式の破壊的変更があった（二次情報） | OAuth の部分は間違い。公式ドキュメントでは OAuth 2.0（Authorization Code + PKCE）の app client に対応しており、他のユーザーの Buffer アカウントにつないで本人の代わりに操作できる。プランごとの App clients 数も公開されている（Free 1 / Essentials 3 / Team 5）。「公開ベータ」は公式の introduction にもサポート記事にも書かれていない。Experimental や early preview の表記は一部機能（post metrics、Tags の変更など）だけ。2026 年 5 月の破壊的変更は公式 changelog で確認できた。2026-05-12 に CreatePostInput.assets などの型が AssetsInput から [AssetInput!]! に変わり、AssetsInput は削除された。 |
| partly | Discord の非 Nitro ユーザーのアップロード上限は 2026-08-14 から 20MB（10MB から引き上げ）。Nitro Basic は 50MB | 20MB（10MB から引き上げ）と Nitro Basic 50MB は公式 FAQ と一致する（Nitro は最大 1GB）。ただし公式 FAQ の書き方は「2026 年 8 月時点（As of August 2026）」だけで、日付はない。8/14 という日付は報道（AUTOMATON など）による。報道によれば、Discord 公式 X が 2026-08-13（米国時間）に「Starting today」と告知しており、8/14 は日本時間での日付にあたる。 |
| partly | [F1] react-arborist は MIT で、react-dnd と react-dnd-html5-backend に依存する。 | MIT は正しい。ただし最新の v4.0.0 以降（現行 4.0.2、2026-11-26 公開）では、react-dnd と react-dnd-html5-backend（いずれも ^16）は dependencies ではなく peerDependencies になっている。利用側で自分でインストールする必要がある。直接の dependencies は redux、react-window、@types/react-window だけ。v3.x までは react-dnd 系が直接の dependencies だった。 |
| partly | [F1] gitoxide の GitHub 上のライセンス表示は Apache-2.0。gix-status は index と worktree の差分、rename の追跡、untracked files に対応している。 | 記述自体は正しい（GitHub API の表示は Apache-2.0。crate-status.md の gix-status には index と worktree の差分、rename 追跡、untracked files に [x] が付いている）。ただし実際のライセンスは「MIT OR Apache-2.0」のデュアルで、ルートの Cargo.toml と gix-status 0.38.0 の Cargo.toml にそう書かれ、LICENSE-MIT と LICENSE-APACHE の両方が置かれている。また gix-status の fs-monitor 対応と、sparse-index / split-index 対応は未実装（[ ]）。 |
| partly | oxipng のライセンスは MIT、Squoosh は Apache-2.0、dufs は Apache-2.0、miniserve は MIT（いずれも GitHub の表示）。 | oxipng（現在は oxipng/oxipng に移管）は MIT、Squoosh は Apache-2.0、miniserve は MIT で合っている。dufs は Apache-2.0 単独ではなく「MIT OR Apache-2.0」のデュアルライセンス（Cargo.toml の license = "MIT OR Apache-2.0"、LICENSE-MIT と LICENSE-APACHE の両方あり）。GitHub の Web 表示も「Apache-2.0, MIT licenses found」で、API の spdx_id だけが Apache-2.0 を返す。 |
| refuted | FFmpeg（BtbN/FFmpeg-Builds の lgpl ビルド） (https://github.com/BtbN/FFmpeg-Builds) のライセンスは LGPL-2.1-or-later。想定する使い方: dependency | BtbN の lgpl / lgpl-shared ビルドは variants/defaults-lgpl.sh で --enable-version3 を付けて configure しており、同梱される LICENSE.txt も COPYING.LGPLv3。つまりバイナリは LGPL-3.0-or-later（LGPL v3）になる。LGPL-2.1-or-later は --enable-version3 を付けない素の FFmpeg の既定。なお FFmpeg-Builds リポジトリ自体（ビルドスクリプト）は MIT。依存として同梱するなら LGPLv3 の義務（再リンク可能性、ソース提供など）を前提にすること。 |
| partly | Czkawka (https://github.com/qarmin/czkawka) のライセンスは MIT。想定する使い方: design-only | リポジトリ全体は MIT ではなく、クレートごとに違う（GitHub の表示は NOASSERTION）。czkawka_core / czkawka_cli / czkawka_gui（GTK 版）は MIT だが、新しい Slint 製 GUI の krokiet と cedinia は GPL-3.0-only。ほかにアイコンなどの CC BY 4.0 素材がある。デザインを参考にするなら、どのクレートを見たかを区別すること。 |
| partly | [F2] ferdium-recipes (https://github.com/ferdium/ferdium-recipes) のライセンスは MIT。想定する使い方: design-only (source given: https://github.com/ferdium/ferdium-recipes) | リポジトリ全体（ルートの LICENSE.md、GitHub 表記、ルート package.json）は MIT で正しい。各レシピも多くは MIT だが、レシピごとに LICENSE ファイルと著作権者が別にある。recipes/weekplan の LICENSE は Apache-2.0 の本文（package.json の表記は MIT で食い違っている）。design-only なら実害は小さいが、レシピのコードを流用するなら、そのレシピの LICENSE を個別に確認する必要がある。 |
| partly | [F2] Zed (https://github.com/zed-industries/zed) のライセンスは GPL-3.0-or-later。想定する使い方: design-only (source given: https://github.com/zed-industries/zed) | エディタ本体（crates/zed、editor、ui、collab など）は GPL-3.0-or-later で正しい。ただしリポジトリは単一ライセンスではない。README には「主に GPL-3.0-or-later、表示のある部品は Apache-2.0」とあり、gpui などは Apache-2.0。ルートにも LICENSE-GPL と LICENSE-APACHE の両方があり、GitHub API の判定は NOASSERTION。design-only なら影響はないが、コードを使うなら crate ごとの Cargo.toml を確認すること。 |
| partly | [F3] AGPL-3.0 や GPL のコードを複製するとアプリ全体のライセンスに影響する。別プロセスの HTTP API として使うだけなら影響しない（一般的な解釈。法的助言ではない）。 | 大筋は FSF の GPL FAQ と合う（同じ実行ファイルやアドレス空間で結合すれば一つのプログラム、パイプ・ソケット・コマンドライン引数でのやりとりは通常は別プログラム）。ただし「影響しない」は言い過ぎで、次の条件が付く。(1) やりとりが内部データ構造を交換するほど密接なら、ソケット経由でも一体のプログラムとみなされうる。(2) AGPL のプログラムを改変して、ネットワーク越しに利用者に使わせるなら、その改変版のソースを提供する義務がある（AGPL 第13条）。(3) AGPL/GPL の本体をアプリに同梱して配布するなら、アプリのライセンスは変わらなくても、その部分は AGPL/GPL の条件（ソース提供など）を守る必要がある。また GPL のコードを複製しても配布しなければ義務は生じないが、AGPL はネットワーク提供でも義務が生じる。 |
| partly | [F4] AFFiNE は packages/backend と packages/common/native 以外が MIT。その 2 つは AFFiNE Enterprise Edition ライセンスで、本番利用にはサブスク契約が要る | ディレクトリの分け方は正しい。ルート LICENSE では、packages/backend と packages/common/native が packages/backend/server/LICENSE の AFFiNE Enterprise Edition (EE) ライセンスで、それ以外は LICENSE-MIT の MIT（取り込んだサードパーティ部分は元のライセンス）。ただし EE ライセンス本文には限定がある。AFFiNE Community Edition (CE) として配布される部分と、クライアント側に配信されるもの（JS、CSS、画像、フォント）は EE ではなく MPL-2.0。開発・テスト目的なら、サブスクなしで複製・改変できる。本番利用で EE Terms への同意と有効な EE サブスクが要るのは、CE に含まれない EE 部分だけ。2 つのディレクトリ全体の本番利用にサブスクが要るわけではない。 |
| partly | [F5] lxgw/kose-font（小赖字体）は OFL-1.1。Excalidraw の Xiaolai がこれに由来するかと、仮名をカバーするかは未確認。 | OFL-1.1 は正しい。ただし「未確認」とした 2 点は一次情報で確認できる。Excalidraw 公式ブログ（CJK 手書きフォント追加の記事）は、採用フォント Xiaolai のリンク先として lxgw/kose-font を挙げている。仮名もカバーしている。ブログには「Japanese (Katakana, Hiragana)」を含むと書かれ、kose-font の README にも「可显示日文假名」とある。補足として、kose-font は瀬戸フォントから派生したフォントで、漢字の字形は中国語寄りになる（ブログもこの点に触れている）。 |
| partly | [F5] wonderunit/storyboarder は GitHub API でライセンスが検出されない。build/license_en.txt は Wonder Unit の EULA。最新リリースは v2.1.0（2020-09-03）。最終 push は 2024-03-17。 | ライセンス未検出（license が null）、build/license_en.txt が Wonder Unit の EULA であること、最終 push が 2024-03-17 であることは正しい。GitHub が「Latest」とする最新の正式リリースも v2.1.0（2020-09-03）で合っている。ただし、それより新しいプレリリース v3.0.0（2021-02-17）がある。 |
| partly | [F5] plait-board/drawnix は MIT、toeverything/blocksuite は MPL-2.0、konvajs/konva は MIT（LICENSE ファイル）。 | drawnix（ルート LICENSE が MIT）と konva（LICENSE 本文と package.json が MIT。GitHub API は NOASSERTION と判定するが、本文は MIT）は正しい。blocksuite はリポジトリ直下の LICENSE と README が MPL-2.0 だが、公開されている各パッケージ（@blocksuite/affine, std, store, global など 72 個）の package.json と npm の license は MIT。MPL-2.0 と書かれているのは非公開のルートと docs だけ。npm の tarball には LICENSE ファイルが入っていない。依存として使うときの実際の扱いは『リポジトリは MPL-2.0、配布パッケージの表記は MIT』で食い違っているので確認が要る。また blocksuite リポジトリ main の最終コミットは 2025-07-07 で、開発は AFFiNE リポジトリの blocksuite/ に移っている（そちらの @blocksuite/affine 0.27.5 も MIT 表記）。 |
| partly | [F5] Storyboarder (Wonder Unit) (https://github.com/wonderunit/storyboarder) のライセンスは NOASSERTION。想定する使い方: design-only | GitHub API の license は NOASSERTION ではなく null（未検出）。リポジトリには LICENSE ファイルがなく、過去にもあった履歴がない。README は『Notes on Open Source License』として Wonder Unit のブログ記事にリンクしているだけで、記事には『例外つきの MIT にする予定』とあるが、正式なライセンスにはなっていない。package.json のビルド設定が参照する build/license_en.txt は Wonder Unit の独自 EULA。OSS ライセンスがはっきりしないので、design-only（コードは流用しない）という扱いは妥当。 |
| partly | [F5] Krita Storyboard Docker (https://docs.krita.org/en/reference_manual/dockers/storyboard_docker.html) のライセンスは GPL-3.0。想定する使い方: design-only | Krita 全体は GPL-3.0（COPYING と README に『Krita as a whole is licensed under GPL v3. Individual files may have a different, but compatible license』とある）。Storyboard Docker のソース（plugins/dockers/storyboarddocker）のファイル単位の SPDX は GPL-2.0-or-later（StoryboardDocker.cpp, StoryboardModel.cpp など）と LGPL-2.0-or-later（StoryboardView.cpp, DlgExportStoryboard.cpp）。出典に挙げたドキュメントページ自体は GNU FDL 1.3+ で、ソフトのライセンスは書いていない。design-only の扱いなら問題はない。 |
| partly | [F6] dockview の Enterprise 限定機能: 方向キーでのフォーカス移動（Spatial keyboard navigation）、キーボードでのドッキング、レイアウト履歴、複数行タブ、ピン留めタブ、端グループの自動非表示、DnD compass、smart guides、高度なオーバーフロー。保存復元、フローティング、ポップアウト、最大化、サイズ制約、キーボードのフォーカス移動（Keyboard focus navigation）は無料版にある。Enterprise には 30 日の無料トライアルがある。 | 挙げられた Enterprise 限定機能、無料版の機能、30 日の無料トライアルはどれも比較表のとおり。ただし Enterprise 限定の一覧から『Dock to edge groups（端グループへのドッキング）』が抜けている。比較表で Enterprise 限定になっているのは 10 項目。 |
| partly | [X2] Plausible Analytics のライセンスは AGPL-3.0 (source given: https://github.com/plausible/analytics) | リポジトリ本体（Plausible CE）は AGPL-3.0（or later）だが、モノレポ内のライセンスは一つではない。extra/ ディレクトリ（SSO・監査ログなどの有償機能）は extra/COPYING.txt に従う独自ライセンスで、参照用に公開されているだけで、使用や再配布の権利は付与されていない。一方、サイトに埋め込む JS トラッカー（tracker/npm_package）は MIT。 |
| partly | [F1] 公式の tauri-plugin-clipboard-manager は text / image / html の読み書きだけに対応し、ファイル一覧は扱えない。 | ファイル一覧を扱う API がないのは正しい。ただし HTML は書き込み（writeHtml）だけで、readHtml はない（コード内のコメントに「HTML は readText で文字列として読むだけ」とある）。公開されている API は writeText / readText / writeImage / readImage / writeHtml / clear / writeSecret の 7 つで、クリア（clear）と、履歴やクラウド同期から外して書き込む writeSecret（2.5.0 以降）もある。 |
| partly | [F1] drag-rs を使うと、アプリのウィンドウから他のアプリへファイルをドラッグで出せる。Windows / macOS / Linux に対応し、tauri-plugin-drag を含む。README には Apache-2.0 と MIT のデュアルと書かれ、GitHub の表示は Apache-2.0。 | ウィンドウからのドラッグ開始、Windows / macOS / Linux（GTK 経由。winit は Linux 非対応）への対応、tauri-plugin-drag（と tauri-plugin-drag-as-window）を含むこと、GitHub の表示が Apache-2.0 であることは正しい。ただし README のライセンス欄は「MIT or MIT/Apache 2.0 where applicable.」という書き方で、Apache-2.0 と MIT のデュアルとは明記していない。デュアルだと分かるのは、ワークスペースの Cargo.toml（license = "Apache-2.0 OR MIT"）、LICENSE.spdx（Apache-2.0 と MIT を宣言）、crates.io の drag / tauri-plugin-drag 2.1.1（Apache-2.0 OR MIT）の方。 |
| partly | [F2] WebView2 の NotificationReceived は SDK 1.0.2651.64（Runtime 127.0.2651.64 以上）で安定版になった。対象は非永続の Web 通知で、ホストがカスタマイズや抑止をできる。 | 安定版（Phase 3）になったのは SDK 1.0.2739.15（2024-08-26、Runtime 128.0.2739.15 以上）。SDK 1.0.2651.64 の安定化項目は WebMessageObjects API だけで、NotificationReceived は入っていない（プレリリースでは 1.0.2730-prerelease で追加）。非永続の Web 通知が対象で、ホストがカスタマイズや抑止をできる点は正しい。 |
| partly | WebView2 で Manifest V3 拡張がどこまで動くかは不明（確認できていない）。 | WebView2 の拡張 API の公式ドキュメント（AddBrowserExtension、ICoreWebView2Profile7、Extensions spec）には MV2/MV3 の記載がなく、対応範囲の公式一覧がないのは事実。ただし WebView2 チーム（David Risney）は「拡張のマニフェスト版サポートは Edge ブラウザに合わせる」と回答しており（WebView2Feedback #3789）、Edge は 2026 年 11 月に一般向けの MV2 サポートを完全終了している。つまり MV3 が前提の形式。利用者の報告（#5805、未解決の機能要望）では MV3 拡張はインストール・ロードでき chrome.sidePanel などの API も見えるが、side panel や action popup のコンテキストをホストする API がないため、それに依存する拡張は動かない。「MV3 は読み込めるが、UI 系コンテキストは使えない。細かい範囲は公式に未記載で実機確認が必要」と書くのが正確。 |
| partly | Ferdium はサービスごとに persist:service-<id> のパーティションでセッションを分ける。 | persist:service-<id> は既定値にすぎない。Service.ts の partition getter は `this.recipe.partition \|\| `persist:service-${this.id}`` で、レシピの config.partition が設定されていればそちらが優先される（Recipe.ts で data.config.partition を読む）。正確には「既定ではサービスごとに persist:service-<id> で分け、レシピが partition を指定した場合はその値を使う」。 |
| partly | Tauri 2 の sidecar は tauri.conf.json の bundle.externalBin で同梱する。バイナリ名には -$TARGET_TRIPLE の接尾辞が要る。起動には shell プラグインと、sidecar: true の権限（shell:allow-execute / shell:allow-spawn）が要る | externalBin、-$TARGET_TRIPLE 接尾辞、shell プラグインが必要という点は正しい。ただし sidecar: true の capability 権限（execute なら shell:allow-execute、spawn なら shell:allow-spawn）が必要なのは JavaScript から起動する場合で、公式ドキュメントの「Running it from Rust」節には shell プラグインの設定しか書かれていない。正確には「どちらから起動する場合も shell プラグインが必要。JS から起動する場合はさらに sidecar: true の権限が要る」。 |
| partly | Tauri 2（dev ブランチ）の Webview にはデスクトップ向けに set_bounds / set_size / set_position / set_focus / hide / show / reparent / set_auto_resize / bounds / position / size がある。reparent は unstable 機能がない場合、WebviewWindow 同士では CannotReparentWebviewWindow エラーになる。 | メソッドがある点（#[cfg(desktop)] の impl ブロック内）は正しい。ただしエラーになる条件は「WebviewWindow 同士」に限らない。unstable 機能が無効のとき、移動する webview か移動先のウィンドウのどちらか一方でも WebviewWindow に属していれば CannotReparentWebviewWindow が返る（コードは `self.window_ref().is_webview_window() \|\| window.is_webview_window()`）。unstable なしで reparent できるのは、Window と子 webview（add_child で作ったもの）の組み合わせだけ。 |
| partly | [F6] Tauri の CEF ランタイムは feat/cef ブランチで開発中（tauri-runtime-cef 関連の issue が 2026-11 時点でも open）。安定版としてのリリース時期は不明。 | feat/cef ブランチは残っていて crates/tauri-runtime-cef も入っているが、最後のコミットは 2026-10-07。いまの CEF ランタイム開発は v3 ブランチで進んでいる（例: 2026-11-27 の「chore(cef): bump CEF to 156.6.0」）。v3 は feat/cef より 362 コミット進んでおり、feat/cef にしかないコミットは 1 つだけ。tauri-runtime-cef は crates.io に 3.0.0-alpha.0〜alpha.7 として公開済みで（alpha.7 は 2026-11-06、v3 系のコミットから出ている）、安定版はまだない（max_stable_version は null）。CEF 関連の open issue が 2026-11 時点で多数あるのは正しい（例: #16481 tauri-runtime-cef が macOS 12.7 でエラー、#16644、#16643）。安定版の時期を示す公式告知は見つからなかった。 |
| partly | [X2] Tauri 2 の data_store_identifier は macOS 14 以上 / iOS 17 以上で data_directory の代わりになる。Windows と Linux では非対応 | 主張の内容そのものは doc コメントどおりで正しい（リリース済みの tauri-v2.12.7 も dev も「macOS >= 14 / iOS >= 17、Windows / Linux / Android は非対応」）。ただ、dev ブランチでは 2026-11-18 のコミット d03f76da（#16054）で data_store_identifier に #[deprecated(since = "2.13.0")] が付いた。後継は profile_identifier で、こちらは Windows にも対応する（WebView2 プロファイル、Runtime 101 以上）。Linux / Android は引き続き非対応。2.13.0 以降を前提に設計するなら profile_identifier を使うこと。 |
| partly | [F1] Zed は notify（自社 fork）、ignore 0.4.22、nucleo-matcher 0.3 を workspace の依存に持つ。 | ignore = "0.4.22" と nucleo = { package = "nucleo-matcher", version = "0.3" }（nucleo という名前で別名指定）は [workspace.dependencies] にある。notify は [workspace.dependencies] にはない。[patch.crates-io] で zed-industries/notify の fork（rev d842f16…、notify-types も同じ）に差し替えている。実際に依存として宣言しているのは crates/fs/Cargo.toml の notify = "9.0.0-rc.4"。 |
| partly | [X1] Azure Artifact Signing の Basic は 5,000 署名/月、Premium は 100,000 署名/月。アカウント作成時点から課金が始まる。公開価格ページでは金額が表示されなかった（不明）。 | クォータ（Basic 5,000、Premium 100,000 署名/月）と「アカウントを作った時点で課金が始まる」は価格ページで確認できた。FAQ には、日割りにせず、作成時に選んだ SKU の全額を請求するともある。価格ページの静的 HTML では金額が「$-」になっていて表示されないが、金額そのものは不明ではない。Azure 公式の Retail Prices API に旧名「Trusted Signing」の名前で載っていて、Basic は 9.99 USD/月、Premium は 99.99 USD/月、クォータを超えた分は 1 署名あたり 0.005 USD。 |
| partly | [X2] Kosmik は 2026-05-31 にサービスを終了した | 公式サイトにあるのは「Kosmik is winding down」と「Kosmik will sunset on May 31st 2026」という予告で、終了日は主張どおり 2026-05-31。ただし本日（2026-11-28）時点でもサイトの文面は予告の未来形のままで、エクスポート手順のページとデスクトップ版のダウンロードリンク（launchpad.kosmik.app）もまだ HTTP 200 を返す。そのため、その日に実際にサービスが止まったことは一次情報では確かめられない。「2026-05-31 に終了すると告知された」と書くのが正確。 |
