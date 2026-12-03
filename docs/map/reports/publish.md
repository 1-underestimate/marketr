# 枝 `publish` の報告

> 司令塔の注記（2026-12-04）: 作業役の最後の報告を、そのまま写したもの。届いた文は約 4,900 文字で切れていて、末尾（残りの節）は欠けている。作業役は利用上限で止まり、続きは受け取れなかった。欠けた分は、差分とテストから読むこと。

# レーン publish の報告

**実際の Postiz では確かめていません。** インスタンスもキーもないためです。確かめたのは単体テストと、127.0.0.1 だけで待ち受ける自前の代役（`.lane/postiz-standin.ps1`、もう止めてあります）までです。HTTPS の経路と、本物の Credential Manager への保存も、この環境では動かせませんでした（3 と 6 に理由）。

持ち主に最初に試してほしい順番:
1. Settings の Posting にアドレス（クラウドなら `https://api.postiz.com/public/v1`、自前なら `https://<ドメイン>/api/public/v1`）とキーを入れ、Connect... を押して確認を進めます。続けて Test connection を押し、自分のチャンネルが並ぶかを見ます。
2. 1 つの媒体（たとえば X だけ）の投稿で、Schedule... を押して来月など遠い日時を選び、確認を進めます。Postiz のカレンダーに、正しい時刻・本文・アカウントで入ったかを見ます。
3. アプリに戻って Refresh を押し、「waiting for its time」と出るかを見ます。続けて Unschedule を押し、Postiz から消えたことを確かめます。
4. ここまで通ってから Post now を使ってください。

## 1. 足したファイルと変えたファイル（★ は複数のワーカーが触る共有ファイル）

新しいファイル:
- `crates/app/src/publish.rs`（中身のロジック）
- `crates/app/src/publish/api.rs`（API の型）
- `crates/app/src/publish/http.rs`（WinHTTP のクライアント）
- `crates/app/src/publish/key.rs`（Credential Manager）
- `crates/app/src/publish/tests.rs`、`crates/app/src/publish/http/tests.rs`
- `crates/app/src/shell/publish.rs`（状態と操作）、`crates/app/src/shell/publish_view.rs`（画面）
- `crates/app-core/src/posts/sent.rs`
- `.lane/postiz-standin.ps1`（代役）

変えたファイル:
- `crates/app-core/src/posts.rs`: `Scheduled` の状態を足し、`mod sent` を足しました。
- `crates/app-core/src/posts/tests.rs`: 1 か所だけ。「知らない状態」の例に `scheduled` を使っていたので、`archived` に替えました。
- `crates/app/Cargo.toml`: `[target.'cfg(windows)'.dependencies]` に windows-sys を素直な形で足しました（機能は 3 つ）。`Cargo.lock` は依存の線が 1 本増えただけで、新しいパッケージは入っていません。
- `main.rs`、★`shell/mod.rs`（mod の 2 行と初期化の 1 行）、★`ui.rs`（定数を 1 かたまり）
- `shell/posts.rs`（状態の色、カレンダーで動かすときの入口 1 行）
- `shell/post_doc.rs`（行を 1 つ、アクセサ、`record_sent`、グローバルを見張る購読）
- `shell/settings.rs`（Posting のグループ）、`shell/overlays.rs`（`confirm_with`、`open_form`、`close_form`）、`shell/calendar.rs`（時計の印）

## 2. ユーザーができるようになったこと

