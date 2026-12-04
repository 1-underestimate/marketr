//! Posting through the user's Postiz, on screen (`crate::publish` is the
//! logic): the state Settings and the Post Draft panes share, and what
//! their buttons do. The views are `publish_view`.
//!
//! Nothing is sent at start-up or in the background. The only requests are
//! Test connection (and Load channels, the same request from a post), a
//! post the user confirmed, Unschedule, Refresh and moving a scheduled post
//! on the calendar, each after a press. One runs at a time, off the UI
//! thread, and each is logged without the key and without the post's text.
//! The key is read from the credential store for each request and dropped
//! after it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use app_core::posts::sent::{Sent, read_sent};
use app_core::posts::{Day, Post, PostStatus};
use app_core::{RelPath, Workspace};
use chrono::{DateTime, Local, NaiveTime, Utc};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use super::Shell;
use super::overlays;
use super::post_doc::PostDoc;
use crate::post_plan::platforms;
use crate::publish::key::Store;
use crate::publish::{
    self, Address, ApiError, ApiKey, Channel, Confirmation, Moved, Picks, Plan, Postiz, RateLimit, Report, State, When,
};
use crate::{tree_model, ui};

/// Where the connection is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Connection {
    /// Being read from the credential store.
    Reading,
    None,
    /// Saved, with this address.
    Saved(String),
    /// The store could not be read; why.
    Failed(String),
}

/// The channels, as last listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Channels {
    NotLoaded,
    Loaded(Vec<Channel>),
    Failed(String),
}

/// A line under a post's row, or under Test connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) text: String,
    pub(super) bad: bool,
}

impl Line {
    fn good(text: impl Into<String>) -> Line {
        Line { text: text.into(), bad: false }
    }

    fn bad(text: impl Into<String>) -> Line {
        Line { text: text.into(), bad: true }
    }
}

/// Posting's state, shared by the shell, Settings and every open post.
pub(super) struct Publishing {
    shell: WeakEntity<Shell>,
    store: Store,
    pub(super) connection: Connection,
    pub(super) channels: Channels,
    limit: RateLimit,
    /// Each post's choices of channels, by its path, while the app runs.
    picks: HashMap<String, Picks>,
    /// What is under way, while a request runs.
    pub(super) busy: Option<&'static str>,
    /// What last happened to each post, by its path.
    pub(super) results: HashMap<String, Vec<Line>>,
    /// What Test connection or Save last said, for Settings.
    pub(super) test: Option<Line>,
    /// A drop the calendar may carry out as a plain move: the post turned
    /// out to have no Postiz record.
    plain_move: Option<String>,
}

impl Global for Publishing {}

impl Publishing {
    pub(super) fn is_connected(&self) -> bool {
        matches!(self.connection, Connection::Saved(_))
    }

    pub(super) fn address(&self) -> Option<&str> {
        match &self.connection {
            Connection::Saved(address) => Some(address),
            _ => None,
        }
    }

    pub(super) fn channel_list(&self) -> &[Channel] {
        match &self.channels {
            Channels::Loaded(channels) => channels,
            _ => &[],
        }
    }

    pub(super) fn picks(&self, rel: &str) -> Picks {
        self.picks.get(rel).cloned().unwrap_or_default()
    }

    /// The post at `rel` uses the next channel of `platform`.
    pub(super) fn next_channel(&mut self, rel: &str, platform: &str) {
        let options: Vec<String> = publish::channels_for(self.channel_list(), platform)
            .iter()
            .map(|channel| channel.id.clone())
            .collect();
        if options.len() < 2 {
            return;
        }
        let picks = self.picks.entry(rel.to_string()).or_default();
        let at = picks
            .channel
            .get(platform)
            .and_then(|id| options.iter().position(|option| option == id))
            .unwrap_or(0);
        picks.channel.insert(platform.to_string(), options[(at + 1) % options.len()].clone());
    }

    /// The post at `rel` goes to the channel `id` too, or no longer.
    pub(super) fn toggle_extra(&mut self, rel: &str, id: &str) {
        let picks = self.picks.entry(rel.to_string()).or_default();
        if let Some(at) = picks.extra.iter().position(|extra| extra == id) {
            picks.extra.remove(at);
        } else {
            picks.extra.push(id.to_string());
        }
    }

    /// Runs `act` on the shell once what is being drawn or clicked now is
    /// done (a post's row and Settings ask from inside their own views).
    pub(super) fn ask(window: &mut Window, cx: &mut App, act: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static) {
        let Some(shell) = cx.try_global::<Publishing>().map(|publishing| publishing.shell.clone()) else {
            return;
        };
        window.defer(cx, move |window, cx| {
            let _ = shell.update(cx, |shell, cx| act(shell, window, cx));
        });
    }
}

