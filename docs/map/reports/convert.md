# convert の枝: 作業者の報告（2026-12-03、1 回目）

Convert / Compress が動くようになった（ユーザーが入れた ffmpeg で、結果は `exports/` へ）。テストは全部通り、`cargo check` は警告なし。画面確認 8 枚。

**この報告は、元の指示書の分。Flect への合わせ込み（`.lane/brief.md` に足した段落）は、この時点では入っていない。入ったら、下に追記する。**

## 1. ファイル（* は共有ファイル）

- 追加: `crates/app/src/convert.rs`（プリセット、ffprobe の JSON、計画、ffmpeg の引数、出力名、進み具合、キュー。テスト 25 本）、`convert_run.rs`（ffprobe と ffmpeg を子プロセスで起動、キャンセル、後片付け。テスト 7 本）、`shell/converter.rs`（ペイン、Convert Queue のパネル、ジョブのスレッド）
- 変更: *`ui.rs`（`CONVERT_` の定数のかたまり）、*`shell/mod.rs`（mod、欄、終了のフック、sync の 4 か所）、*`shell/tiles.rs`（1 行）、*`shell/dock_view.rs`（2 行）、*`views.rs`（下絵 2 つを削除）、*`panes.rs`（`is_built`、`summary`、テスト）、`docks.rs`（`PanelSketch::Queue` を Built に。id を `convert::PANEL_ID` に）、`developer.rs`（`find_program` を追加）、`main.rs`

## 2. できるようになったこと

- 「Choose Files...」、エクスプローラーからのドロップ、Preview で開いているファイルの「Add <名前>」で、ファイルを選ぶ。
- ファイルごとに、ffprobe が読んだ長さ・解像度・大きさと、読める計画（例「1080p -> 480p, about 9.1 MB, MP4」）。
- 行き先: Discord / X / Instagram Reel / TikTok / GIF / MP3 / WebP / JPEG / Custom（大きさ MB、長辺 px、形式）。
- 収まらないときは「Try 720p」と出し、「Use 720p」で切り替える。
- 「Add to Queue」で、1 本ずつ進み具合のバーつきで走る。Cancel で止まり、途中の出力と 2 パスのログを消す。アプリを閉じても同じ。
- 終わったジョブは、新しい大きさと減った割合。「Show in Folder」と「Open」。成功・失敗・キャンセルは Log に残る。
- ffmpeg が無ければ、入れ方と「Check Again」。何もダウンロードしない。

## 3. 指示書にない判断

- 1 MB = 1,000,000 バイト。予算は目標の 95%。
- 2 パスに `-maxrate`（目標）と `-bufsize`（2 倍）。全面ノイズのクリップで 40% 超過（10.8 MB）したのを見つけて直した。仕上がりが目標を超えたら警告色で出す。
- 解像度ごとの最低／最高ビットレートは経験則: 1080p 1200 / 8000、720p 600 / 5000、480p 300 / 2500 kbps。
- 音声 128k（厳しいとき 64k）。X / Instagram / TikTok は CRF 23 の 1 パス。X は 140 秒を超えたら断る（切り詰めない）。
- 縦長は縦長のまま。回転のメタデータも読む。GIF は長辺 480、12fps、60 秒まで。
- 出力名: 「clip discord.mp4」、取られていたら「… 2.mp4」。ファイル名は絶対パスで独立した引数。
- **ffmpeg 8 は、上書きを断っても終了コード 0 を返す**。「完了」の条件に、出力があって空でないこと、「already exists」が出ていないことを足した。
- 2 パスのログは、ジョブ専用の一時フォルダに置いて、終わったら消す。
- 選んだファイルとキューはウィンドウに 1 つ。保存しない。
- 参考にした考え: HandBrake（行き先ごとのプリセット、1 本ずつのキュー）。コードは写していない。

## 4. テスト

- `cargo test -p app`: 313 passed（新規 32）
- `cargo test -p app-core`: 全部 ok
- `cargo check -p app`: 警告なし
- テストでは ffmpeg を起動しない。

## 5. 画面（`.lane/shots/`）と実測

- `c1-empty`、`c3-plan`（「0:08 · 1920x1080 · 43.4 MB」「1080p, about 7.8 MB, MP4」）、`c3-running`（進み具合）、`c3-done`（直す前の 10.8 MB）、`c4-cancel-light`（明るいテーマ、Custom、Cancelled）、`c5-missing`（ffmpeg 無し）、`c6-suggest`（「Try 720p」）。
- 直したあとの結果（ffprobe で確認）: `exports/clip discord.mp4` は 8,257,946 バイト、h264 1920x1080、8.12 Mbps、aac 126 kbps、エラーなくデコード。
- 撮らずに確かめたこと: 2 パス目の 93% でキャンセル → 途中の出力が消えた。ジョブ中にウィンドウを閉じる → ffmpeg が止まり、片付いた。残りの 7 プリセットを全部実行。Use 720p で 1280x720、4,543,843 バイト。

