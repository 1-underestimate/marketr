# フォルダとファイル

[English](files.md) | **日本語**

何が、どこに、どんな形で保存されるか。Marktr では、ディスクの上のファイルが正で、アプリはそれを読み書きする道具です。

[ドキュメントの目次](../README.ja.md) ・ [使い方](usage.ja.md)

## 2 つの置き場

| 置き場 | 中身 | 持ち主 |
|---|---|---|
| **自分で開いたフォルダ** | メモ、クリップ、板。Markdown と JSON | あなた。Git に入れても、Obsidian で開いても、ほかのエディタで直してもよい |
| **アプリの設定**（フォルダの外） | 画面の並び、ブラウザのログイン | アプリ。開いたフォルダを汚さないために、外に置く |

## 開いたフォルダの中

フォルダの形は自由です。アプリが決まった名前で使うのは、`clips/`、`boards/`、`posts/`、`exports/`（と `exports/review/`）だけです。

```
あなたのフォルダ/
├─ clips/                         Clip か Extract を押すたびに 1 ファイル
│   └─ 2026-12-01 フックは最初の3秒で決まる.md
├─ boards/
│   ├─ storyboard.json            絵コンテの板（boards/*.json の 1 つ 1 つが板）
│   └─ storyboard.md              板の横のテキスト欄（板と同じ名前）
├─ posts/                         投稿の下書き。1 つの投稿が 1 ファイル
│   └─ Launch teaser.md
├─ exports/                       Convert / Compress が作ったもの
│   ├─ clip discord.mp4
│   └─ review/                    人に見てもらうために書き出した投稿（Ask for review）
│       └─ Launch teaser.md
├─ notes/                         メモは、どのフォルダに置いてもよい
│   ├─ Hooks.md
│   └─ Formats.md
└─ （画像、動画、PDF なども、好きな所に）
```

どのファイルも、何か描くか書くか取るまで作られません。フォルダを開いただけでは、何も増えません。

### メモ

ふつうの Markdown のファイル（`.md`）です。

```markdown
---
title: Hooks
tags: [script, hook]
aliases: [フック]
---

# Hooks

最初の 1 文で何を約束するか。形は [[Formats]]、出す時間は [[Timing|いつ出すか]]。
```

- 先頭の `---` で囲んだ部分（frontmatter）は任意です。`title`、`tags`、`aliases` を読みます。プレビューには出しません。
- `[[メモ名]]`、`[[メモ名|表示名]]`、`[[メモ名#見出し]]` がリンクになります。Obsidian と同じ書き方です。
- リンク、逆リンク、検索のための索引は、フォルダを開くたびにファイルから作ります。索引のファイルはありません。

### クリップ

クリップも、ふつうのメモです。frontmatter に `type: clip` が付いています。

```markdown
---
type: clip
url: "https://notes.example/hooks"
title: "フックは最初の3秒で決まる"
clipped: 2026-12-01T10:24:00+10:30
---

# フックは最初の3秒で決まる

> 最初の 1 文は約束。2 文目でその約束を果たさないと、人は離れる。

[フックは最初の3秒で決まる](https://notes.example/hooks)
```

- ファイル名は `取った日 ページのタイトル.md`。同じ名前があれば上書きせず、`… copy.md` になります。
- `clipped` は、取ったときの現地の時刻です。
- `url` からは、保存する前にトークンや追跡用の部分を消してあります（`access_token`、`utm_*`、`fbclid` など）。`#見出し` と `#t=1m30s` は残します。
- 引用（`>` の行）は、ページの文字をそのまま文字として書いたものです。
- 手で書いたファイルでも、`type: clip` と、`http`/`https` の `url`、`clipped` があれば、Clips の一覧に出ます。

**抜き出したメモ。** Browser の Extract が保存するのは、キーが 1 つ多いクリップです。`extract:` が、何を読んだかを示します: `text`、`links`、`table`、`list`（Pick similar items で選んだ項目）。名前、置き場所、ほかのキーはクリップと同じです。

```markdown
---
type: clip
url: "https://news.example/"
title: "今日のニュース"
clipped: 2026-12-04T10:57:51+10:30
extract: links
---

# 今日のニュース

[今日のニュース](https://news.example/)

- [1 つ目の記事](https://news.example/1)
- [2 つ目の記事](https://news.example/2)
```