/// A client for the saved connection, made off the UI thread; the key is
/// read here and lives as long as the client.
fn connect(store: &Store) -> Result<Box<dyn Postiz>, ApiError> {
    let (address, key) = store
        .load()
        .map_err(|why| ApiError::Network(format!("{why} ")))?
        .ok_or(ApiError::NoKey)?;
    // A key changed outside the app (in Windows' Credential Manager) is
    // held to the same rule as one saved here: it cannot break the header.
    publish::key::check_key(&key).map_err(|_| ApiError::NoKey)?;
    let address = Address::parse(&address).map_err(ApiError::BadAddress)?;
    client(address, key)
}

#[cfg(windows)]
fn client(address: Address, key: ApiKey) -> Result<Box<dyn Postiz>, ApiError> {
    Ok(Box::new(publish::http::Client::new(address, key)))
}

#[cfg(not(windows))]
fn client(_address: Address, _key: ApiKey) -> Result<Box<dyn Postiz>, ApiError> {
    Err(ApiError::NotAvailable)
}

impl Shell {
    /// Sets up posting for this run and reads, off the UI thread, whether a
    /// connection is saved. A test run keeps its key in memory only.
    pub(super) fn init_publishing(&mut self, test_run: bool, cx: &mut Context<Self>) {
        let store = Store::for_run(test_run);
        cx.set_global(Publishing {
            shell: cx.weak_entity(),
            store: store.clone(),
            connection: Connection::Reading,
            channels: Channels::NotLoaded,
            limit: RateLimit::default(),
            picks: HashMap::new(),
            busy: None,
            results: HashMap::new(),
            test: None,
            plain_move: None,
        });
        // The key is dropped at once: only whether there is one matters.
        let task = cx.background_spawn(async move { store.load().map(|saved| saved.map(|(address, _)| address)) });
        cx.spawn(async move |_, cx| {
            let read = task.await;
            let _ = cx.update(|cx| {
                cx.global_mut::<Publishing>().connection = match read {
                    Ok(Some(address)) => Connection::Saved(address),
                    Ok(None) => Connection::None,
                    Err(why) => Connection::Failed(why),
                };
            });
        })
        .detach();
    }

    fn postiz_say(&mut self, line: Line, cx: &mut Context<Self>) {
        cx.global_mut::<Publishing>().test = Some(line);
        cx.notify();
    }

    /// Saves the address and the key. Before the first key, a notice the
    /// user confirms: what connecting means. An empty key keeps the saved
    /// one (the address alone changes).
    pub(super) fn postiz_save(&mut self, address: String, key: Option<ApiKey>, window: &mut Window, cx: &mut Context<Self>) {
        let address = match Address::parse(&address) {
            Ok(address) => address.display(),
            Err(why) => return self.postiz_say(Line::bad(why), cx),
        };
        let first = !cx.global::<Publishing>().is_connected();
        if first && key.is_none() {
            return self.postiz_say(Line::bad("Paste your Postiz API key (in Postiz: Settings, Public API)."), cx);
        }
        if let Some(key) = &key
            && let Err(why) = publish::key::check_key(key)
        {
            return self.postiz_say(Line::bad(why), cx);
        }
        if !first {
            self.postiz_store(address, key, cx);
            return;
        }
        let shell = cx.weak_entity();
        // The key waits in the confirmation and goes with it if cancelled.
        let held = Rc::new(RefCell::new(key));
        overlays::confirm(
            "Connect to Postiz?",
            "Posts you choose to send, with their text and files, go to your Postiz and from there to your accounts. \
             Nothing is sent until you press Post now or Schedule and confirm what goes where and when. \
             The app never sees your platforms' passwords; your key stays in Windows' Credential Manager.",
            "Connect",
            move |_, cx| {
                let key = held.borrow_mut().take();
                let address = address.clone();
                let _ = shell.update(cx, |shell, cx| shell.postiz_store(address, key, cx));
            },
            window,
            cx,
        );
    }

    /// Writes the connection to the credential store, off the UI thread.
    fn postiz_store(&mut self, address: String, key: Option<ApiKey>, cx: &mut Context<Self>) {
        let store = cx.global::<Publishing>().store.clone();
        let saving = address.clone();
        let task = cx.background_spawn(async move {
            let key = match key {
                Some(key) => key,
                None => store.load()?.map(|(_, key)| key).ok_or("No key is saved.")?,
            };
            store.save(&saving, &key)
        });
        cx.spawn(async move |this, cx| {
            let saved = task.await;
            let _ = this.update(cx, |shell, cx| match saved {
                Ok(()) => {
                    {
                        let publishing = cx.global_mut::<Publishing>();
                        publishing.connection = Connection::Saved(address);
                        publishing.channels = Channels::NotLoaded;
                    }
                    shell.postiz_say(Line::good("Saved. Test the connection to list your channels."), cx);
                    shell.log_info("Postiz: the connection is saved", cx);
                }
                Err(why) => {
                    shell.log_error(format!("Postiz: could not save the connection: {why}"), cx);
                    shell.postiz_say(Line::bad(why), cx);
                }
            });
        })
        .detach();
    }

