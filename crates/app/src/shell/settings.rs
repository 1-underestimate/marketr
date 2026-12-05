//! The Settings dialog's content: the theme, the layout and Developer mode,
//! a row each with its name, a line on what it does and its control. A view
//! of its own that reads the shell and redraws whenever the shell changes,
//! so a control shows its new state at once. The dialog itself opens and
//! closes through `overlays`, as every overlay does.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, ThemeMode, WindowExt as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    switch::Switch,
    v_flex,
};
use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::branding::{APP_NAME, APP_VERSION};
use crate::guide::Place;
use crate::motion::Animations;
use crate::panes::PaneKind;
use crate::ui;

/// What the dialog shows: the shell's settings, read at each redraw.
pub(super) struct SettingsView {
    shell: WeakEntity<Shell>,
    /// The Posting group (`publish_view`), made at the first draw.
    posting: Option<Entity<super::publish_view::PostingSettings>>,
    _observe: Subscription,
}

impl SettingsView {
    fn new(shell: &Entity<Shell>, cx: &mut Context<Self>) -> Self {
        Self {
            shell: shell.downgrade(),
            posting: None,
            // A switch flipped here changes the shell; this redraws with it.
            _observe: cx.observe(shell, |_, _, cx| cx.notify()),
        }
    }
}