- 見出しとページへのリンクのあとに、読んだものの Markdown が続きます: 本文（`text`）、リンク 1 つに 1 行（`links`）、Markdown の表（`table`。セルの中の改行は `<br>`）、選んだ項目 1 つに 1 つのリストの項目とその下の行（`list`）。
- クリップの引用と同じく、ページの文字は文字として書き込みます（`[`、`<`、`#`、`|` などの前に `\`）。アドレスは全部掃除します。
- Markdown は 1MB まで。それより長いときはブロックの切れ目で切り、最後の行が `[The extract was cut here.]` になります。

**X から取った投稿。** X では、投稿 1 つ 1 つの操作の列（返信、リポスト、いいね…）の最後に Clip ボタンが付きます。Browser でも SNS の列でも同じです。1 回押すと、その投稿が、キーが 2 つ多いクリップとして保存されます: `author`（名前とハンドル）と `posted`（投稿された時刻。現地の時刻で。ページにあればそれ、無ければ投稿の番号が持つ時刻。2010 年 11 月より前の投稿には無いことがあります）。

```markdown
---
type: clip
url: "https://x.com/alice/status/1795936320123456789"
title: "Alice Example (@alice): 投稿の 1 行目"
clipped: 2026-11-29T16:12:00+09:00
author: "Alice Example (@alice)"
posted: 2026-11-29T15:00:30+09:00
---

# Alice Example (@alice): 投稿の 1 行目

> 投稿の 1 行目
> 2 行目 https://example.com/real
> [The timeline showed only this much of the post.]

Reposted by Bob (@bob).

Quoting:

