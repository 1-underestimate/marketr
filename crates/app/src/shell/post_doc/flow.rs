//! A post's way out, in its Post Draft pane: the campaign it belongs to,
//! the files that go with it, the first reply on each platform, the marks
//! in its links and campaign tags, what to look at before it goes out, the
//! row that takes it out by hand on each platform, review, and planning it
//! again.
//!
//! Nothing here sends anything. Open shows a platform's own page for
//! writing a post (with the text in it where the platform allows) and the
//! user presses Post there; the app never types into or clicks on a page.
//! Files are referred to, never copied. The rules are app-core's `posts`
//! and `crate::post_flow`.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use app_core::EntryKind;
use app_core::posts::checks::{self, Finding};
use app_core::posts::links;
use app_core::posts::{Post, PostStatus, compose, count, review_markdown};
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    calendar::Date as PickerDate,
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::asset_library::{Library, abs_path};
use super::super::overlays;
use super::{PostDoc, PostEvent, Shared, from_picker, to_picker};
use crate::asset_library::{self as media, Asset, MediaKind};
use crate::post_flow::{self, PostFacts};
use crate::post_plan::{self, platforms};
use crate::social::{self, Site};
use crate::thumbnail::{ThumbKey, ThumbState};
use crate::{tree_model, ui};

/// The day Plan again starts from: this many days from today.
const AGAIN_AFTER_DAYS: i64 = 7;

/// What is known of one of the post's files on disk.
#[derive(Clone, Copy, Debug)]
struct FileFacts {
    exists: bool,
    modified: Option<SystemTime>,
}

/// The Add picker: the folder's media, searchable.
struct Picker {
    search: Entity<InputState>,
    /// The folder's media once walked, or why it could not be.
    media: Option<Result<Vec<Asset>, String>>,
    _walk: Task<()>,
    _search: Subscription,
}

/// What a post holds for its way out.
pub(super) struct Way {
    library: Entity<Library>,
    facts: Rc<PostFacts>,
    campaign: Entity<InputState>,
    /// The editors of the first replies, by platform, made when first
    /// opened.
    replies: HashMap<&'static str, Entity<TextareaState>>,
    /// The platforms whose Reply field is open.
    replies_open: HashSet<&'static str>,
    /// The post's files on disk, by path in lower case.
    files: HashMap<String, FileFacts>,
    files_task: Option<Task<()>>,
    picker: Option<Picker>,
    /// The campaign tags' before and after show.
    utm: bool,
    /// Plan again: its day picker and the day chosen, while it shows.
    again: Option<(Entity<DatePickerState>, Subscription)>,
    again_day: Option<app_core::posts::Day>,
}

impl Way {
    /// The way out of a new post, with the subscription of its campaign
    /// field.
    pub(super) fn new(shared: Shared, window: &mut Window, cx: &mut Context<PostDoc>) -> (Way, Subscription) {
        let campaign = cx.new(|cx| InputState::new(window, cx).placeholder("Campaign"));
        let subscription = cx.subscribe_in(&campaign, window, |doc, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                doc.post.campaign = input.read(cx).value().to_string();
                doc.edited(cx);
            }
        });
        let way = Way {
            library: shared.library,
            facts: shared.facts,
            campaign,
            replies: HashMap::new(),
            replies_open: HashSet::new(),
            files: HashMap::new(),
            files_task: None,
            picker: None,
            utm: false,
            again: None,
            again_day: None,
        };
        (way, subscription)
    }
}

