//! Convert / Compress on screen: the pane where the user picks files and
//! where they are going, and the list of jobs it shares with the Convert
//! Queue dock panel. The shell holds the queue; one job runs at a time on a
//! thread of its own, as a child process, and its events come back here.
//! What to run is `crate::convert` (its size logic and encoder choice
//! ported from Flect, see those files); running it is `crate::convert_run`.
//! ffmpeg is the user's own install: nothing is downloaded.

use std::path::PathBuf;
use std::sync::Arc;

use futures::StreamExt as _;
use gpui_kit::base::Selectable as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    progress::Progress,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::*;

use super::Shell;
use crate::branding::APP_NAME;
use crate::commands::Command;
use crate::convert::{self, Custom, EXPORTS_DIR, Format, Job, JobState, PresetId, Probe, Target};
use crate::convert_encoder::{self, Hardware};
use crate::convert_run::{self, Control, Event, Finish, Spec, Tools};
use crate::docks::DockSide;
use crate::panes::PaneKind;
use crate::ui;
use crate::viewer::{self, FileKind};
use crate::views;

/// Where to get ffmpeg, for the button that opens it in the browser.
const FFMPEG_URL: &str = "https://ffmpeg.org/download.html";

/// A file chosen to convert.
struct Chosen {
    path: PathBuf,
    name: String,
    kind: FileKind,
    probe: Probing,
}

/// What ffprobe has said about a chosen file.
enum Probing {
    /// Until ffprobe is found.
    Waiting,
    Reading,
    Ready(Probe),
    Failed(String),
}

/// Custom's two fields; the format is a row of chips.
struct CustomFields {
    size: Entity<InputState>,
    longest: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

/// The converter's state, one for the window: every Convert / Compress
/// pane shows the same files and queue.
pub(super) struct Converter {
    /// ffmpeg and ffprobe; `None` until they are looked up.
    tools: Option<Tools>,
    looking: bool,
    files: Vec<Chosen>,
    preset: PresetId,
    custom_format: Format,
    /// Made the first time Custom is chosen.
    fields: Option<CustomFields>,
    /// The GPU to encode MP4s on; `None`: the CPU, as Flect starts.
    gpu: Option<Hardware>,
    queue: convert::Queue,
    /// The job that runs, and its switch.
    running: Option<(u64, Arc<Control>)>,
}

impl Default for Converter {
    fn default() -> Self {
        Self {
            tools: None,
            looking: false,
            files: Vec::new(),
            preset: PresetId::Discord,
            custom_format: Format::Mp4,
            fields: None,
            gpu: None,
            queue: convert::Queue::default(),
            running: None,
        }
    }
}

impl Shell {
    /// Looks ffmpeg up the first time a Convert / Compress pane or the
    /// queue panel shows. Called at the start of a frame.
    pub(super) fn sync_converter(&mut self, cx: &mut Context<Self>) {
        if self.converter.tools.is_some() || self.converter.looking {
            return;
        }
        let panes = &self.sections.active().panes;
        let pane_shown = panes
            .leaf_ids()
            .into_iter()
            .any(|id| panes.kind_of(id) == Some(PaneKind::Converter));
        let panel_shown = DockSide::ALL.into_iter().any(|side| {
            let dock = self.docks.dock(side);
            dock.is_visible() && dock.active().is_some_and(|panel| panel.id == convert::PANEL_ID)
        });
        if pane_shown || panel_shown {
            self.find_converter_tools(cx);
        }
    }

    /// Looks ffmpeg and ffprobe up on the `PATH`, off the UI thread. Nothing
    /// is started.
    fn find_converter_tools(&mut self, cx: &mut Context<Self>) {
        self.converter.looking = true;
        cx.notify();
        let task = cx.background_spawn(async { convert_run::find_tools() });
        cx.spawn(async move |this, cx| {
            let tools = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.converter.looking = false;
                shell.converter.tools = Some(tools);
                shell.read_waiting_files(cx);
                shell.start_next_conversion(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks the system for files to convert.
    fn choose_convert_files(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let picked = answer.await;
            let _ = this.update(cx, |shell, cx| match picked {
                Ok(Ok(Some(paths))) => shell.add_convert_files(paths, cx),
                Ok(Err(error)) => shell.log_error(format!("The file picker failed: {error}"), cx),
                // Cancelled.
                _ => {}
            });
        })
        .detach();
    }

    /// Adds files to convert; one already there is not added twice.
    /// Whether ffmpeg can read a file is for ffprobe to say.
    fn add_convert_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in paths {
            if self.converter.files.iter().any(|chosen| chosen.path == path) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()).map(str::to_string) else {
                self.log_warning(format!("Not converted, its name is not Unicode: {}", path.display()), cx);
                continue;
            };
            self.converter.files.push(Chosen {
                kind: viewer::classify(&name),
                path,
                name,
                probe: Probing::Waiting,
            });
        }
        self.read_waiting_files(cx);
        cx.notify();
    }