/// The settings as the dialog shows them.
struct Values {
    dark: bool,
    sections_fill: bool,
    nav_expanded: bool,
    rail_views: bool,
    developer_mode: bool,
    posts_need_approval: bool,
    post_clip_buttons: bool,
    animations: Animations,
    post_hide_ads: bool,
    post_scores: bool,
    pane_limit: usize,
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(shell) = self.shell.upgrade() else {
            return div().into_any_element();
        };
        let posting = self
            .posting
            .get_or_insert_with(|| cx.new(|cx| super::publish_view::PostingSettings::new(window, cx)))
            .clone();
        let values = {
            let shell = shell.read(cx);
            Values {
                dark: shell.theme.is_dark(),
                sections_fill: shell.sections_fill,
                nav_expanded: shell.nav.is_expanded(),
                rail_views: shell.rail_views,
                developer_mode: shell.developer_mode,
                posts_need_approval: shell.posts.need_approval,
                post_clip_buttons: shell.post_clip_buttons,
                animations: shell.motion.setting,
                post_hide_ads: shell.post_hide_ads,
                post_scores: shell.post_scores,
                pane_limit: shell.open_where.limit,
            }
        };
        let weak = self.shell.clone();
        // Runs `act` on the shell, with the window, from a control.
        let on_shell = move |act: fn(&mut Shell, bool, &mut Window, &mut Context<Shell>)| {
            let weak = weak.clone();
            move |on: &bool, window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |shell, cx| act(shell, *on, window, cx));
            }
        };

        let theme = {
            let shell = self.shell.clone();
            ButtonGroup::new("settings-theme")
                .outline()
                .small()
                .child(Button::new("settings-theme-dark").label("Dark").selected(values.dark))
                .child(Button::new("settings-theme-light").label("Light").selected(!values.dark))
                .on_click(move |clicked: &Vec<usize>, window, cx| {
                    let mode = if clicked.contains(&1) {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    };
                    let _ = shell.update(cx, |shell, cx| shell.set_theme(mode, window, cx));
                })
        };
        // Follow system, On, Off: the panes, tabs, file tree and docks.
        let animations = {
            let shell = self.shell.clone();
            Animations::ALL
                .into_iter()
                .enumerate()
                .fold(ButtonGroup::new("settings-animations").outline().small(), |group, (n, choice)| {
                    group.child(
                        Button::new(("settings-animations", n))
                            .label(choice.label())
                            .selected(values.animations == choice),
                    )
                })
                .on_click(move |clicked: &Vec<usize>, _, cx| {
                    let Some(choice) = clicked.first().and_then(|n| Animations::ALL.get(*n)) else {
                        return;
                    };
                    let _ = shell.update(cx, |shell, cx| shell.set_animations(*choice, cx));
                })
        };
        // Four to eight: past it, a new view is refused with the reason.
        let pane_limit = {
            let shell = self.shell.clone();
            crate::open_where::PANE_LIMITS
                .into_iter()
                .fold(ButtonGroup::new("settings-pane-limit").outline().small(), |group, count| {
                    group.child(
                        Button::new(("settings-pane-limit", count))
                            .label(count.to_string())
                            .selected(values.pane_limit == count),
                    )
                })
                .on_click(move |clicked: &Vec<usize>, _, cx| {
                    let Some(count) = clicked.first().and_then(|n| crate::open_where::PANE_LIMITS.get(*n)) else {
                        return;
                    };
                    let _ = shell.update(cx, |shell, cx| shell.set_pane_limit(*count, cx));
                })
        };
        let switch = |id: &'static str, name: &'static str, on: bool| {
            Switch::new(id).checked(on).accessibility_label(name)
        };

        let muted = cx.theme().muted_foreground;
        // Scrolls once the groups are taller than the window (the
        // Extensions group grows with its list).
        let max_height = window.viewport_size().height - px(ui::palette_top() + ui::SETTINGS_CHROME_HEIGHT);
        v_flex()
            .id("settings-content")
            .max_h(max_height)
            .overflow_y_scroll()
            .gap(px(ui::SETTINGS_GROUP_GAP))
            .child(group(
                "Appearance",
                vec![
                    row(
                        "Theme",
                        "Dark or light, for the whole app.",
                        theme.into_any_element(),
                        cx,
                    ),
                    row(
                        "Animations",
                        "Panes and docks glide into place. Follow system obeys Windows' animation effects.",
                        animations.into_any_element(),
                        cx,
                    ),
                ],
                cx,
            ))
            .child(group(
                "Layout",
                vec![
                    row(
                        "Stretch section tabs",
                        "The section chips share the whole row.",
                        switch("settings-sections-fill", "Stretch section tabs", values.sections_fill)
                            .on_click(on_shell(|shell, on, _, cx| {
                                if shell.sections_fill != on {
                                    shell.toggle_section_fill(cx);
                                }
                            }))
                            .into_any_element(),
                        cx,
                    ),
                    row(
                        "Names in the navigation rail",
                        "Each entry in the left rail shows its name.",
                        switch("settings-nav-names", "Names in the navigation rail", values.nav_expanded)
                            .on_click(on_shell(|shell, on, _, cx| {
                                if shell.nav.is_expanded() != on {
                                    shell.toggle_nav(cx);
                                }
                            }))
                            .into_any_element(),
                        cx,
                    ),
                    row(
                        "View buttons in the navigation rail",
                        "A button for each view, under New Tab.",
                        switch("settings-rail-views", "View buttons in the navigation rail", values.rail_views)
                            .on_click(on_shell(|shell, on, _, cx| shell.set_rail_views(on, cx)))
                            .into_any_element(),
                        cx,
                    ),
                    row(
                        "Panes per section",
                        "The most a section shows at once. At the limit a new view asks you to close one or open it in place of another.",
                        pane_limit.into_any_element(),
                        cx,
                    ),
                ],
                cx,
            ))
            .child(group(
                "Browser",
                vec![
                    row(
                        "Clip button on posts",
                        "Adds a Clip button to each post on x.com pages shown in the app; one press saves that post in clips/. Pages opened after a change follow it.",
                        switch("settings-post-clip", "Clip button on posts", values.post_clip_buttons)
                            .on_click(on_shell(|shell, on, _, cx| shell.set_post_clip_buttons(on, cx)))
                            .into_any_element(),
                        cx,
                    ),
                    row(
                        "Engagement score on posts",
                        "Shows a score beside each post's Clip button on x.com, worked out from the counts the post shows (the X Score formula), and keeps it with the posts you clip. Not shown where the X Score extension shows its own.",
                        switch("settings-post-score", "Engagement score on posts", values.post_scores)
                            .on_click(on_shell(|shell, on, _, cx| shell.set_post_scores(on, cx)))
                            .into_any_element(),
                        cx,
                    ),
                    row(
                        "Hide ads on X",
                        "Hides promoted posts in x.com timelines shown in the app; the Log panel says how many per page. Off: a reload shows them again. For ads on other sites, add an ad blocker you trust under Extensions.",
                        switch("settings-post-ads", "Hide ads on X", values.post_hide_ads)
                            .on_click(on_shell(|shell, on, _, cx| shell.set_post_hide_ads(on, cx)))
                            .into_any_element(),
                        cx,
                    ),
                ],
                cx,
            ))
            .child(group("Posting", vec![postiz_guide_link(self.shell.clone()), posting.into_any_element()], cx))
            .child(group(
                "Posts",
                vec![row(
                    "Posts need approval before they go out",
                    "Mark as posted, Open all, Post now and Schedule ask first unless the post is Ready.",
                    switch("settings-posts-approval", "Posts need approval before they go out", values.posts_need_approval)
                        .on_click(on_shell(|shell, on, _, cx| shell.set_posts_need_approval(on, cx)))
                        .into_any_element(),
                    cx,
                )],
                cx,
            ))
            .child(group(
                "Developer",
                vec![row(
                    "Developer mode",
                    "Tools outside official APIs, at your own risk.",
                    switch("settings-developer", "Developer mode", values.developer_mode)
                        .on_click(on_shell(|shell, on, window, cx| {
                            if shell.developer_mode != on {
                                shell.toggle_developer_mode(window, cx);
                            }
                        }))
                        .into_any_element(),
                    cx,
                )],
                cx,
            ))
            // Only while Developer mode is on.
            .children(super::extensions::extensions_group(&shell, cx))
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("{APP_NAME} v{APP_VERSION}")),
            )
            .into_any_element()
    }
}