**画面で確かめていないこと**: エクスプローラーからのドロップ、システムのファイル選択、Show in Folder、Open、Log の行、ffmpeg を入れたあとの Check Again。

## 6. 弱い所

- アプリが強制終了すると、途中の出力とログのフォルダが残る（ffmpeg 自体は止まる）。Job Object でつなぐには `windows-sys` を app の依存に足す必要があり、入れていない（**判断がほしい**）。
- PATH はアプリ自身の環境から読むので、winget で入れた直後は再起動が要る。
- GIF / WebP / JPEG は大きさの見積もりを出さない。ビットレートの下限は経験則。
- **メタデータ（位置情報など）は、ffmpeg の既定どおり写される。消していない。**
- 作業者は `memory/decisions.md` に書いていない。3 節を取り込みのときに記録すること。

---

# 追加の報告（2026-12-03、2 回目）: Flect への合わせ込み

Flect（`flect-1.2` = `9caf61b`、Apache-2.0、Copyright 2026 Konayukiw）の規則を移した。骨組み（計画 → 引数の配列 → 子プロセス、キュー、画面）はそのまま。テストは全部通過（app 331）、`cargo check` は警告なし。Flect のソースは `.lane/ref/flect` に読むだけの用途で取ってあり、リポジトリには入れていない。

## ファイル

- 新規: `crates/app/src/convert_size.rs`（大きさ合わせ）、`convert_encoder.rs`（エンコーダー選び）、`THIRD_PARTY_NOTICES.md`（Flect の名前・URL・著作権・移したファイルの対応表・Apache-2.0 の全文）
- 書き直し: `convert.rs`、`convert_run.rs`
- 変更: `shell/converter.rs`（「Use 720p」を外し、「Encode on」の行を足した）、`main.rs`
- 移したコードを含む 4 ファイルの先頭に、Flect の名前・ライセンス・著作権・タグ・「Rust で書き直して変更した」旨。

## Flect から移したもの

- `convert_size.rs`: 安全な目標（`max(64 KiB, 0.3%)` を引く）、映像のビットレート、音声 64 / 128 / 160 kbps、狙いは安全な目標の 93%、音声は AAC で既定以下ならコピー、段の候補（そのまま → 30fps → 24fps → 1080 / 720 / 480 の各 24fps、bpp が 0.03 以上の最初の段、拡大しない）、Remux → 音声だけ再エンコード → 最大 2 回のエンコード（2 回目は補正）、画像の品質の二分探索と縮小。
- `convert_encoder.rs`: `-encoders` の読み取り、NVENC / QSV / AMF の引数、320x240 の黒い画面を 1 秒エンコードする試験（15 秒で打ち切り）、CPU への切り替え。
- `convert.rs`: ffprobe の項目、試行ごとの引数、「目標以下ならそのまま」、GIF の設定（15fps、幅 640 まで）、MP3 192k、WebP 80。
- `convert_run.rs`: 作業フォルダを出力の隣に作る（`exports/.convert-*`。1 時間以上放置されたものは掃除）、GPU で失敗したら同じ試行を CPU でやり直す、ffmpeg を低い優先度で動かす。

## 移さなかったもの

MKV / WebM と H.265 / VP9 / AV1（各サイトが求めるのは MP4 / H.264）、Speed / Quality の優先度（Balanced だけ）、スレッド数を段々下げるやり方、GPU の試験結果のファイル保存（セッション中だけ覚える）、Magick による減色と JPEG から WebP への切り替え、HEIF、出力名の `_compressed`。

## 自分の規則を残した所（安全側）

- Discord は 10 MB のまま（Flect は 20 MiB）。1 MB = 10^6 バイト。
- 上書きしない（`-n`）、ファイル名は独立した引数、形式を `-f` で明示（Flect は `-y`）。
- 80 kbps を下回る計画は断る。
- **libx264 に `-maxrate` / `-bufsize` を付けた**（下の CPU の結果が根拠）。
- 奇数の寸法は必ず偶数にする。
- 1 回目の版から外したもの: 2 パス、自分で決めた下限の表、「Use 720p」（段の自動選択に置き換え）。

## 実際の圧縮（RTX 3050。NVENC は試験に通り、QSV と AMF は失敗したので候補に出さない）