- Settings の Posting で、アドレスとキーを保存できます。キーはパスワード欄で、保存後は「Set」と Remove だけが出ます。最初の保存の前に、何が起きるかの説明を確認します。Test connection でチャンネルの一覧が出ます。
- 接続しているときだけ、Post Draft の手動投稿の行の上に Postiz の行が出ます。各媒体がどのチャンネルに出るかが分かります。同じ媒体にアカウントが複数あれば、クリックで切り替えます。アプリが知らない媒体（Bluesky など）は、投稿ごとに足せます。
- Post now と Schedule...（日付と時刻、過去は不可）は、確認を通してから送ります。確認には、チャンネルごとの文字数、ファイル数、時刻、送らないものとその理由が出ます。ボタンは「Post to 3 channels now」「Schedule for Dec 4, 21:00」のように動作を名指しします。
- 受け付けられると、状態（posted または scheduled）、日付、`scheduled:`、`postiz: [...]` をファイルに書きます。拒否はチャンネルごとに出ます。
- 予約済みの投稿には Unschedule と Refresh があります。Refresh で、全部出ていれば Posted になり、媒体の拒否はチャンネルごとに出ます。
- カレンダーでは、予約済みの投稿に時計の印が付きます。別の日へドラッグすると「Postiz でも動かすか」を聞き、両方動かすか、どちらも動かしません。
- 接続がなければ、今までと同じです。

## 3. ブリーフが決めていなかったこと（安全な側を選びました）

- **通信の手段:** curl.exe ではなく WinHTTP にしました。キーが別プロセスに渡らず、時間の上限、サイズの上限、リダイレクトの扱いを細かく決められ、OS の証明書とプロキシをそのまま使えるからです。
- **リダイレクト:** 同じホストへのものも含め、一切追いません。向かった先のホストだけを伝えます。
- **回数の上限:** 文書が食い違っています。概要のページは「投稿作成だけ 1 時間 90 回（クラウドは 100）」、各エンドポイントのページは「1 時間 30 回」です。小さいほうを取り、全リクエストを 1 時間 30 回で数えます。足りないときは「Postiz allows 30 requests an hour; next one at HH:MM」と出します。
- **X の返信設定（`who_can_reply_post`）:** 必須の項目なので `everyone` を入れました。X 自身と Postiz の作成画面の初期値と同じで、投稿の公開範囲は変わらないため、プライバシーの設定ではないと判断しました。確認画面に「Replies: everyone」と出します。
- **埋められない必須設定:** Instagram（post か story か）、YouTube（公開範囲）、TikTok（公開範囲など）と、文書にある必須設定を持つ媒体は「Needs options set in Postiz」として送りません。画像や動画が要る媒体にファイルがないときも送りません。
- **リクエストの分け方:** チャンネルごとに作成リクエストを分けました。1 つが拒否されても他は出ますし、Postiz の削除はグループ単位なので、巻き込みも防げます。
- **アドレスの置き場所:** state.json ではなく、キーと同じ資格情報（ユーザー名の欄）に入れました。persist.rs に触れずに済み、Remove で両方消えます。
- **テスト起動（`--fresh`、`--state-file`）:** キーを Credential Manager に書かず、メモリだけに持ちます。持ち主の資格情報に触れないためです。もう 1 つの理由として、この環境では `cmdkey` でも書き込みが error 8 になり、テストで保存できませんでした。
- **`scheduled:` の中身:** オフセット付きの現地時刻です。Post now のときは送った時刻を書きます。`date` は出る日に合わせます。
- **送り直し:** 予約済みのものは送り直しを拒みます（二重に出るため）。Unschedule するか、カレンダーで動かすよう案内します。Posted のものは、いつ出たかを示して聞いてから送ります。
- **カレンダーで動かすとき:** GET /posts で元のチャンネルを読み、同じチャンネルにだけ予約し直します。先に作り、それから古いものを消し、失敗したら作ったものを消して戻します。それも失敗したときは全部の id を残して警告します。「No date」へ落とすのは拒みます。
- **チャンネルの選択:** 起動中だけ覚えます。既定は名前順の最初です。起動時は何も送らないので、行に「Load channels」を置きました（Test connection と同じリクエストです）。
- **ファイルと最初の返信:** 送る仕組み（multipart のアップロード、スレッドの 2 つ目の値

（ここで切れている）
