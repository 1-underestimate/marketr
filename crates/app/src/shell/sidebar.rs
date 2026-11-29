//! The card beside the panes that holds the file tree (`file_tree`).

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::*;

use super::Shell;
use crate::ui;

impl Shell {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let card = v_flex()
            .size_full()
            .rounded(px(ui::CARD_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(theme.border)
            .bg(ui::card(cx))
            .text_color(theme.sidebar_foreground)
            .overflow_hidden()
            .child(self.file_tree.clone());
        div().size_full().p(ui::half_gap()).child(card)
    }
}