    /// Has ffprobe read the chosen files it has not read yet, off the UI
    /// thread. Waits for ffprobe to be found.
    fn read_waiting_files(&mut self, cx: &mut Context<Self>) {
        let Some(ffprobe) = self.converter.tools.as_ref().and_then(|tools| tools.ffprobe.clone()) else {
            return;
        };
        for chosen in &mut self.converter.files {
            if !matches!(chosen.probe, Probing::Waiting) {
                continue;
            }
            chosen.probe = Probing::Reading;
            let (ffprobe, path) = (ffprobe.clone(), chosen.path.clone());
            let task = cx.background_spawn(async move { convert_run::probe(&ffprobe, &path) });
            let path = chosen.path.clone();
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |shell, cx| {
                    // A file removed meanwhile stays removed.
                    if let Some(chosen) = shell.converter.files.iter_mut().find(|chosen| chosen.path == path) {
                        chosen.probe = match result {
                            Ok(probe) => Probing::Ready(probe),
                            Err(reason) => Probing::Failed(reason),
                        };
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn remove_convert_file(&mut self, path: &PathBuf, cx: &mut Context<Self>) {
        self.converter.files.retain(|chosen| &chosen.path != path);
        cx.notify();
    }

    /// Chooses where the files go. Choosing Custom the first time makes
    /// its fields.
    fn set_convert_preset(&mut self, id: PresetId, window: &mut Window, cx: &mut Context<Self>) {
        self.converter.preset = id;
        if id == PresetId::Custom && self.converter.fields.is_none() {
            let size = cx.new(|cx| InputState::new(window, cx).placeholder("No limit"));
            let longest = cx.new(|cx| InputState::new(window, cx).placeholder("As it is"));
            // The plans follow what is typed.
            let follow = |input: &Entity<InputState>, cx: &mut Context<Self>| {
                cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
            };
            let subscriptions = [follow(&size, cx), follow(&longest, cx)];
            self.converter.fields = Some(CustomFields {
                size,
                longest,
                _subscriptions: subscriptions,
            });
        }
        cx.notify();
    }

    /// Where the files go now, with Custom's fields read; or what is wrong
    /// with what was typed in them.
    fn convert_target(&self, cx: &App) -> Result<Target, &'static str> {
        let preset = convert::preset(self.converter.preset);
        let mut custom = Custom {
            format: self.converter.custom_format,
            ..Custom::default()
        };
        if preset.id == PresetId::Custom
            && let Some(fields) = &self.converter.fields
        {
            custom.size_mb = convert::parse_mb(&fields.size.read(cx).value())?;
            custom.longest = convert::parse_side(&fields.longest.read(cx).value())?;
        }
        Ok(Target::new(preset, &custom))
    }

    /// Queues every chosen file that has a plan, then starts the queue.
    fn queue_conversions(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(PathBuf::from) else {
            return;
        };
        let Ok(target) = self.convert_target(cx) else {
            return;
        };
        let converter = &mut self.converter;
        for chosen in &converter.files {
            let Probing::Ready(probe) = &chosen.probe else {
                continue;
            };
            let Ok(plan) = convert::plan(probe, &target) else {
                continue;
            };
            converter.queue.push(Job {
                id: 0,
                source: chosen.path.clone(),
                name: chosen.name.clone(),
                source_bytes: probe.bytes,
                target: target.clone(),
                plan,
                folder: folder.clone(),
                state: JobState::Waiting,
            });
        }
        self.start_next_conversion(cx);
        cx.notify();
    }

    /// Starts the next waiting job when none runs: ffmpeg on a thread of
    /// its own, its events coming back to `conversion_event`.
    fn start_next_conversion(&mut self, cx: &mut Context<Self>) {
        if self.converter.running.is_some() {
            return;
        }
        let Some(tools) = self.converter.tools.as_ref() else {
            return;
        };
        let Some(ffmpeg) = tools.ffmpeg.clone() else {
            return;
        };
        let Some(job) = self.converter.queue.next().and_then(|id| self.converter.queue.get(id)) else {
            return;
        };
        let id = job.id;
        let spec = Spec {
            ffmpeg,
            source: job.source.clone(),
            name: job.name.clone(),
            suffix: job.target.suffix,
            plan: job.plan.clone(),
            folder: job.folder.clone(),
            id,
            encoder: convert_encoder::choose(&tools.encoders, &tools.hardware, self.converter.gpu),
            encoders: tools.encoders.clone(),
        };
        let control = Arc::new(Control::default());
        let (sender, mut events) = futures::channel::mpsc::unbounded();
        let thread = std::thread::Builder::new().name("convert".into()).spawn({
            let control = control.clone();
            move || convert_run::run(&spec, &control, &|event| {
                let _ = sender.unbounded_send(event);
            })
        });
        if let Err(error) = thread {
            self.converter.queue.set(id, JobState::Failed(vec![format!("Could not start: {error}")]));
            self.log_error(format!("Could not start a conversion: {error}"), cx);
            return;
        }
        self.converter.queue.set(
            id,
            JobState::Running {
                step: "Starting".to_string(),
                done: None,
            },
        );
        self.converter.running = Some((id, control));
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this.update(cx, |shell, cx| shell.conversion_event(id, event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// What the running job `id` reported.
    fn conversion_event(&mut self, id: u64, event: Event, cx: &mut Context<Self>) {
        let queue = &mut self.converter.queue;
        let step_now = match queue.get(id).map(|job| &job.state) {
            Some(JobState::Running { step, .. }) => step.clone(),
            _ => String::new(),
        };
        match event {
            Event::Step(step) => {
                queue.set(id, JobState::Running { step, done: None });
            }
            Event::Progress(done) => {
                queue.set(id, JobState::Running { step: step_now, done });
            }
            Event::HardwareFailed(hardware) => {
                // Not used again this session (Flect's `DisableHardware`).
                if let Some(tools) = self.converter.tools.as_mut() {
                    tools.hardware.retain(|usable| *usable != hardware);
                }
                if self.converter.gpu == Some(hardware) {
                    self.converter.gpu = None;
                }
                self.log_warning(
                    format!("{} failed to encode; encoding on the CPU instead.", hardware.label()),
                    cx,
                );
            }
            Event::Finished(finish) => {
                let state = match finish {
                    Finish::Done { output, bytes } => JobState::Done { output, bytes },
                    Finish::Failed(lines) => JobState::Failed(lines),
                    Finish::Cancelled => JobState::Cancelled,
                };
                queue.set(id, state);
                if self.converter.running.as_ref().is_some_and(|(running, _)| *running == id) {
                    self.converter.running = None;
                }
                if let Some(job) = self.converter.queue.get(id) {
                    let rel = match &job.state {
                        JobState::Done { output, .. } => output_rel(output),
                        _ => String::new(),
                    };
                    let (line, failed) = (job.log_line(&rel), matches!(job.state, JobState::Failed(_)));
                    let missed = match &job.state {
                        JobState::Done { bytes, .. } => job.missed_size(*bytes).is_some(),
                        _ => false,
                    };
                    // What became of it, in the status bar too, unless the
                    // user cancelled it.
                    if !matches!(job.state, JobState::Cancelled) {
                        self.show_status(line.clone(), cx);
                    }
                    if failed {
                        self.log_error(line, cx);
                    } else if missed {
                        self.log_warning(line, cx);
                    } else {
                        self.log_info(line, cx);
                    }
                }
                self.start_next_conversion(cx);
            }
        }
        cx.notify();
    }

    /// Cancels job `id`: a waiting one at once, the running one by stopping
    /// ffmpeg (its thread then removes what it left).
    fn cancel_conversion(&mut self, id: u64, cx: &mut Context<Self>) {
        match &self.converter.running {
            Some((running, control)) if *running == id => control.cancel(),
            _ => {
                self.converter.queue.cancel_waiting(id);
            }
        }
        cx.notify();
    }

    fn clear_finished_conversions(&mut self, cx: &mut Context<Self>) {
        if self.converter.queue.clear_finished() {
            cx.notify();
        }
    }

    /// Before quitting: the running job stops and what it left is removed
    /// now, since the app does not wait for its thread.
    pub(super) fn stop_conversions(&mut self) {
        if let Some((_, control)) = self.converter.running.take() {
            control.stop();
        }
    }

    /// The body of a Convert / Compress pane.
    pub(super) fn render_converter(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("convert-{section}-{pane}");
        let heading = views::heading(
            PaneKind::Converter.title(),
            "Shrink or convert a video, a sound or a picture for where it is going",
            cx,
        );
        let mut column = v_flex()
            .w_full()
            .max_w(px(ui::CONVERT_MAX_WIDTH))
            .gap(px(ui::CONVERT_GROUP_GAP))
            .child(heading);
        if self.file_tree.read(cx).folder().is_none() {
            column = column
                .child(note("Open a folder first: converted files go to its exports folder.", cx))
                .child(
                    h_flex().child(
                        Button::new(SharedString::from(format!("{key}-open-folder")))
                            .outline()
                            .small()
                            .icon(Icon::default().path("icons/folder-open.svg"))
                            .label("Open Folder")
                            .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenFolder, window, cx))),
                    ),
                );
        } else {
            match &self.converter.tools {
                Some(tools) if tools.ready() => {
                    column = column
                        .child(self.render_convert_files(&key, cx))
                        .child(self.render_convert_targets(&key, cx))
                        .child(self.render_convert_jobs(&key, false, cx));
                }
                Some(tools) if !self.converter.looking => {
                    column = column.child(render_ffmpeg_missing(tools, &key, cx));
                }
                _ => column = column.child(note("Looking for ffmpeg and its encoders...", cx)),
            }
        }
        let primary = cx.theme().primary;
        div()
            .id(SharedString::from(key))
            .size_full()
            .overflow_y_scrollbar()
            // Files dropped from the system's file manager.
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(primary.opacity(ui::CONVERT_DROP_ALPHA)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_convert_files(paths.paths().to_vec(), cx);
            }))
            .child(div().w_full().p(px(ui::CONVERT_PADDING)).child(column))
            .into_any_element()
    }

    /// The chosen files with what ffprobe found and the plan for each, or
    /// the place to drop them; the buttons that add files above.
    fn render_convert_files(&self, key: &str, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let mut buttons = h_flex().w_full().flex_wrap().gap(px(ui::CONVERT_CHIP_GAP)).child(
            Button::new(SharedString::from(format!("{key}-choose")))
                .outline()
                .small()
                .icon(Icon::default().path("icons/folder-open.svg"))
                .label("Choose Files...")
                .on_click(cx.listener(|this, _, _, cx| this.choose_convert_files(cx))),
        );
        // The file open in Preview, a click away.
        if let Some(file) = &self.opened.preview
            && matches!(file.kind, FileKind::Video | FileKind::Audio | FileKind::Image)
            && !self.converter.files.iter().any(|chosen| chosen.path == file.abs)
        {
            let path = file.abs.clone();
            buttons = buttons.child(
                Button::new(SharedString::from(format!("{key}-add-preview")))
                    .ghost()
                    .small()
                    .icon(Icon::default().path("icons/plus.svg"))
                    .label(format!("Add {}", file.name))
                    .tooltip("The file open in Preview")
                    .on_click(cx.listener(move |this, _, _, cx| this.add_convert_files(vec![path.clone()], cx))),
            );
        }
        if !self.converter.files.is_empty() {
            buttons = buttons.child(div().flex_1()).child(
                Button::new(SharedString::from(format!("{key}-clear-files")))
                    .ghost()
                    .small()
                    .label("Clear")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.converter.files.clear();
                        cx.notify();
                    })),
            );
        }

