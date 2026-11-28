# Zed ソース分析（Marktr の UI 設計の参考）— 2026-11-28

## 0. 何を読んだか・ライセンス上の注意

- 対象: `zed-industries/zed` の shallow clone。コミット `11e4141daab052916566e2f617f128b15b5b7d1c`（2026-11-27）。置き場所は `refs/zed/`（gitignore 済み）。ビルドも実行もしていない。
- 読んだクレート: `workspace`（workspace.rs, pane.rs, pane_group.rs, dock.rs, status_bar.rs, toolbar.rs, item.rs, persistence.rs, persistence/model.rs）、`project_panel`、`worktree`、`fs`、`command_palette`、`picker`、`fuzzy`、`fuzzy_nucleo`、`settings`（keymap_file.rs）、`assets/keymaps/default-windows.json`、`title_bar`、`platform_title_bar`、`zed`（main.rs, zed.rs, app_menus.rs）、`db`、`sqlez`、`markdown`、`markdown_preview`、`image_viewer`、`gpui`（key_dispatch.rs, keymap.rs, view.rs）、`gpui_windows`（events.rs）、`ui`（constants.rs）。
- ライセンス: 上のクレートのうち `workspace` `project_panel` `worktree` `fs` `command_palette` `picker` `fuzzy` `title_bar` `markdown` `sqlez` `db` `settings` `ui` `rope` は **GPL-3.0-or-later**。`gpui` `gpui_windows` `gpui_platform` `sum_tree` `collections` `util` `refineable` `scheduler` は **Apache-2.0**。
- この文書は設計・データ構造・振る舞いを自分の言葉でまとめたもの。関数本体は写していない。識別子名と短いシグネチャだけを引用する。
- 実装の注意: Marktr のコードを書くとき、Zed の GPL ファイルを横に開いて書き写さない。この文書の言葉から書き起こす。`sqlez` も GPL なので依存にしない（SQLite は `rusqlite` などを別途検討）。Apache-2.0 の `sum_tree` は依存にできるが、依存を足すかは別途ユーザーに確認する。

---

## 1. ワークスペースの殻（窓の構成）

### 仕組み
- `Workspace` が 1 窓の状態を持つ。主なフィールド: `center: PaneGroup`（中央の分割木）、`left_dock` / `right_dock` / `bottom_dock: Entity<Dock>`、`panes: Vec<Entity<Pane>>`、`active_pane`、`last_active_center_pane`、`status_bar`、`modal_layer`、`toast_layer`、`titlebar_item`、`zoomed`、`maximized_pane`。
- `Workspace::render` の縦の並び: タイトルバー（`titlebar_item`）→ 窓タブ → 本体 → ステータスバー → トースト層。本体は「左ドック｜中央｜右ドック」の横並び。下ドックの位置は `BottomDockLayout`（Full / LeftAligned など）で切り替える。
- 本体の中に、何も描かない `canvas` を置いている。毎フレーム本体の bounds を測り、サイズが変わったら各ドックの幅・高さを `clamp_panel_size` で丸める。窓を縮めたときにドックがはみ出さない。
- ドックのリサイズは `on_drag_move::<DraggedDock>` で受ける。マウス座標から幅を計算し、そのたびに `serialize_workspace` を呼ぶ（呼び出しは間引かれる。4 章）。
- zoom（ペインやパネルを全面に出す）は、元の場所に空の `div` を描き、全面のオーバーレイに本物を描く。

### Marktr に借りる設計
- 窓の構成要素はすべて Workspace のフィールドに置き、要素ごとに別の Entity にする。ステータスバーだけ、ドックだけを再描画できる。
- 本体の bounds を測る見えない canvas と、リサイズ時のクランプ。
- zoom と maximize の 2 段階。dwindle で細かく割ったとき、1 枚を一時的に全面にする操作が要る。

### 借りないもの
- コラボ（follower、leader の枠）、リモート開発、デバッガ関連の状態。Marktr はソロでローカル。
- `MultiWorkspace`（1 窓に複数ワークスペース）。M1 では 1 窓 1 保管庫でよい。

### 参照ファイル
`crates/workspace/src/workspace.rs`（`pub struct Workspace`、`fn render`、`fn render_dock`）

---

## 2. ペインの分割木（pane_group）

### 仕組み（データ構造）
- `PaneGroup { root: Member }`。
- `enum Member { Axis(PaneAxis), Pane(Entity<Pane>) }`。葉がペイン、節が軸。
- `PaneAxis { axis: Axis, members: Vec<Member>, flexes: Arc<Mutex<Vec<f32>>>, bounding_boxes: Arc<Mutex<Vec<Option<Bounds<Pixels>>>>> }`。
  - **n 分木**。1 つの軸に 3 枚以上並べられる。
  - `flexes` は比率。既定は全員 1.0。合計が「子の数」になるよう保つ（例: `1.33, 1, 0.67`）。子のサイズ = 親の長さ × flex ÷ 子の数。
  - `bounding_boxes` は、直前の描画で各子が占めた矩形。prepaint で書き込む。方向移動やヒットテストに使う。
- `SplitDirection { Up, Down, Left, Right }`。Up/Down は縦軸、Left/Right は横軸。Up/Left なら新ペインは前、Down/Right なら後ろに入る。

### 分割の流れ
- `Pane` は木を知らない。タブの右クリックやキーで `pane::Event::Split { direction, mode }` を emit するだけ。
- `Workspace::handle_pane_event` がそれを受け、`split_pane` / `split_and_clone` / `split_and_move` を呼ぶ（`SplitMode::{ClonePane, EmptyPane, MovePane}`）。
- `split_pane` の手順: `add_pane`（Pane を作る、イベントを購読する、フォーカスを移す）→ `center.split(old, new, direction)` → `cx.notify()`。
- `PaneAxis::split` の規則:
  - 対象ペインの親軸が分割方向と同じ軸なら、兄弟として隣に挿入する。このとき **その軸の flexes を全員 1.0 に戻す**（既存の比率が消える）。
  - 違う軸なら、その葉を新しい 2 子の軸で置き換える。
  - 対象が見つからないときは最初のペインを割る（保険）。

