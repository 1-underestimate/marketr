//! The notes index of the open folder, as the shell and the open notes see
//! it: app-core's `Vault`, loaded off the UI thread and kept up to date.
//!
//! The index is a cache of what is on disk. It is rebuilt when the folder
//! opens and, a moment after the last change, whenever something changes
//! on disk; a note saved here is put in at once, so its links and
//! backlinks do not wait for the rebuild.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use app_core::{LoadControl, RelPath, Vault, load_vault_with};
use gpui_kit::*;

use crate::graph_layout;

/// Quiet time after a change on disk before the index is rebuilt.
const RELOAD_DELAY: Duration = Duration::from_millis(1200);

/// The graph of the notes, laid out: what the graph view draws.
pub(super) struct GraphPicture {
    pub nodes: Vec<GraphPoint>,
    /// Pairs of indexes into `nodes`.
    pub edges: Vec<(usize, usize)>,
}

pub(super) struct GraphPoint {
    /// Where the note is; `None` for a link to a note that does not exist.
    pub path: Option<String>,
    pub label: String,
    /// How many links it has, either way.
    pub links: usize,
    /// Its place, each axis in `0.0..=1.0`.
    pub place: (f32, f32),
}

pub(super) struct Index {
    /// Shared with the searches that run off the UI thread
    /// (`search_box`); a change while one still holds it copies it.
    vault: Arc<Vault>,
    root: Option<PathBuf>,
    /// Counts the changes to the vault, so what is derived from it knows
    /// when it is out of date.
    generation: u64,
    loading: bool,
    /// Stops a load that is no longer wanted.
    control: Option<Arc<LoadControl>>,
    load: Option<Task<()>>,
    reload_timer: Option<Task<()>>,
    /// The laid-out graph and the generation it was made from.
    graph: Option<(u64, Arc<GraphPicture>)>,
    graph_task: Option<Task<()>>,
}

impl Index {
    pub(super) fn new() -> Self {
        Self {
            vault: Arc::new(Vault::new()),
            root: None,
            generation: 0,
            loading: false,
            control: None,
            load: None,
            reload_timer: None,
            graph: None,
            graph_task: None,
        }
    }

    pub(super) fn vault(&self) -> &Vault {
        &self.vault
    }

    /// The index as it is now, for a search off the UI thread. It stays as
    /// it is: a later change goes to a copy.
    pub(super) fn shared(&self) -> Arc<Vault> {
        self.vault.clone()
    }

    /// Counts the changes to the index: a search made at another count
    /// is out of date.
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    pub(super) fn root(&self) -> Option<&PathBuf> {
        self.root.as_ref()
    }

    /// Whether the first load of the folder is still running: until it is
    /// done, a note that is not found may simply not be indexed yet.
    pub(super) fn is_loading(&self) -> bool {
        self.loading
    }

    /// Indexes another folder (or none). What was indexed is dropped.
    pub(super) fn open(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(control) = self.control.take() {
            control.cancel();
        }
        self.vault = Arc::new(Vault::new());
        self.generation += 1;
        self.graph = None;
        self.graph_task = None;
        self.reload_timer = None;
        self.load = None;
        self.root = root;
        self.loading = self.root.is_some();
        self.start_load(cx);
        cx.notify();
    }

    /// Rebuilds the index once changes on disk have paused. The index in
    /// use stays until the new one is ready.
    pub(super) fn reload_soon(&mut self, cx: &mut Context<Self>) {
        if self.root.is_none() {
            return;
        }
        self.reload_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DELAY).await;
            let _ = this.update(cx, |index, cx| {
                index.reload_timer = None;
                index.start_load(cx);
            });
        }));
    }

    fn start_load(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        // A load still running is for an older state of the disk.
        if let Some(control) = self.control.take() {
            control.cancel();
        }
        let control = Arc::new(LoadControl::new());
        self.control = Some(control.clone());
        let task = cx.background_spawn({
            let root = root.clone();
            async move { load_vault_with(&root, &control) }
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let loaded = task.await;
            let _ = this.update(cx, |index, cx| {
                // Another folder was opened meanwhile: not ours any more.
                if index.root.as_ref() != Some(&root) {
                    return;
                }
                if let Ok(vault) = loaded {
                    index.vault = Arc::new(vault);
                    index.generation += 1;
                }
                index.loading = false;
                cx.notify();
            });
        }));
    }

    /// A note was saved here: its text goes in now.
    pub(super) fn note_saved(&mut self, rel: &str, text: &str, cx: &mut Context<Self>) {
        let Ok(path) = RelPath::new(rel) else {
            return;
        };
        Arc::make_mut(&mut self.vault).upsert_note(path, text, Some(SystemTime::now()));
        self.changed(cx);
    }

    /// The file tree renamed or moved a file or a folder.
    pub(super) fn renamed(&mut self, from: &RelPath, to: &RelPath, cx: &mut Context<Self>) {
        if Arc::make_mut(&mut self.vault).rename(from, to.clone()) {
            self.changed(cx);
        }
    }

    /// The file tree sent a file or a folder to the trash.
    pub(super) fn removed(&mut self, path: &RelPath, cx: &mut Context<Self>) {
        if Arc::make_mut(&mut self.vault).remove(path) {
            self.changed(cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        cx.notify();
    }

    /// The graph of the notes as last laid out. When the notes changed
    /// since, a new layout starts off the UI thread and the old picture
    /// stays until it is ready. `None` before the first one.
    pub(super) fn graph(&mut self, cx: &mut Context<Self>) -> Option<Arc<GraphPicture>> {
        let current = self.graph.as_ref().is_some_and(|(made, _)| *made == self.generation);
        if !current && self.graph_task.is_none() {
            let generation = self.generation;
            let graph = self.vault.graph();
            let task = cx.background_spawn(async move {
                let places = graph_layout::layout(graph.nodes.len(), &graph.edges);
                let nodes = graph
                    .nodes
                    .into_iter()
                    .zip(places)
                    .map(|(node, place)| GraphPoint {
                        path: node.path.map(|path| path.to_string()),
                        label: node.label,
                        links: node.links,
                        place,
                    })
                    .collect();
                GraphPicture {
                    nodes,
                    edges: graph.edges,
                }
            });
            self.graph_task = Some(cx.spawn(async move |this, cx| {
                let picture = task.await;
                let _ = this.update(cx, |index, cx| {
                    index.graph = Some((generation, Arc::new(picture)));
                    index.graph_task = None;
                    cx.notify();
                });
            }));
        }
        self.graph.as_ref().map(|(_, picture)| picture.clone())
    }
}