        let body = if self.converter.files.is_empty() {
            let border = cx.theme().border;
            v_flex()
                .w_full()
                .h(px(ui::CONVERT_DROP_HEIGHT))
                .items_center()
                .justify_center()
                .gap(px(ui::CONVERT_LINE_GAP))
                .rounded(px(ui::CONVERT_ROW_RADIUS))
                .border(px(ui::CARD_BORDER))
                .border_dashed()
                .border_color(border)
                .text_sm()
                .text_color(muted)
                .child(Icon::default().path("icons/file-output.svg").text_color(muted))
                .child("Drop videos, sounds or pictures here, or choose them.")
        } else {
            let target = self.convert_target(cx);
            let mut rows = v_flex().w_full().gap(px(ui::CONVERT_ROW_GAP));
            for chosen in &self.converter.files {
                rows = rows.child(self.render_convert_file(key, chosen, target.as_ref().ok(), cx));
            }
            rows
        };
        v_flex()
            .w_full()
            .gap(px(ui::CONVERT_LINE_GAP))
            .child(buttons)
            .child(body)
    }

    /// One chosen file: its name, what ffprobe found, and the plan for the
    /// chosen target, or why there is none.
    fn render_convert_file(
        &self,
        key: &str,
        chosen: &Chosen,
        target: Option<&Target>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme();
        let (muted, warning, danger) = (theme.muted_foreground, theme.warning, theme.danger);
        let line = |text: String| div().text_xs().child(text);
        let mut text = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(ui::CONVERT_TEXT_GAP))
            .child(row_title(chosen.name.clone()));
        match &chosen.probe {
            Probing::Waiting | Probing::Reading => {
                text = text.child(line("Reading...".into()).text_color(muted));
            }
            Probing::Failed(reason) => {
                text = text.child(line(format!("ffprobe could not read it: {reason}")).text_color(danger));
            }
            Probing::Ready(probe) => {
                text = text.child(line(probe.facts()).text_color(muted));
                if let Some(target) = target {
                    match convert::plan(probe, target) {
                        Ok(plan) => text = text.child(line(plan.describe())),
                        Err(unfit) => {
                            text = text.child(line(unfit.describe(target)).text_color(warning));
                        }
                    }
                }
            }
        }
        let path = chosen.path.clone();
        let id = |what: &str| SharedString::from(format!("{key}-{what}-{}", chosen.path.display()));
        let buttons = h_flex().flex_none().gap(px(ui::CONVERT_CHIP_GAP)).child(
            Button::new(id("remove"))
                .ghost()
                .xsmall()
                .icon(Icon::default().path("icons/x.svg"))
                .tooltip("Remove from the list")
                .on_click(cx.listener(move |this, _, _, cx| this.remove_convert_file(&path, cx))),
        );
        row(chosen.kind, cx).child(text).child(buttons)
    }

    /// Where the files go: a chip per preset, Custom's fields, a chosen
    /// lower resolution, and the button that queues them.
    fn render_convert_targets(&self, key: &str, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let mut chips = h_flex().w_full().flex_wrap().gap(px(ui::CONVERT_CHIP_GAP));
        for preset in convert::PRESETS {
            let id = preset.id;
            chips = chips.child(
                choice(
                    Button::new(SharedString::from(format!("{key}-preset-{}", preset.label))).small(),
                    self.converter.preset == id,
                )
                .label(preset.label)
                .on_click(cx.listener(move |this, _, window, cx| this.set_convert_preset(id, window, cx))),
            );
        }
        let mut group = v_flex()
            .w_full()
            .gap(px(ui::CONVERT_LINE_GAP))
            .child(group_title("Where it is going"))
            .child(chips);

        if self.converter.preset == PresetId::Custom
            && let Some(fields) = &self.converter.fields
        {
            let field = |label: &'static str, input: &Entity<InputState>, unit: &'static str| {
                h_flex()
                    .gap(px(ui::CONVERT_CHIP_GAP))
                    .items_center()
                    .text_sm()
                    .child(label)
                    .child(div().w(px(ui::CONVERT_FIELD_WIDTH)).child(Input::new(input).small()))
                    .child(div().text_color(muted).child(unit))
            };
            let mut formats = h_flex().gap(px(ui::CONVERT_CHIP_GAP)).items_center().text_sm().child("Format");
            for format in Format::ALL {
                formats = formats.child(
                    choice(
                        Button::new(SharedString::from(format!("{key}-format-{}", format.label()))).xsmall(),
                        self.converter.custom_format == format,
                    )
                    .label(format.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.converter.custom_format = format;
                        cx.notify();
                    })),
                );
            }
            group = group.child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap(px(ui::CONVERT_GROUP_GAP))
                    .child(field("Size", &fields.size, "MB"))
                    .child(field("Longest side", &fields.longest, "px"))
                    .child(formats),
            );
            if !self.converter.custom_format.takes_size() {
                group = group.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child("A GIF takes no size: it is made as well as it goes."),
                );
            }
        }

        let makes_video = convert::preset(self.converter.preset).format == Format::Mp4
            || (self.converter.preset == PresetId::Custom && self.converter.custom_format == Format::Mp4);
        if makes_video && let Some(tools) = &self.converter.tools {
            group = group.child(self.render_convert_encoders(key, tools, cx));
        }
        // What every output leaves behind (`convert::LEAVE_BEHIND`).
        group = group.child(div().text_xs().text_color(muted).child(
            "Made without the source's metadata: no place, device, dates, titles or chapters. \
             Only the picture and the first sound are kept.",
        ));

        let target = self.convert_target(cx);
        let ready = match &target {
            Ok(target) => self
                .converter
                .files
                .iter()
                .filter(|chosen| match &chosen.probe {
                    Probing::Ready(probe) => convert::plan(probe, target).is_ok(),
                    _ => false,
                })
                .count(),
            Err(_) => 0,
        };
        let label = match ready {
            0 | 1 => "Add to Queue".to_string(),
            count => format!("Add {count} to Queue"),
        };
        let mut action = h_flex().w_full().gap(px(ui::CONVERT_CHIP_GAP)).items_center().child(
            Button::new(SharedString::from(format!("{key}-queue")))
                .primary()
                .small()
                .label(label)
                .disabled(ready == 0)
                .on_click(cx.listener(|this, _, _, cx| this.queue_conversions(cx))),
        );
        let why = match &target {
            Err(problem) => Some((problem.to_string(), danger)),
            Ok(_) if self.converter.files.is_empty() => Some(("Choose a file first.".to_string(), muted)),
            Ok(_) if ready == 0 => Some(("None of the files fits this choice.".to_string(), muted)),
            Ok(_) => None,
        };
        if let Some((why, colour)) = why {
            action = action.child(div().text_xs().text_color(colour).child(why));
        }
        group.child(action)
    }

    /// Where MP4s are encoded: the CPU, with the encoder this ffmpeg has,
    /// or a GPU whose test encode passed (Flect's encoder choice).
    fn render_convert_encoders(&self, key: &str, tools: &Tools, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let software = convert_encoder::software(&tools.encoders);
        let mut row = h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(ui::CONVERT_CHIP_GAP))
            .items_center()
            .text_sm()
            .child("Encode on")
            .child(
                choice(
                    Button::new(SharedString::from(format!("{key}-encoder-cpu"))).xsmall(),
                    self.converter.gpu.is_none(),
                )
                .label(format!("CPU ({})", software.name))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.converter.gpu = None;
                    cx.notify();
                })),
            );
        for hardware in tools.hardware.iter().copied() {
            row = row.child(
                choice(
                    Button::new(SharedString::from(format!("{key}-encoder-{}", hardware.h264()))).xsmall(),
                    self.converter.gpu == Some(hardware),
                )
                .label(hardware.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.converter.gpu = Some(hardware);
                    cx.notify();
                })),
            );
        }
        let mut group = v_flex().w_full().gap(px(ui::CONVERT_TEXT_GAP)).child(row);
        if software.is_last_resort() && self.converter.gpu.is_none() {
            group = group.child(div().text_xs().text_color(muted).child(
                "This ffmpeg has no H.264 encoder: MP4s come out as MPEG-4 Part 2, which some sites do not play.",
            ));
        }
        group
    }

    /// The jobs, newest last, with their progress and what each became.
    /// `panel`: drawn in the Convert Queue panel, which has its own title.
    fn render_convert_jobs(&self, key: &str, panel: bool, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let mut header = h_flex().w_full().items_center().gap(px(ui::CONVERT_CHIP_GAP));
        if !panel {
            header = header.child(group_title("Queue"));
        }
        header = header.child(div().flex_1());
        if self.converter.queue.has_finished() {
            header = header.child(
                Button::new(SharedString::from(format!("{key}-clear-jobs")))
                    .ghost()
                    .xsmall()
                    .label("Clear Finished")
                    .on_click(cx.listener(|this, _, _, cx| this.clear_finished_conversions(cx))),
            );
        }
        let mut group = v_flex().w_full().gap(px(ui::CONVERT_LINE_GAP)).child(header);
        if self.converter.queue.is_empty() {
            let text = if panel {
                "Nothing queued. Add files in Convert / Compress."
            } else {
                "Nothing queued. Choose files above, pick where they are going and press Add to Queue."
            };
            return group.child(div().text_sm().text_color(muted).child(text));
        }
        let mut rows = v_flex().w_full().gap(px(ui::CONVERT_ROW_GAP));
        for job in self.converter.queue.jobs() {
            rows = rows.child(self.render_convert_job(key, job, cx));
        }
        group = group.child(rows);
        group
    }

    /// One job: its file and target, how far it is or what it became, and
    /// what can be done with it.
    fn render_convert_job(&self, key: &str, job: &Job, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (muted, danger, success, warning) =
            (theme.muted_foreground, theme.danger, theme.success, theme.warning);
        let id = |what: &str| SharedString::from(format!("{key}-job-{what}-{}", job.id));
        let job_id = job.id;
        let cancel = || {
            Button::new(id("cancel"))
                .ghost()
                .xsmall()
                .label("Cancel")
                .on_click(cx.listener(move |this, _, _, cx| this.cancel_conversion(job_id, cx)))
        };
        let line = |text: String| div().text_xs().child(text);
        let mut text = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(ui::CONVERT_TEXT_GAP))
            .child(row_title(format!("{} · {}", job.name, job.target.label)));
        let mut buttons = h_flex().flex_none().gap(px(ui::CONVERT_CHIP_GAP));
        match &job.state {
            JobState::Waiting => {
                text = text.child(line(format!("Waiting · {}", job.plan.describe())).text_color(muted));
                buttons = buttons.child(cancel());
            }
            JobState::Running { step, done } => {
                let mut words = vec![step.clone()];
                if let Some(done) = done {
                    words.push(format!("{}%", (done * 100.).floor() as u32));
                }
                let words = words.join(" · ");
                text = text
                    .child(
                        Progress::new(id("progress"))
                            .small()
                            .loading(done.is_none())
                            .value(done.unwrap_or(0.) * 100.),
                    )
                    .child(line(words).text_color(muted));
                buttons = buttons.child(cancel());
            }
            JobState::Done { output, bytes } => {
                let saving = convert::saving(*bytes, job.source_bytes)
                    .map(|saving| format!(", {saving}"))
                    .unwrap_or_default();
                // Over its size target, it says so in the warning colour.
                let (missed, colour) = match job.missed_size(*bytes) {
                    Some(limit) => (format!(", over the {} target", convert::mb(limit)), warning),
                    None => (String::new(), success),
                };
                text = text.child(
                    line(format!(
                        "{} · {}{saving}{missed}",
                        output_rel(output),
                        viewer::format_size(*bytes)
                    ))
                    .text_color(colour),
                );
                let shown = output.clone();
                buttons = buttons.child(
                    Button::new(id("reveal"))
                        .ghost()
                        .xsmall()
                        .label("Show in Folder")
                        .on_click(move |_, _, cx| cx.reveal_path(&shown)),
                );
                // Opens in a Preview pane while its folder is the open one.
                let open_folder = self.file_tree.read(cx).folder().map(PathBuf::from);
                if open_folder.as_ref() == Some(&job.folder) {
                    let rel = output_rel(output);
                    buttons = buttons.child(
                        Button::new(id("open"))
                            .outline()
                            .xsmall()
                            .label("Open")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_file(rel.clone(), window, cx);
                            })),
                    );
                }
            }
            JobState::Failed(lines) => {
                text = text.child(line("Failed".into()).text_color(danger));
                let start = lines.len().saturating_sub(ui::CONVERT_FAILED_LINES);
                for failure in &lines[start..] {
                    text = text.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(failure.clone()),
                    );
                }
            }
            JobState::Cancelled => {
                text = text.child(line("Cancelled".into()).text_color(muted));
            }
        }
        row(viewer::classify(&job.name), cx).child(text).child(buttons)
    }

    /// The Convert Queue dock panel: the same jobs as the pane.
    pub(super) fn render_convert_queue_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let spec = crate::docks::panel(convert::PANEL_ID);
        let (title, hint) = spec.map_or(("Convert Queue", ""), |panel| (panel.title, panel.hint));
        let key = "convert-panel";
        let mut page = views::page()
            .id(key)
            .overflow_y_scroll()
            .child(views::heading(title, hint, cx));
        page = match &self.converter.tools {
            Some(tools) if !tools.ready() && !self.converter.looking => page.child(render_ffmpeg_missing(tools, key, cx)),
            _ => page.child(self.render_convert_jobs(key, true, cx)),
        };
        if self.converter.queue.is_empty() {
            page = page.child(
                h_flex().child(
                    Button::new("convert-panel-open")
                        .outline()
                        .small()
                        .icon(Icon::default().path(PaneKind::Converter.icon_path()))
                        .label("Open Convert / Compress")
                        .on_click(cx.listener(|this, _, _, cx| this.open(PaneKind::Converter, cx))),
                ),
            );
        }
        page.into_any_element()
    }
}

