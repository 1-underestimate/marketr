# Marktr（仮称）製品ブリーフ レビュー

- 対象: `docs/2026-11-28_product_brief.md` のみを前提に回答（他の古い資料は参照していません）
- 調査日: 2026-11-29（Web の公開情報。価格は税別・USD 表記のものが多く、変わりやすいので購入前に公式で再確認を）
- 信頼度の記号: **◎** 公式ページ / **○** 第三者のまとめ・比較記事（ベンダー自身のものを含む）/ **△** 私の推測・意見
- わからないことは「不明」「未確認」と書いています。数字は出典のあるものだけで、出典のない目安は「△私の案」と明記しました。

---

## 先に結論（8点）

1. **一番近い競合は Poststacks**（調査→台本→絵コンテ→MP4→9 SNS に投稿→成績を調査に戻す、をクラウドで一本化。現在は無料ベータ、予定は $29/月）。ContentLead、PublishBench も近い。いずれもクラウド型で、ローカル優先のデスクトップアプリで同じループを謳うものは今回の調査では見つからなかった。
2. **誰も持っていない（見つからなかった）もの**: 「クリップ→絵コンテ→投稿→成績」を 1 本の系譜でつなぐこと（部分的に近いのは Poststacks）、メモ・クリップ・投稿・文字起こし・画像内文字を日本語で横断する検索、素材が「どの投稿で使われたか」まで分かる素材管理。
3. **すでに誰かが持っている**: 視聴維持率を台本に重ねる（ScriptFox 等）、参照動画の分解（Veltake 等）、MCP（Eagle・Typefully・Postiz）、ローカル文字起こし（MacWhisper）、台本→絵コンテ（Poststacks 等）。ここで勝負しない方がいい。
4. **ソロがお金を払うのは「時間を直接減らすもの」**: 編集・制作、AI、宣伝が上位。ボードやメモは Obsidian（無料）など安い／無料の層で、課金の根拠にしにくい。
5. **足りていない需要（△）**: スマホからのネタ取り込み、サムネ・タイトル・説明文のパッケージング、長尺→ショートの切り出し、週次の振り返り画面、日本の PR 表記（ステマ規制）チェック。
6. **優先順位への反論**: 3（検索）を最優先に上げ、5（AI ガードレール）は「機能」でなく設計原則にし、1（系譜）は最初は ID 設計だけで、グラフ画面は後。2（台本→自動絵コンテ）は最後。
7. **価格**: ローカルのコアは買い切り（Eagle $34.95 が一番近い基準点）。サブスクは運用コストが発生する部分（同期・バックアップ）だけ。OSS 併売は初期はやらず、「閉じる時はソースを公開する」約束と開かれたファイル形式で Kosmik 後の不安に答える（△）。
8. **一番大きいプラットフォームリスク**: YouTube の 30 日ルールと「派生指標を作るな」の規定、Meta の「他人のアカウントを扱うアプリ」は App Review ＋ビジネス認証が必要という仕組み、TikTok の公開投稿には監査が必要という点。配布するアプリが各ユーザーのアカウントに API 接続すると、全部が「審査待ち」になる。
   **失敗しそうな理由（△）**: ループが端から端まで一度も動く前に、土台（GPUI＋WebView2＋日本語 IME）に時間を使い切ること。最初の 3 か月は、土台の検証と「1 クリップ→1 投稿→1 個の数字」の薄い縦切りを先にやる。

---

## 1. 領域ごとの直接競合