> > Carol (@carol)
> > 引用された投稿の文
> > [The quoted post](https://x.com/carol/status/42)

Pictures:

- [Picture 1](https://pbs.twimg.com/media/AAA?format=jpg&name=small)

The post has a video. The video itself was not saved.

Counts when clipped: 12 replies, 1 repost, 3,456 likes, 1,234,567 views.

[Alice Example (@alice): 投稿の 1 行目](https://x.com/alice/status/1795936320123456789)
```

- `url` は投稿そのもののアドレスで、いつも `https://x.com/<ハンドル>/status/<番号>` の形で書きます。タイトルは、書いた人と本文の書き出しです。
- 引用は、ページに出ていたとおりの投稿の本文です（改行もそのまま）。短縮リンク（`t.co`）は、それが指すアドレスで書き、ほかのアドレスと同じく掃除します。タイムラインが投稿の一部だけを出していたとき（「さらに表示」）は、引用の最後の行が `[The timeline showed only this much of the post.]` になります。
- そのあとに、投稿にあるときだけ: タイムラインに流した人（リポスト）、引用している投稿（引用の中の引用と、そのリンク）、画像のアドレス（画像そのものはダウンロードしません）、動画があるかどうか（これもダウンロードしません）、ページに出ていた数（押したときの数）。
- 1 つの投稿は 1 回だけ保存します。もう `clips/` にある投稿の Clip を押しても何も書かず、ステータスバーがそのファイルを示します。投稿の番号で探すので、twitter.com から取ったときや、数が変わっていても同じです。
- ボタンを消すには、Settings の **Clip button on posts** を切ります。そのあとに開いたページには出ません。

### 投稿

投稿も Markdown のファイルで、frontmatter に `type: post` が付いています。

```markdown
---
type: post
title: Launch teaser
status: draft
date: 2026-12-05
platforms: [x, instagram]
campaign: Winter sale
assets: [media/teaser.png, media/clip.mp4]
from: clips/2026-12-01 A hook is decided in the first 3 seconds.md
---
どの媒体も、ここから始める元の文。

## X
X 用の、短い版。 #launch

### Reply
リンクは最初のリプライに: https://example.com/sale

## Instagram
### Reply
リンクはプロフィールから。

## Review
良いと思います。X の文を少し短く。
```

- `status` は `idea`、`draft`、`review`（誰かの OK 待ち）、`ready`、`scheduled`（あとで出すサービスに渡した）、`posted` のどれか。`date` は出す日（`YYYY-MM-DD`）。`platforms` は出す媒体。
- 無くてもよいもの: `campaign`（まとめて出す投稿が共有する名前）、`assets`（投稿に添えるフォルダのファイル。フォルダの中のパスで、コピーはせず場所を指すだけ）、`from`（投稿の元にしたメモやクリップ）。値があるときだけ書かれます。
- あなたの Postiz が投稿を受け付けたあとに、アプリが frontmatter の最後に書くもの（[自分の Postiz から出す](usage.ja.md#自分の-postiz-から出す)）: `scheduled: 2026-12-15T12:00:00+09:00`（出る時刻・出た時刻。あなたの時計の時刻と時差）と `postiz: [id, ...]`（Postiz が付けた番号。受け付けたチャンネルごとに 1 つ）。Unschedule で 2 つとも消えます。キーとアドレスは、投稿に書かれることはありません。
- 最初の媒体の見出し（`## X`、`## Instagram` など）か `## Review` までが元の文で、媒体の見出しの下がその媒体の版です。版の無い媒体は、元の文を使います。
- 媒体の見出しの下の `### Reply` から、その媒体での最初のリプライです（次の `##` の見出しまで）。リプライだけの媒体（上の Instagram）は、元の文を投稿します。
- `## Review` は、見た人のメモです。アプリは読み取り専用で見せ、書き換えません。
- Ask for review は `exports/review/<投稿の名前>.md` を書きます: 題、日付、キャンペーン、媒体ごとの最終の文と文字数、リプライ、ファイルの名前、空の `## Review`。名前が使われていれば番号を足し（`Launch teaser 2.md`）、そこにあるファイルを上書きしません。
- ファイル名は、最初に付けた題から決まります（`Launch teaser.md`。重なれば `Launch teaser 2.md`）。あとで題を変えても、ファイル名は変わりません。
- アプリは、変わった行だけを書き換えます。知らないキー、ほかの見出し、あなたが書き足した文は、そのまま残ります。
- `type: post` でないファイルは投稿として扱わず、書き換えません。

### 板

`boards/` の `.json` のファイルが 1 枚ずつ板で、ファイル名が板の名前です（最初に出るのは `storyboard.json`）。項目を描いた順に並べた JSON で、1 行に 1 項目なので Git の差分が読めます。

```json
{
  "version": 1,
  "items": [
    {"id": 1, "type": "stroke", "color": "ink", "width": 2, "points": [[10, 12.5], [14, 18]]},
    {"id": 2, "type": "text", "color": "#E5484D", "size": 16, "at": [40, 60], "text": "Hook\nfirst 2 seconds"}
  ]
}
```

- `stroke` は手で描いた線（点の列）、`text` は文字です。
- `rect` と `ellipse` は四角と楕円（`at` と `size`、塗るときは `"fill": true`）、`line` と `arrow` は直線と矢印（`from` と `to`）です。
- `image` は画像、`card` はメモの付箋で、どちらもフォルダの中のパス（`"path": "assets/a.png"`）でファイルを指します。ファイルそのものは写しも変えもしません。フォルダの外を指すパス（`..`、`C:` など）は読みません。
- 色の `ink` は「テーマの文字の色」という意味で、暗いテーマでは明るく、明るいテーマでは暗く描かれます。ほかは `#RRGGBB`。
- この版が知らない種類の項目や欄は、消さずにそのまま書き戻します。
- 新しい版のアプリが書いたファイルは、見るだけで変更できません。JSON として読めないファイルは開かず、上書きもしません。

### 変換したファイル

[変換と圧縮](usage.ja.md#変換と圧縮convert--compress)は、元のファイルがどこにあっても、開いたフォルダの `exports/` に書きます。

- 名前は、元の名前と行き先: `clip discord.mp4`、`clip x.mp4`、`photo.webp`、`song.mp3`。名前が使われていれば番号を足し（`clip discord 2.mp4`）、そこにあるファイルは決して置き換えません。
- 元のファイルは読むだけです。変えず、動かさず、消しません。
- 結果には、元のメタデータが残りません: 場所、機種、日時、題、コメント、チャプター、画像の EXIF。残るのは絵と最初の音声だけです。
- ジョブが走っている間は、その専用のフォルダ `exports/.convert-<数字>/` で作り、できあがった結果だけを名前を付けて外へ移します。キャンセルや失敗のとき、アプリを閉じたときは、そのフォルダを消します。アプリが強制終了したときは残り、そのフォルダで次に走るジョブが、1 時間たったものを消します（中身がジョブの試しのファイルだけのときに限る）。

## ファイルを守るための決まり

アプリがあなたのファイルに対してすることは、次の範囲に限られます。

| 決まり | 中身 |
|---|---|
| フォルダの外に出ない | 読み書きは、開いたフォルダの中だけ。リンクやジャンクションをたどって外へ出ない |
| 作るときに上書きしない | 同じ名前があれば、別の名前にするか、やめて理由を言う |
| 消さずに、ごみ箱へ | ファイルを消す操作は、OS のごみ箱へ送るだけ |
| 保存で壊さない | 一時ファイルに書いてから置き換える。途中で落ちても、元のファイルが残る |
| 黙って上書きしない | ほかのアプリが同じファイルを変えていたら、どちらを残すかを聞く |
| 元の形を保つ | 改行コード（LF / CRLF）と BOM は、開いたときのまま |
| 読めないものは触らない | 開けなかったファイル、知らない形式のファイルは、書き換えない |
| 大きすぎるものは開かない | 1MB を超えるテキストは、メモとして開かない |

## アプリの設定（フォルダの外）

| 場所 | 中身 |
|---|---|
| `%APPDATA%\marktr\state.json` | セクションとペインの並び、大きさ、開いていたメモと Browser のタブ、最後に開いたフォルダ、テーマ、SNS の列の並びとペインごとの行の始まり、設定の切り替え |
| `%LOCALAPPDATA%\marktr\browser\profiles\main\` | Browser と SNS の列のログインと Cookie。このアプリ専用で、ふだんのブラウザとは別 |
| Windows の資格情報マネージャー（汎用の資格情報 `Marktr Postiz`） | Postiz をつないだときの、アドレス（ユーザー名の欄）と API キー（秘密の欄）。Settings → Posting → Remove で消える。Windows の資格情報マネージャーで消してもよい。`--fresh` と `--state-file` の起動では、メモリにだけ持つ |

- `state.json` が壊れていても、起動できます。壊れた部分だけ既定に戻し、使えなかったファイルは `state.json.bak` に写します。
- 並びを最初に戻したいときは、アプリを閉じて `state.json` を消します。メモやクリップには影響しません。
- ログインを全部消したいときは、アプリを閉じて `profiles\main` のフォルダを消します。

## Git と Obsidian と一緒に使う

- **Git**: 開いたフォルダは、そのまま Git で版管理できます。クリップの URL は掃除してあり、ログインと Cookie はフォルダの外にあるので、フォルダに鍵は入りません。
- **Obsidian**: 同じフォルダを Obsidian の保管庫として開けます。アプリは `.obsidian` の設定を使わず、書き換えもしません。
- **ほかのエディタ**: 外で変えたファイルは、アプリにすぐ反映されます。同じメモを両方で同時に直した場合は、どちらを残すかを選ぶ帯が出ます。

## アプリが通信するとき

アプリは、自分からはどこにも通信しません。利用状況の送信も、更新の確認もありません。通信するのは次の 2 つです。

- あなたが Browser と SNS の列で開いたページ（ページを表示する部品は、Windows の WebView2 です）。
- あなたがつないだ Postiz。Test connection、Load channels、Post now か Schedule...（確認を進めたあと）、Unschedule、Refresh を押したときと、カレンダーで予約済みの投稿を動かす確認を進めたときだけです。送るのは、チャンネルごとの投稿の文と媒体の設定で、キーは `Authorization` のヘッダーにだけ入ります。HTTPS だけ（HTTP はこのコンピューターの中だけ）で、リダイレクトはたどりません。

メモ、クリップ、板の中身が外に送られることはありません。

変換と圧縮も通信しません。このコンピューターに入っている ffmpeg を動かすだけです。`Get ffmpeg` のボタンは、ffmpeg.org をあなたのブラウザで開くだけです。