/// The output's place for people: `exports/clip discord.mp4`.
fn output_rel(output: &std::path::Path) -> String {
    let name = output.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{EXPORTS_DIR}/{name}")
}

/// A chip of a row of choices: the chosen one filled, like the shown dock
/// panel's tab; the others outlined.
fn choice(button: Button, chosen: bool) -> Button {
    let button = button.rounded(px(ui::PILL_RADIUS)).selected(chosen);
    if chosen { button.secondary() } else { button.outline() }
}

/// A muted line, for states with nothing else to show.
fn note(text: &'static str, cx: &App) -> Div {
    div().text_sm().text_color(cx.theme().muted_foreground).child(text)
}

fn group_title(text: &'static str) -> Div {
    div().text_sm().font_weight(FontWeight::SEMIBOLD).child(text)
}

fn row_title(text: String) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(text)
}

/// A file or job row, with the icon of its kind; its text and buttons
/// follow.
fn row(kind: FileKind, cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .items_start()
        .gap(px(ui::CONVERT_ROW_INNER_GAP))
        .p(px(ui::CONVERT_ROW_PADDING))
        .rounded(px(ui::CONVERT_ROW_RADIUS))
        .border(px(ui::CARD_BORDER))
        .border_color(theme.border)
        .child(
            Icon::default()
                .path(kind.icon_path())
                .flex_none()
                .w(px(ui::CONVERT_ICON_SIZE))
                .h(px(ui::CONVERT_ICON_SIZE))
                .text_color(theme.muted_foreground),
        )
}