/// A quiet way from the Posting group to the guide's page on Postiz: the
/// dialog closes and the page opens.
fn postiz_guide_link(shell: WeakEntity<Shell>) -> AnyElement {
    h_flex()
        .child(
            Button::new("settings-postiz-guide")
                .ghost()
                .xsmall()
                .icon(Icon::default().path(PaneKind::Guide.icon_path()))
                .label("How to connect Postiz")
                .on_click(move |_, window, cx| {
                    overlays::close_settings(window, cx);
                    let _ = shell.update(cx, |shell, cx| shell.open_guide(Some(Place::Postiz), cx));
                }),
        )
        .into_any_element()
}

/// A group of rows under its name.
pub(super) fn group(name: &'static str, rows: Vec<AnyElement>, cx: &App) -> Div {
    v_flex()
        .gap(px(ui::SETTINGS_ROW_GAP))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(name),
        )
        .children(rows)
}

/// One setting: its name and what it does at the left, its control at the
/// right.
pub(super) fn row(name: &'static str, does: &'static str, control: AnyElement, cx: &App) -> AnyElement {
    h_flex()
        .w_full()
        .gap(px(ui::SETTINGS_CONTROL_GAP))
        .items_center()
        .py(px(ui::SETTINGS_ROW_PADDING_Y))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(ui::SETTINGS_LABEL_GAP))
                .child(div().text_sm().child(name))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(does)),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

impl Shell {
    /// Opens the Settings dialog. While it is open, this does nothing: one
    /// dialog, never two stacked.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The dialog holds the only handle to its view, so the view goes
        // when the dialog closes, however it closes.
        let open = self.settings.as_ref().is_some_and(|view| view.upgrade().is_some());
        if open && window.has_active_dialog(cx) {
            return;
        }
        // A listed extension folder may have gone or changed since.
        self.recheck_extensions(cx);
        let shell = cx.entity();
        let view = cx.new(|cx| SettingsView::new(&shell, cx));
        self.settings = Some(view.downgrade());
        overlays::open_settings(view, window, cx);
    }

    /// Turns the Clip button on every post on X on or off; saved. The
    /// open pages are told, and follow from their next page on.
    pub fn set_post_clip_buttons(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.post_clip_buttons != on {
            self.post_clip_buttons = on;
            self.apply_post_clip_buttons(cx);
            cx.notify();
        }
    }

    /// Turns hiding promoted posts on X on or off; saved. The open pages
    /// follow from their next page on.
    pub fn set_post_hide_ads(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.post_hide_ads != on {
            self.post_hide_ads = on;
            self.apply_post_clip_buttons(cx);
            cx.notify();
        }
    }

    /// Turns the engagement score on every post on X on or off; saved. The
    /// open pages follow from their next page on.
    pub fn set_post_scores(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.post_scores != on {
            self.post_scores = on;
            self.apply_post_clip_buttons(cx);
            cx.notify();
        }
    }

    /// Shows or hides the view buttons in the navigation rail; saved.
    pub fn set_rail_views(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.rail_views != on {
            self.rail_views = on;
            cx.notify();
        }
    }
}
