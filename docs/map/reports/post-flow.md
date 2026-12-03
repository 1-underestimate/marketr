# 枝 `post-flow` の報告

> 司令塔の注記（2026-12-04）: 作業役の最後の報告を、そのまま写したもの。届いた文は約 4,900 文字で切れていて、末尾（残りの節）は欠けている。作業役は利用上限で止まり、続きは受け取れなかった。欠けた分は、差分とテストから読むこと。

レーン post-flow は Part A〜C まで全部入れました。テストは全部通り（app-core 160 件ほか、app 332 件）、`cargo check -p app` も警告なしです。画面の確かめはスクショ 10 枚ちょうどで、指示書の項目のうち Open all・承認設定の確認ダイアログ・SNS 列で開く経路の 3 つは画面で見られていません（5 節）。

## 1. 追加・変更したファイル
共有ファイルのうち触ったのは【共有】印の 2 つだけで、どちらも追記です。

- 追加（app-core）: `crates/app-core/src/posts/links.rs`（共有ボタンが付ける印の検出と除去、UTM、テストは `posts/links/tests.rs`）、`posts/compose.rs`（各媒体の投稿画面の表）、`posts/checks.rs`（出す前のチェック）、`posts/review.rs`（レビュー用ファイル）、`posts/flow_tests.rs`
- 追加（app）: `crates/app/src/post_flow.rs`（純ロジックとテスト）、`crates/app/src/shell/post_doc/flow.rs`（新しい行の画面）
- 変更（app-core）: `posts.rs`（新しい状態、`campaign` / `assets` / `from`、`### Reply`、`## Review`、Plan again）、`clips.rs`（URL の分解と秘密の判定を共通化。クリップの挙動は変えていない）、`posts/tests.rs`
- 変更（app）: `shell/post_doc.rs`、`shell/posts.rs`、`shell/post_draft.rs`、`shell/calendar.rs`、`shell/browser.rs`、`shell/asset_library.rs`（サムネイルを共有するために公開範囲を広げただけ）、`shell/settings.rs`、`persist.rs`、`store.rs`、`shell/saving.rs`、`main.rs`
- 【共有】`ui.rs`: 「Post flow」の定数を 1 ブロック追加
- 【共有】`shell/mod.rs`: 2 行（設定を `posts::Posts::new` へ渡すだけ）

## 2. ユーザーができるようになったこと
- 投稿ごとにキャンペーン名を付けられる。欄の横のメニューから、フォルダで使っている名前を選べる。
- 投稿一覧とカレンダーを、キャンペーンで絞り込める。
- 投稿に添えるファイル（画像はサムネイル付き）を `Add...` でフォルダの中から選べる。コピーはせず参照だけで、× で外せる。フォルダに無いファイルは警告色で出る。
- 媒体ごとの最初のリプライを書ける（`Reply` を開くと欄が出て、文字数も出る）。
- リンクに共有の印（igshid など）があると「This link carries a mark that tells Instagram who shared it.」と出て、`Clean` で外せる。取り消しは本文欄の 1 手。
- キャンペーンがある投稿では `Add UTM` で、付ける前と後を見てから確定できる。
- 出す前に見ることを一覧で出す（文字数超過、日付なし、フォルダに無いファイル、共有の印、秘密入りのリンク、30 日以内の同じ文面）。止めはしない。Ready にすると件数をステータスバーで知らせる。
- 媒体タブごとの手順の行: `Copy text` → `Open X` → `Copy reply` → `Show files` → `Mark as posted`。
- `Open all` で、選んだ全媒体の投稿画面をそれぞれ Browser タブで開く。投稿ボタンを押すのはユーザー。
- `Ask for review` で状態を Review にし、`exports/review/<名前>.md` を書く（上書きせず番号を足す）。`Approve` で Ready になる。投稿の `## Review` は読み取り専用で表示する。
- 設定「Posts need approval before they go out」（既定オフ、保存される）。オンで Ready でないときは、`Mark as posted` と `Open all` の前に確認が出る。
- 投稿済みの投稿で `Plan again...` → 日付を選んで新しい下書きを作る（`from:` 付き、状態は draft）。
- 状態の色: Review は紫、Scheduled は青。両テーマで見分けられることをテストで確かめた。

