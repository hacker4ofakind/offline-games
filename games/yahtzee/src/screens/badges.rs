//! The shared Badges screen.

use crate::app::Services;
use crate::badges::Badge;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub type BadgesScreen = arcade::ui::badges::BadgesScreen<Badge>;

pub fn render(x: &BadgesScreen, buf: &mut Buffer, c: Rect, s: &Services) {
    x.render(buf, c, s, |_, n| n.to_string());
}
