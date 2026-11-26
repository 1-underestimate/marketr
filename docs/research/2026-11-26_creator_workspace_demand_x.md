# X上の需要調査: 軽量クリエイター用ワークスペース（メモ＋ホワイトボード＋内蔵ブラウザ＋脚本）

- 調査日: 2026-11-26（Australia/Adelaide）
- 依頼: t305u「Xじょうで需要あるか調べて」（構想は t304u: Zed のように軽いデスクトップアプリ、内蔵ブラウザ、ホワイトボード、Obsidian 的なメモ、脚本・絵コンテ。後から AI エージェントと SNS 投稿）
- 方法: X 公式検索（namespace `x` の `get_posts_counts_recent` と `search_posts_all` のみ。fxtwitter / ブラウザは未使用）。件数は直近約7日（2026-11-19 〜 2026-11-26 UTC）。投稿検索は主に 2025-01-01 以降、関連度順。競合の機能・価格は Parallel `web_search` で公式ページ等を確認。
- X 呼び出し: 件数 9 回、投稿検索 8 回（合計 17 回）。投稿の引用はすべてツールが返した実 URL。数字は捏造していない。

---

## 結論

**ニッチ需要あり。大衆向けの「爆発的な需要」は X 上では見えない。**

「メモ＋ホワイトボード＋内蔵ブラウザ＋脚本」が一つになった軽いデスクトップアプリを、その組み合わせのまま欲しがっている投稿は少ない。いいねも大半が一桁で、件数も小さい。一方で、部品ごとの不満ははっきりしている。

1. いちばん近かった競合 **Kosmik**（無限キャンバス＋内蔵ブラウザ＋メモ／PDF）は、公式発表どおり **2026-05-31 に終了**した。後継を一つで全部置き換えるアプリはまだない、と代替記事も書いている。
2. **Milanote** ユーザーの不満は「高い・買い切りがほしい・オフラインがほしい・配置が弱い・クラウドが落ちる」。Obsidian Canvas を試しても Milanote の使い心地には届かない、という声もある。
3. **Obsidian Canvas** は無料で使われているが、「手で組むのが遅い」「線が思い通りに行かない」「Canvas API が公開されていない」ため、プラグインや自作で穴を塞ぐ人が出ている。
4. 日本語圏では「調べる → 構成する → 脚本にする」作業自体はあるが、X 上の「脚本アプリ」投稿は AI 動画の自動生成宣伝にかなり汚染されている。企画・ボード用の空き地は、量産ツールの隣に静かに残っている。

最初から「全部入りのマーケティングエディタ」で Notion や AI 動画ジェネレータと正面衝突するより、**調べたページをクリップしてボードに並べ、そこから脚本・絵コンテに落とす**ところを楔にするのが、X 上の証拠とも一番よく合う。

---

## ボリューム信号（直近約7日、リツイート除外）

`get_posts_counts_recent` の `meta.total_tweet_count`。7日スナップショットであり、年間需要そのものではない。クエリによってノイズが大きい。

| クエリ | 7日合計 | メモ |
|---|---:|---|
| `Milanote -is:retweet` | 38 | このカテゴリでは安定して言及がある |
| `Heptabase -is:retweet` | 15 | 小さいが固有名詞なので比較的きれい |
| `("Obsidian Canvas" OR "obsidian canvas") -is:retweet` | 5 | フレーズ固定。実利用はもう少し多いはず |
| `Scrintal -is:retweet` | 3 | ほぼ話題になっていない |
| `ネタ帳 アプリ -is:retweet` | 19 | 日本語のネタ管理需要。中身は雑多 |
| `脚本 アプリ -is:retweet` | 41 | **ノイズ多め**（AI動画量産・宣伝が混ざる） |
| `Obsidian (ホワイトボード OR キャンバス OR Canvas) -is:retweet` | 264 | **ノイズ多め**（Canvas が広く当たる。11/26 だけ 75 件と不自然に多い） |
| `(AFFiNE OR @AffineOfficial OR affine.pro) (notes OR whiteboard OR canvas OR "open source" OR Notion OR Obsidian) -is:retweet` | 149 | 絞った件数。製品としての言及は競合より多い |
| `AFFiNE -is:retweet`（絞る前） | 882 | **使えない**。数学の affine など別義で膨らむ |