    /// Deletes the saved connection.
    pub(super) fn postiz_remove(&mut self, cx: &mut Context<Self>) {
        let store = cx.global::<Publishing>().store.clone();
        let task = cx.background_spawn(async move { store.remove() });
        cx.spawn(async move |this, cx| {
            let removed = task.await;
            let _ = this.update(cx, |shell, cx| match removed {
                Ok(()) => {
                    {
                        let publishing = cx.global_mut::<Publishing>();
                        publishing.connection = Connection::None;
                        publishing.channels = Channels::NotLoaded;
                        publishing.test = None;
                    }
                    shell.log_info("Postiz: the connection was removed", cx);
                    cx.notify();
                }
                Err(why) => shell.postiz_say(Line::bad(why), cx),
            });
        })
        .detach();
    }

    /// Room for `needed` requests now, counted; else says when there is.
    fn postiz_room(&mut self, needed: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(what) = cx.global::<Publishing>().busy {
            overlays::notify_info(format!("Postiz: {what} Wait for it to finish."), window, cx);
            return false;
        }
        let now = SystemTime::now();
        let checked = cx.global_mut::<Publishing>().limit.check(now, needed);
        match checked {
            Ok(()) => {
                cx.global_mut::<Publishing>().limit.record(now, needed);
                true
            }
            Err(next) => {
                let text = cx.global::<Publishing>().limit.message(needed, next);
                self.log_warning(format!("Postiz: not sent. {text}"), cx);
                overlays::notify_warning(text, window, cx);
                false
            }
        }
    }

    fn postiz_busy(&mut self, what: Option<&'static str>, cx: &mut Context<Self>) {
        cx.global_mut::<Publishing>().busy = what;
        cx.notify();
    }

    fn postiz_result(&mut self, rel: &str, lines: Vec<Line>, cx: &mut Context<Self>) {
        cx.global_mut::<Publishing>().results.insert(rel.to_string(), lines);
        cx.notify();
    }