impl PostDoc {
    /// Shows the post's campaign and replies in their fields, without
    /// counting it as a change.
    pub(super) fn fill_way(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let campaign = self.post.campaign.clone();
        self.way
            .campaign
            .update(cx, |input, cx| input.set_value(campaign, window, cx));
        let replies: Vec<(&'static str, String)> = self
            .way
            .replies
            .keys()
            .map(|id| (*id, self.post.reply(id).unwrap_or_default().to_string()))
            .collect();
        for (id, text) in replies {
            if let Some(editor) = self.way.replies.get(id) {
                editor.update(cx, |editor, cx| editor.set_value(text, window, cx));
            }
        }
        self.way.utm = false;
    }

    /// What the folder says changed (it was listed again), or the setting.
    pub(in super::super) fn set_facts(&mut self, facts: Rc<PostFacts>, cx: &mut Context<Self>) {
        self.way.facts = facts;
        self.refresh_files(cx);
        cx.notify();
    }

    /// Looks up the post's files on disk, off the UI thread: which are in
    /// the folder, and when they changed (for their thumbnails).
    pub(super) fn refresh_files(&mut self, cx: &mut Context<Self>) {
        let assets = self.post.assets.clone();
        if assets.is_empty() {
            self.way.files.clear();
            self.way.files_task = None;
            return;
        }
        let answer = self.writer.with_folder(self.root.clone(), move |folder| {
            Ok(assets
                .into_iter()
                .map(|path| {
                    let facts = match folder.entry(&path) {
                        Ok(entry) if entry.kind == EntryKind::File => FileFacts {
                            exists: true,
                            modified: entry.modified,
                        },
                        _ => FileFacts {
                            exists: false,
                            modified: None,
                        },
                    };
                    (path.to_lowercase(), facts)
                })
                .collect::<Vec<_>>())
        });
        self.way.files_task = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(found)) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| {
                doc.way.files = found.into_iter().collect();
                cx.notify();
            });
        }));
    }

    /// What to look at before the post goes out.
    fn findings(&self) -> Vec<Finding> {
        let others: Vec<&Post> = self
            .way
            .facts
            .posts
            .iter()
            .filter(|entry| Some(entry.path.as_str()) != self.rel.as_deref())
            .map(|entry| &entry.post)
            .collect();
        let files = &self.way.files;
        // A file not looked up yet counts as there.
        let exists = |path: &str| files.get(&path.to_lowercase()).is_none_or(|file| file.exists);
        checks::check(&self.post, post_plan::today(), &exists, &others)
    }

    /// What to look at before the post goes out, as sentences: the
    /// confirmation of Post now and Schedule... (Postiz) lists them.
    pub(in crate::shell) fn finding_lines(&self) -> Vec<String> {
        let today = post_plan::today();
        self.findings()
            .iter()
            .map(|finding| post_flow::finding_line(finding, today))
            .collect()
    }

    /// Set to Ready: the status bar says how much there is to look at.
    pub(super) fn say_findings(&mut self, cx: &mut Context<Self>) {
        let found = self.findings().len();
        if found > 0 {
            cx.emit(PostEvent::Note(format!(
                "Ready. Things to look at before it goes out: {found}. They are listed above the buttons."
            )));
        }
    }

    // --- Campaign -----------------------------------------------------------

    fn choose_campaign(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.way
            .campaign
            .update(cx, |input, cx| input.set_value(name.clone(), window, cx));
        if self.post.campaign != name {
            self.post.campaign = name;
            self.edited(cx);
        }
    }

    /// The campaign field, with the folder's campaigns to choose from.
    pub(super) fn render_campaign(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let known = self.way.facts.campaigns.clone();
        let doc = cx.entity().downgrade();
        let menu = (!known.is_empty()).then(|| {
            Button::new("post-campaign-menu")
                .ghost()
                .xsmall()
                .icon(Icon::default().path(post_flow::ICON_MENU))
                .tooltip("Campaigns in this folder")
                .dropdown_menu(move |menu, _, _| {
                    known.iter().fold(menu, |menu, name| {
                        let (doc, name) = (doc.clone(), name.clone());
                        menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, window, cx| {
                            let _ = doc.update(cx, |doc, cx| doc.choose_campaign(name.clone(), window, cx));
                        }))
                    })
                })
        });
        h_flex()
            .flex_none()
            .gap_1()
            .items_center()
            .child(
                Icon::default()
                    .path(post_flow::ICON_CAMPAIGN)
                    .size(px(ui::POST_MARK_SIZE))
                    .text_color(muted),
            )
            .child(
                div()
                    .w(px(ui::POST_CAMPAIGN_WIDTH))
                    .child(Input::new(&self.way.campaign).small().cleanable(true)),
            )
            .children(menu)
            .into_any_element()
    }

    // --- Replies ------------------------------------------------------------

    /// The editor of `platform`'s first reply, made the first time.
    fn reply_editor(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some(editor) = self.way.replies.get(platform) {
            return editor.clone();
        }
        let text = self.post.reply(platform).unwrap_or_default().to_string();
        let editor = cx.new(|cx| {
            let mut editor = TextareaState::new(window, cx).placeholder("The first reply, posted under the post");
            editor.set_value(text, window, cx);
            editor
        });
        let subscription = cx.subscribe_in(&editor, window, move |doc, editor, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let text = editor.read(cx).value().to_string();
                doc.post.set_reply(platform, text);
                doc.edited(cx);
            }
        });
        self._subscriptions.push(subscription);
        self.way.replies.insert(platform, editor.clone());
        editor
    }

    fn toggle_reply(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.way.replies_open.remove(platform) {
            self.way.replies_open.insert(platform);
            let editor = self.reply_editor(platform, window, cx);
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    /// Under a platform's text: its first reply, folded with its count.
    fn render_reply(&self, site: &'static Site, cx: &mut Context<Self>) -> AnyElement {
        let id = site.id;
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let open = self.way.replies_open.contains(id);
        let reply = self.post.reply(id).unwrap_or_default();
        let parts = post_plan::count_parts(&count::count(id, reply));
        let counts = (!reply.is_empty()).then(|| {
            h_flex()
                .flex_wrap()
                .gap_x_3()
                .text_xs()
                .children(parts.into_iter().map(move |(text, over)| {
                    div().text_color(if over { warning } else { muted }).child(text)
                }))
        });
        let header = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .child(
                Button::new(SharedString::from(format!("post-reply-{id}")))
                    .ghost()
                    .xsmall()
                    .icon(Icon::default().path(if open {
                        "icons/chevron-down.svg"
                    } else {
                        "icons/chevron-right.svg"
                    }))
                    .label("Reply")
                    .tooltip(format!("The first reply on {}, for a link you keep out of the post", site.name))
                    .on_click(cx.listener(move |doc, _, window, cx| doc.toggle_reply(id, window, cx))),
            )
            .children(counts);
        let editor = open
            .then(|| self.way.replies.get(id))
            .flatten()
            .map(|editor| {
                Textarea::new(editor)
                    .h(px(ui::POST_REPLY_HEIGHT))
                    .text_size(px(ui::POST_TEXT_SIZE))
            });
        v_flex()
            .flex_none()
            .gap_1()
            .child(header)
            .children(editor)
            .into_any_element()
    }

    // --- Links --------------------------------------------------------------

    /// The editor that holds what shows on the tab: the platform's own
    /// text, else the base text.
    fn text_editor(&self) -> Entity<TextareaState> {
        self.tab
            .filter(|id| self.post.version(id).is_some())
            .and_then(|id| self.versions.get(id))
            .cloned()
            .unwrap_or_else(|| self.base.clone())
    }

    /// Takes the share marks out of the links of what shows (one undo step
    /// in the text).
    fn clean_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.text_editor();
        clean_in(&editor, window, cx);
        cx.emit(PostEvent::Note("Took the share marks out of the links.".to_string()));
    }

    fn clean_reply(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.reply_editor(platform, window, cx);
        clean_in(&editor, window, cx);
        cx.emit(PostEvent::Note("Took the share marks out of the reply's links.".to_string()));
    }

    /// Adds the campaign tags to the links of `platform`'s text and reply.
    /// A platform that posts the base text gets a text of its own, so the
    /// other platforms' links stay as they are.
    fn apply_utm(&mut self, platform: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let campaign = self.post.campaign.trim().to_string();
        if campaign.is_empty() {
            return;
        }
        match self.versions.get(platform).filter(|_| self.post.version(platform).is_some()) {
            Some(editor) => {
                let editor = editor.clone();
                let text = editor.read(cx).value().to_string();
                let tagged = links::add_utm(&text, platform, &campaign);
                if tagged != text {
                    editor.update(cx, |editor, cx| editor.replace_all(tagged, window, cx));
                }
            }
            None => {
                let text = self.post.base.clone();
                let tagged = links::add_utm(&text, platform, &campaign);
                if tagged != text {
                    self.post.set_version(platform, tagged.clone());
                    let editor = self.version_editor(platform, window, cx);
                    editor.update(cx, |editor, cx| editor.set_value(tagged, window, cx));
                    self.edited(cx);
                }
            }
        }
        if let Some(reply) = self.post.reply(platform).map(str::to_string) {
            let tagged = links::add_utm(&reply, platform, &campaign);
            if tagged != reply {
                let editor = self.reply_editor(platform, window, cx);
                editor.update(cx, |editor, cx| editor.replace_all(tagged, window, cx));
            }
        }
        self.way.utm = false;
        cx.emit(PostEvent::Note(format!(
            "Added the campaign tags to the links for {}.",
            post_flow::platform_name(platform)
        )));
        cx.notify();
    }

    /// Under the text: the reply, the links that carry share marks, and the
    /// campaign tags to add.
    pub(super) fn render_below_text(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let site = self.tab.and_then(social::site);
        let text = match site {
            Some(site) => self.post.text_for(site.id).to_string(),
            None => self.post.base.clone(),
        };
        let marked: Vec<links::Link> = links::find_links(&text)
            .into_iter()
            .filter(|link| !link.marks.is_empty())
            .collect();
        if !marked.is_empty() {
            out.push(link_lines(
                &marked,
                Button::new("post-clean")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_CLEAN))
                    .label("Clean")
                    .tooltip("Take the marks out of the links")
                    .on_click(cx.listener(|doc, _, window, cx| doc.clean_text(window, cx))),
                cx,
            ));
        }
        let Some(site) = site else {
            return out;
        };
        let id = site.id;
        out.push(self.render_reply(site, cx));
        let reply = self.post.reply(id).unwrap_or_default().to_string();
        let marked: Vec<links::Link> = links::find_links(&reply)
            .into_iter()
            .filter(|link| !link.marks.is_empty())
            .collect();
        if !marked.is_empty() {
            out.push(link_lines(
                &marked,
                Button::new("post-clean-reply")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_CLEAN))
                    .label("Clean the reply")
                    .tooltip("Take the marks out of the reply's links")
                    .on_click(cx.listener(move |doc, _, window, cx| doc.clean_reply(id, window, cx))),
                cx,
            ));
        }
        // Campaign tags: only for a post with a campaign, only where a link
        // has none yet.
        let campaign = self.post.campaign.trim();
        if campaign.is_empty() {
            return out;
        }
        let changes: Vec<links::UtmChange> = links::utm_changes(&text, id, campaign)
            .into_iter()
            .chain(links::utm_changes(&reply, id, campaign))
            .collect();
        if changes.is_empty() {
            return out;
        }
        let theme = cx.theme();
        let (muted, fill) = (theme.muted_foreground, theme.secondary);
        if !self.way.utm {
            out.push(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("Campaign tags for {campaign}"))
                    .child(
                        Button::new("post-utm")
                            .outline()
                            .xsmall()
                            .icon(Icon::default().path(post_flow::ICON_UTM))
                            .label("Add UTM")
                            .tooltip("Show the links with campaign tags before adding them")
                            .on_click(cx.listener(|doc, _, _, cx| {
                                doc.way.utm = true;
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
            return out;
        }
        let rows = changes.into_iter().map(|change| {
            v_flex()
                .gap(px(ui::POST_ROW_GAP / 3.))
                .child(div().text_color(muted).child(change.before))
                .child(div().child(format!("\u{2192} {}", change.after)))
        });
        out.push(
            v_flex()
                .id("post-utm-preview")
                .flex_none()
                .gap(px(ui::POST_ROW_GAP))
                .p(px(ui::POST_BOX_PADDING))
                .rounded(px(ui::ROW_RADIUS))
                .bg(fill)
                .text_xs()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                    "Campaign tags for {} (utm_source={id}, utm_medium=social)",
                    site.name
                )))
                .children(rows)
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("post-utm-apply")
                                .primary()
                                .xsmall()
                                .label("Add the tags")
                                .on_click(cx.listener(move |doc, _, window, cx| doc.apply_utm(id, window, cx))),
                        )
                        .child(
                            Button::new("post-utm-cancel")
                                .ghost()
                                .xsmall()
                                .label("Cancel")
                                .on_click(cx.listener(|doc, _, _, cx| {
                                    doc.way.utm = false;
                                    cx.notify();
                                })),
                        ),
                )
                .into_any_element(),
        );
        out
    }

    // --- Files --------------------------------------------------------------

    fn toggle_asset(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.post.add_asset(&path) {
            self.post.remove_asset(&path);
        }
        self.edited(cx);
        self.refresh_files(cx);
    }

    fn remove_asset(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.post.remove_asset(path) {
            self.edited(cx);
            self.refresh_files(cx);
        }
    }

    /// Opens the Add picker (or closes it): the folder's media are walked
    /// off the UI thread.
    fn toggle_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.way.picker.take().is_some() {
            cx.notify();
            return;
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search the folder's pictures, videos, sounds and PDFs"));
        let subscription = cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let root = self.root.clone();
        let task = cx.background_spawn(async move {
            media::scan(&root, &AtomicBool::new(false))
                .map(|scan| scan.assets)
                .map_err(|error| tree_model::error_text(&error))
        });
        let walk = cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |doc, cx| {
                if let Some(picker) = &mut doc.way.picker {
                    picker.media = Some(found);
                    cx.notify();
                }
            });
        });
        search.update(cx, |search, cx| search.focus(window, cx));
        self.way.picker = Some(Picker {
            search,
            media: None,
            _walk: walk,
            _search: subscription,
        });
        cx.notify();
    }

    /// Opens the folder in the system's file manager with the post's first
    /// file that is there selected.
    fn show_files(&mut self, cx: &mut Context<Self>) {
        let first = self
            .post
            .assets
            .iter()
            .find(|path| self.way.files.get(&path.to_lowercase()).is_none_or(|file| file.exists));
        match first {
            Some(path) => cx.reveal_path(&abs_path(&self.root, path)),
            None => cx.emit(PostEvent::Note("None of the post's files is in the folder.".to_string())),
        }
    }

    /// The post's files as small tiles, with Add... to pick more.
    fn render_files(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let header = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .text_xs()
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(muted).child("Files"))
            .when(self.post.assets.is_empty(), |row| {
                row.child(div().text_color(muted).child("Pictures and videos of the folder that go with the post."))
            })
            .child(
                Button::new("post-files-add")
                    .ghost()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_ADD))
                    .label("Add...")
                    .tooltip("Choose files of the folder; they are referred to, not copied")
                    .on_click(cx.listener(|doc, _, window, cx| doc.toggle_picker(window, cx))),
            );
        let px_side = (ui::POST_ASSET_TILE * f32::from(window.scale_factor())).round().max(1.) as u32;
        let tiles = (!self.post.assets.is_empty()).then(|| {
            h_flex()
                .flex_wrap()
                .gap(px(ui::POST_ASSET_GAP))
                .children(
                    self.post
                        .assets
                        .iter()
                        .enumerate()
                        .map(|(at, path)| self.render_file(at, path, px_side, cx)),
                )
        });
        v_flex()
            .flex_none()
            .gap(px(ui::POST_ROW_GAP))
            .child(header)
            .children(tiles)
            .children(self.way.picker.as_ref().map(|picker| self.render_picker(picker, cx)))
            .into_any_element()
    }

    /// One file: its picture (or its kind) and its name; a click on the ×
    /// takes it out of the post.
    fn render_file(&self, at: usize, path: &str, px_side: u32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, warning) = (theme.muted_foreground, theme.border, theme.warning);
        let fill = theme.muted.opacity(ui::ASSET_THUMB_FILL_ALPHA);
        let facts = self.way.files.get(&path.to_lowercase()).copied();
        let exists = facts.is_none_or(|file| file.exists);
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let kind = MediaKind::of(&name);
        let key = facts
            .filter(|file| file.exists && kind == Some(MediaKind::Image))
            .map(|file| ThumbKey {
                path: abs_path(&self.root, path),
                modified: file.modified,
                px: px_side,
            });
        let icon = kind.map_or(post_flow::ICON_FILE, MediaKind::icon_path);
        let state = key.as_ref().map(|key| match self.way.library.read(cx).thumb(key) {
            ThumbState::Ready(image) => Some(image.clone()),
            _ => None,
        });
        let face = match state.flatten() {
            Some(image) => img(image)
                .size_full()
                .rounded(px(ui::POST_ASSET_RADIUS))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::default()
                        .path(icon)
                        .size(px(ui::POST_ASSET_ICON))
                        .text_color(if exists { muted } else { warning }),
                )
                .into_any_element(),
        };
        let mut frame = div()
            .size(px(ui::POST_ASSET_TILE))
            .flex_none()
            .relative()
            .rounded(px(ui::POST_ASSET_RADIUS))
            .border(px(ui::HAIRLINE))
            .border_color(if exists { border } else { warning })
            .bg(fill)
            .overflow_hidden()
            .child(face);
        if let Some(key) = key {
            let library = self.way.library.clone();
            frame = frame.on_prepaint(move |_, window, cx| {
                library.update(cx, |library, cx| library.want(&key, window, cx));
            });
        }
        let remove = {
            let path = path.to_string();
            Button::new(SharedString::from(format!("post-file-remove-{at}")))
                .ghost()
                .xsmall()
                .icon(Icon::default().path(post_flow::ICON_REMOVE))
                .tooltip("Take it out of the post (the file stays)")
                .on_click(cx.listener(move |doc, _, _, cx| doc.remove_asset(&path, cx)))
        };
        v_flex()
            .id(SharedString::from(format!("post-file-{at}")))
            .flex_none()
            .w(px(ui::POST_ASSET_TILE))
            .gap(px(ui::POST_ROW_GAP / 3.))
            .child(frame)
            .child(
                h_flex()
                    .h(px(ui::POST_ASSET_NAME_HEIGHT))
                    .w_full()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(if exists { muted } else { warning })
                            .child(name),
                    )
                    .child(remove),
            )
            .into_any_element()
    }

    /// The Add picker: a search over the folder's media; a click adds a file
    /// or takes it out again.
    fn render_picker(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, hover, fg) = (theme.muted_foreground, theme.border, theme.list_hover, theme.foreground);
        let query = picker.search.read(cx).value().to_lowercase();
        let body: AnyElement = match &picker.media {
            None => div().p_2().text_xs().text_color(muted).child("Looking through the folder...").into_any_element(),
            Some(Err(reason)) => div()
                .p_2()
                .text_xs()
                .text_color(muted)
                .child(format!("Could not look through the folder: {reason}"))
                .into_any_element(),
            Some(Ok(all)) if all.is_empty() => div()
                .p_2()
                .text_xs()
                .text_color(muted)
                .child("This folder has no pictures, videos, sounds or PDFs yet.")
                .into_any_element(),
            Some(Ok(all)) => {
                let found: Vec<&Asset> = all
                    .iter()
                    .filter(|asset| query.is_empty() || asset.rel.to_lowercase().contains(&query))
                    .collect();
                let more = found.len().saturating_sub(ui::POST_PICKER_MAX_ROWS);
                let rows = found.into_iter().take(ui::POST_PICKER_MAX_ROWS).enumerate().map(|(at, asset)| {
                    let added = self.post.has_asset(&asset.rel);
                    let rel = asset.rel.clone();
                    h_flex()
                        .id(SharedString::from(format!("post-pick-{at}")))
                        .flex_none()
                        .w_full()
                        .h(px(ui::POST_ROW_HEIGHT))
                        .px(px(ui::POST_ROW_PADDING_X))
                        .gap_2()
                        .items_center()
                        .rounded(px(ui::ROW_RADIUS))
                        .text_xs()
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .child(
                            Icon::default()
                                .path(asset.kind.icon_path())
                                .size(px(ui::POST_MARK_SIZE))
                                .text_color(muted),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(fg)
                                .child(asset.rel.clone()),
                        )
                        .children(added.then(|| {
                            Icon::default()
                                .path(post_flow::ICON_POSTED)
                                .size(px(ui::POST_MARK_SIZE))
                                .text_color(fg)
                        }))
                        .on_click(cx.listener(move |doc, _, _, cx| doc.toggle_asset(rel.clone(), cx)))
                });
                v_flex()
                    .children(rows)
                    .when(more > 0, |list| {
                        list.child(
                            div()
                                .p_2()
                                .text_xs()
                                .text_color(muted)
                                .child(format!("{more} more: search to narrow the list.")),
                        )
                    })
                    .into_any_element()
            }
        };
        v_flex()
            .flex_none()
            .gap(px(ui::POST_ROW_GAP))
            .p(px(ui::POST_BOX_PADDING))
            .rounded(px(ui::ROW_RADIUS))
            .border_1()
            .border_color(border)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(Input::new(&picker.search).small().cleanable(true)))
                    .child(
                        Button::new("post-pick-done")
                            .outline()
                            .xsmall()
                            .label("Done")
                            .on_click(cx.listener(|doc, _, _, cx| {
                                doc.way.picker = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("post-pick-list")
                    .h(px(ui::POST_PICKER_HEIGHT))
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element()
    }

    // --- Going out by hand ---------------------------------------------------

    /// Opens `platform`'s page for writing a post: in its SNS column when
    /// the section has one, else in a Browser tab (the shell decides).
    fn open_platform(&mut self, platform: &'static str, cx: &mut Context<Self>) {
        let text = self.post.text_for(platform).to_string();
        let Some(link) = compose::compose_link(platform, &text) else {
            cx.emit(PostEvent::Note(format!(
                "{} has no page for writing a post that the app knows.",
                post_flow::platform_name(platform)
            )));
            return;
        };
        cx.emit(PostEvent::Open {
            platform,
            url: link.url,
            copy: link.text_on_clipboard.then_some(text),
            secret: link.secret,
        });
    }

    /// Opens every chosen platform's page, each in a Browser tab of its own,
    /// with the first platform's text on the clipboard.
    fn open_all(&mut self, cx: &mut Context<Self>) {
        let chosen: Vec<&'static str> = self.chosen().map(|site| site.id).collect();
        let mut held = Vec::new();
        let pages: Vec<(&'static str, String)> = chosen
            .iter()
            .filter_map(|id| {
                let link = compose::compose_link(id, self.post.text_for(id))?;
                if link.secret {
                    held.push(*id);
                }
                Some((*id, link.url))
            })
            .collect();
        let copy = pages
            .first()
            .map(|(id, _)| (*id, self.post.text_for(id).to_string()));
        cx.emit(PostEvent::OpenAll { pages, copy, held });
    }

    /// Runs `go` now, or after a yes when posts need one and this one has
    /// none. Post now and Schedule... (Postiz) ask through here too.
    pub(in crate::shell) fn asking_first(
        &mut self,
        what: &'static str,
        go: fn(&mut PostDoc, &mut Window, &mut Context<PostDoc>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !post_flow::asks_first(self.way.facts.need_approval, self.post.status) {
            go(self, window, cx);
            return;
        }
        let doc = cx.entity().downgrade();
        overlays::confirm(
            "This post has no yes yet",
            format!(
                "Its status is {}. Posts need approval before they go out (Settings). Go on anyway?",
                self.post.status.label()
            ),
            what,
            move |window, cx| {
                let _ = doc.update(cx, |doc, cx| go(doc, window, cx));
            },
            window,
            cx,
        );
    }

    pub(super) fn mark_posted_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking_first("Mark as posted", |doc, window, cx| doc.mark_posted(window, cx), window, cx);
    }

    fn open_all_asking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.asking_first("Open all", |doc, _, cx| doc.open_all(cx), window, cx);
    }

    fn copy_reply(&mut self, platform: &'static str, cx: &mut Context<Self>) {
        let Some(reply) = self.post.reply(platform) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(reply.trim().to_string()));
        cx.emit(PostEvent::Note(format!(
            "Copied the {} reply. Paste it under the post once it is up.",
            post_flow::platform_name(platform)
        )));
    }

    // --- Review and planning again ----------------------------------------

    /// Asks for a yes: the status is Review, and the post is written out to
    /// `exports/review/` for whoever reviews it.
    fn ask_for_review(&mut self, cx: &mut Context<Self>) {
        let Some(rel) = self.rel.clone() else {
            return;
        };
        self.set_status(PostStatus::Review, cx);
        let text = review_markdown(&self.post, &rel, platforms());
        let name = post_flow::review_name(&rel);
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| folder.create_review(&name, &text));
        cx.spawn(async move |this, cx| {
            let Ok(made) = answer.await else {
                return;
            };
            let _ = this.update(cx, |_, cx| match made {
                Ok(path) => cx.emit(PostEvent::Note(format!("Wrote {path} for review."))),
                Err(error) => cx.emit(PostEvent::Failed(format!(
                    "Could not write the review file: {}",
                    tree_model::error_text(&error)
                ))),
            });
        })
        .detach();
    }

    fn toggle_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.way.again.take().is_none() {
            let picker = cx.new(|cx| {
                DatePickerState::new(window, cx)
                    .date_format("%Y-%m-%d")
                    .first_day_of_week(jiff::civil::Weekday::Monday)
            });
            let subscription = cx.subscribe_in(&picker, window, |doc, _, event: &DatePickerEvent, _, cx| {
                let DatePickerEvent::Change(value) = event;
                doc.way.again_day = value.start().and_then(|value| from_picker(value.date()));
                cx.notify();
            });
            // A week from today to start from; the user picks the day.
            let day = post_plan::today().add_days(AGAIN_AFTER_DAYS);
            picker.update(cx, |picker, cx| {
                picker.set_date(PickerDate::Single(day.and_then(to_picker)), window, cx);
            });
            self.way.again = Some((picker, subscription));
            self.way.again_day = day;
        }
        cx.notify();
    }

    /// Makes a new draft of this post for the chosen day, from this one.
    fn plan_again(&mut self, cx: &mut Context<Self>) {
        let (Some(rel), Some(day)) = (self.rel.clone(), self.way.again_day) else {
            return;
        };
        let post = self.post.planned_again(&rel, day);
        let answer = self
            .writer
            .with_folder(self.root.clone(), move |folder| folder.create_post(&post, platforms()));
        cx.spawn(async move |this, cx| {
            let Ok(made) = answer.await else {
                return;
            };
            let _ = this.update(cx, |doc, cx| match made {
                Ok(path) => {
                    doc.way.again = None;
                    cx.emit(PostEvent::Planned(path.to_string()));
                    cx.notify();
                }
                Err(error) => cx.emit(PostEvent::Failed(format!(
                    "Could not make the new draft: {}",
                    tree_model::error_text(&error)
                ))),
            });
        })
        .detach();
    }

    // --- The rows under the text ------------------------------------------

    /// Under the counts: the files, what to look at, the platform's row, the
    /// post's row, planning again and the review notes.
    pub(super) fn render_way_out(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![self.render_files(window, cx)];
        let findings = self.findings();
        if !findings.is_empty() {
            out.push(self.render_findings(&findings, cx));
        }
        if let Some(site) = self.tab.and_then(social::site) {
            out.push(self.render_hand_row(site, cx));
        }
        out.push(self.render_post_row(cx));
        if let Some(results) = self.render_results(cx) {
            out.push(results);
        }
        if let Some((picker, _)) = &self.way.again {
            out.push(self.render_again(picker, cx));
        }
        if let Some(review) = &self.post.review {
            out.push(render_review(review, cx));
        }
        out
    }

    fn render_findings(&self, findings: &[Finding], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (warning, fg) = (theme.warning, theme.foreground);
        let today = post_plan::today();
        v_flex()
            .flex_none()
            .gap(px(ui::POST_ROW_GAP / 2.))
            .p(px(ui::POST_BOX_PADDING))
            .rounded(px(ui::ROW_RADIUS))
            .bg(warning.opacity(ui::POST_FINDINGS_ALPHA))
            .text_xs()
            .text_color(fg)
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Before it goes out"))
            .children(findings.iter().map(|finding| {
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        Icon::default()
                            .path(post_flow::ICON_FINDING)
                            .size(px(ui::POST_MARK_SIZE))
                            .flex_none()
                            .text_color(warning),
                    )
                    .child(div().flex_1().min_w_0().child(post_flow::finding_line(finding, today)))
            }))
            .into_any_element()
    }

    /// One platform's way out by hand: copy its text, open its page, copy
    /// the reply, show the files, mark the post as posted.
    fn render_hand_row(&self, site: &'static Site, cx: &mut Context<Self>) -> AnyElement {
        let id = site.id;
        let has_reply = self.post.reply(id).is_some();
        let has_files = !self.post.assets.is_empty();
        let prefills = compose::composer(id).is_some_and(|composer| composer.with_text.is_some());
        let open_tip = if prefills {
            format!("Open {}'s page for a new post, with the text in it. You press Post there.", site.name)
        } else {
            format!("Open {}'s page for a new post. Paste the text there; you press Post.", site.name)
        };
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(ui::POST_ROW_GAP))
            .items_center()
            .child(
                Button::new("post-hand-copy")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_COPY))
                    .label("Copy text")
                    .tooltip(format!("Copy the {} text, to paste into {} by hand", site.name, site.name))
                    .on_click(cx.listener(|doc, _, _, cx| doc.copy(cx))),
            )
            .child(
                Button::new("post-hand-open")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_OPEN))
                    .label(post_flow::open_label(id))
                    .tooltip(open_tip)
                    .on_click(cx.listener(move |doc, _, _, cx| doc.open_platform(id, cx))),
            )
            .when(has_reply, |row| {
                row.child(
                    Button::new("post-hand-reply")
                        .outline()
                        .xsmall()
                        .icon(Icon::default().path(post_flow::ICON_REPLY))
                        .label("Copy reply")
                        .on_click(cx.listener(move |doc, _, _, cx| doc.copy_reply(id, cx))),
                )
            })
            .when(has_files, |row| {
                row.child(
                    Button::new("post-hand-files")
                        .outline()
                        .xsmall()
                        .icon(Icon::default().path(post_flow::ICON_FILES))
                        .label("Show files")
                        .tooltip("Open the folder with the post's first file selected")
                        .on_click(cx.listener(|doc, _, _, cx| doc.show_files(cx))),
                )
            })
            .child(self.mark_posted_button(cx))
            .into_any_element()
    }

    /// The whole post's row: open every platform's page, ask for a yes or
    /// give it, plan a posted post again.
    fn render_post_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.chosen().count();
        let status = self.post.status;
        let review = match status {
            PostStatus::Review => Some(
                Button::new("post-approve")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_APPROVE))
                    .label("Approve")
                    .tooltip("Say yes: the post is Ready")
                    .on_click(cx.listener(|doc, _, _, cx| doc.set_status(PostStatus::Ready, cx))),
            ),
            PostStatus::Idea | PostStatus::Draft => Some(
                Button::new("post-ask-review")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_REVIEW))
                    .label("Ask for review")
                    .tooltip("Set the status to Review and write the post out to exports/review/ for whoever reviews it")
                    .disabled(self.rel.is_none())
                    .on_click(cx.listener(|doc, _, _, cx| doc.ask_for_review(cx))),
            ),
            PostStatus::Ready | PostStatus::Scheduled | PostStatus::Posted => None,
        };
        let again = (status == PostStatus::Posted).then(|| {
            Button::new("post-plan-again")
                .outline()
                .xsmall()
                .icon(Icon::default().path(post_flow::ICON_AGAIN))
                .label("Plan again...")
                .tooltip("A new draft with the same texts, for another day")
                .disabled(self.rel.is_none())
                .on_click(cx.listener(|doc, _, window, cx| doc.toggle_again(window, cx)))
        });
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(ui::POST_ROW_GAP))
            .items_center()
            .child(
                Button::new("post-open-all")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_OPEN_ALL))
                    .label("Open all")
                    .tooltip("Open every chosen platform's page for a new post, each in a Browser tab. You press Post on each.")
                    .disabled(chosen == 0)
                    .on_click(cx.listener(|doc, _, window, cx| doc.open_all_asking(window, cx))),
            )
            .children(review)
            .children(again)
            .into_any_element()
    }

    fn render_again(&self, picker: &Entity<DatePickerState>, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap(px(ui::POST_ROW_GAP))
            .items_center()
            .text_xs()
            .child(div().text_color(muted).child("A new draft for"))
            .child(
                div()
                    .flex_none()
                    .w(px(ui::POST_DATE_WIDTH))
                    .child(DatePicker::new(picker).small().placeholder("Choose a day")),
            )
            .child(
                Button::new("post-again-make")
                    .primary()
                    .xsmall()
                    .label("Make the draft")
                    .disabled(self.way.again_day.is_none())
                    .on_click(cx.listener(|doc, _, _, cx| doc.plan_again(cx))),
            )
            .child(
                Button::new("post-again-cancel")
                    .ghost()
                    .xsmall()
                    .label("Cancel")
                    .on_click(cx.listener(|doc, _, _, cx| {
                        doc.way.again = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

/// Takes the share marks out of the links in `editor`, as one step its
/// undo brings back.
fn clean_in(editor: &Entity<TextareaState>, window: &mut Window, cx: &mut App) {
    let text = editor.read(cx).value().to_string();
    let cleaned = links::clean_links(&text);
    if cleaned != text {
        editor.update(cx, |editor, cx| editor.replace_all(cleaned, window, cx));
    }
}

/// The quiet lines that say a link carries share marks, with what cleans
/// them.
fn link_lines(marked: &[links::Link], clean: Button, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, warning) = (theme.muted_foreground, theme.warning);
    v_flex()
        .flex_none()
        .gap(px(ui::POST_ROW_GAP / 2.))
        .text_xs()
        .text_color(muted)
        .children(marked.iter().map(|link| {
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    Icon::default()
                        .path(post_flow::ICON_FINDING)
                        .size(px(ui::POST_MARK_SIZE))
                        .flex_none()
                        .text_color(warning),
                )
                .child(div().flex_1().min_w_0().child(post_flow::tracking_line(link)))
        }))
        .child(h_flex().child(clean))
        .into_any_element()
}

/// The reviewer's notes, as the post's `## Review` holds them; read only.
fn render_review(review: &str, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    v_flex()
        .id("post-review-notes")
        .flex_none()
        .max_h(px(ui::POST_REVIEW_MAX_HEIGHT))
        .overflow_y_scroll()
        .gap(px(ui::POST_ROW_GAP / 2.))
        .p(px(ui::POST_BOX_PADDING))
        .rounded(px(ui::ROW_RADIUS))
        .border_1()
        .border_color(border)
        .text_xs()
        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(muted).child("Review notes"))
        .child(div().whitespace_normal().child(review.to_string()))
        .into_any_element()
}