### 閉じる流れ
- 最後のアイテムを閉じたペインは `pane::Event::Remove { focus_on_pane }` を emit する。Workspace の `remove_pane` が木から外す。
- `PaneAxis::remove`: 子を外し、flexes を均等に戻す。残りが 1 子になったら、その子を親の位置に繰り上げる（軸ノードを潰す）。root がペイン 1 枚のときは消さない。

### リサイズ
- 境界ハンドル: 当たり判定 `HANDLE_HITBOX_SIZE = 4px`、描く線 `DIVIDER_SIZE = 1px`。最小サイズは横 `80px`、縦 `100px`。
- 描画は自前の Element `PaneAxisElement`。prepaint で子の矩形を計算し、`bounding_boxes` を更新し、ハンドルの hitbox を登録する。paint で mouse down / move / up を `window.on_mouse_event` で直接受ける。ドラッグ中のハンドル番号は element state（`with_element_state`）に置く。
- ドラッグでは、ピクセル差分を隣の子から順に「最小サイズまで」吸わせる。足りなければさらに先の子へ回す。3 列以上でも破綻しない。
- flexes は `Arc<Mutex>` で、木と Element が共有している。Element が直接書き換え、`window.refresh()` で再描画し、`serialize_workspace` で保存を予約する。
- ハンドルをダブルクリックすると、その軸の flexes が均等に戻る。
- キーボードでのリサイズは `Workspace::resize_pane` → `PaneGroup::resize(pane, axis, amount, bounds)`。

### フォーカス移動
- ペインは自分の FocusHandle に `cx.on_focus_in` を付ける。フォーカスが入ると `pane::Event::Focus` を emit し、Workspace の `handle_pane_focused` が `active_pane` を更新する。**アクティブペインは実際のフォーカスから導く**。別の状態としては持たない。
- 方向移動 `find_pane_in_direction`: アクティブペインの矩形（`bounding_boxes` 由来）から、カーソル位置か中心を基準に、辺の 4px 外側の点を作る。その点を含むペインを `pane_at_pixel_position` で引く。木の構造ではなく **前フレームの座標** で決めている。
- `activate_pane_in_direction` は中央だけでなく、左・右・下のドックやサイドバーとの間も移動する。
- ほかに `swap_pane_in_direction`、`move_pane_to_border`（Vim の `ctrl-w H/J/K/L` 相当）、`join_pane_into_next`、`join_all_panes`、`invert_axies` がある。

### ドラッグでの分割
- タブをペインの端へドラッグすると分割になる。`Pane::handle_drag_move` は、カーソルが「ペインの短辺 × 設定値 `drop_target_size`」の帯に入ったかを見る。入っていたら最も近い辺を `drag_split_direction` にする。

### 描画の工夫
- 葉のペインは `AnyView::from(pane).cached(...)` で描く。`cached` は、その Entity が `notify` されていなければ前フレームの描画を使い回す。Workspace が再描画されても、他のペインは描き直されない。
- maximize 中は、そのペインを含む枝だけを描く。

### Marktr に借りる設計
- 責務の分け方。Pane は Event を出すだけで、木の変更は Workspace が持つ。
- 前フレームの bounding box を記録し、方向移動と「どちらに割るか」の判定に使う。
- 最小サイズ付きのドラッグリサイズと、ダブルクリックでの均等化。
- 葉の cached 描画。
- 保存した比率を読むときに検証し、不正なら均等に戻す（`PaneAxis::load`）。

### 借りないもの・合わないもの
- **n 分木と「同じ軸なら兄弟に挿入して均等化」**。dwindle で、開くたびに他のペインの比率がリセットされるのは困る。Marktr は 2 分木にする（10.1）。
- 木が `Entity<Pane>` を直接持つ形。GPUI なしでは単体テストしにくい。Marktr は ID を持たせる（10.1）。
- フォローとリーダー枠（`PaneLeaderDecorator`）。

### 参照ファイル
`crates/workspace/src/pane_group.rs`（`PaneGroup`, `Member`, `PaneAxis`, `SplitDirection`, `mod element`）、`crates/workspace/src/workspace.rs`（`split_pane`, `remove_pane`, `handle_pane_event`, `handle_pane_focused`, `activate_pane_in_direction`）、`crates/workspace/src/pane.rs`（`pub struct Pane`, `SplitMode`, `handle_drag_move`, `focus_in`）

---

## 3. ドック・ステータスバー・ツールバー

### 仕組み
- `trait Panel`: `persistent_name()`, `panel_key()`, `position()`, `position_is_valid()`, `default_size()`, `min_size()`, `icon()`, `icon_tooltip()`, `toggle_action()`, `activation_priority()`, `starts_open()`, `set_zoomed()` など。パネルは自分の場所・大きさ・アイコン・開閉アクションを自己申告する。
- `Dock { position, panel_entries, is_open, active_panel_index, ... }`。1 つのドックに複数のパネルが入り、表示は 1 つだけ。
- `PanelButtons` がドックごとのアイコン列を作る。Zed はこれを **ステータスバーの左右** に置いている（縦のアクティビティバーはない）。
- パネルの開閉状態は `DockStructure { left, right, bottom: DockData { visible, active_panel, zoom } }` としてワークスペースと一緒に保存する。パネルの幅は KV ストアの `dock_panel_size` スコープに保存する。
- `StatusBar { left_items, right_items, active_pane }`。各アイテムは `trait StatusItemView` を実装する。アクティブなアイテムが変わると `set_active_pane_item` で知らされる（カーソル位置の表示などはこれで更新される）。
- `Toolbar` はペインごとにある。`trait ToolbarItemView` の `set_active_pane_item` と、配置 `ToolbarItemLocation::{Hidden, PrimaryLeft, PrimaryRight, Secondary}`。`contribute_context` でキーコンテキストに値を足せる。

