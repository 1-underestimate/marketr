# Marketing editor 調査ノート

- 日付: 2026-11-26（Australia/Adelaide）
- 元の質問 (t302u): Zed風のネイティブデスクトップで、Agent + 内蔵ブラウザ + マーケティング自動化 + 画像編集 + 動画編集が揃ったソフトはあるか
- 絞り込み (t303u): 「Marketing editor」。オンラインブランド構築向け。AI + 内蔵ブラウザ + SNSマーケティング（マルチプラットフォームの予約投稿・分析、とくに X）+ SNS投稿制作（コピー、画像、短い動画）。画像・動画編集は投稿制作レベルでよい。ソロクリエイターが X でブランドを作る適合度で順位付け。自作の余地も残す
- 結論の要約: **5本柱を1つの速いネイティブ（Zed風）アプリで満たす製品は、2026-11-26時点では見当たらない。** 市場は「X向けの執筆・予約」「ビジュアル制作＋予約」「エージェント付きブラウザ」「エージェント連携のスケジューラ」に分かれている

調査は公式ページを優先し、URLは HTTP ステータスで生存確認した。存在しない機能は書いていない。不確かな価格・機能は明示した。404 やブロックされた URL は使っていない。

## 評価の5本柱（絞り込み後）

1. AI（アシスタント、できればエージェント）
2. 内蔵ブラウザ（サインインしたサイトを読んで操作できるもの）
3. SNSマーケティング（予約投稿・分析。とくに X。できれば複数プラットフォーム）
4. 投稿制作（コピー、画像、短い動画。本格的な編集ソフトである必要はない）
5. （参考）デスクトップ／ローカルか、Webか。Zedのような速いネイティブかは加点項目

---

## 判定

**単体では存在しない。**  
「エージェントがブラウザを動かすデスクトップ」と「Xの投稿を書いて予約するエディタ」と「画像・短尺動画を作るスタジオ」は、それぞれある。ただし、X向けのブランド構築を1つのZed風シェルにまとめた Marketing editor は確認できなかった。

ソロで X ブランドを始めるなら、今いちばん現実的なのは次の組み合わせ。

