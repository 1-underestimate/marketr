# Postiz で投稿する

[English](postiz.md) | **日本語**

自分の Postiz をつないで、投稿を渡すまでの手順です。Postiz を使ったことがない人に向けて書いています。Postiz そのものについての記述は、[Postiz の文書](https://docs.postiz.com)を 2026-12-04 に読んだ内容です。Postiz は変わります。このページと Postiz の文書が食い違っていたら、Postiz の文書が正です。

[ドキュメントの目次](../README.ja.md) ・ [使い方](usage.ja.md#自分の-postiz-から出す) ・ [フォルダとファイル](files.ja.md#投稿)

> **この版の時点で、本物の Postiz につないで動かした人はまだいません。** Postiz の公開 API の文書をもとに作り、1 台のコンピューターの中の小さな代役でだけ確かめています。大事な投稿に使う前に、[まず安全に試す](#まず安全に試す)を一通りやってください。

## Postiz とは、アプリは何をするのか

[Postiz](https://postiz.com) は、SNS の投稿を予約するためのサービスです。Postiz 自身の言葉では「すべての SNS アカウントを 1 か所で管理する」ものです。自分のアカウント（X、Threads、Bluesky、LinkedIn など多数）を一度 Postiz につないでおくと、すぐに、または決めた時刻に、Postiz が代わりに投稿します。

アプリとの分担は次のとおりです。

1. 投稿は、いつもどおりこのアプリの Post Draft で書きます。
2. **Post now** か **Schedule...** を押し、何がどこへいつ出るかを確認して進めます。そのときにだけ、アプリは投稿をあなたの Postiz に渡します。
3. アカウントを持っているのは Postiz で、すぐに、または決めた時刻に投稿します。そのとき、アプリが開いている必要はありません。

アプリは、各媒体のパスワードを一切知りません。それは Postiz の側にあります。アプリが知っているのは、あなたの Postiz のアドレスと、Postiz が発行するキーだけで、どちらも Windows の資格情報マネージャーに置きます。アプリが自分から投稿することもありません。上のボタンを押して確認を進めるまで、Postiz には何も渡りません。

## Postiz を用意する

方法は 2 つあります。どちらでも、最後にアプリに要るのは 2 つ、Postiz の API の**アドレス**と **API キー**です。

### Postiz Cloud（契約して使う）

Postiz の運営元が動かしているものを使います。場所は platform.postiz.com です。

- 無料プランはありません。新しいアカウントには、ふつう 7 日間の試用が付き、始めるには支払い方法の登録が要ります（[Postiz Cloud の試用](https://docs.postiz.com/cloud/trial)）。
- アプリが使う公開 API は、Standard プラン以上で使えます。試用中も使えます（[Developers の設定](https://docs.postiz.com/general/settings/developers)）。
- アプリに入れるアドレス: `https://api.postiz.com/public/v1`

### 自分で動かす Postiz

自分のコンピューターやサーバーで Postiz を動かします。

- Postiz の文書には、公式の Docker Compose の構成が載っています。軽く使うだけでも CPU 2 コア、メモリー 2 GB、ディスク 20 GB は要り、文書が勧めるのは 4 コア、8 GB、50 GB です。手順は [Docker Compose](https://docs.postiz.com/self-host/installation/docker-compose) と[動かすのに要るもの](https://docs.postiz.com/self-host/installation/system-requirements)にあり、このページでは繰り返しません。
- この構成では、ブラウザで `http://localhost:4007` を開くと Postiz が出ます。
- 自分で動かす Postiz では、ほとんどの媒体について、その媒体の開発者向けサイトで自分用のアプリを登録し、そのキーを Postiz に設定する必要があります。たとえば X なら、自分の X の開発者アプリが要ります。[Providers](https://docs.postiz.com/self-host/providers/overview) を見てください。
- アプリに入れるアドレス: Postiz の API の説明では `https://<ドメイン>/api/public/v1` と書かれています。`<ドメイン>` のところは、あなたの Postiz のものです。上の Docker Compose の構成をこのコンピューターで動かしているなら、公式の compose ファイルが Postiz のバックエンドのアドレスを `http://localhost:4007/api` にしているので、`http://localhost:4007/api/public/v1` を試してください。ほかの構成なら、Postiz に設定したバックエンドのアドレス（`NEXT_PUBLIC_BACKEND_URL`。[設定の一覧](https://docs.postiz.com/self-host/configuration/reference)を参照）の後ろに `/public/v1` を付けます。どちらの場合も、つないで **Test connection** を押せば、そのアドレスが答えるかどうかがすぐ分かります。これらのアドレスは、まだ本物の Postiz で確かめていません。

### API キー

Postiz で **Settings** を開き、**Developers** へ。**Your API key** の下にキーがあります（[Developers の設定](https://docs.postiz.com/general/settings/developers)）。

- キーはパスワードと同じように扱ってください。キーがあれば、誰でもあなたの Postiz を通して、あなたのアカウントに投稿できます。
- キーに期限はありません。漏れたら Postiz でキーを作り直し（文書によれば、それが唯一の対処です）、新しいキーをアプリに入れ直します。

### チャンネル

Postiz では、つないだアカウントを**チャンネル**と呼びます。アプリをつなぐ前に、Postiz の側でアカウントをつないでおいてください。Postiz の **Calendar** で、左の欄の **Add Channel** です（[チャンネルをつなぐ](https://docs.postiz.com/general/channels/connect)）。

## アプリをつなぐ

1. **Settings**（タイトルバーの歯車、または <kbd>Ctrl</kbd>+<kbd>,</kbd>）を開き、**Posting** の欄を見ます。
2. **Postiz address**: 上で決めたアドレスを入れます。`https://` はどの Postiz にも使え、`http://` はこのコンピューターの中の Postiz（`localhost`）にだけ使えます。
3. **API key**: キーを貼ります。欄には表示されません。
4. **Connect...** を押します。最初の 1 回は、つなぐと何が起きるかの説明（「Connect to Postiz?」）が出るので、**Connect** で進めます。キーの状態が `Set` になり、「Saved. Test the connection to list your channels.」と出ます。
5. **Test connection** を押します。「Connected. 2 channels found:」（数はあなたのチャンネルの数）と出て、`X: あなたの名前 (@you)` のようにチャンネルが並べば成功です。

アドレスとキーは、Windows の資格情報マネージャーに `Marktr Postiz` という名前で置かれ、ほかのどこにも書かれません。ファイルにも、保存される画面の並びにも、Log にも残りません。`--fresh` で起動したときは、その回のあいだメモリーに置くだけです。

つないだあとは、ボタンが **Save** になります。アドレスを直し、キーが変わったならキーも入れて押します。キーの欄を空のまま押すと、保存済みのキーはそのままで、アドレスだけが変わります。

## まず安全に試す

大事なものを送る前に、一度だけ、この順番でやってください。出てしまっても困らない投稿を使います。

1. つないで **Test connection** を押します（上の手順）。チャンネルが並ぶはずです。
2. 媒体を **1 つだけ**（たとえば X だけ）にした投稿で **Schedule...** を押し、ずっと先の日（来月など）を選んで確認を進めます。そのあと Postiz のカレンダーを開き、その時刻・その文・そのアカウントで入っているかを見ます。
3. アプリに戻り、投稿の Postiz の行の **Refresh** を押します。`waiting for its time` と出るはずです。
4. **Unschedule** を押して確認を進めます。Postiz から消えたことを確かめます。
5. ここまで通ってから、**Post now** を使います。

## 使い方

### 投稿の Postiz の行

アプリが Postiz につながっているあいだ、Post Draft の各投稿に **Postiz** という行が出ます。手で出すためのボタンの上です。つないでいなければ、この行は出ず、Post Draft は今までどおりです。

- 最初は「Your channels are not listed yet.」と出ます。**Load channels**（または Settings の Test connection）を押してください。起動時や裏で、アプリが Postiz に問い合わせることはありません。
- チャンネルが分かると、投稿の媒体ごとにチップが並び、行き先のチャンネル（`X: あなたの名前 (@you)`）と、**Post now**、**Schedule...** のボタンが出ます。
- 題も本文もまだ無い投稿では「Give the post a title or a text; then it can go to Postiz.」と出ます。

### 媒体ごとの行き先

- **X、Instagram、TikTok、Threads、YouTube**（投稿でオンにした媒体）: Postiz にあるその媒体のチャンネルのうち、名前順で最初のもの。1 つの媒体にアカウントが複数あれば、チップをクリックするたびに次へ移ります。
- **Postiz にチャンネルの無い媒体**: どこにも出ません。チップに `no channel in Postiz` と出ます。
- **Bluesky、LinkedIn、Mastodon など、アプリが知らない媒体**: そのチャンネルが追加のチップとして並びます。クリックすると、この投稿をそこにも送り、もう一度クリックすると外します。
- **Postiz で止めてあるチャンネル**は使いません。

### Post now（いますぐ出す）

**Post now** を押すと、何が起きるかを並べた確認が出ます。ボタンには、することがそのまま書かれています（「Post to 2 channels now」）。押すと投稿が Postiz に渡り、Postiz が投稿します。行には、チャンネルごとに `X: sent`、または Postiz が断った理由が出ます。

### Schedule...（時刻を決めて出す）

**Schedule...** を押し、日を選び、自分の時計での時刻（`10:00`、`21:30`）を入れて **Continue**。過ぎた時刻は受け付けません（「That time has passed. Choose a later one.」）。続いて同じ確認が出て、ボタンは「Schedule for Dec 15, 12:00」のようになります。その時刻に Postiz が投稿し、アプリが開いている必要はありません。

Settings → Posts →「Posts need approval before they go out」がオンなら、Ready でない投稿では、Post now と Schedule... の前に確認が出ます。

### 確認に並ぶもの

- チャンネルごとに、文の長さと媒体の上限（`123 / 280 characters`）、アプリが付けた設定。X には `Replies: everyone` が付きます（Postiz が必須にしている設定です）。
- 「Before it goes out」が投稿に何か見つけたときは、「Things to look at before it goes out」。
- **When**: いますぐか、あなたの時計での時刻。
- **Not included**: 渡らないものと、その理由（[まだ渡らないもの](#まだ渡らないもの)）。

ボタンを押すまで、何も送られません。Cancel か <kbd>Esc</kbd> なら何も変わりません。

### 出したあと

投稿のファイルに書かれるのは、Postiz が受け付けたことだけです。状態が `posted` か `scheduled` になり、`scheduled:`（いつ）と `postiz:`（Postiz が付けた番号）が足されます（[フォルダとファイル](files.ja.md#投稿)）。行には「Scheduled for Dec 15, 12:00 on 1 channel」や「Went to Postiz for ...」と出ます。

- **Refresh** は、チャンネルごとにどうなったかを Postiz に聞きます。`out`（出た）、`waiting for its time`（時刻待ち）、`refused by the platform`（媒体が拒否。理由つき）、`not in Postiz any more (deleted there?)`（Postiz に無い）のどれかです。全部のチャンネルで出ていれば、投稿は posted になります。
- **Unschedule** は、予約した投稿で、確認のあと Postiz から投稿を消します。こちらの投稿は Ready に戻ります。
- 前に出した投稿は、もう一度送る前に「Send this post again?」と聞きます。予約中の投稿は送り直せません。取り消すか、動かします。

### カレンダーの時計の印

Content Calendar で、Postiz に予約した投稿のチップには小さな時計が付きます。動かすときは、チップを別の日へドラッグします。「Move it in Postiz too?」と聞かれ、Postiz とこちらの両方を動かすか（同じ時刻のまま、新しい日へ）、どちらも動かさないかになります。日付を外したいときは、先に予約を取り消します。

## まだ渡らないもの

この版では、次のものは Postiz に渡りません。

- **投稿に添えたファイル**。画像や動画は Postiz に渡りません。確認の **Not included** に「Files: 1 file is not sent through Postiz yet; add them there, or post this one by hand」と出ます。
- **最初のリプライ**。「First reply on X: not sent through Postiz yet; copy it under the post once it is up」と出ます。
- **画像か動画が要る媒体**。Instagram、TikTok、YouTube は画像か動画が無いと投稿できず、ファイルはまだ渡らないので、送りません。チップに `needs a picture or a video` と出ます。
- **Postiz で設定が要る媒体**も送りません。チップに `needs options set in Postiz` と出ます。Instagram（投稿かストーリーか）、TikTok（見られる人、デュエット・スティッチ・コメントの可否）、YouTube（公開範囲）もこれに当たり、ほかに Reddit と Lemmy（コミュニティと題）、Pinterest（ボード）、Discord と Slack（チャンネル）などがあります。
- **投稿の日付の欄で日を変えても、Postiz の予約は動きません**。投稿には新しい日が出ますが、Postiz は元の時刻に投稿します。予約した投稿は、カレンダーで動かしてください。

## うまくいかないとき

アプリが出す文と、確かめること。どれも Log（<kbd>Ctrl</kbd>+<kbd>J</kbd> の Log のタブ）に、投稿の名前つきで残ります。

- **「The address starts with https:// (or http:// for a Postiz on this computer).」**、**「Use https:// for a Postiz on another computer. Only localhost may use http://.」**: アドレスを `https://` から全部書きます（`http://` は `localhost` だけ）。
- **「Could not reach Postiz: … Check the address and your connection.」**: アドレスが違う、Postiz が動いていない（自分で動かしているなら、ブラウザで開けるか）、このコンピューターがネットにつながっていない、のどれかです。
- **「Postiz has no such thing here (404). Check that the address ends where the API is …」**: アドレスの終わりは、クラウドなら `/public/v1`、自分で動かす Postiz なら `/api/public/v1` です。
- **「Postiz answered with a redirect to …, which the app does not follow.」**: 示されたアドレスが自分のものなら、そちらを使います（`http://` と打ったところが `https://` だった、ホスト名が違った、など）。
- **「Postiz's answer could not be read: … Check the address.」**: アドレスが Postiz の API ではなく、ウェブページを指しています。
- **「Postiz did not accept the key (401).」**: Postiz（Settings → Developers）からキーを写し直して保存します。作り直したあとは、新しいキーしか通りません。
- **「Postiz refused: this key may not do that (403).」**: Postiz Cloud では、公開 API に Standard プラン以上が要ります。
- **「Connected, but Postiz has no channels. Connect your accounts in Postiz first.」**: Postiz の Calendar → Add Channel でつなぎます。Postiz で止めてあるチャンネルは `(disabled in Postiz)` と出て、使いません。
- **「Nothing to send: no channel takes this post.」**: その下に、媒体ごとの理由が出ます（Postiz にチャンネルが無い、画像か動画が要る、設定が要る）。
- **「Postiz allows 30 requests an hour; next one at 14:05.」**: その時刻まで待ちます（下を参照）。
- **「This needs 34 requests and Postiz allows 30 an hour. Send to fewer channels at a time.」**: チャンネルを減らして送り、残りはあとで送ります。
- **「Postiz says too many requests this hour (429). Try again later.」**: Postiz の数えた回数が、アプリの数えた回数より多いということです。同じキーを別の道具も使っているかもしれません。1 時間待ちます。
- **「X: あなたの名前 refused. …」**、**「Postiz refused X; the rest went. The post says why.」**: Postiz がそのチャンネルを断りました。行に出る理由は Postiz のものです。ほかのチャンネルには出ています。
- **「X: あなたの名前: refused by the platform. …」**（Refresh のあと）: Postiz は受け取りましたが、媒体が断りました。理由を読み、Postiz か媒体の側で直します。
- **「Postiz had a problem (500). Try again in a while.」**: Postiz の側の不具合です。

### 1 時間の上限と、アプリが 30 回で数える理由

Postiz は、1 時間に受け付ける要求の数を制限しています。文書には 2 つの数があります。API の概要のページでは、投稿を作る要求が 1 時間 90 回（クラウドは 100 回）。個々の要求のページでは「1 時間 30 回」。そして公式の Docker Compose の構成は、上限を 30 にしています。アプリは、自分が送る要求をすべて、いちばん少ない 1 時間 30 回で数えます。Postiz に断られる要求を送らないためです。

- Test connection、Load channels、Refresh: 1 回ずつ。
- Post now と Schedule...: チャンネル 1 つにつき 1 回。
- Unschedule: 送ったチャンネル 1 つにつき 1 回。
- カレンダーで予約を動かす: チャンネル 1 つにつき 2 回と、先に読むための 1、2 回。

30 回を使い切ると、次に送れる時刻を出し、それまでは何も送りません。数はアプリを起動するたびに 0 に戻ります。

## つなぐのをやめる

- **アプリで**: Settings → Posting の、キーの状態の横の **Remove**。アドレスとキーが資格情報マネージャーから消え、投稿から Postiz の行が消えます。
- **Windows で**: 資格情報マネージャー → Windows 資格情報 → 汎用資格情報の `Marktr Postiz`。そこで消しても同じです。
- **Postiz で**: キーを作り直します（Settings → Developers）。古いキーはどこでも通らなくなります。

Postiz を通した投稿のファイルには、`scheduled:` と `postiz:` が残ります。Postiz に予約が残っている投稿は、つなぐのをやめても出ます。出したくないなら、やめる前に予約を取り消してください。