### Marktr に借りる設計
- Panel の自己申告（icon、toggle_action、activation_priority）。Marktr の縦アクティビティバーは、この情報を縦に並べて描くだけで作れる。
- ステータスバーの項目は「アクティブなアイテムが変わったら通知」だけで足りる。メモの文字数や、絵コンテのコマ数などに使える。

### 借りないもの
- ドックボタンをステータスバーに置く配置。Marktr は左のアクティビティバーに置く。

### 参照ファイル
`crates/workspace/src/dock.rs`（`trait Panel`, `struct Dock`, `PanelButtons`）、`crates/workspace/src/status_bar.rs`、`crates/workspace/src/toolbar.rs`、`crates/workspace/src/persistence/model.rs`（`DockStructure`, `DockData`）

---

## 4. レイアウトの保存と復元

### 仕組み
- `serialize_workspace` は **間引き（throttle）** する。予約がなければ、`SERIALIZATION_THROTTLE_TIME = 200ms` 後に 1 回だけ実行するタスクを置く。予約中の呼び出しは無視する。ドラッグ中に毎フレーム呼んでも、書き込みは 200ms に 1 回で済む。
- 保存の形: `SerializedPaneGroup::{Group { axis, children, flexes: Option<Vec<f32>> }, Pane(SerializedPane)}`、`SerializedPane { active, children: Vec<SerializedItem>, pinned_count }`、`SerializedItem { kind: Arc<str>, item_id, active, preview }`。
- SQLite の表: `workspaces`、`pane_groups(group_id, parent_group_id, position, axis)`、`panes`、`center_panes(pane_id, parent_group_id, position)`、`items(item_id, pane_id, kind, position, active)`。木を「親 ID と位置」で正規化して入れている。
- アイテム本体の状態（開いているファイルのパスなど）は、アイテム型ごとに自分の表へ保存する。使うのは `trait SerializableItem` の `serialized_item_kind()`、`serialize()`、`deserialize()`、`cleanup()`、`should_serialize(event)`。`register_serializable_item::<T>()` で、`kind` 文字列から復元関数を引く表に登録する。
- 復元 `SerializedPaneGroup::deserialize`: 葉から再帰でペインを作る。アイテムが 1 つも復元できなかったペインは捨てる。子が 1 つになった軸は潰す。比率は `PaneAxis::load` で検証する。
- DB 側の設定: WAL、`synchronous=NORMAL`、`busy_timeout=500`、外部キー有効。書き込みは DB ファイルごとの専用スレッドのキューに積む。読み取りはスレッドローカルの接続で行う。移行 SQL は `Domain { NAME, MIGRATIONS }` で領域ごとに持つ。

### Marktr に借りる設計
- 200ms の throttle 保存。
- 「レイアウト木」と「アイテムごとの状態」を分ける。木にはアイテムの `kind` と参照だけを入れ、復元は kind の登録表で行う。
- 復元に失敗した葉は捨てて木を整える。比率は読むときに検証する。

### 借りないもの・合わないもの
- レイアウトを SQLite に正規化して入れる方式。Marktr の原則は「ディスクの Markdown / JSON が正で、SQLite は作り直せる索引」（REQUIREMENTS.md）。レイアウトは JSON 1 ファイルでよい（10.1）。
- `sqlez` そのもの（GPL）。

### 参照ファイル
`crates/workspace/src/workspace.rs`（`serialize_workspace`, `serialize_workspace_internal`, `SERIALIZATION_THROTTLE_TIME`, `register_serializable_item`）、`crates/workspace/src/persistence.rs`（`MIGRATIONS`）、`crates/workspace/src/persistence/model.rs`、`crates/workspace/src/item.rs`（`trait SerializableItem`）、`crates/db/src/db.rs`、`crates/sqlez/src/thread_safe_connection.rs`

---

## 5. プロジェクトパネル（ファイルツリー）＋ worktree ＋ fs

### 仕組み: 走査（worktree）
- `Snapshot` はエントリを `entries_by_path: SumTree<Entry>` と `entries_by_id: SumTree<PathEntry>` で持つ。UI には不変のスナップショットを渡す。
- `EntryKind::{UnloadedDir, PendingDir, Dir, File}`。**gitignore されたディレクトリは、最初は走査しない**。`should_scan_directory` が false なら `UnloadedDir` のまま置く。ユーザーが展開したときに `expand_entry` → `refresh_entries_for_paths` で読む。一度読んだ dir は以後も追跡する（`scanned_dirs`）。リポジトリ外では、`file_scan_depth` より深いところも後回しにする。
- 設定の `is_always_included` パターンに合うものは、ignore されていても常に読む。
- 初回走査ではジョブのチャネルを作り、CPU 数ぶんのワーカーで並列に読む（優先度 Low）。進捗の通知はタイマーで間引き、原子カウンタを使って 1 ワーカーだけが送る。
- イベントループは `select_biased!` を使い、**ユーザーの要求（展開・リフレッシュ）を FS イベントより先に** 処理する。
- FS イベントを受け取ったら、`poll!` でチャネルに溜まっている分も全部吸い出し、1 回でまとめて処理する（合体）。
- ルートが消えたか・移動したかを定期的にチェックする。