    /// Test connection (Settings) and Load channels (a post): lists the
    /// channels.
    pub(super) fn postiz_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.postiz_room(1, window, cx) {
            return;
        }
        self.postiz_busy(Some("Listing your channels..."), cx);
        let store = cx.global::<Publishing>().store.clone();
        let task = cx.background_spawn(async move { connect(&store).and_then(|api| api.channels()) });
        cx.spawn(async move |this, cx| {
            let listed = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.postiz_busy(None, cx);
                match listed {
                    Ok(channels) => {
                        let n = channels.len();
                        cx.global_mut::<Publishing>().channels = Channels::Loaded(channels);
                        let text = match n {
                            0 => "Connected, but Postiz has no channels. Connect your accounts in Postiz first.".to_string(),
                            1 => "Connected. 1 channel found:".to_string(),
                            n => format!("Connected. {n} channels found:"),
                        };
                        shell.postiz_say(Line::good(text), cx);
                        shell.log_info(format!("Postiz: test connection: {n} channels"), cx);
                    }
                    Err(error) => {
                        let text = error.to_string();
                        cx.global_mut::<Publishing>().channels = Channels::Failed(text.clone());
                        shell.log_error(format!("Postiz: test connection failed: {text}"), cx);
                        shell.postiz_say(Line::bad(text), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Post now, from the post `doc`: asks first, then sends.
    pub(super) fn postiz_post_now(&mut self, doc: &Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) {
        if self.postiz_plan(doc, window, cx).is_none() {
            return;
        }
        let doc = doc.clone();
        self.postiz_resend_check(&doc.clone(), window, cx, move |shell, window, cx| {
            if let Some((rel, plan)) = shell.postiz_plan(&doc, window, cx) {
                let mut confirmation = publish::confirmation(&plan, When::Now, "");
                confirmation.findings = doc.read(cx).finding_lines();
                shell.postiz_confirm(rel, plan, When::Now, None, confirmation, window, cx);
            }
        });
    }

    /// Schedule..., from the post `doc`: the form for a day and a time,
    /// then the confirmation.
    pub(super) fn postiz_schedule(&mut self, doc: &Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) {
        if self.postiz_plan(doc, window, cx).is_none() {
            return;
        }
        let doc = doc.clone();
        self.postiz_resend_check(&doc.clone(), window, cx, move |_, window, cx| {
            let day = doc.read(cx).post().date;
            super::publish_view::open_schedule_form(doc.clone(), day, window, cx);
        });
    }

    /// The schedule form's Continue: `day` at `time`, if that is a time to
    /// come, goes to the confirmation. Says why not otherwise.
    pub(super) fn postiz_schedule_at(
        &mut self,
        doc: &Entity<PostDoc>,
        day: Day,
        time: NaiveTime,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let now = Utc::now();
        let at = publish::schedule_at(day, time, &Local, now)?;
        overlays::close_form(window, cx);
        let Some((rel, plan)) = self.postiz_plan(doc, window, cx) else {
            return Ok(());
        };
        let when_text = publish::say_time(at, &Local, now);
        let mut confirmation = publish::confirmation(&plan, When::At(at), &when_text);
        confirmation.findings = doc.read(cx).finding_lines();
        self.postiz_confirm(rel, plan, When::At(at), local_day(at), confirmation, window, cx);
        Ok(())
    }

    /// The plan for the post `doc`, or why there is none (said here).
    fn postiz_plan(&mut self, doc: &Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) -> Option<(String, Plan)> {
        let (rel, post, ready) = {
            let doc = doc.read(cx);
            (doc.rel().map(str::to_string), doc.post().clone(), doc.ready_to_send())
        };
        if let Err(why) = ready {
            overlays::notify_info(why.to_string(), window, cx);
            return None;
        }
        let rel = rel?;
        let publishing = cx.global::<Publishing>();
        let mut plan = publish::plan(
            &post,
            &files_of(&post),
            first_reply_of(&post),
            publishing.channel_list(),
            &publishing.picks(&rel),
        );
        let not_carried = publish::not_carried(&post, &plan);
        plan.left_out.extend(not_carried);
        if plan.targets.is_empty() {
            let mut text = "Nothing to send: no channel takes this post.".to_string();
            for left in &plan.left_out {
                text.push_str(&format!("\n{}: {}", left.name, left.reason));
            }
            overlays::notify_info(text, window, cx);
            return None;
        }
        Some((rel, plan))
    }

    /// A post that went to Postiz before: asked about first, naming when.
    /// One scheduled there is not sent again (it would go out twice).
    fn postiz_resend_check(
        &mut self,
        doc: &Entity<PostDoc>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let (sent, status) = {
            let doc = doc.read(cx);
            (doc.sent(), doc.post().status)
        };
        if !sent.is_sent() {
            then(self, window, cx);
            return;
        }
        let when = sent_time(&sent).unwrap_or_else(|| "an earlier time".to_string());
        if status == PostStatus::Scheduled {
            overlays::notify_info(
                format!(
                    "This post is scheduled in Postiz for {when}. Unschedule it first, or drag it to another day on the calendar."
                ),
                window,
                cx,
            );
            return;
        }
        let shell = cx.weak_entity();
        let then = Rc::new(then);
        overlays::confirm(
            "Send this post again?",
            format!("It went to Postiz for {when}. Sending it again posts it again."),
            "Send again",
            move |window, cx| {
                let (then, shell) = (then.clone(), shell.clone());
                // After this dialog has closed.
                window.defer(cx, move |window, cx| {
                    let _ = shell.update(cx, |shell, cx| then(shell, window, cx));
                });
            },
            window,
            cx,
        );
    }

    /// The confirmation that lists each channel, the length of its text,
    /// the files and when; its button sends.
    #[allow(clippy::too_many_arguments)]
    fn postiz_confirm(
        &mut self,
        rel: String,
        plan: Plan,
        when: When,
        day: Option<Day>,
        confirmation: Confirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell = cx.weak_entity();
        let (title, button) = (confirmation.title.clone(), confirmation.button.clone());
        overlays::confirm_with(
            title,
            move |cx| super::publish_view::confirmation_body(&confirmation, cx),
            button,
            move |window, cx| {
                let (rel, plan) = (rel.clone(), plan.clone());
                let _ = shell.update(cx, |shell, cx| shell.postiz_send(rel, plan, when, day, window, cx));
            },
            window,
            cx,
        );
    }

    /// Sends the confirmed plan; records what was accepted in the post's
    /// file and says what was refused.
    fn postiz_send(&mut self, rel: String, plan: Plan, when: When, day: Option<Day>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.postiz_room(plan.requests(), window, cx) {
            return;
        }
        self.postiz_busy(Some(if when == When::Now { "Posting..." } else { "Scheduling..." }), cx);
        let store = cx.global::<Publishing>().store.clone();
        let task = cx.background_spawn(async move {
            let now = Utc::now();
            connect(&store).map(|api| publish::send(api.as_ref(), &plan, when, now))
        });
        cx.spawn_in(window, async move |this, cx| {
            let report = task.await;
            let _ = this.update_in(cx, |shell, window, cx| shell.postiz_sent(rel, when, day, report, window, cx));
        })
        .detach();
    }

    fn postiz_sent(
        &mut self,
        rel: String,
        when: When,
        day: Option<Day>,
        report: Result<Report, ApiError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.postiz_busy(None, cx);
        let report = match report {
            Ok(report) => report,
            Err(error) => {
                let text = error.to_string();
                self.log_error(format!("Postiz: {rel} was not sent: {text}"), cx);
                self.postiz_result(&rel, vec![Line::bad(text.clone())], cx);
                overlays::notify_error(text, window, cx);
                return;
            }
        };
        let done = if when == When::Now { "sent" } else { "scheduled" };
        let lines: Vec<Line> = report
            .outcomes
            .iter()
            .map(|outcome| match &outcome.result {
                Ok(_) => Line::good(format!("{}: {}", outcome.channel.platform_name(), done)),
                Err(why) => Line::bad(format!("{}: {} refused. {why}", outcome.channel.platform_name(), outcome.channel.label())),
            })
            .collect();
        self.postiz_result(&rel, lines, cx);
        let accepted = report.accepted();
        let refused = report.refused();
        let now = Utc::now();
        let (at, status) = match when {
            When::Now => (now, PostStatus::Posted),
            When::At(at) => (at, PostStatus::Scheduled),
        };
        if !accepted.is_empty() {
            let sent = Sent {
                scheduled: Some(publish::file_time(at, &Local)),
                postiz: accepted.clone(),
            };
            self.postiz_record(&rel, status, day.or_else(|| local_day(at)), sent, window, cx);
            let channels = if accepted.len() == 1 { "1 channel".to_string() } else { format!("{} channels", accepted.len()) };
            let what = match when {
                When::Now => "Posted".to_string(),
                When::At(_) => format!("Scheduled for {}", publish::say_time(at, &Local, now)),
            };
            self.log_info(format!("Postiz: {rel}: {what} on {channels}"), cx);
            self.show_status(format!("{what} on {channels} through Postiz."), cx);
        }
        if !refused.is_empty() {
            for outcome in &refused {
                let why = outcome.result.clone().err().unwrap_or_default();
                self.log_warning(format!("Postiz: {rel}: {} refused: {why}", outcome.channel.label()), cx);
            }
            let names: Vec<String> = refused.iter().map(|outcome| outcome.channel.platform_name()).collect();
            let text = if accepted.is_empty() {
                format!("Nothing was sent: Postiz refused {}. The post says why.", names.join(", "))
            } else {
                format!("Postiz refused {}; the rest went. The post says why.", names.join(", "))
            };
            overlays::notify_warning(text, window, cx);
        }
    }

    /// Writes where the post at `rel` went: through its open post when it
    /// is open (its unsaved changes go with it), else into its file.
    fn postiz_record(&mut self, rel: &str, status: PostStatus, day: Option<Day>, sent: Sent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(doc) = self.open_post_doc(rel, cx) {
            doc.update(cx, |doc, cx| doc.record_sent(status, day, &sent, window, cx));
            return;
        }
        let (Some(folder), Ok(path)) = (self.posts.folder.clone(), RelPath::new(rel)) else {
            return;
        };
        if let Some(entry) = self.posts.entries.iter_mut().find(|entry| entry.path == path) {
            entry.post.status = status;
            if day.is_some() {
                entry.post.date = day;
            }
        }
        let answer = self.notes.writer().with_folder(PathBuf::from(folder), move |workspace: &Workspace| {
            workspace.set_post_sent(&path, status, day, &sent, platforms())
        });
        let rel = rel.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(written) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                if let Err(error) = written {
                    let text = format!(
                        "Postiz took {rel}, but its file could not be updated: {}",
                        tree_model::error_text(&error)
                    );
                    shell.log_error(&text, cx);
                    overlays::notify_error(text, window, cx);
                }
                shell.posts_disk_changed(cx);
            });
        })
        .detach();
    }

    /// The open post at `rel`, if a Post Draft pane shows it.
    fn open_post_doc(&self, rel: &str, cx: &App) -> Option<Entity<PostDoc>> {
        self.posts.drafts.values().find_map(|pane| {
            let open = pane.open.as_ref()?;
            (open.doc.read(cx).rel() == Some(rel)).then(|| open.doc.clone())
        })
    }

    /// Unschedule: asks, takes the post out of Postiz, then clears its
    /// record and sets it back to ready.
    pub(super) fn postiz_unschedule(&mut self, doc: &Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) {
        let (rel, sent) = {
            let doc = doc.read(cx);
            (doc.rel().map(str::to_string), doc.sent())
        };
        let Some(rel) = rel.filter(|_| sent.is_sent()) else {
            return;
        };
        let when = sent_time(&sent).unwrap_or_else(|| "its time".to_string());
        let shell = cx.weak_entity();
        overlays::confirm(
            "Unschedule this post?",
            format!("It is taken out of Postiz and will not go out on {when}. The post stays here, as Ready."),
            "Unschedule",
            move |window, cx| {
                let (rel, sent) = (rel.clone(), sent.clone());
                let _ = shell.update(cx, |shell, cx| shell.postiz_take_out(rel, sent, window, cx));
            },
            window,
            cx,
        );
    }

    fn postiz_take_out(&mut self, rel: String, sent: Sent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.postiz_room(sent.postiz.len(), window, cx) {
            return;
        }
        self.postiz_busy(Some("Unscheduling..."), cx);
        let store = cx.global::<Publishing>().store.clone();
        let ids = sent.postiz.clone();
        let task = cx.background_spawn(async move { connect(&store).map(|api| publish::unschedule(api.as_ref(), &ids)) });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.postiz_busy(None, cx);
                let results = match results {
                    Ok(results) => results,
                    Err(error) => {
                        let text = error.to_string();
                        shell.log_error(format!("Postiz: could not unschedule {rel}: {text}"), cx);
                        overlays::notify_error(text, window, cx);
                        return;
                    }
                };
                let left: Vec<String> = results
                    .iter()
                    .filter(|(_, result)| result.is_err())
                    .map(|(id, _)| id.clone())
                    .collect();
                if left.is_empty() {
                    shell.postiz_record(&rel, PostStatus::Ready, None, Sent::default(), window, cx);
                    cx.global_mut::<Publishing>().results.remove(&rel);
                    shell.log_info(format!("Postiz: {rel} unscheduled"), cx);
                    shell.show_status("Unscheduled: taken out of Postiz. The post is Ready again.", cx);
                } else {
                    // What was taken out is no longer recorded.
                    let still = Sent {
                        scheduled: sent.scheduled.clone(),
                        postiz: left,
                    };
                    shell.postiz_record(&rel, PostStatus::Scheduled, None, still, window, cx);
                    let why = results.iter().find_map(|(_, result)| result.clone().err()).unwrap_or_default();
                    let text = format!("Some of it could not be taken out of Postiz: {why}");
                    shell.log_error(format!("Postiz: {rel}: {text}"), cx);
                    shell.postiz_result(&rel, vec![Line::bad(text.clone())], cx);
                    overlays::notify_error(text, window, cx);
                }
            });
        })
        .detach();
    }

    /// Refresh: reads the state of the post's posts in Postiz. When every
    /// one is out, the post becomes Posted; a refusal is shown per channel.
    pub(super) fn postiz_refresh(&mut self, doc: &Entity<PostDoc>, window: &mut Window, cx: &mut Context<Self>) {
        let (rel, sent, status) = {
            let doc = doc.read(cx);
            (doc.rel().map(str::to_string), doc.sent(), doc.post().status)
        };
        let Some(rel) = rel.filter(|_| sent.is_sent()) else {
            return;
        };
        if !self.postiz_room(1, window, cx) {
            return;
        }
        let at = sent.scheduled.as_deref().and_then(publish::read_file_time).unwrap_or_else(Utc::now);
        self.postiz_busy(Some("Refreshing..."), cx);
        let store = cx.global::<Publishing>().store.clone();
        let ids = sent.postiz.clone();
        let channels = cx.global::<Publishing>().channel_list().to_vec();
        let task = cx.background_spawn(async move {
            let (start, end) = publish::refresh_range(at);
            let listed = connect(&store).and_then(|api| api.posts(&start, &end))?;
            let names: Vec<String> = ids.iter().map(|id| listed_name(id, &listed, &channels)).collect();
            Ok::<_, ApiError>((publish::states(&ids, &listed), names))
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = task.await;
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.postiz_busy(None, cx);
                let (states, names) = match read {
                    Ok(read) => read,
                    Err(error) => {
                        let text = error.to_string();
                        shell.log_error(format!("Postiz: could not refresh {rel}: {text}"), cx);
                        shell.postiz_result(&rel, vec![Line::bad(text.clone())], cx);
                        overlays::notify_error(text, window, cx);
                        return;
                    }
                };
                let lines: Vec<Line> = states
                    .iter()
                    .zip(&names)
                    .map(|((_, state), name)| match state {
                        State::Published => Line::good(format!("{name}: out")),
                        State::Waiting => Line::good(format!("{name}: waiting for its time")),
                        State::Failed(why) => Line::bad(format!("{name}: refused by the platform. {why}")),
                        State::Missing => Line::bad(format!("{name}: not in Postiz any more (deleted there?)")),
                    })
                    .collect();
                let all_out = states.iter().all(|(_, state)| *state == State::Published);
                let failed = states.iter().any(|(_, state)| matches!(state, State::Failed(_)));
                shell.postiz_result(&rel, lines, cx);
                if all_out && status != PostStatus::Posted {
                    shell.postiz_record(&rel, PostStatus::Posted, None, sent.clone(), window, cx);
                    shell.show_status("Refreshed: it is out on every channel. The post is Posted.", cx);
                } else if failed {
                    shell.show_status("Refreshed: a platform refused it. The post says why.", cx);
                } else {
                    shell.show_status("Refreshed.", cx);
                }
                shell.log_info(format!("Postiz: refreshed {rel}"), cx);
            });
        })
        .detach();
    }

    /// A post's chip was dropped on another day. A scheduled post moves in
    /// Postiz too, after asking, or not at all. Returns whether this takes
    /// the drop (else the calendar moves the post as any other).
    pub(super) fn postiz_move(&mut self, rel: &str, day: Option<Day>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if cx.global::<Publishing>().plain_move.as_deref() == Some(rel) {
            cx.global_mut::<Publishing>().plain_move = None;
            return false;
        }
        let Ok(path) = RelPath::new(rel) else {
            return false;
        };
        let Some(entry) = self.posts.entries.iter().find(|entry| entry.path == path) else {
            return false;
        };
        if entry.post.status != PostStatus::Scheduled || entry.post.date == day {
            return false;
        }
        let open = self.open_post_doc(rel, cx);
        let post = match &open {
            Some(doc) => doc.read(cx).post().clone(),
            None => entry.post.clone(),
        };
        // The record: from the open post, else read from the file off the
        // UI thread.
        if let Some(doc) = open {
            let sent = doc.read(cx).sent();
            if !sent.is_sent() {
                return false;
            }
            self.postiz_move_ask(rel.to_string(), post, sent, day, window, cx);
            return true;
        }
        let Some(folder) = self.posts.folder.clone() else {
            return false;
        };
        let answer = self
            .notes
            .writer()
            .with_folder(PathBuf::from(folder), move |workspace: &Workspace| workspace.read_text(&path));
        let rel = rel.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(read) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| {
                let sent = read.map(|file| read_sent(&file.text)).unwrap_or_default();
                if sent.is_sent() {
                    shell.postiz_move_ask(rel, post, sent, day, window, cx);
                } else {
                    // Scheduled by hand, not through Postiz: a plain move.
                    cx.global_mut::<Publishing>().plain_move = Some(rel.clone());
                    shell.move_post(&rel, day, window, cx);
                }
            });
        })
        .detach();
        true
    }

    /// Asks whether to move the scheduled post in Postiz too.
    fn postiz_move_ask(&mut self, rel: String, post: Post, sent: Sent, day: Option<Day>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(day) = day else {
            overlays::notify_info(
                "A scheduled post keeps its day. Unschedule it first to take its day away.".to_string(),
                window,
                cx,
            );
            return;
        };
        if !cx.global::<Publishing>().is_connected() {
            overlays::notify_info(
                "This post is scheduled in Postiz. Connect Postiz in Settings to move it, or unschedule it first.".to_string(),
                window,
                cx,
            );
            return;
        }
        let Some(old_at) = sent.scheduled.as_deref().and_then(publish::read_file_time) else {
            overlays::notify_info("The post's scheduled time cannot be read from its file.".to_string(), window, cx);
            return;
        };
        // The same time of day, on the new day.
        let time = old_at.with_timezone(&Local).time();
        let now = Utc::now();
        let at = match publish::schedule_at(day, time, &Local, now) {
            Ok(at) => at,
            Err(why) => return overlays::notify_info(why, window, cx),
        };
        let (old_text, new_text) = (publish::say_time(old_at, &Local, now), publish::say_time(at, &Local, now));
        let shell = cx.weak_entity();
        overlays::confirm(
            "Move it in Postiz too?",
            format!(
                "It is scheduled in Postiz for {old_text}. Moving it schedules it for {new_text} and takes the old one out. \
                 If Postiz refuses, nothing moves."
            ),
            "Move in Postiz too",
            move |window, cx| {
                let (rel, post, ids) = (rel.clone(), post.clone(), sent.postiz.clone());
                let _ = shell.update(cx, |shell, cx| shell.postiz_moving(rel, post, ids, old_at, at, day, window, cx));
            },
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn postiz_moving(
        &mut self,
        rel: String,
        post: Post,
        old: Vec<String>,
        old_at: DateTime<Utc>,
        at: DateTime<Utc>,
        day: Day,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (channels, store) = {
            let publishing = cx.global::<Publishing>();
            (publishing.channel_list().to_vec(), publishing.store.clone())
        };
        // Without the channels listed, they are listed first. Then the old
        // posts are read, to schedule again on the very channels they were
        // on, whatever this post's row picks now.
        let needs_list = channels.is_empty();
        let files = files_of(&post).len();
        let needed = usize::from(needs_list) + 1 + files + 2 * old.len();
        if !self.postiz_room(needed, window, cx) {
            return;
        }
        self.postiz_busy(Some("Moving..."), cx);
        let task = cx.background_spawn(async move {
            let api = connect(&store)?;
            let channels = if needs_list { api.channels()? } else { channels };
            let (start, end) = publish::refresh_range(old_at);
            let listed = api.posts(&start, &end)?;
            let plan = publish::replan(&post, &files_of(&post), first_reply_of(&post), &channels, &old, &listed);
            let moved = match plan {
                None => Moved::NotMoved(
                    "Postiz no longer lists it on the same channels. Unschedule it, then schedule it again.".to_string(),
                ),
                Some(plan) => publish::move_scheduled(api.as_ref(), &plan, &old, When::At(at), Utc::now()),
            };
            Ok::<_, ApiError>((moved, channels))
        });
        cx.spawn_in(window, async move |this, cx| {
            let moved = task.await;
            let _ = this.update_in(cx, |shell, window, cx| {
                shell.postiz_busy(None, cx);
                let record = |ids: Vec<String>| Sent {
                    scheduled: Some(publish::file_time(at, &Local)),
                    postiz: ids,
                };
                match moved {
                    Ok((Moved::Done(ids), channels)) => {
                        cx.global_mut::<Publishing>().channels = Channels::Loaded(channels);
                        shell.postiz_record(&rel, PostStatus::Scheduled, Some(day), record(ids), window, cx);
                        let text = format!("Moved: scheduled in Postiz for {}.", publish::say_time(at, &Local, Utc::now()));
                        shell.log_info(format!("Postiz: {rel} moved"), cx);
                        shell.show_status(text, cx);
                    }
                    Ok((Moved::NotMoved(why), _)) => {
                        let text = format!("Not moved: {why}");
                        shell.log_warning(format!("Postiz: {rel}: {text}"), cx);
                        overlays::notify_warning(text, window, cx);
                    }
                    Ok((Moved::Both { ids, why }, _)) => {
                        // Both may go out: every id is kept, so Unschedule
                        // takes them all out.
                        shell.postiz_record(&rel, PostStatus::Scheduled, Some(day), record(ids), window, cx);
                        let text =
                            format!("Careful: the post may now be in Postiz twice. {why} Unschedule it, then schedule it again.");
                        shell.log_error(format!("Postiz: {rel}: {text}"), cx);
                        overlays::notify_error(text, window, cx);
                    }
                    Err(error) => {
                        let text = format!("Not moved: {error}");
                        shell.log_error(format!("Postiz: {rel}: {text}"), cx);
                        overlays::notify_error(text, window, cx);
                    }
                }
            });
        })
        .detach();
    }
}

/// The files that go to Postiz with a post: none yet. A post's own files
/// (`assets:`, from the post flow) are not uploaded; `publish::not_carried`
/// lists them in the confirmation as not included. Sending them is a
/// follow-up (`memory/decisions.md`, 2026-12-04).
fn files_of(_post: &Post) -> Vec<PathBuf> {
    Vec::new()
}

/// The first reply that goes to Postiz with a post: none yet. The post
/// flow's replies are per platform (`### Reply`) and are listed as not
/// included, as the files are.
fn first_reply_of(_post: &Post) -> Option<&str> {
    None
}

/// How a listed post's channel reads: `X: Brand` as the channels list it,
/// else as the listed post names it, else the post's id.
fn listed_name(id: &str, listed: &[publish::api::ListedPost], channels: &[Channel]) -> String {
    listed
        .iter()
        .find(|post| post.id == id)
        .and_then(|post| post.integration.as_ref())
        .map(|channel| {
            if let Some(known) = channels.iter().find(|known| known.id == channel.id) {
                return format!("{}: {}", known.platform_name(), known.label());
            }
            let platform = publish::platform_of(&channel.provider_identifier)
                .and_then(crate::social::site)
                .map_or(channel.provider_identifier.clone(), |site| site.name.to_string());
            match (platform.is_empty(), channel.name.is_empty()) {
                (false, false) => format!("{platform}: {}", channel.name),
                (false, true) => platform,
                (true, false) => channel.name.clone(),
                (true, true) => format!("Post {id}"),
            }
        })
        .unwrap_or_else(|| format!("Post {id}"))
}

/// The day a moment falls on, on the user's clock.
fn local_day(at: DateTime<Utc>) -> Option<Day> {
    use chrono::Datelike as _;
    let local = at.with_timezone(&Local).date_naive();
    Day::new(local.year(), local.month(), local.day())
}

/// When the record says the post went (or goes) out, on the user's clock.
pub(super) fn sent_time(sent: &Sent) -> Option<String> {
    let at = publish::read_file_time(sent.scheduled.as_deref()?)?;
    Some(publish::say_time(at, &Local, Utc::now()))
}

/// Lines under a post's row or under Test connection.
pub(super) fn lines(lines: &[Line], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, danger) = (theme.muted_foreground, theme.danger);
    v_flex()
        .gap(px(ui::PUBLISH_GAP / 2.))
        .text_xs()
        .children(lines.iter().map(|line| {
            div()
                .whitespace_normal()
                .text_color(if line.bad { danger } else { muted })
                .child(line.text.clone())
        }))
        .into_any_element()
}
