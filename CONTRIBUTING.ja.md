# 開発に加わる人へ

[English](CONTRIBUTING.md) | **日本語**

Marktr（仮称）のコードを書く人、直す人のための入口です。人にも、AI の作業者にも同じ決まりが当てはまります。

> いまの状態: リポジトリは、まだ非公開です。コードのライセンスは MIT OR Apache-2.0（[LICENSE-MIT](LICENSE-MIT)、[LICENSE-APACHE](LICENSE-APACHE)）で、貢献も、断りが無ければ同じ 2 つのライセンスで受け取ります。Flect から写した 4 ファイルは、Apache-2.0 のまま告知を付けています（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。そのファイルを直すときも、先頭の告知は残します。

## 最初に読むもの

| 順 | 文書 | 何が分かるか | 目安 |
|---|---|---|---|
| 1 | [docs/architecture.md](docs/architecture.ja.md) | コードの分かれ方、データの流れ | 10 分 |
| 2 | [docs/map/README.md](docs/map/README.md) の 2〜4 節 | 何を作っていて、何を基準に選ぶか | 10 分 |
| 3 | [CLAUDE.md](CLAUDE.md) | 規則。作らないもの、コミットと版の決まり | 5 分 |
| 4 | 仕事に合わせて: [design.md](docs/map/design.md)（画面）、[build.md](docs/map/build.md)（コード）、[features.md](docs/map/features.md)（機能の設計） | | 要る所だけ |

AI の作業者は、先に [AGENTS.md](AGENTS.md) を読みます。

## 環境

要るものは [はじめる](docs/guide/getting-started.ja.md) と同じです（Windows、Rust、WebView2 ランタイム）。

```powershell
cargo run -p app -- --fresh --folder <試験用のフォルダ>   # 起動（保存を読まない・書かない）
cargo test -p app -p app-core -p web-pane                 # テスト
cargo check -p app                                        # 警告を見る
```

- 自分で起動して試すときは、`--fresh` と `--folder` を付けます。付けないと、保存してある並びと、前に開いたフォルダを使います。
- `Dummy-project/` は持ち主の実データです。読むのはよいが、試験で書き込まないこと。
- `cargo fmt` はかけません（`crates/app` は整形していないので、全体が変わってしまう）。触るファイルの書き方に合わせます。

## コードの決まり

| 決まり | 中身 |
|---|---|
| ロジックにテスト | 純ロジックは `crates/app-core`（ファイルの話）か `crates/app/src/*.rs` に書き、窓なしのテストを付ける。画面は `crates/app/src/shell/` に薄く書く |
| 値は `ui.rs` | 大きさ、隙間、角の丸み、色を、コードに直書きしない。名前つきの定数にして、暗いテーマと明るいテーマの両方で読めること |
| 名前は `branding.rs` | 製品名を文字列で書かない（名前は仮のもので、あとで変わる） |
| コマンドは登録簿 | メニュー、キー、パレットに出すものは `commands.rs` に足す。`id` は一度決めたら変えない |
| UI スレッドを止めない | ディスク、プロセスの起動、重い計算は、裏のスレッドで |
| ファイルを壊さない | 上書きしない、消さずにごみ箱へ、フォルダの外に書かない、読めないファイルは触らない |
| 勝手に通信しない | 新しいコードは、指示書がそう書いている所（ユーザーが自分でつないだ Postiz へ、押して確認した投稿を渡す）以外では通信しない |
| 依存を足さない | `Cargo.lock` に無いクレートは足さない。要ると思ったら、足す前に相談する |
| 写すコード | MIT、Apache-2.0、BSD のものだけ、出どころを書いて。GPL、AGPL、LGPL、Zed 本体のコードは写さない |
| 画面の文字 | いまは英語。短く、ボタンは動詞で始める |

## 作らないもの

規則の正は [CLAUDE.md](CLAUDE.md) の「禁止事項」です。ここは要点です。

- アプリがページを自動で操作して投稿すること、自動の返信や DM、アカウントの購入や運用の自動化。
- 投稿を送る機能は、決まった形でだけ作ります: ユーザーが自分でつないだ Postiz に下書きを渡すか、各媒体の公式の投稿画面を文面入りで開く。送るのは、ユーザーがそのためのボタンを押して、何がどこへいつ出るかを確かめたときだけ。
- 従量課金の API、開発側の API キーの組み込み、利用状況の送信。
- アカウントを別人に見せる仕組み。サイトの検知や防御をすり抜ける仕組み（設計も指示書も無く、持ち主が保留にしている）。
- 自作のブラウザエンジン。
- シークレット（キー、トークン、パスワード）をファイルやログに書くこと。

## 出す前の確かめ

1. `cargo test -p app -p app-core -p web-pane` が通る。
2. `cargo check -p app` に、新しい警告が無い。
3. 画面を変えたら、実際に起動して自分の目で見る。暗いテーマ、明るいテーマ、小さいペイン（320×220）の 3 つ。
4. [design.md](docs/map/design.md) の 11 節の一覧に、全部「はい」と言える。

画面の確かめには [`tools/ui-check/post.ps1`](tools/ui-check/post.ps1) を使います。アプリの窓にだけクリックとキーを送るので、使っている人のマウスとキーボードは動きません。

```powershell
# ビルドした app.exe は、必ず別の場所にコピーしてから動かす
tools\ui-check\post.ps1 -Exe <コピー> -OutPrefix <出力の頭> `
  -Steps @("wait:2000", "click:30,250", "shot:1") `
  -AppArgs @("--fresh", "--folder", "<試験用のフォルダ>")
```

## コミットと版

- コミットは小さく、動く単位で。メッセージは、何を、なぜ変えたかが分かるように書きます（例: `docs: lanes that show web pages need a temp folder of their own; always pass --folder`）。
- 版は、ルートの `Cargo.toml` の `[workspace.package] version` の 1 か所です。push するたびに末尾を 1 つ上げ、同じ番号のタグ（`v0.3.35-beta` の形）を付けます。
- 判断したことは、日付と理由を付けて [memory/decisions.md](memory/decisions.md) に書き足します。
- 何が動くかが変わったら、[README.md](README.md) の「今の状態」を直します。

## 並列で作るとき

同じ作業フォルダで 2 人が同時に書くと、片方の書きかけで、もう片方のビルドが壊れます。仕事 1 つにつき、枝と作業用の複製（git worktree）を 1 つ作ります。

```
.worktrees/<名前>/     ブランチ lane/<名前> の作業用の複製
```

作り方、ビルドの置き場の共有、取り込みの手順は [build.md](docs/map/build.md) の 5〜6 節に、いま走っている枝は [lanes.md](docs/map/lanes.md) にあります。

## 報告のしかた

確かめたことと、確かめていないことを分けて書きます。「たぶん動く」を「動く」と書かないこと。うまくいかなかった試みも隠さずに書きます。次に読む人は、その報告を信じて判断します。