### 仕組み: 監視とファイル操作（fs）
- `trait Fs`: `create_dir`, `create_file`, `copy_file`, `rename`, `remove_dir`, `remove_file`, `trash`, `restore`, `atomic_write`, `save`, `load`, `metadata`, `read_dir`, `watch` など。本物の `RealFs` と、テスト用の `FakeFs` がある。
- 監視には `notify` クレートを使う。イベントのパスを `Mutex<Vec>` に溜め、`FS_WATCH_LATENCY = 100ms` 待ってからまとめて取り出す（デバウンス）。Windows ではパスの大文字小文字を区別しない前提で比べる。ネットワークドライブなどではポーリング監視に切り替える。
- `trash` は `trash` クレートの `delete_with_info` を使い、`TrashId` を返す。`restore(TrashId)` で元に戻せる。パスの絶対化には `canonicalize` ではなく `std::path::absolute` を使う（シンボリックリンクの先を消さないため）。
- `atomic_write` は、保存先と同じディレクトリに一時ファイルを作って書き、それで置き換える（別ドライブ間リンクのエラーを避けるため）。

### 仕組み: パネル（project_panel）
- `State { visible_entries: Vec<VisibleEntriesForWorktree>, expanded_dir_ids: HashMap<WorktreeId, Vec<ProjectEntryId>>, unfolded_dir_ids, edit_state, ancestors, max_width_item_index, ... }`。
- **表示行の平坦なリスト** を持つ。`update_visible_entries` が worktree のスナップショットを集め、`background_spawn` で計算する。走査では、展開されていない dir の子孫を `advance_to_sibling` で丸ごと飛ばす。展開済みの ID はソート済みの `Vec` に入れ、`binary_search` で引く。並べ替えは並列ソート。
- 計算タスクは `update_visible_entries_task` に入れる。新しい計算を始めると、古いタスクは drop されて止まる（最新だけが生きる）。
- 描画は `uniform_list("entries", item_count, …)`。見えている範囲 `Range<usize>` の行だけを作る。横幅は最も長い行の番号（`max_width_item_index`）から測る。インデントガイドは `with_decoration` で描く。sticky 表示（スクロール中に親フォルダを上に固定する）もある。
- `auto_fold_dirs`: 子が dir 1 つだけの dir を、`a/b/c` のように 1 行にまとめる。
- 新規作成とリネームは、リストの中にインラインの編集欄（`filename_editor`）を出す。新規作成では仮 ID `NEW_ENTRY_ID` の行を差し込む。
- コピーと切り取りは `ClipboardEntry::{Copied, Cut}`。
- 取り消し: `undo.rs` に `Change::{Created, Trashed, Renamed, Restored, Batched, DirCreated, DirRemoved}` がある。各変更から逆操作を作る（作成 → ゴミ箱へ、ゴミ箱 → 復元、リネーム → 逆リネーム）。
- ドラッグ＆ドロップ: 中のエントリ（`DraggedSelection`）と、外部のファイル（`ExternalPaths`、エクスプローラーからのドロップ）の両方を受ける。閉じた dir の上で 500ms 止まると開く。リストの上下の端に近づくと、16ms ごとに自動スクロールする。
- 更新のきっかけ: `project::Event::WorktreeUpdatedEntries` / `WorktreeAdded` / `WorktreeRemoved` と、git の `StatusesChanged`。診断の更新は 30ms 待ってから反映する。
- 設定が変わったら、古い設定のコピーと比べる。関係する項目（`hide_gitignore`, `hide_hidden`, `sort_mode` など）が変わったときだけ再計算する。
- git 状態の色付けは、`GitTraversal` がスナップショットの走査に git の要約を添えて渡す。

### Marktr に借りる設計
- ignore した dir を後回しにする遅延走査。保管庫に `node_modules` や動画の書き出しフォルダがあっても、初回が速い。
- 「不変スナップショット → バックグラウンドで平坦なリスト → `uniform_list`」の 3 段。
- 展開状態はソート済みの Vec で持ち、閉じた枝は丸ごとスキップする。
- 100ms の監視デバウンスと、溜まったイベントの吸い出し。
- `trash` + `TrashId` + 逆操作による取り消し。
- `atomic_write`（Obsidian の保管庫を壊さないために必須）。
- `Fs` トレイトと `FakeFs`。保存・読み込み・インデックス再構築を純ロジックでテストできる。
- エクスプローラーからのドロップの受け入れ、ホバーでの展開、端での自動スクロール。

### 借りないもの・合わないもの
- リモート worktree、診断の表示、複数の worktree（M1 は保管庫 1 つ）。
- git 状態の色付けは M1 では要らない。後で足すなら、同じく「走査に要約を添える」形がよい。

### 参照ファイル
`crates/project_panel/src/project_panel.rs`（`struct ProjectPanel`, `struct State`, `update_visible_entries`, `for_each_visible_entry`, render の `uniform_list`）、`crates/project_panel/src/undo.rs`、`crates/worktree/src/worktree.rs`（`EntryKind`, `should_scan_directory`, `scan_dirs`, `run`, `FS_WATCH_LATENCY`）、`crates/fs/src/fs.rs`（`trait Fs`, `trash`, `atomic_write`）、`crates/fs/src/fs_watcher.rs`

---

## 6. コマンドパレット・アクション・キーマップ

### 仕組み: アクション
- アクションは型で表す。`actions!(workspace, [ActivateNextPane, ...])` や `#[derive(Action)] #[action(namespace = workspace)]` で定義する。名前は `namespace::Name`。引数付きのアクションは serde で JSON から作れる。
- ハンドラは描画時に、要素へ `on_action(cx.listener(...))` で付ける。キーやメニューから来たアクションは、フォーカスのある要素から親へ向かって流れ、最初に見つかったハンドラが処理する。
- 機能クレートは Workspace に直接手を入れない。`cx.observe_new(|workspace: &mut Workspace, …| workspace.register_action(...))` を使い、Workspace ができたときにハンドラを足す。Workspace は描画時に、その一覧を自分の div に付ける（`add_workspace_actions_listeners`）。
- キーコンテキスト: 要素ごとに `KeyContext` を持つ（`Workspace`, `Pane`, `ProjectPanel`, `Editor` など）。値も持てる（例: `left_dock = <panel_key>`）。