/// ffmpeg (or ffprobe) is not on the `PATH`: what to install, and a button
/// to look again. Nothing is downloaded by the app.
fn render_ffmpeg_missing(tools: &Tools, key: &str, cx: &mut Context<Shell>) -> Div {
    let theme = cx.theme();
    let (muted, warning, border) = (theme.muted_foreground, theme.warning, theme.border);
    let title = if tools.ffmpeg.is_none() {
        "ffmpeg is not installed"
    } else {
        "ffprobe is missing"
    };
    v_flex()
        .w_full()
        .gap(px(ui::CONVERT_LINE_GAP))
        .p(px(ui::CONVERT_ROW_PADDING))
        .rounded(px(ui::CONVERT_ROW_RADIUS))
        .border(px(ui::CARD_BORDER))
        .border_color(border)
        .child(
            h_flex()
                .gap(px(ui::CONVERT_CHIP_GAP))
                .items_center()
                .child(Icon::default().path("icons/triangle-alert.svg").small().text_color(warning))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(title)),
        )
        .child(div().text_sm().child(
            "Convert / Compress runs ffmpeg, which you install yourself. The app does not download it.",
        ))
        .child(div().text_xs().text_color(muted).child(format!(
            "On Windows, run winget install Gyan.FFmpeg in a terminal, or get a build from ffmpeg.org; \
             ffprobe comes with it. Then press Check Again. If it is still not found, restart {APP_NAME} \
             so it sees the new PATH."
        )))
        .child(
            h_flex()
                .gap(px(ui::CONVERT_CHIP_GAP))
                .child(
                    Button::new(SharedString::from(format!("{key}-check")))
                        .outline()
                        .small()
                        .label("Check Again")
                        .on_click(cx.listener(|this, _, _, cx| this.find_converter_tools(cx))),
                )
                .child(
                    Button::new(SharedString::from(format!("{key}-get")))
                        .ghost()
                        .small()
                        .icon(Icon::default().path("icons/external-link.svg"))
                        .label("Get ffmpeg")
                        .on_click(|_, _, cx| cx.open_url(FFMPEG_URL)),
                )
                .child(
                    Button::new(SharedString::from(format!("{key}-guide")))
                        .ghost()
                        .small()
                        .icon(Icon::default().path(PaneKind::Guide.icon_path()))
                        .label("Guide")
                        .tooltip("How to get ffmpeg, in the guide")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_guide(Some(crate::guide::Place::Convert), cx)
                        })),
                ),
        )
}