### リサーチ／クリップ
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| Obsidian ＋ Web Clipper | ローカルの Markdown、クリップも保管庫に保存。Marktr の「既存保管庫を開く」と直接ぶつかる | 本体は無料（仕事でも）。Sync $4/月（年払い）、Publish $8/月、商用ライセンス $50/年は任意 | ブラウザ内蔵なし、投稿・分析なし | ◎[価格](https://obsidian.md/pricing) ◎[Clipper](https://obsidian.md/help/web-clipper) |
| Heptabase | リンクしたカードのホワイトボード、PDF ハイライト | Pro $8.99/月（年払い）、Premium $17.99/月 | Web はクリップ止まり、無料なし | ◎[価格](https://heptabase.com/pricing) ○[Tabula](https://tabulaapp.com/kosmik-alternative) |
| Capacities | オブジェクト型のメモ | Pro $9.99/月（年払い）、無料版あり | 制作・投稿の流れはない | ◎[価格](https://capacities.io/pricing) |
| Raindrop.io | ブックマーク管理 | 無料版あり、Pro は $27.99/年 | クリップ止まり | ○[apppricer](https://apppricer.com/app/1021913807) |
| Tabula（Mac） | 生きた Web ページをキャンバスに置く | 無料、$9.99/月で拡張 | Mac のみ。ベンダー自身の記事 | ○[Tabula](https://tabulaapp.com/kosmik-alternative) |

### ボード
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| Milanote | ムードボードの定番。Win/Mac/Web/スマホ | 無料は 100 カード、Pro $9.99/月（年払い） | リンクはプレビューのみ。クラウド | ○[Tabula](https://tabulaapp.com/kosmik-alternative) |
| Allume（旧 Muse） | 入れ子のボード、端末にデータを置いて同期 | 無料枠あり、$9.99/月 または $99.99/年 | Apple 端末のみ | ○[Tabula](https://tabulaapp.com/kosmik-alternative) |
| Excalidraw / tldraw | 無料。Marktr が内蔵予定のものそのもの | 無料（tldraw の商用ライセンス条件は今回未確認） | ボードだけ | ○[Tabula](https://tabulaapp.com/kosmik-alternative) |

### 絵コンテ／脚本
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| Boords | 絵コンテ専用、脚本と連動 | 無料（絵コンテ 5・脚本 3）。Solo $39/月（年払いで $26） | 映像制作チーム向け、クラウド | ◎[価格](https://boords.com/pricing) ○[比較](https://storyflow.so/blog/storyboarding-software-pricing-and-features-comparison-2026) |
| StudioBinder | 脚本・ショットリスト・スケジュールまで | Starter $29/月、Indie $49/月（比較記事の数字） | 同上 | ○[比較](https://proproduction.app/compare/studiobinder) |
| Poststacks / ContentLead | AI で台本→絵コンテ→MP4（下記 2 参照） | Poststacks Creator $29/月 | クラウド、ベータ | ◎[Poststacks](https://poststacks.io/) ◎[ContentLead](https://contentlead.in/contentlead/all-features) |

### 素材管理
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| **Eagle** | 大量の画像をタグで整理。Win/Mac。ローカル。MCP プラグイン（ベータ）。Eagle 5 は開発中 | **$34.95 買い切り**、2 台、更新無料、30 日トライアル | モバイルなし。投稿との紐づけなし | ◎[ストア](https://en.eagle.cool/store) ◎[MCP](https://en.eagle.cool/support/article/eagle-mcp-server) ◎[Eagle5](https://en.eagle.cool/blog/post/eagle5-teaser) |
| PureRef / DarkRef | 参照ボード（PureRef はローカル）。DarkRef は端末をまたいだ同期 | 価格は未確認（DarkRef は無料で使え、同期は Pro とのこと） | 制作・投稿なし | ○[KeyStone](https://keystone-studios.com/blog/best-kosmik-alternatives) |

「数万点」を扱う性能での比較は、公開の数字を見つけられず**不明**。

### 投稿予約
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| Buffer | 多数の SNS、無料 3 チャンネル | Essentials $5/チャンネル/月（年払い、月払い $6）、Team $10 | チャンネル単位課金 | ◎[価格](https://buffer.com/pricing) |
| Typefully | 書く体験が良い。X 中心。API・MCP あり | Free（10 投稿/月）、Creator $99/年（年払いのみ）、Business $18/セット/月 | 対応は X・LinkedIn・Threads・Bluesky・Mastodon・Substack。**Instagram/TikTok/YouTube なし**。成績は X のみ | ◎[価格](https://typefully.com/pricing) ○[解説](https://justpricing.com/typefully-pricing) |
| Postiz | OSS（AGPL-3.0）。MCP・API が全プランに付く | クラウド $29〜$99/月（5〜100 チャンネル）、自前運用は無料（サーバー代と手間は自分持ち） | 自前運用は Docker＋Postgres＋Redis＋Temporal が必要。各 SNS の開発者アプリを自分で審査に通す必要あり | ◎[価格](https://postiz.com/pricing) ◎[プラン](https://docs.postiz.com/cloud/plans) ○[自前運用の手順](https://futuretweets.com/self-host-postiz-docker-setup-2026/) |
| SocialDog（日本） | X・Instagram の予約投稿 | Personal ¥1,480/月（年払い）、Professional ¥4,980/月（年払い）、税抜 | X は Free〜Professional で 1 アカウントまで | ◎[価格](https://social-dog.net/ja/pricing/) |

→ **ブリーフの「予約は Postiz / Typefully / Buffer に渡す」について**: Typefully に渡せるのは X 系のテキスト SNS だけ。Instagram/TikTok/YouTube へ渡せるのは Buffer と Postiz。渡し先ごとに対応 SNS が違う点を UI で見せる必要があります。

### 分析
| 製品 | 強み | 価格 | 弱み | 出典 |
|---|---|---|---|---|
| Metricool | 多数の SNS の分析と予約 | Free（1 ブランド、分析 30 日分）、Starter $20/月（年払い、月払い $25）、Advanced $53/月〜（年払い） | 無料は X・LinkedIn なし | ◎[価格](https://metricool.com/pricing/) |
| Buffer（Essentials 以上） | 投稿に直結した分析 | 上記 | 企画には戻らない | ◎[価格](https://buffer.com/pricing) |
| Typefully | X の詳細指標 | Creator 以上 | 「成績は X のみ対応」（公式ヘルプの記述）| ○[解説](https://justpricing.com/typefully-pricing) |
| vidIQ（YouTube） | YouTube リサーチ | 価格は今回未確認 | YouTube 中心 | ○[Poststacks の比較表](https://poststacks.io/) |

---

## 2. この流れを一つにまとめた製品は？ Kosmik の利用者は？

**近い製品は複数あるが、いずれもクラウド型でローカル優先ではない。**
| 製品 | 内容 | 状態・価格 | 出典 |
|---|---|---|---|
| **Poststacks** | 調査（キーワード、競合の外れ値）→台本→絵コンテ→Remotion の MP4→9 SNS に投稿（Ayrshare 経由）→成績を調査に戻す。自分の AI キー（BYOK）は「予定」 | 無料ベータ。Creator $29/月（$290/年）、Studio $79/月 | ◎[公式](https://poststacks.io/) |
| ContentLead | 調査・台本・B ロール・編集・投稿。統合分析は「近日」 | ₹199/月 | ◎[公式](https://contentlead.in/contentlead/all-features) |
| PublishBench | YouTube 専用。調査→台本→サムネ・メタデータ。YouTube は読み取り専用 | 全プランで全機能（価格詳細は未確認） | ◎[公式](https://publishbench.com/) |
| OmniCreator | 調査・台本・編集・成績を一つに、と謳う | 内容は未確認 | ○検索結果のみ [公式](https://omnicreator.app/) |

- **差別化の核は「ローカル・ファイルが手元・オフライン」**。ただし Poststacks のような先行者がこの方向に寄せてくる可能性はある（△）。
- **Kosmik** は公式に 2026-05-31 で終了（新規登録停止、ダウンロードして書き出しは可能）。[公式](https://www.kosmik.app/)
- **移行先**（まとめ記事の整理）: Milanote（ムードボード）、Allume（Apple）、DarkRef、Eagle、PureRef、Heptabase（調査）、tldraw、Grein、Tabula（生きた Web ページ）。「画像・PDF・メモ・ブラウザを一枚のキャンバスで」を全部満たす代替はないと複数の記事が書いている。Kosmik のファイルを直接取り込める製品があるかは、公開情報では確認できなかった（Grein は「Kosmik の書き出しを見ながらボードを作り直す」手順を案内）。
  出典: ○[KeyStone](https://keystone-studios.com/blog/best-kosmik-alternatives) ○[Tabula](https://tabulaapp.com/kosmik-alternative) ○[Grein](https://grein.studio/alternatives/kosmik)
- **実際に何人がどこへ移ったかの数字は不明**（公開データなし）。
- 教訓として、まとめ記事は「ローカルでプライバシー重視のアプリが伸びている」「閉じるアプリへの不信が上がった」と書いている。○[Mindfully Productive](https://www.mindfullyproductive101.com/p/what-can-we-learn-from-kosmik-shutting)

---

## 3. 10 機能：競合が持っているもの／誰も持っていないもの

| # | 機能 | 判定 | 根拠・メモ |
|---|---|---|---|
| 1 | 系譜グラフ（クリップ→絵コンテ→投稿→成績） | **持っている所は見つからず**（△部分的に Poststacks） | Poststacks は「成績→次の調査」に戻すが、クリップ単位の系譜かは**不明**。ローカルでは見当たらない |
| 2 | 台本→ショット一覧・絵コンテ自動生成（描いた絵は消さない） | 自動生成は**持っている**。「台本を直しても描いた絵を残す」は**確認できず** | Poststacks（台本→絵コンテ→MP4）、ContentLead（文ごとの B ロール）。Boords は台本と絵コンテを連動 |
| 3 | 瞬間全文検索（メモ・クリップ・投稿・文字起こし・画像内文字、日本語） | 部分的。**この横断範囲＋日本語は見つからず** | Obsidian の検索はメモ中心。Eagle の画像内文字検索は今回未確認 |
| 4 | メディア処理（一括書き出し・仕様検査） | 部分的に**ある** | Poststacks は SNS ごとのコピーと縦横比の変種を作る。「仕様検査」まで一式は不明 |
| 5 | AI のガードレール（提案→事前確認→まとめて取り消し） | 考え方は**ある** | Eagle 5 は「整理の変更を先に一覧し、適用は自分で決める」。Eagle MCP は範囲を限定した一括変更 |
| 6 | 数万点の素材ライブラリ（どの投稿で使ったか分かる） | 大量素材は Eagle が**ある**。「使った投稿」まで分かる製品は**見つからず** | 性能の数字は不明 |
| 7 | ローカル音声文字起こし | **ある** | MacWhisper（Mac、Pro €64 買い切り）。Descript はクラウド（Hobbyist $16/月〜）。Windows のローカル製品の比較は未確認 |
| 8 | 視聴維持率を台本に重ねる | **ある** | ScriptFox、Contentine、Shorta |
| 9 | 参照動画の分解 | **ある（コモディティ化）** | Veltake（カット検出→絵コンテに取り込み）、EditPicked（ローカル）、PopShot、BrightWayAI の OSS |
| 10 | ワークスペースの MCP サーバー | **ある** | Eagle MCP（ベータ、localhost）、Typefully・Postiz は MCP 付き |

出典: ◎[Poststacks](https://poststacks.io/) ◎[ContentLead](https://contentlead.in/contentlead/all-features) ◎[Eagle Teaser](https://en.eagle.cool/blog/post/eagle5-teaser) ◎[Eagle MCP](https://en.eagle.cool/support/article/eagle-mcp-server) ○[ScriptFox](https://getscriptfox.com/help/retention-insights) ○[Contentine](https://analyze.contentine.ai/features/retention-overlay.html) ○[Veltake](https://veltake.ai/en/tools/video-shot-breakdown) ○[EditPicked](https://editpicked.com/en/breakdown/) ○[PopShot](https://popshot.ai/skills/video-shot-breakdown/) ○[video-analyzer](https://github.com/BrightWayAI/video-analyzer) ○[MacWhisper](https://scrieb.com/macwhisper-pricing/) ○[Descript](https://www.descript.com/pricing) ◎[Typefully](https://typefully.com/pricing) ◎[Postiz](https://postiz.com/pricing)

**「誰も持っていない」と言えるのは**、1 の「つなぎ全体をローカルで」、3 の「横断＋日本語」、6 の「使った投稿まで分かる」。つまり**個別機能ではなく、同じ ID でつながったデータ**が差別化。7〜10 を作っても差別化にはならない（△）。

---

## 4. ソロのクリエイターが実際にお金を払っているもの

- **編集・制作 31%、AI ツール 27%、宣伝 19%**（ポッドキャスター 195 人のアンケート。標本が小さく、ポッドキャスト偏り）。月の支出は $1〜25 が 32%、$26〜50 が 18%、$51〜100 が 15%。○[RSS.com](https://rss.com/blog/podcaster-insights-survey/)
- **AI の使い道の筆頭は再利用（リパーパス）で 46.9%**。○[Kit](https://kit.com/resources/blog/ai-creator-economy-report)
- 80 人のツール構成の監査では、動画 1 本あたり平均 12 ツール、月 $187（個人ブログの調査で、小標本）。○[encore](https://encore-app.online/creator-tool-stack-audit-12-tools-per-video/)
- 実際の価格帯の目安（上の表から）: 予約投稿 $5〜$29/月、文字起こし €64 買い切り〜$24/月、素材管理 $34.95 買い切り、絵コンテ $26〜39/月。

**読み方（△）**: 払われているのは「編集・文字起こし・再利用・予約投稿」。ボード・メモ・リサーチは無料や安い層（Obsidian 無料、Raindrop 無料版）に多く、そこだけでは課金されにくい。Marktr は**「投稿して数字を見て企画に戻す」の部分**で払う理由を作る必要がある。

---

## 5. 毎週困っているのに計画に入っていないもの

2026 年の調査では、困りごとの上位は**時間管理、収入の不安定さ、燃え尽き**で、作業面のニーズは編集・アイデア出し・台本／キャプション・分析・自動化／予約。○[Creator Economy Report 2026](https://theinfluencermarketingfactory.com/wp-content/uploads/2026/02/Creator-Economy-Report-2026.pdf)

計画に**ない**もの（根拠は上の調査と競合の機能、残りは △ 私の意見）:
1. **スマホからのネタ取り込み**: 外出中の思いつきを保管庫に入れる経路。Kosmik もスマホアプリを持たなかった（○KeyStone）。Windows 先のデスクトップ専用だと空白になる。Obsidian Sync は $4/月（◎）。
2. **パッケージング**: サムネ・タイトル・説明文・チャプター・ハッシュタグ・固定コメント。PublishBench が一括で出している（◎）。
3. **長尺→ショートの切り出し**（再利用 46.9% の中身）。Postiz は「AI クリップ分」をプランに含めている（◎）。
4. **コメントの確認**: 自動返信は「やらない」ので正しいが、読むだけの受信箱は Buffer にもある。
5. **週次の振り返り画面**（今週何が伸び、次に何を作るか）。カレンダーの色分けよりも「次の企画 3 つ」を出す方が、ブリーフの冒頭の流れに合う。
6. **案件・PR 管理**: 日本ではステマ規制で、広告主に表示義務がある（次節）。ContentLead は案件分析を「近日」と掲示。
7. **バックアップと履歴**: ローカル優先ならデータ消失が最大の不安。自動スナップショットと「元に戻す」。

---

## 6. 優先順位（1〜5）への反論

| 順位（私の案） | 機能 | 理由 |
|---|---|---|
| **1** | **3. 瞬間全文検索** | 日本語対応のローカル検索は、SQLite FTS5 の trigram＋形態素解析で現実的に作れる（○[Qiita 比較](https://qiita.com/xxyc/items/f27f6fb14042f58bdc9a)、○[Janome＋FTS5](https://www.lunaplus.net/posts/2026/05/japanese-morphological-search/)）。毎日使い、「ローカル優先」の価値が最も分かりやすい。画像内文字や文字起こしは後から足せる |
| **2** | **5. AI ガードレール** | 機能というより**書き込み層の設計原則**。AI も人間も「変更＝差分」で、まとめて取り消せる形を最初に入れる方が、後から足すより安い。Eagle 5 も同じ発想（◎） |
| 3 | 4. メディア処理（薄く） | 「Discord 20MB」のような宛先別プリセットは毎週使う。ただし「動画編集ソフトにしない」方針なので、ffmpeg の薄いラッパーに限定 |
| 4 | 1. 系譜グラフ | 価値の中心だが、**成績を取り込む経路（API 審査と CSV）が詰まるとただの「つながり図」**。まず**全オブジェクトに ID と親子リンクを持たせるデータ設計**だけ（M1）。グラフの画面は後 |
| 5 | 2. 台本→自動絵コンテ | 競合が複数あり（Poststacks 等）、出来は AI 次第。「台本を直しても絵を残す」はマージの難問。手動のショット一覧と台本のリンクを先に |

追加の反論:
- **5 つのうち、どれも「ループが 1 周するか」を保証しない**。見た目だけで中身のない領域（メモ、ブラウザ、SNS 列、分析、カレンダー、下書き）が残っているので、**難しい機能より先に薄い縦切り**（1 クリップ→1 メモ→1 下書き→Buffer/Postiz に渡す→CSV で 1 数字）を通すべき（△）。
- **SNS 列**: 試作で 4 ページ約 1GB。列を 4 つ並べるだけで重い。「見えている列だけ有効、他は停止」などの方針を先に決めるべき。
- **カレンダー（日ごとの成績を色で）は後回し**。数字の入り口が決まるまで作ってもデータがない。

---

## 7. 価格と配布の形

**基準点**
| 製品 | モデル | 価格 | 出典 |
|---|---|---|---|
| Eagle（Win/Mac、ローカル） | 買い切り、更新無料、30 日トライアル | $34.95 | ◎[ストア](https://en.eagle.cool/store) |
| MacWhisper Pro（Mac、ローカル） | 買い切り | €64 | ○[scrieb](https://scrieb.com/macwhisper-pricing/) |
| Obsidian | 本体無料。Sync は $4/月、商用ライセンス $50/年は任意で機能差なし | — | ◎[価格](https://obsidian.md/pricing) |
| Buffer / Typefully | サブスク | $5/チャンネル/月、$99/年 | ◎ |
| Postiz | OSS（AGPL-3.0）＋ホスト版 | 自前は無料／$29〜 | ◎ |
| SocialDog（日本） | サブスク | ¥1,480〜/月（年払い、税抜） | ◎ |

**私の推奨（△）**
- **コアは買い切り**。ローカル・オフライン・BYOK で、運用コストがほぼ無い製品にサブスクを課すと、Kosmik 後の不信に刺さる。Eagle $34.95 が一番近い競合基準点。具体額は検証前なので出さないが、Eagle 超え〜MacWhisper 前後の範囲を事前予約で試すのが現実的（根拠のある適正額は**不明**）。
- 更新は「永続ライセンス＋1 年分の更新」か「Eagle 型の更新無料」のどちらか。小さな開発者が長く続けるなら前者が無理がない。
- **サブスクにする部分は、運用コストがかかるものだけ**（同期・バックアップ、チーム共有）。AI は BYOK なので上乗せ不要。
- **OSS ＋有料版は今は勧めない**。Postiz の例では OSS の主な収益はホスト版で、自前運用は「手間が無料」という位置づけ（◎ [Postiz FAQ](https://postiz.com/pricing)）。デスクトップのローカル製品では、OSS 版が有料版を食う。代わりに、**ファイル形式の仕様公開、書き出し、「サービスを終える時はソースを公開する」宣言**で信頼を作る（△）。
- Postiz を組み込む場合: AGPL なので改造して提供する場合は条件がある（◎ 同上）。API を呼ぶだけなら別。
- 日本向け: SocialDog Personal ¥1,480/月や Notta ¥1,185/月が「月額の感覚」の目安。○[Notta](https://www.notta.ai/pricing)

---

## 8. プラットフォームの規約・API で危ない点

| プラットフォーム | 事実 | Marktr への影響 |
|---|---|---|
| **Instagram** | 公開投稿 API は**ビジネス／クリエイターのプロアカウント**のみ（個人アカウント不可）。◎[公式](https://developers.facebook.com/documentation/instagram-platform/content-publishing)　自分の事業用なら Standard Access で審査不要。**複数の事業を扱うアプリ（Tech Provider）は Advanced Access＋App Review が必須**。◎[公式](https://developers.facebook.com/docs/instagram-platform/app-review)　指標も変わる（`impressions` は 2025-04-21 に廃止、`views` へ）。◎[Changelog](https://developers.facebook.com/documentation/instagram-platform/changelog) | **配布するアプリは「他人のアカウントを扱う」扱いになり得る**（△、審査の扱いは要確認）。自分用の検証は審査不要。投稿は渡し先に任せる方針は正解 |
| **TikTok** | Direct Post API は**未監査クライアントだと非公開（SELF_ONLY）のみ、24 時間に 5 ユーザーまで**。公開には監査が必要。◎[公式](https://developers.tiktok.com/docs/en/content-sharing-guidelines)　分析は TikTok API for Business のアカウント分析（承認が必要）。Display API は累計値のみ（○[Adeli](https://www.tryadeli.com/blog/tiktok-analytics-api)、◎[Business API](https://business-api.tiktok.com/portal/docs/accounts-api-overview/v1.3)） | 最初の分析は **CSV ／手動取り込み**が現実的。TikTok API の承認を事業の前提にしない（△） |
| **YouTube** | 2026-06-01 から Data API のクォータが細分化。増枠は API Compliance Audit。◎[公式](https://developers.google.com/youtube/data/guides/quota_and_compliance_audits)　**本人が認可したデータでも、分析 API／Reporting API／統計値以外は 30 日で削除か更新**。統計は 30 日ごとに認可と動画の存在を再確認すれば保存可。認可なしの統計は 30 日を超えて保存不可。さらに **API データから新しい派生指標を作ることは原則禁止**（監査を通った分析用途は別枠）。◎[ポリシー](https://developers.google.com/youtube/terms/developer-policies) | 「Markdown と JSON が正」「成績をグラフ化・台本に重ねる」と**直接ぶつかる箇所がある**。参照動画（他人の）の情報を長期保存するのも不可。△ 設計時に法務確認を |
| **X** | 2026-02 から従量課金（事前チャージ式）。投稿の読み取り $0.005、ユーザー読み取り $0.010。2026-11-22 から拡張項目（著者・メディア等）も読み取りとして課金。◎[公式](https://docs.x.com/x-api/getting-started/pricing)　本格的な商用は Enterprise が必要になりやすい（○[TwitterAPI.io](https://twitterapi.io/blog/twitter-api-license)） | ブリーフは「X API は使わない」なので課金面は回避できる。分析は **analytics.x.com の CSV**（Premium 不要、30 日・3,000 投稿まで）で取り込める（○[Measure](https://www.measure.studio/blog/x-twitter-analytics)）。X の画面の規約上の扱い（自動操作は禁止）はブリーフの方針で回避できているが、**利用規約の原文は今回未確認** |

共通: **「ブラウザ内の画面から数字を抜かない」「公式 API か CSV か手入力」という方針は、規約面では守りやすい**。一方で、埋め込みブラウザではログインを弾く SNS があるかどうかは**未確認**（試作で確認を）。

---

## 9. 日本語市場に固有の事情

- **利用率（総務省、2025 年 12 月、13〜79 歳）**: LINE 92.9%、YouTube 81.5%、Instagram 54.8%、X 44.7%、TikTok 36.7%。◎[総務省](https://www.soumu.go.jp/menu_news/s-news/01iicp01_02000130.html)　X が強い一方、**Typefully など海外ツールの得意領域（X）と日本の主戦場が重なる**のに、X の API は高く、分析は CSV 頼み（△）。**LINE は計画に出てこない**（公式アカウントの扱いは別事情）。
- **日本の競合**: SocialDog（X・Instagram の予約、Instagram は 1 アカウント 24 時間 50 件まで）。◎[価格](https://social-dog.net/ja/pricing/)　字幕・文字起こしは Vrew、Notta（プレミアム年払い月 ¥1,185）、Rimo（月 ¥1,650〜）。○[Vrew お知らせ](https://docs.channel.io/vrew-jp/ja/articles/%E3%81%8A%E7%9F%A5%E3%82%89%E3%81%9B2026%E5%B9%B412%E6%9C%881%E6%97%A5%E3%82%88%E3%82%8A%E6%96%99%E9%87%91%E3%83%97%E3%83%A9%E3%83%B3%E3%81%A8%E8%BF%94%E9%87%91%E3%83%9D%E3%83%AA%E3%82%B7%E3%83%BC%E3%81%8C%E6%96%B0%E3%81%97%E3%81%8F%E3%81%AA%E3%82%8A%E3%81%BE%E3%81%99-c7c568e7) ○[Notta](https://www.notta.ai/pricing)
- **日本語の文字起こし**: Whisper large-v3 が汎用では最良（FLEURS の文字誤り率 4.49%）、large-v3-turbo は 4.81%、kotoba-whisper v2.2 は 6.92%、ReazonSpeech は 9.40%（○[DevelopersIO](https://dev.classmethod.jp/articles/japanese-asr-l40s-fleurs-benchmark/)）。**固有名詞は Whisper が相対的に強く、kotoba・ReazonSpeech は弱い**（○[Neosophie](https://neosophie.com/ja/blog/20260421-asr-evaluation)）。Whisper は稀に繰り返し・幻聴が暴走するので、音声区間検出（VAD）で分割して幻聴の閾値を設ける運用が必要（○[Zenn](https://zenn.dev/yukobayashi500/articles/849115a7c596f7)）。→ 「速くて軽い日本語特化モデル」を選ぶと**固有名詞（人名・商品名）で落とす**。
- **日本語の検索**: 分かち書きがないので、SQLite FTS5 は `trigram` で部分一致を確保し、2 文字語は LIKE で補う。精度を上げるなら Janome／Sudachi で内容語と原形を登録。形態素解析器の間の差は小さく、**正規化と内容語の抽出が効く**。○[Qiita](https://qiita.com/xxyc/items/f27f6fb14042f58bdc9a) ○[lunaplus](https://www.lunaplus.net/posts/2026/05/japanese-morphological-search/) ○[slack-chan の評価](https://github.com/hummer98/slack-chan/pull/4)
- **日本語入力（IME）が GPUI の最大の日本語リスク**: Zed の Windows 版で、半角・全角キーが効かない／IME が使えない問題があり（[#40300](https://github.com/zed-industries/zed/issues/40300)）、2025 年 11 月に入力処理の改善が入ったが（[PR #41259](https://github.com/zed-industries/zed/pull/41259)）、2026 年にも候補ウィンドウが組み立て中の文字に重なる（[#64850](https://github.com/zed-industries/zed/issues/64850)）、フォーカス移動で変換が取り消されない（[#67180](https://github.com/zed-industries/zed/issues/67180)）という報告が出ている。◎ 日本語ユーザーには致命的なので、**最初に実機で確認**（M1 の最優先）。
- **ステマ規制（2023-10-01 施行）**: 広告であることを隠した投稿は景品表示法違反。表示義務を負うのは**広告主**で、依頼を受けたクリエイター本人は原則対象外。表示は投稿の冒頭や動画内に「PR」等、ハッシュタグに埋めたり末尾に置くのは不十分。◎[消費者庁](https://www.caa.go.jp/policies/policy/representation/fair%5Flabeling/stealth%5Fmarketing/) ○[UUUM](https://www.advertimes.com/20230925/article434513/)　→ 投稿の下書きに **PR 表記チェック**を入れると、日本のクリエイターと小さなブランド（広告主側）の両方に効く（△）。
- 未確認: 日本のクリエイター向けに Eagle／Obsidian がどれだけ使われているか、Marktr の日本語 UI 要件、国内の「リサーチ→投稿」一体型製品の有無。

---

## 10. 失敗するとしたら、いちばんありそうな理由と、最初の 3 か月

### いちばんありそうな失敗理由（△）
**土台に時間を使い切り、ループが一度も端から端まで動かない。** 根拠:
- 技術の土台が若い。GPUI は crates.io の公開版が 0.2.2（1.0 前、破壊的変更が頻繁）。◎[crates.io](https://crates.io/api/v1/crates/gpui) ◎[README](https://github.com/zed-industries/zed/blob/main/crates/gpui/README.md)
- WebView2 と GPUI の重なり問題は、Zed 本体が 2026 年 11 月に修正（子ウィンドウを GPUI 描画の上に出す。PR [#66368](https://github.com/zed-industries/zed/pull/66368)）。だがメニューやオーバーレイが WebView の下に隠れる制約は、GPUI Kit では Windows で未解決（○[GPUI Kit](https://gpui-kit.com/docs/webview/)）。
- 画面の中身は「見た目だけ」の領域が多く、最後の「結果を見る」は各 API の審査・規約に左右される（第 8 節）。
- ありがちな二番手の失敗: 「Obsidian＋Eagle＋Buffer を組み合わせる方が、Marktr より安くて十分」と言われて乗り換える理由がない。Kosmik のように、使い込んだ利用者がいても終了することがあり、利用者は閉じるアプリに敏感になっている（○[Mindfully Productive](https://www.mindfullyproductive101.com/p/what-can-we-learn-from-kosmik-shutting)）。

### 最初の 3 か月で確かめること（目安の数字は△私の案）
**1 か月目: 技術の見切り検証（できなければ土台を変える判断）**
- 日本語 IME: メモ欄・検索窓・コマンドパレットで、変換・候補位置・確定・取り消し・フォーカス移動を実機で確認。
- WebView2: メニューとダイアログが WebView の下に隠れる問題の回避策を本番相当で。ページ 4 枚で約 1GB は、8GB 機でどこまで許容か（列の停止・解放ルール）。
- 薄い縦切り: 1 クリップ → 1 メモ → 1 下書き → Buffer か Postiz に渡す → CSV で 1 個の数字を戻す、を**自分の x-brand で**通す。
**2 か月目: 需要の検証**
- ソロのクリエイター 8〜10 人（日本語話者含む）に、今のやり方（Obsidian・Eagle・Buffer 等）を見せてもらい、「ネタ→投稿」と「振り返り」にかけている週あたりの時間を聞く。
- 検索と素材の紐づけ（「この素材はどの投稿で使ったか」）の画面を見せて、**それ単体にお金を払うか**を聞く。目安: 半数未満なら、売りの設計を見直す。
- 並行して: Meta の自分用アプリ（Standard Access）、YouTube Analytics API（自分のチャンネル）、TikTok と X の CSV で、**審査なしで取れる数字の範囲**を一覧にする。
**3 か月目: 実使用**
- 5〜10 人のクローズドベータで、1 週間分の実投稿を回してもらう。指標は、(a) 数字が付いた投稿の割合（ループの完走率）、(b) 週に何日開くか、(c) 「企画に戻した」回数。
- 事前予約（買い切り）で支払い意思を測る。Eagle $34.95 と MacWhisper €64 の間にいくつか価格を置いて A/B。**数字の目安が出せない**ので、実験で決める。
- 打ち切り基準を先に決める: 週 3 日以上使う人がほぼいなければ、全部入りをやめて、検索＋素材の紐づけ（3＋6）単体に絞る（△）。

---

## 付録: 今回確認できなかったこと
- Kosmik 利用者が実際にどこへ移ったかの人数・割合
- 「数万点」素材での各製品の性能、Eagle の画像内文字検索の有無
- Poststacks／OmniCreator の実運用での品質（ベータ・紹介ページの記述のみ）
- X の利用規約原文、埋め込みブラウザでログインを弾く SNS の有無
- Windows のローカル文字起こしソフト間の比較
- 日本向けの Marktr の需要（日本のソロクリエイターのツール利用実態）
- Meta の「配布デスクトップアプリがユーザー自身のアカウントに接続する場合」の審査の扱い（公式表からは Tech Provider 扱いとなる可能性があるが、個別の判断は未確認）