### 仕組み: キーマップ
- 既定のキーマップは OS ごとの JSON（`assets/keymaps/default-windows.json` など）。その上にユーザーの keymap.json が重なる。形は `KeymapSection { context, bindings, unbind, use_key_equivalents }`。
- `context` は `Workspace`、`ProjectPanel && not_editing`、`Picker || menu` のような式で書く。
- 優先順位: フォーカス木で **深いコンテキストが勝つ**。同じ深さなら **後に書いたものが勝つ**。`"key": null` で無効化できる。`ctrl-k ctrl-o` のような 2 打鍵も書ける。
- キーの表示は `KeyBinding::for_action_in(action, focus_handle)` で行う。その文脈で有効なキーが出る。

### 仕組み: コマンドパレット
- 一覧は `window.available_actions(cx)` から作る。**今のフォーカス経路にハンドラがあるアクションだけ** が出る。実行できないコマンドは出ない。
- 表示名は `humanize_action_name` で作る（`editor::GoToDefinition` → `editor: go to definition`）。`CommandPaletteFilter` で特定のコマンドを隠せる。
- 照合: `fuzzy_nucleo::match_strings_async` をバックグラウンドで実行する。候補を CPU 数で分けて並列に照合し、最大 10,000 件を返す。
- よく使う順に並べる: 実行のたびに `CommandPaletteDB` に記録する。使用回数の多い順に並べてから、照合結果を並べ直す。クエリの履歴もある。
- 体感速度の工夫（`picker`）: 開いた直後は **4ms だけ同期で結果を待つ**。最初のフレームから候補が出るので、ちらつかない。照合中に Enter が押されたら **16ms だけ待つ**。間に合わなければ、結果が届いた時点で確定する。
- 確定時は、パレットを開く前のフォーカスに戻してから `window.dispatch_action` する。アクションは元の文脈で処理される。
- `Picker<D: PickerDelegate>` は汎用の部品。delegate は `match_count`, `selected_index`, `update_matches`, `confirm`, `render_match` などを実装する。ファイル検索やテーマ選択も同じ部品で作られている。

### Marktr に借りる設計
- 1 つのアクションで、キー・メニュー・パレットを全部動かす。
- `available_actions` を使い、「今できること」だけを出すパレット。
- 4ms / 16ms の待ち時間。使用回数による並べ替え。
- OS 別の既定キーマップ JSON とユーザーの上書き、コンテキスト式、深さと順序による優先規則。
- 機能モジュールが `register_action` で自分のハンドラを足す、疎結合の形。

### 借りないもの・合わないもの
- 表示名を英語のアクション名から自動生成する方式。Marktr の UI は日本語なので、アクション名 → 日本語の表示名の表を別に持つ。照合は表示名と英語名の両方にかける。
- vim キーマップと、base keymap の切り替え（VS Code 風 / JetBrains 風）。

### 参照ファイル
`crates/command_palette/src/command_palette.rs`（`toggle`, `new`, `update_matches`, `finalize_update_matches`, `confirm`, `humanize_action_name`）、`crates/picker/src/picker.rs`（`trait PickerDelegate`, `confirm`）、`crates/fuzzy_nucleo/src/strings.rs`、`crates/fuzzy/src/char_bag.rs`、`crates/settings/src/keymap_file.rs`（`KeymapSection`）、`assets/keymaps/default-windows.json`、`crates/gpui/src/key_dispatch.rs`（`available_actions`）、`crates/gpui/src/keymap.rs`（`bindings_for_input` のコメント）、`crates/workspace/src/workspace.rs`（`register_action`, `key_context`, `actions`）

---

## 7. タイトルバーとアプリメニュー

### 仕組み
- メニューは `app_menus(cx) -> Vec<Menu>` の 1 か所で定義する。項目は `MenuItem::action("Split Right", workspace::SplitRight::default())`、`MenuItem::separator()`、`MenuItem::submenu(Menu { … })`。起動時に `cx.set_menus(menus)` で渡す。
- macOS では、これがネイティブのメニューバーになる。
- Windows / Linux では、`title_bar` クレートの `ApplicationMenu` が `cx.get_menus()` で同じ定義を読み、自前で描く。
  - 設定 `show_menus` が false（既定）ならハンバーガーのボタン 1 個。true なら「File Edit View …」が横に並ぶ。true のときタイトルバーは 2 段になる（1 段目がメニューと窓ボタン、2 段目がプロジェクト名など）。
  - 各メニューは `PopoverMenu` + `ContextMenu` で作る。メニューを作るとき、**今フォーカスのある要素を context として渡す**。表示されるキーと実行先は、その文脈のものになる。
  - どれか 1 つのメニューが開いている間は、隣のメニューにホバーするだけで切り替わる（`open_menus_on_hover` 設定でも可）。切り替えは `defer` で次の処理に回す（前のメニューからフォーカスを受け取るため）。
  - `ActivateMenuLeft` / `ActivateMenuRight` で左右に移動する。`OpenApplicationMenu(name)` で、名前を指定して開ける。
- 窓の枠: `WindowDecorations::Client`（クライアント側で描く）と `TitlebarOptions { appears_transparent: true }`。
- `PlatformTitleBar` がドラッグ領域になる。`window_control_area(WindowControlArea::Drag)` を付ける。Windows では GPUI が `WM_NCHITTEST` に `HTCAPTION` / `HTMAXBUTTON` / `HTMINBUTTON` / `HTCLOSE` を返す（`gpui_windows/src/events.rs`）。最大化ボタンでスナップレイアウトが出るのはこのため。窓ボタンは Segoe Fluent Icons（なければ Segoe MDL2 Assets）のグリフで描く。
- Windows のタイトルバーの高さは 32px 固定（`platform_title_bar_height`）。
- タイトルバーの右クリックで `window.show_window_menu`（システムメニュー）を出す。