元: 8 秒、1920x1080、30fps、全面ノイズ、45.5 MB。目標は Discord の 10 MB。

| エンコーダー | 経過 | 結果 |
|---|---|---|
| NVENC | 音声だけ再エンコードは大きすぎ → 9082k は超過 → 補正して 8560k | 9,503,233 B。最後までデコードできた |
| libx264（Flect と同じやり方） | 9082k が約 2.4 倍の超過 → 補正して 3933k | 10,492,770 B。**10 MB を超えた**（警告つきで残す） |
| libx264（上限つき。最終の版） | 9082k の 1 回 | 9,891,112 B。最後までデコードできた |

CPU の切り替え先は、入っている ffmpeg の一覧から選ぶ: libx264 → OpenH264 → Media Foundation → MPEG-4。Media Foundation はビットレートを大まかにしか守らないので、libx264 も OpenH264 も無い LGPL 版では、大きさの目標は目安になる。

## 確かめていないこと

- 画面の撮影は上限に達していたので、新しい「Encode on」の行は画面で見ていない（座標を計算して押し、NVENC が選ばれたことを一時的な記録で確かめた）。
- QSV / AMF の引数は単体テストだけ（この機械に無い）。OpenH264 も単体テストだけ。

## 前の報告から良くなった点

- 強制終了で残る作業フォルダは、1 時間後に片付く。
- 書きかけのファイルが、`exports` に最終の名前で現れることは無くなった。

## まだ決まっていないこと（取り込む人へ）

- 変換後のファイルに、位置情報などのメタデータがそのまま写される（ffmpeg の既定）。消すかどうかは持ち主に確認中。
- 強制終了のときに ffmpeg も一緒に止めるには `windows-sys` を app の依存に足す必要がある。足していない。持ち主に確認中。

---

# 追加の報告（2026-12-03、3 回目）: メタデータを消す、ffmpeg を道連れで止める

持ち主の決定 2 つを入れた（別の作業者）。`cargo test -p app` は 336 本通過（1 ignored は補助用）、`cargo check -p app` は警告なし。

## ファイル

- 新規: `crates/app/src/tied_child.rs`（ffmpeg / ffprobe を Job Object に入れて起動する型 `TiedChild`）
- 変更: `convert.rs`（メタデータを外す引数、写真の向きの読み取り、テスト 3 本）、`convert_run.rs`（起動 3 か所を `TiedChild` に）、`main.rs`
- **依存: `crates/app/Cargo.toml` に `windows-sys = "0.61"`**（features は `Win32_Security`、`Win32_System_JobObjects`、`Win32_System_Threading`）。`Cargo.lock` は辺が 1 行増えただけで、パッケージ数は前後とも 920。

## メタデータ

- どの試行でも、入力のすぐ後ろに `-map_metadata -1 -map_chapters -1 -fflags +bitexact`。全体と各ストリームのタグ、チャプター、ffmpeg 自身のバージョン表記が外れる。JPEG には `-flags:v +bitexact` も。
- 向き: ストリームのコピーでは回転の情報（display matrix）が残る。再エンコードでは ffmpeg が絵を正立させる。引数は足していない。
- 色のタグ（primaries / transfer / matrix / range）は、どの経路でも残る。
- **途中で見つけて直した不具合**: ffmpeg 8 では、写真の EXIF の向きは最初のフレームにしか出ない。横倒しに保存された写真を縮小すると絵が潰れていた。ffprobe で最初のフレームも読むようにした。
- 実物での確認: 位置情報・題・機種・作成日時・チャプター 2 つ・回転 90 度を持つ `phone.mov` を、再エンコードとコピーの両方で変換。どちらの結果にも、題、位置、機種、日時の文字列はバイト列で検索して 0 件。向きは正しく、色も同じ。EXIF（GPS、機種、向き 6）つきの写真を WebP と JPEG に変換し、どちらも正立で EXIF は 0 件。

## ffmpeg を道連れで止める

- 子プロセスごとに Job Object を 1 つ作り、kill-on-job-close を設定。ジョブのハンドルはアプリだけが持つので、アプリがどう終わっても、子も終わる。unsafe は 3 か所で、それぞれ理由をコメントに書いた。作れないとき、Windows 以外では、普通の子プロセス。
- 実物での確認: 長い変換を始めて 3 秒後にアプリを強制終了し、1 秒後に ffmpeg が残っていないことを確かめた（作業者の報告の要約。全文は途中で切れて届いた）。

## 取り込みのときに記録すること

外す引数の組、JPEG の `-flags:v +bitexact`、ffprobe で最初のフレームも読むこと、子ごとの Job Object。作業者は `memory/decisions.md` に書いていない。
