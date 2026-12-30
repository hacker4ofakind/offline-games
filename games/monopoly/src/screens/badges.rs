//! The shared Badges screen, with rent written in the board's money.

use crate::app::Services;
use crate::badges::{Badge, Career};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub type BadgesScreen = arcade::ui::badges::BadgesScreen<Badge>;

pub fn render(x: &BadgesScreen, buf: &mut Buffer, c: Rect, s: &Services) {
    x.render(buf, c, s, |b, n| match b.career() {
        Some((Career::Rent, _)) => s.save.settings.board.money(n),
        _ => n.to_string(),
    });
}