### Marktr に借りる設計
- メニューの定義は 1 か所にまとめ、項目はアクションを指すだけにする。Photoshop 風のメニューバーもこの形で作れる。
- Windows では、自前描画のメニューバーを 1 段で出す（Marktr は常に展開して表示する。ハンバーガーは使わない）。
- 開いたメニューの文脈は直前のフォーカスにする。ホバーでの切り替えと、左右キーでの移動も入れる。
- `WindowControlArea` で、ドラッグ領域と窓ボタンを OS に知らせる。

### 借りないもの・合わないもの
- メニュー名を直書きする部分。Marktr のアプリ名は仮称なので、設定の 1 か所から読む。最初のメニュー名（Zed では "Zed"）も設定から取る。
- 2 段のタイトルバー。縦の場所がもったいない。

### 参照ファイル
`crates/zed/src/zed/app_menus.rs`、`crates/zed/src/main.rs`（`cx.set_menus`）、`crates/title_bar/src/application_menu.rs`、`crates/title_bar/src/title_bar.rs`、`crates/platform_title_bar/src/platform_title_bar.rs`、`crates/platform_title_bar/src/platforms/platform_windows.rs`、`crates/ui/src/utils/constants.rs`、`crates/gpui_windows/src/events.rs`

---

## 8. 性能の習慣（GPUI アプリとして）

読んだ範囲で繰り返し出てきた型をまとめる。

1. **重い計算はバックグラウンドで行い、反映だけを前景で行う。** `cx.spawn_in(window, async move |this, cx| { let r = cx.background_spawn(...).await; this.update_in(cx, ...) })` の形。表示行の計算、ファジー照合、Markdown の解析、画像のデコードがすべてこの形。
2. **タスクはフィールドに持ち、上書きで古いものを止める。** GPUI の `Task` は drop すると止まる。例: `update_visible_entries_task`、`diagnostic_summary_update`、`hover_expand_task`。「最新だけが生きる」処理が自然に書ける。
3. **間引きの数字。** レイアウト保存 200ms（throttle）、FS 監視 100ms、Markdown プレビューの再解析 200ms（`REPARSE_DEBOUNCE`）、診断の反映 30ms、ホバーでの展開 500ms、自動スクロール 16ms 周期。
4. **解析は 1 本だけ走らせ、走行中の変更は dirty フラグで覚える。** `Markdown::parse` は、`pending_parse` があれば `should_reparse = true` にするだけ。解析が終わったとき dirty なら、1 回だけやり直す。
5. **仮想化する。** 同じ高さの行は `uniform_list`（見えている Range だけ作る）。高さが違う行は `list` + `ListState`。横幅は最長行の番号から測る。
6. **キャッシュして描く。** ペインやドックのパネルは `AnyView::cached(style)` で描く。notify されていない Entity は前フレームの描画を使い回す。ただし `window.refresh()` はキャッシュを無視するので、多用しない。
7. **notify の範囲を狭くする。** 状態を変えた Entity だけに `cx.notify()` する。設定が変わったら古い値と比べ、関係があるときだけ再計算する。
8. **スナップショットを渡す。** worktree は不変のスナップショット（`SumTree`）を UI とバックグラウンドに渡す。ロックを持ったまま描画しない。
9. **イベントは合体する。** チャネルに溜まった FS イベントは吸い出して 1 回で処理する。ユーザーの操作は `select_biased!` で先に処理する。
10. **起動を軽くする。** `main.rs` では、ログインシェルの環境変数の読み込みと認証を非同期にしている。使用中のテーマとアイコンテーマだけを先に読み（`eager_load_active_theme_and_icon_theme`）、ほかのユーザーテーマは `load_user_themes_in_background` で後から読む。ワークスペースの復元も非同期のタスク。最初のフレームを描いたら `"Rendered first frame"` をログに出し、時間を測っている。
11. **GPU の資源を明示的に返す。** `image_viewer` は画像を差し替えるとき、`window.drop_image(render_image)` と `image.remove_asset(cx)` でアトラスとキャッシュから消す。サムネイルを大量に出すアセットライブラリでは必須。

参照: 上の各章のファイル、`crates/zed/src/main.rs`、`crates/zed/src/zed.rs`（`eager_load_active_theme_and_icon_theme`）、`crates/gpui/src/view.rs`（`cached` のドキュメント）

---

## 9. Markdown と画像（WebView はない）

### 仕組み
- **Zed に WebView はない。** Cargo.toml を検索したが、wry や WebView2 の依存は見つからなかった。Markdown も画像も GPUI で直接描いている。Marktr の内蔵ブラウザについては Zed から学べない（gpui-kit の `webview` クレートを別途見る）。
- `markdown` クレート: `pulldown-cmark` で解析し、HTML 片は `html5ever` で読む。`Markdown` Entity が `source`、`parsed_markdown`、`pending_parse`、`images_by_source_offset` を持つ。描画は自前の `MarkdownElement`（`impl Element`）。コードブロックの色分け、mermaid の図、チェックボックス、リンク、選択とコピーを扱う。
- 画像は、`MarkdownElement` に `image_resolver(Fn(&str, &App) -> Option<ImageSource>)` を渡して解決する。相対パスの解決を呼び出し側に任せられる。
- `markdown_preview`: エディタの `EditorEvent::Edited` などを購読し、200ms 待ってから再解析する。エディタのカーソル位置に合わせてプレビューをスクロールする（`request_autoscroll_to_source_index`）。
- `image_viewer`: `ImageView { zoom_level, pan_offset, image_size, pending_image, displayed_image }`。拡大・縮小、画面に合わせる、実寸の表示がある。透過部分は `checkerboard` で描く。読み込みは `project/src/image_store.rs` が行い、`image` クレートの `ImageReader` をバックグラウンドで使う。メタデータ（サイズ・形式）も取る。