読み方: このジャンルは X では小さい。Milanote でも週几十件、Heptabase / Scrintal / 「Obsidian Canvas」正確フレーズはさらに少ない。「全部入りワークスペース」を英語で探すと、Notion テンプレの宣伝スパムが大半を占めた。

---

## 代表的な投稿（8件）

いいねが少なくても、製品イメージに近い本音は残した。日時は Australia/Adelaide（ACDT、UTC+10:30）に変換。

1. **@Alexcheney_**（2025-10-14 04:25 Adelaide）  
   [https://x.com/Alexcheney_/status/1977795337969713618](https://x.com/Alexcheney_/status/1977795337969713618)  
   散らからない執筆アプリがほしい。FigJam / Freeform のようなキャンバスに資料・写真・リンクを置けるとよい、と書いている。いいね 0、表示 78。需要の「型」そのものだが、バズってはいない。

2. **@DreamingAstra**（2025-04-25 03:59 Adelaide）  
   [https://x.com/DreamingAstra/status/1915473253998412214](https://x.com/DreamingAstra/status/1915473253998412214)  
   Milanote は好きだが値段が高すぎる。Obsidian Canvas も試したけれど Milanote の方が好み。オフラインの買い切りがほしい。いいね 0、表示 106。競合の隙間が一文にまとまっている。

3. **@lordarsonizzzzt**（2026-11-08 13:15 Adelaide）  
   [https://x.com/lordarsonizzzzt/status/2119259908449468567](https://x.com/lordarsonizzzzt/status/2119259908449468567)  
   Milanote のデザインボードは好き。買い切りならすぐ買う。いいね 3、表示 112。直近の同じ不満。

4. **@stefanbauerme**（2026-11-11 16:40 Adelaide）  
   [https://x.com/stefanbauerme/status/2120398697263427588](https://x.com/stefanbauerme/status/2120398697263427588)  
   アイデアはメモではなく、動画・記事・画像・リンクと途中の思考で、タブやブックマークに散らばっている、という理由で Panaloom を3日で作ったと述べている。いいね 7、表示 629、ブックマーク 3。同じ課題を自分で埋め始めた例。

5. **@DanKornas**（2026-08-15 10:35 Adelaide）  
   [https://x.com/DanKornas/status/2088431731065901413](https://x.com/DanKornas/status/2088431731065901413)  
   「Obsidian Canvas を手で組むのは遅い」。Claude にレイアウトさせるプラグインを紹介。いいね 19、表示 3,313、ブックマーク 37。今回集めた英語投稿では、関連投稿としていちばん反応が大きかった。

6. **@BlackBoxBird**（2026-10-02 08:25 Adelaide）  
   [https://x.com/BlackBoxBird/status/2105778570899476637](https://x.com/BlackBoxBird/status/2105778570899476637)  
   Obsidian Canvas の接続線が思い通りに行かないので、曲げ点とラベルを動かす無料プラグインを自作した。いいね 4、表示 77。標準キャンバスの完成度不足を示す。

7. **@kamalu808writer**（2025-04-19 07:37 Adelaide）  
   [https://x.com/kamalu808writer/status/1913353596076515483](https://x.com/kamalu808writer/status/1913353596076515483)  
   Dynalist を note のネタ帳と構成作りに使っている、と日本語で紹介。いいね 10、表示 166。日本の書き手は「ボード一体型」より、ネタ → 構成が一本で進む道具を求めている。

8. **@kazumi_design31**（2026-03-15 21:11 Adelaide）  
   [https://x.com/kazumi_design31/status/2033131589186494873](https://x.com/kazumi_design31/status/2033131589186494873)  
   参考を探して、構成して、フォントと配色を決める、という流れ。参考集めには Eagle が有能、と述べている。いいね 214、表示 13,145、ブックマーク 127。日本の制作フローそのもの。ただし求めているのは「全部入りエディタ」ではなく、資料集めの強さ。

補足（代表8には入れなかったが有用）:

- **@NyssasOrbit** [https://x.com/NyssasOrbit/status/2045971095656792465](https://x.com/NyssasOrbit/status/2045971095656792465)（2026-04-20 07:31 Adelaide）: Milanote の発想は好きだが、課金したくない、ノートの移動・整列が弱い。代替に Trello を勧める。いいね 0。
- **@darashinai_moka** [https://x.com/darashinai_moka/status/1927671570195206532](https://x.com/darashinai_moka/status/1927671570195206532)（2025-05-28 19:51 Adelaide）: Milanote が突然切れ、サーバーに繋がらないとログアウトされた。いいね 0。
- **@itsrommel**（filmmaker）[https://x.com/itsrommel/status/2102883781212566007](https://x.com/itsrommel/status/2102883781212566007)（2026-09-24 08:42 Adelaide）: 日々のビジュアルの断片・着想の置き場を探して、Milanote か何かと質問。いいね 0。
- **@JacobColling** [https://x.com/JacobColling/status/1969027121403109610](https://x.com/JacobColling/status/1969027121403109610)（2025-09-19 22:43 Adelaide）: Obsidian の Canvas API が公開されておらず tldraw 統合が難しいので、自分で作り始めた。いいね 1。
- **@geraldreimertz** [https://x.com/geraldreimertz/status/2102088647616950660](https://x.com/geraldreimertz/status/2102088647616950660)（2026-09-22 04:02 Adelaide）: Kosmik 終了後の代替として、ローカル＆プライベートなアプリを作っていると投稿。いいね 1。終了そのものは X であまり話題になっていない。
- **@RANVIJAYANIMAL** [https://x.com/RANVIJAYANIMAL/status/1915457943174353090](https://x.com/RANVIJAYANIMAL/status/1915457943174353090)（2025-04-25 03:58 Adelaide）: 「PC 向けの良い脚本アプリを教えて」。いいね 14、返信 8。脚本単体の需要。
- **@Kyyhky7** [https://x.com/Kyyhky7/status/2036111488646058346](https://x.com/Kyyhky7/status/2036111488646058346)（2026-03-24 02:33 Adelaide）: iPad で使える無料の絵コンテアプリを探している。CSP の再生が重い。いいね 0。
- **@yavcworld** [https://x.com/yavcworld/status/1923610317621203241](https://x.com/yavcworld/status/1923610317621203241)（2025-05-17 14:53 Adelaide）: Obsidian が Milanote や脚本ソフトまで置き換わる、もっとできてほしい。いいね 0。

---

## 競合と、X / 公開情報で見える不満

価格・機能は 2026-11-26 時点の公式または比較記事。X の声は上記の実投稿。

### Kosmik（いちばん近い。ただし終了済み）

- 公式: [https://www.kosmik.app/](https://www.kosmik.app/) に「Kosmik will sunset on May 31st 2026」と明記。無限キャンバス、内蔵ブラウザ、Web クリップ、PDF、描画、共同編集。
- 代替記事 [Tabula, 2026-09-28](https://tabulaapp.com/kosmik-alternative): 終了後、「全部を置き換えるアプリは一つもない」。画像・メモ・PDF のボードなら Allume（旧 Muse）や Milanote が近い。内蔵ブラウザ側の穴は残る。
- 旧価格（比較記事、2026-10 確認）: 1週間トライアルのあと Pro 年払い $11.99/月、または月払い $14.99。継続無料プランなし。
- X: アプリ終了そのものの会話はほとんど見つからなかった。「Kosmik」は「宇宙的」などの別義で汚染されやすい。代替を自作する投稿はあったが、いいねは 1。

### Milanote

- 公式価格: [https://milanote.com/plans](https://milanote.com/plans) 無料はノート・画像・リンク合計 100、ファイルアップロード 10。個人は年払い $9.99/月、または月払い $12.50。チームは年払い $49/月。
- 強み: デザイナー・クリエイター向けのムードボード。弱み: 学術的な PDF / ローカルファースト PKM、深いノートリンク。
- X の不満: 高い、買い切り希望、Obsidian Canvas では足りない、整列が弱い、サーバー切断、無料版のフォントや色が少ない。

### Heptabase

- 公式: [https://heptabase.com/](https://heptabase.com/) / [価格](https://heptabase.com/pricing)。カード＋ホワイトボードの視覚的ナレッジベース。PDF、YouTube 字幕、Readwise / Zotero。Pro $8.99/月（年払い表示）、Premium $17.99、Premium+ $53.99。無料プランなし、7日トライアル。
- 学習・研究向きで、クリエイティブなムードボードやクライアント提出、脚本・絵コンテ向けではない、と代替記事が書いている。カードが多いホワイトボードで遅くなる、という指摘もある（自社トラブルシュートでもカード数を減らす案内）。モバイルはデスクトップの補助。
- X 上の苦情は今回の検索では薄かった（言及自体が週 15 件）。Android で YouTube 共有のカード種別が変わらない、という機能要望はあった。

### Scrintal

- カードをキャンバスに並べて双方向リンク。研究・執筆向き。比較記事によると Pro の年払いが中心で、無料プランがなく、価格がページに出ていない時期もあった。コミュニティは小さい。
- X では週 3 件。ほぼ不在。

### Obsidian Canvas

- 無料、ローカル Markdown。ノート・画像・PDF・動画・Web ページをボードに置ける。同期は Sync 約 $4/月（年払い）。コラボは本体機能ではない。
- X: アウトラインやストーリー分岐に使う人はいる。同時に「手組みが遅い」「線が思い通りでない」「API が出ていない」ためプラグイン依存が強い。Milanote の代替としては「似ているが Milanote の方が好き」と評される。

### AFFiNE

- 公式: [https://affine.pro/](https://affine.pro/) / [価格](https://affine.pro/pricing)。オープンソース、ローカルファースト。ドキュメント＋ホワイトボード（Edgeless）＋データベース。ストーリーボード用テンプレも謳っている。ローカルは無料。クラウド無料は 10GB など制限あり。AI は年払い表示 $8.9/月、Team は $10/席/月。GitHub スター 70K+、Pro ユーザー 200K+ と公式が主張。
- Obsidian との差: ディスク上の素の Markdown フォルダやグラフビューはない（2026 年にもグラフ要望が出ていた）。内蔵ブラウザで調べてボードにクリップする体験は Kosmik ほど中心ではない。
- X では絞っても週 149 件と、この調査の競合ではいちばん話題が多い。ただし「全部入り」を謳う既存プレイヤーで、軽量の Zed 的体験とは方向が違う。

### そのほか（隣接）

- **Napkin.ai** ([https://www.napkin.ai/](https://www.napkin.ai/)): テキストから図やスライドを生成するツール。メモ＋ブラウザ＋脚本のワークスペースではない。
- **Arc**: 2026-12-22 に終了予定。後継は Dia。ブラウザであり、ホワイトボードや脚本アプリではない。ブラウザを自前で持つ負担の大きさ（セキュリティ）を、終了理由として公式が挙げている。
- **Allume**（旧 Muse）: Apple 限定の空間キャンバス。会員おおよそ $9.99/月。
- **Eagle**: 日本のデザイナーが参考集めに使う素材ライブラリ。メモや脚本とは別ツール。
- **Notion「Content Creator OS」系**: 「全部一つに」需要をテンプレ販売が吸収している。X 検索がスパムだらけになる理由。
- 新規・隣接: Flexnote、Storyflow、Tabula（空間ブラウザ）、Panaloom など。どれも Kosmik の全部置換にはなっていない。

---

## いちばん空きが大きい楔

**Web で調べたものをボードにクリップし、そこから短尺・ブランド動画の脚本や絵コンテに落とす、ローカル優先の軽いデスクトップアプリ。**

根拠:

- Kosmik が担っていた「キャンバス＋内蔵ブラウザ」が 2026-05-31 に消え、公式・代替記事とも「完全な後任はいない」としている。
- Milanote は見た目のボードは強いが、課金・買い切り・オフライン・整列・クラウド障害で不満が出る。
- Obsidian はメモの所有権は強いが、キャンバスが第一級の道具になっていない。
- Heptabase / Scrintal は研究・学習寄りで、映像の脚本フロー向けではない。
- 日本語では Eagle（収集）と Dynalist / メモ（ネタ→構成）と ChatGPT（脚本）が分業している。その間を一本でつなぐ軽い箱は、宣伝だらけの「AI が脚本から完成動画まで作る」ツールとは別物。
- @Alexcheney_ や @stefanbauerme、映像監督の @itsrommel の投稿は、まさに「タブに散らばった資料を一つの面に置く」需要。

最初の版は、前回の提案どおり「調べたページをクリップして、ボードに並べて、脚本に落とす」が一画面でできればよい。AI エージェントや SNS 予約は後回しで、Typefully や Claude Code と連携する方が、X 上の空き地とも矛盾しない。

避けるべき正面衝突: Notion テンプレの「Creator OS」、および日本語 X に多い AI 動画の全自動生成。そっちはすでに宣伝で埋まっている。

---

## 注意点・限界

- **X 上の声は小さい。** 的確な投稿でもいいね 0〜7 が中心。需要が「ある」ことと、「今すぐ大きく売れる」ことは別。
- 件数は 7 日だけ。季節やキャンペーンで変わる。`脚本 アプリ`、素の `AFFiNE`、`Obsidian … Canvas`、`Kosmik` は誤検出が多い。
- 「all-in-one workspace」系の英語検索は Notion テンプレ宣伝が大半で、オーガニックな需要としては弱い。
- Kosmik 終了は製品面では大きいイベントだが、X ではほとんど波紋が見えなかった。終了ユーザーが X にいない可能性もある。
- 内蔵ブラウザは Arc の終了理由（継続的なセキュリティ負担）を見ると、最初から本格ブラウザを自前実装するのは重い。WebView で「横に開いてクリップする」程度から始める判断は、需要以前にリスク管理としても妥当。
- この調査は X と公開 Web のみ。Reddit、Product Hunt、Discord、アプリストアのレビューは見ていない。
- 投稿者の主張（自作アプリの完成度、公式のユーザー数など）は未検証。

---

## ソース

- X: `get_posts_counts_recent`（2026-11-19〜11-26 UTC）、`search_posts_all`（主に 2025-01-01 以降、Kosmik 終了関連のみ 2026-04-01 以降）
- 公式・解説: [heptabase.com/pricing](https://heptabase.com/pricing)、[milanote.com/plans](https://milanote.com/plans)、[kosmik.app](https://www.kosmik.app/)、[affine.pro/pricing](https://affine.pro/pricing)、[napkin.ai](https://www.napkin.ai/)、[tabulaapp.com/kosmik-alternative](https://tabulaapp.com/kosmik-alternative)、[storyflow.so の Milanote 代替記事](https://storyflow.so/blog/best-milanote-alternatives-2026)、[arc.net の Arc 終了告知](https://arc.net/?source=nathan.swiss)