## 3. 指示書が決めていなかった点の判断（軽い方を選んだ）
- `### Reply` は、その媒体の見出しの終わりまでを返信とみなす。
- 自分の文がなく返信だけの媒体は、ベースの文を投稿する扱い（空の自分の文と返信が並んだときも同じ）。
- `## Review` は、媒体の見出しより前にあってもベースの文を終わらせる。保存で書き換えることはしない。
- Instagram は Web に投稿画面の URL が無いので、トップページを開く。TikTok と YouTube はアップロード画面。
- Add UTM は媒体タブでだけ出す。自分の文のない媒体に付けるときは、その媒体の文を新しく作る（他の媒体のリンクに utm_source が混ざらないように）。返信のリンクにも付ける。
- Clean は、いま表示している文に効く（自分の文がない媒体ではベースの文）。
- UTM の確認と Plan again の日付選びは、ダイアログではなくその場の行で行う。
- Plan again の日付は「今日から 7 日後」を最初に入れておき、ユーザーが変えられる。
- `Scheduled` のボタンは、その状態の投稿のときだけ出す（設定するのは publish レーンなので）。
- 媒体タブでは `Mark as posted` を手順の行に移した。ベースの文のタブでは従来どおり下に置いてある。
- `--fresh` で起動したときは、Open all と長すぎる文の Open でクリップボードに書かない（Clip Page と同じ）。
- 30 日の重複は、投稿の日付から数える（日付がなければ今日から）。
- 他アプリから借りたもの: X の Web Intent（公式の仕組み）。共有の印を外す考え方は ClearURLs と同じ系統だが、コードは写していない。パラメータの一覧は指示書のとおり。

## 4. テスト
- app-core: `test result: ok. 160 passed`（そのほか 4 / 11 / 5 / 1 / 14 / 2 / 3 / 20 / 10 / 6 件、すべて ok）
- app: `test result: ok. 332 passed`
- `cargo check -p app`: 警告なし

## 5. スクショ（`.lane\shots\`、10 枚）
- `s-01-post.png`: キャンペーン、添付ファイル 3 つ（サムネイル、動画、フォルダに無いもの）、出す前のチェック、Open all / Ask for review。
- `s-02-x-tab.png`: igshid の行と Clean、Reply の折りたたみと文字数、Add UTM、手順の行。
- `s-03-clean-reply.png`: Clean 後（印が消えた）、Reply を開いたところ。
- `s-04-utm.png`: UTM の付ける前と後。確定後のファイルにも tag が入ったことを確かめた。
- `s-05-open-x.png`: Open X で Browser のペインが開いた。X はログイン前なので onboarding に飛び、投稿画面の URL は `redirect_after_login` の中にある。アドレス欄が切れていて文面までは目で見えない（URL の組み立てはテストで確認）。このとき Post Draft のペインが幅 565px の狭い表示になっており、これを「狭いペイン」の確認とした。
- `s-06-review.png`: Ask for review 後。状態 Review、Approve、ステータスバーの知らせ。書かれたファイルは下に載せる。
- `s-07-plan-again.png`: 押す行を間違えて別の投稿（Ready）を開いたもの。Ready の色と、ファイルがないときの表示の確認になった。
- `s-08-plan-again.png`: Plan again の行（日付入り）と Review notes。
- `s-09-new-draft.png`: できた新しい下書き。ファイルは `from: posts/spring.md`、状態 draft、日付 2026-12-10。
- `s-10-calendar-light.png`: 明るいテーマで、カレンダーを Winter sale で絞り込んだところ。

画面なし（ファイルで確認）: Add... の選択で `assets: [m

（ここで切れている）