### Marktr に借りる設計
- Markdown の表示は「エディタ（ソース）」と「GPUI で描くプレビュー」を分ける。200ms のデバウンスと、ソース位置の対応表でスクロールを同期する。
- `image_resolver` の考え方。保管庫内の相対パスや `[[埋め込み]]` を Marktr 側で解決し、`ImageSource` を返す。
- アセットライブラリのサムネイル: バックグラウンドでデコードと縮小 → 見えている分だけ `uniform_list` かグリッドで描く → 画面外に出たら `drop_image` / `remove_asset` で資源を返す。

### 借りないもの・合わないもの
- Zed の `markdown` / `editor` クレートそのもの（GPL で、しかも巨大）。Marktr は gpui-kit の入力部品か、自前の小さなエディタで始める。
- mermaid の描画は M1 では要らない。

### 参照ファイル
`crates/markdown/src/markdown.rs`（`pub struct Markdown`, `parse`, `start_background_parse`, `MarkdownElement`, `image_resolver`）、`crates/markdown/Cargo.toml`、`crates/markdown_preview/src/markdown_preview_view.rs`（`REPARSE_DEBOUNCE`）、`crates/image_viewer/src/image_viewer.rs`（`ImageView`, `DisplayedImage`）、`crates/project/src/image_store.rs`

---

## 10. Marktr への提案

### 10.1 dwindle のペイン木（Zed の pane_group を元にした案）

**データ構造（GPUI に依存しない純ロジック）**
- `enum Node { Leaf(PaneId), Split { axis: Axis, ratio: f32, first: Box<Node>, second: Box<Node> } }`。**2 分木** にする。`ratio` は first の取り分（0.0〜1.0）。
- 木は `PaneId`（u64）だけを持つ。`PaneId → Entity<Pane>` の表は Workspace が持つ。こうすると、分割・削除・リサイズ・保存の往復を GPUI なしで単体テストできる（Zed は `Entity<Pane>` を直接持つので、テストに GPUI の文脈が要る）。
- 前フレームの矩形は `HashMap<PaneId, Bounds<Pixels>>` として Workspace が持ち、prepaint で更新する（Zed の `bounding_boxes` と同じ役割）。

**新しいタブを開く = フォーカス中の葉を半分に割る**
1. フォーカス中のペインの、前フレームの矩形を見る。幅 ≥ 高さなら `Horizontal`（左右に割る）、そうでなければ `Vertical`（上下に割る）。Hyprland の dwindle と同じく、長い辺の方向で割る。矩形がまだない初回は、深さの偶奇で交互にする。
2. 葉を `Split { axis, ratio: 0.5, first: 元の葉, second: 新しい葉 }` に置き換える。**他のノードの ratio は変えない**。Zed の「兄弟に挿入して均等化」をやめるのはこのため。
3. 新しいペインにフォーカスを移す（Zed の `add_pane` と同じ）。
4. 割った後の片側が最小サイズを下回るなら割らない。最小サイズは Zed と同じ横 80px・縦 100px から始める。割らない場合は、そのペインのタブとして足す。Pane は Zed と同じくタブの列（`items`）を持つので、この逃げ道が使える。明示的に「タブで開く」操作（例: Shift 付き）も用意する。

**閉じる**
- 葉を消したら、親の `Split` を残った兄弟で置き換える（Zed の「1 子になった軸を潰す」と同じ考え）。フォーカスは兄弟側の葉のうち、消えたペインに最も近いものへ移す。
- root が葉 1 枚なら消さず、空のペイン（ようこそ画面）にする。

**リサイズ**
- 境界ハンドルは、その `Split` の ratio だけを動かす。当たり判定 4px、線 1px。ダブルクリックで 0.5 に戻し、最小サイズでクランプする。2 分木なので、Zed の「差分を順に吸わせる」処理は要らない。
- キーボードでのリサイズも用意する。フォーカス中の葉に最も近い、指定した軸の祖先 `Split` を動かす。

**フォーカス移動**
- Zed と同じく座標で決める。フォーカス中の矩形の辺から 4px 外の点を作り、その点を含む葉を引く。木の形に依存しないので、dwindle の深い入れ子でも直感どおりに動く。
- キーは `ctrl-k` + 矢印の 2 打鍵か、`alt` + 矢印。キーマップ JSON で決める。

**描画**
- `Node` を再帰で描く。`Split` は自前の Element（Zed の `PaneAxisElement` に当たるもの）で描くか、gpui-kit の `resizable` で足りるかを先に確かめる（11 章）。葉は `cached` で描く。
- zoom（1 枚を全面に出す）を最初から入れる。細かく割るほど必要になる。

**保存**
- レイアウトは JSON 1 ファイルに保存する。例: `{ "root": { "split": "h", "ratio": 0.5, "first": {...}, "second": { "pane": { "items": [{ "kind": "note", "path": "notes/a.md" }], "active": 0 } } } }`。
- アイテムは `kind` とディスク上のパス（またはボード ID）で表す。開くときは kind → 復元関数の登録表を引く（Zed の `register_serializable_item` の考え方）。
- 復元できなかったアイテムは捨て、空になった葉は消して木を整える。ratio が 0.05〜0.95 の外なら 0.5 に戻す。
- 保存は 200ms の throttle。置き場所は、アプリのデータディレクトリか保管庫内の隠しフォルダ。`.obsidian` には書かない（CLAUDE.md の方針）。どちらに置くかはユーザーに確認する。

**テスト（純ロジック）**
- 割る → 閉じる → 割る、の後で木の形と ratio が期待どおりか。
- 最小サイズ未満では、タブの追加に切り替わるか。
- JSON の往復。壊れた JSON や不正な ratio から復元できるか。
- 方向移動（矩形の表を手で作って与える）。