- 執筆・予約・X分析・エージェント連携: [Typefully](https://typefully.com/)
- 画像・短尺・ブランドキット・（必要なら）予約: [Canva Pro](https://www.canva.com/pro/content-planner/)
- 調査やページ操作のエージェント: [Claude in Chrome](https://claude.com/claude-in-chrome) または [Perplexity Comet](https://www.perplexity.ai/download-comet) / ChatGPT デスクトップ

1つに寄せるなら、コピー中心なら Typefully、ビジュアル中心なら Canva、自前でエージェントとカレンダーを繋ぐなら Postiz（セルフホスト可）。

---

## ソロ X ブランド向けランキング（最大8）

順位は「Xでブランドを育てる Marketing editor」への近さ。Zed完全一致ではない。

### 1. Typefully — X第一の執筆・予約エディタ（いちばん近い出発点）

- URL: https://typefully.com/ （価格: https://typefully.com/pricing ） MCP: https://support.typefully.com/en/articles/13128440-typefully-mcp-server （2026-08-28）
- 形態: Web。公式に Mac アプリもあり
- 価格: Free（1ソーシャルセット、月10投稿、MCP/API/Agents あり、メディア制限あり）。Creator は年払いのみ。公式価格ウィジェットは数字がアニメーションで、こちらでは確定額を読めなかった。2026年の二次記事は一貫して **年額 US$99** と書いてある。購入前に公式ページで確認すること。Creator は X 分析、AI執筆、メディア無制限、月1000投稿、1ユーザー。Business はソーシャルセット課金
- 柱: AI○（Writing Assistant、MCP / Agent Skills で Claude・ChatGPT・Cursor などが下書き・予約・キュー操作） / ブラウザ× / SNS◎（X、LinkedIn、Threads、Bluesky、Mastodon、Substack。X分析は Creator+） / 制作△（テキストとスレッドが本体。画像の説明文AI、動画アップロード。画像・動画スタジオではない）
- 一言: Xの文章・スレッド・予約・分析とエージェント連携なら今いちばん合う。ビジュアル制作と内蔵ブラウザはない

### 2. Canva Pro — ビジュアル投稿の制作＋予約

- URL: https://www.canva.com/pro/content-planner/  予約の公式ヘルプ: https://www.canva.com/help/content-planner  価格: https://www.canva.com/en_au/pricing/
- 形態: Web＋デスクトップ（Pro に Canva Offline）
- 価格: 公式AU価格ページ（2026-11-26取得）では Pro が **1人あたり US$18/月**。同時に 50% off の **US$9/月** 表示あり（キャンペーンなので変動しうる）。Content Planner / ソーシャル予約は Pro・Business・Education・Nonprofits の対象プラン。1デザインにつき予約先は1プラットフォーム、という制限がヘルプにある
- 柱: AI○（Canva AI、画像生成、短尺動画、キャプション。会話型デザイン。ウェブを広く操作するエージェントではない） / ブラウザ× / SNS○（Facebook、Instagram、X、LinkedIn、Pinterest、Slack、Tumblr。Threads / Bluesky は公式ヘルプに未記載） / 制作◎（ブランドキット、画像、短尺、テンプレ）
- 一言: 見た目のある投稿を作って X に予約するなら最強。スレッド文化やX特化の分析、エージェントブラウザは弱い

### 3. Postiz — エージェント連携の「作って予約する」プラットフォーム（OSSあり）

- URL: https://postiz.com/  価格: https://postiz.com/pricing  ソース: https://github.com/gitroomhq/postiz-app
- 形態: ホスト型Web。オープンソースでセルフホスト可。ネイティブのZed風アプリではない
- 価格: Cloud に恒久無料プランはなし。7日間無料トライアル。Standard **US$29/月**（年払い約 US$23）。Team 39、Pro 49、Ultimate 99（年払いは約2割安）。Standard はチャネル5、無制限投稿、AIテキスト、AI動画 3本/月、切り出し60分、MCP/API。**AI画像は Standard に含まれず**、Team から（100枚/月）
- 柱: AI○（内蔵 Smart Agent、Claude / ChatGPT / Cursor 等向け MCP） / ブラウザ× / SNS◎（X を含む30+。カレンダー、分析、クロスポスト） / 制作○（内蔵画像エディタ、AI画像は Team+、短尺AI動画と長尺の切り出し）
- 一言: 「コピー＋軽いビジュアル＋予約＋外部エージェント」を1製品に寄せるならいちばん近い。内蔵ブラウザはなく、X特化の執筆体験は Typefully より落ちる

### 4. Buffer — シンプルなマルチプラットフォーム予約

- URL: https://buffer.com/x  価格: https://buffer.com/pricing
- 形態: Web（モバイルアプリもあり）
- 価格: Free（チャネル3、チャネルあたり予約10、AI Assistant、Insights、API、Community inbox）。Essentials は年払い換算 **チャネルあたり US$5/月**（US$60/年、予約無制限、高度な分析）。Team はチャネルあたり US$10/月（年払い）。Claude / ChatGPT / Cursor 連携と Canva 取り込みが全プランに含まれる、と公式価格ページにある
- 柱: AI△（AI Assistant。画像・動画生成は公式に見当たらない） / ブラウザ× / SNS◎（X、IG、FB、TikTok、LinkedIn、YouTube、Threads、Pinterest、GBP、Bluesky、Mastodon、Substack など） / 制作△（投稿作成とCanva取り込み。制作スタジオではない）
- 一言: 予約と複数チャネルの土台として優秀。Marketing editor 単体にはならない

### 5. Tweet Hunter — X特化の成長ツール

- URL: https://tweethunter.io/  価格: https://tweethunter.io/pricing
- 形態: Web
- 価格: 7日トライアル。価格ページ上の Discover は **US$29/月** 相当、Grow（AIライターとCRM）は **US$49/月**、Enterprise は約 **US$199–200/月**。トップのタイトルやFAQに「US$49/月から」とあり、表記がページ内で揺れるので購入前に確認。無料プランなし
- 柱: AI○（Grow以上でAIライター。Discover はバイラルライブラリ中心） / ブラウザ×（X用サイドバー「Twemex」はあるが、汎用エージェントブラウザではない） / SNS○（**Xのみ**。予約、分析、エバーグリーン。Auto-DM / Auto-plug / Auto-RT あり → Xの規約リスクあり、安易に使わない） / 制作△（文章と既存ツイート研究。本格的な画像・動画制作ではない。メディア付き投稿は可）
- 一言: Xのネタ出し・予約・分析には強い。ブランドの世界観づくりやビジュアル制作の拠点にはならない

### 6. Predis.ai — AIで画像・短尺・コピーを量産して予約

- URL: https://predis.ai/  X連携: https://predis.ai/integrations/predis-for-twitter/
- 形態: Web
- 価格: 公式はクレジット制で、2026-11-26時点の表示は値引き後。Core **US$19/月**（年額 US$230、定価表示 US$32。1ブランド、自動投稿なし、チャネル10）。Rise **US$40/月**（年額 US$474、定価表示 US$79。自動投稿あり、最大4ブランド、チャネル20）。キャンペーン価格は変わりうる
- 柱: AI○（画像・短尺動画・コピー生成、MCPの記載あり） / ブラウザ× / SNS○（公式Xページでツイート・画像・動画の生成とカレンダー予約を案内。自動投稿は Rise 以上） / 制作◎（広告・UGC寄りのビジュアルが強い）
- 一言: ビジュアル量産と予約は強い。Xのスレッド執筆体験は Typefully に劣り、広告寄りの印象

### 7. Claude in Chrome — エージェント＋サインイン済みブラウザ（制作・予約は別途）

- URL: https://claude.com/claude-in-chrome  ヘルプ: https://support.claude.com/en/articles/12012173-get-started-with-claude-in-chrome  一般提供記事: https://claude.com/resources/articles/claude-in-chrome-generally-available
- 形態: Chrome 拡張。有料プラン（Pro / Max など）が必要。Chrome Web Store で提供。他の Chromium（Brave など）での公式サポートは未確認のため不確実
- 価格: Claude の有料プランに含まれる（プラン本体の料金は https://claude.com/pricing ）
- 柱: AI◎ / ブラウザ◎（開いているタブでクリック、入力、フォーム。独自の内蔵ブラウザにも言及） / SNS△（Xを直接予約する製品ではない。サインインしたXや Typefully を操作することは原理的に可能） / 制作△（調査や資料作成はできるが、投稿スタジオではない）
- 一言: 「エージェント＋ブラウザ」の柱はここで足りる。Marketing editor そのものではない。Typefully MCP と組むのが現実的

### 8. Perplexity Comet / ChatGPT デスクトップ — エージェントブラウザ（予約・スタジオはなし）

- Comet: https://www.perplexity.ai/download-comet （Windows / macOS。公式ダウンロード文面は Linux 未対応。curl は 403 だったがページ自体は取得でき生存を確認）。価格表: https://www.perplexity.ai/hub/pricing （同様にボット対策あり）。Assistant はプラン表に載る。エージェント回数の正確な無料／有料境界とドル表示は、公式表からこちらで確定できず。二次記事は Pro を年払い約 US$17/月または US$20/月と書くことが多い。公式で確認すること
- ChatGPT デスクトップ: https://chatgpt.com/desktop は解決する。Atlas は公式に廃止済み（https://help.openai.com/en/articles/20001371-chatgpt-atlas-retirement 、2026-08頃終了）。OpenAI はデスクトップアプリの内蔵ブラウザと Chrome 拡張へ案内している
- 柱: AI◎ / ブラウザ◎ / SNS×（製品としての予約カレンダー・分析はなし） / 制作△（生成はできてもSNS運用の編集室ではない）
- 一言: 調査と操作には使える。Xの運用拠点にはならない

---

## ランキング外だが近い部分製品

- **Hypefury** https://hypefury.com/ — AI投稿と予約、MCPあり。公式は Instagram / Facebook / Threads / LinkedIn / TikTok / Bluesky。**2026年に X 対応を終了**しているため、今回の用途では外した。Flexible US$6/月/プラットフォーム、Creator US$19/月
- **OutreachBox Desktop** https://outreachbox.com/desktop  価格: https://outreachbox.com/pricing — 本物のデスクトップ＋埋め込みブラウザ＋役割別マーケティングエージェント。Social Media Manager や Video Producer の役割はある。ただし本体はメール／見込み客／SEO寄り。Desktop は公式FAQで Growth / Scale / Enterprise に含まれる。Growth は **US$199/月** からで、ソロのXブランドには高すぎて方向も違う
- **Polimake Desktop** https://polimake.com/en-us/desktop — Windows専用、ローカル無料。動画・デザイン・文字起こし。Claude または Codex をプロジェクトに接続できる、という公式ドキュメントあり（https://polimake.com/en-us/docs/create-with-ai-in-desktop ）。SNS予約の本体ではなく、ドキュメント上は Buffer など外部接続に触れている。制作側の部分解
- **Limitless** https://limitlessbrowser.ai/limitless-ai と https://limitlessbrowser.ai/ — デスクトップでエージェント＋実ブラウザ＋画像／動画制作を謳う。`/limitless-ai` は **Alpha · v0.0.x**。トップは「130サービス」など宣伝が強い。サイドバーに Social とあるが、Xの予約・分析として使えるかは公式からは確認不足。実験的候補としてのみ記録。価格はトップ文面で US$0–149.99/月、詳細は https://limitlessbrowser.ai/pricing
- **Dia** https://www.diabrowser.com/ — Arc チーム系のAIブラウザ。仕事の文脈統合は強いが、SNS予約スタジオではない。ある比較記事は「任意サイトをまたいで自律ナビできない」と公式セキュリティ記述を引用
- **Brave Leo** https://brave.com/ai/ — プライバシー重視のブラウザ内アシスタント。要約・生成が中心。エージェント閲覧はオプトインの実験機能で、通常プロファイルから隔離。Marketing editor ではない
- **Hootsuite Social OS** — チーム／エンタープライズ向け（二次情報では Standard が年払い US$99/ユーザー/月から）。ソロのXブランドには重い
- 2026年に増えている MCP 型スケジューラ（TryPost、PostNext、Autoposti など）はサイトは存在するが、今回は実績と公式確認の薄いものは上位に入れていない

## オープンソース

- **Postiz**: https://github.com/gitroomhq/postiz-app — 確認した中で、投稿制作（軽め）＋予約＋分析＋外部AIエージェントをまとめたOSSとして最も近い。セルフホストならサブスクは不要だが、X API キーと運用は自分持ち。ホスト型は上記の有料プラン

ChatGPT Atlas は廃止済みなので候補から外した。古い記事のインストール案内は使わない。

---

## 自作の余地と最小スタック

ギャップは本物。Zedのように速く、エージェントとブラウザが同じシェルにあり、X第一の投稿エディタ（コピー・画像・短尺）と予約・分析まで一枚で完結するデスクトップは、大手もまだ出していない。世界観・バナー・隔離ブラウザを自分で組み立てようとしている今の方針（AgentFarm の `x-brand`、Brave の専用プロファイル）とも噛み合う。

すでに手元にあるもので足りる最小スタック:

1. **Claude Code**（エージェント、スキル、Typefully や Postiz の MCP）
2. **隔離した Brave プロファイル**（または Claude in Chrome / Comet）で調査と X の画面確認。本垢と混ぜない
3. **Typefully** で執筆・スレッド・予約・X分析（または後で Postiz をセルフホストしてカレンダーを自前化）
4. ビジュアルは **Canva** か、手元の **ffmpeg / Remotion / Blender MCP** で投稿用の画像と短尺を出す

最初から全部入りソフトを自作する必要はない。まずは Typefully + 制作ツール + エージェントを MCP でつなぎ、足りない「1つのシェル」だけを `x-brand` 側に足せばよい。

注意: 買ったXアカウントの運用や、Auto-DM 系の自動化は規約と凍結リスクがある。スケジューラと制作の話とは別に扱う。

---

## 出典と確認状況（2026-11-26）

生存確認で 200 を確認: typefully.com/pricing, buffer.com/pricing, canva.com/pro/content-planner/, canva.com/en_au/pricing/, postiz.com/, postiz.com/pricing, github.com/gitroomhq/postiz-app, tweethunter.io/pricing, hypefury.com/, predis.ai/, predis.ai/integrations/predis-for-twitter/, limitlessbrowser.ai/limitless-ai, outreachbox.com/desktop, outreachbox.com/pricing, polimake.com/en-us/desktop, help.openai.com/.../chatgpt-atlas-retirement, brave.com/ai/, diabrowser.com, chatgpt.com/desktop, claude.com/claude-in-chrome

- https://www.anthropic.com/news/claude-in-chrome は **404**。公式は https://claude.com/claude-in-chrome を使用
- perplexity.ai/download-comet と hub/pricing は curl が 403（ボット対策）。Parallel 経由では中身を取得。Linux からは「未対応」と表示された
- Typefully Creator の正確な公式金額はウィジェットのため未確定（二次情報は年額 US$99）
- Comet / ChatGPT Desktop の正確なドル料金は、公式表からこの調査では確定せず
- Limitless の Social が予約投稿機能かは未確認。アルファ扱い
- Predis の X ページは公式だが、抽出キャッシュが 2026-02 のものなので、予約の細部はアプリ側で再確認した方がよい
- 価格のキャンペーン表示（Canva、Predis）は当日のもので、すぐに変わりうる

使った主なツール: Parallel MCP `web_search` / `web_fetch`、通常の WebSearch / WebFetch、curl による URL 生存確認。X検索は使っていない。