### 10.2 ファイルツリー
- 走査は Rust の別スレッドで行う。`ignore` クレートで `.gitignore` を読む。ignore された dir と既定の除外（`.git`、`node_modules`、書き出しキャッシュ）は `Unloaded` のまま置き、展開したときに読む。
- 中身は `path → Entry` の不変スナップショット（`Arc` で共有）。最初はソート済みの `Vec` か `BTreeMap` で足りる。遅ければ Apache-2.0 の `sum_tree` を検討する（依存の追加は確認してから）。
- 表示行はバックグラウンドで平坦化する。閉じた dir の子孫は丸ごと飛ばす。展開状態はソート済みの Vec で持ち、レイアウト JSON と一緒に保存する。
- 描画は `uniform_list`。行の高さは固定にし、最長行で横幅を決める。
- 監視は `notify`。100ms ためてからまとめて処理し、溜まったイベントは吸い出して合体する。ユーザーの操作（展開、リネーム）は監視イベントより先に処理する。
- 削除は `trash` クレートでゴミ箱へ送る。`TrashId` を取り消しスタックに積む。リネーム・移動・作成も逆操作を積む。
- 保存は必ず「同じディレクトリに一時ファイル → 置き換え」で行う。
- `Fs` トレイトを作り、テストは偽の FS で回す（保存・読み込み・インデックス再構築・frontmatter）。
- ドラッグ＆ドロップ: エクスプローラーからのドロップ（アセットの取り込み）、ホバー 500ms での展開、端での自動スクロールを入れる。ツリーからペインの端へドロップしたら、分割して開く（2 章の `drag_split_direction` と同じ判定）。

### 10.3 コマンドとキーマップ
- アクションは機能ごとの namespace で定義する（`workspace::SplitFocused`、`notes::NewNote`、`board::AddClip` など）。**アプリ名を namespace にしない**（仮称なので）。
- 各アクションの日本語の表示名を表で持つ。パレットとメニューはこの表を使う。照合は日本語名と英語名の両方に対して行う。
- メニューは `app_menus()` の 1 か所で定義し、`cx.set_menus` に渡す。Windows では、自前描画のメニューバー（Photoshop 風に常に横並び）が `cx.get_menus()` を読む。メニューを開くときは、直前のフォーカスを context にする。
- キーマップは同梱の `keymaps/default-windows.json` と、ユーザーの `keymap.json`。コンテキストは `Workspace`、`Pane`、`FileTree`、`NoteEditor`、`Board` など。優先規則は Zed（GPUI）のまま使う（深い方、後の方が勝つ）。
- パレットは `available_actions` で、今できることだけを出す。開いた直後に 4ms、Enter 時に 16ms 待つ。使用回数は小さな JSON か SQLite の索引に置く（消えても困らない情報なので）。
- 機能モジュールは、Workspace ができたときに `register_action` でハンドラを足す形にする。`workspace.rs` を太らせない。

### 10.4 性能の習慣（Marktr のチェックリスト）
- IO・解析・照合・画像のデコードは、すべてバックグラウンドで行う。前景は結果の反映だけ。
- 進行中のタスクはフィールドに持ち、新しい要求が来たら上書きする。
- 間引きの初期値: 保存 200ms、監視 100ms、プレビューの再解析 200ms。検索入力は「照合 1 本 + dirty フラグ」。
- 1 万行級のリストは、必ず `uniform_list` か `list` で描く。
- ペインとパネルは `cached` で描き、`notify` は変わった Entity だけにする。`window.refresh()` はなるべく使わない。
- 起動時に同期で読むのは、テーマ・フォント・前回のレイアウトだけにする。索引の再構築、サムネイルの生成、ネットワークは最初のフレームの後に回す。最初のフレームの時刻をログに出し、毎回測る。
- サムネイルが画面外に出たら、GPU の資源を返す。

---

## 11. 未確認・要検証

- **gpui-kit との対応。** gpui-kit 0.11 には `crates/base/src/dock/`（`dock_area.rs`, `tab_group.rs`, `layout/` など）、`crates/base/src/resizable/`、`crates/webview/` がある（ファイル名だけ確認した）。dwindle を自前の Element で作るか、gpui-kit の部品で足りるかは調べていない。
- **gpui のバージョン差。** gpui-kit が依存する gpui のバージョンで、`AnyView::cached`、`window.available_actions`、`WindowControlArea`、`uniform_list` の API が Zed の HEAD と同じかは確かめていない。
- **日本語のファジー照合。** `fuzzy` の `CharBag` は、ASCII の小文字だけを数えているように読めた。`fuzzy_nucleo`（nucleo）が日本語の部分一致や読み（かな）をどう扱うかは確かめていない。Marktr ではファイル名とコマンド名の多くが日本語になるので、照合ライブラリを別に試す必要がある。
- **Windows の自前メニューで、使えないアクションを灰色にする処理。** `MenuItem` の `disabled` フラグは使っている。ただ、フォーカスの文脈で `is_action_available` を見て自動で無効にしているかは読み切れていない。
- **`modal_layer` の描画位置。** Workspace のフィールドにあり、パレットは `toggle_modal` で出る。ただ、どの要素の子として描かれるか（`MultiWorkspace` 側か）は確かめていない。
- **アイテムごとの保存の中身。** エディタなどが `SerializableItem` で何をどの表に入れているかは読んでいない。
- **worktree の詳細。** `SumTree` のスナップショットを複製するコストと、`process_events` の中身（リネームの検出、`reuse_entry_id` による ID の再利用）は流し読みしただけ。数万ファイルの保管庫での実測もしていない。
- **大きな Markdown 文書。** `MarkdownElement` が長い文書を仮想化しているか（全ブロックを毎回レイアウトしていないか）は確かめていない。Marktr のメモは長くなるので、確認が要る。
- **エディタ。** Markdown の編集部分（テキスト入力、IME、undo）は Zed の `editor` クレート（GPL）なので読んでいない。gpui-kit の `input` で日本語 IME が十分に動くかは別に検証する。
- **`multi_workspace`、`sidebar`、`session` クレート。** 読んでいない。
