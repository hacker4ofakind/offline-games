//! The board's own drawing and colours, on top of the shared `arcade::ui`.

pub mod board;
pub mod deed;

pub use arcade::ui::*;

use crate::game::board::Group;
use ratatui::style::Color;

pub fn group_color(g: Group) -> Color {
    match g {
        Group::Brown => Color::Rgb(150, 88, 56),
        Group::LightBlue => Color::Rgb(150, 214, 245),
        Group::Pink => Color::Rgb(222, 70, 160),
        Group::Orange => Color::Rgb(246, 146, 36),
        Group::Red => Color::Rgb(230, 46, 52),
        Group::Yellow => Color::Rgb(246, 222, 52),
        Group::Green => Color::Rgb(30, 168, 88),
        Group::DarkBlue => Color::Rgb(44, 82, 210),
        Group::Railroad => Color::Rgb(170, 176, 190),
        Group::Utility => Color::Rgb(190, 200, 140),
    }
}

/// The shared colours, plus the board's and the players'.
pub mod theme {
    pub use arcade::ui::theme::*;
    use ratatui::style::Color;

    // The board.
    pub const BOARD_BG: Color = Color::Rgb(14, 18, 24);
    pub const CELL_BG: Color = Color::Rgb(30, 36, 47);
    pub const CELL_BG2: Color = Color::Rgb(36, 43, 56);
    pub const CENTER_BG: Color = Color::Rgb(19, 27, 30);
    pub const LOGO_RED: Color = Color::Rgb(206, 38, 46);
    pub const HOUSE: Color = Color::Rgb(96, 220, 120);
    pub const HOTEL: Color = Color::Rgb(250, 84, 84);

    // Players: you (default skin) and the three bots by seat.
    pub const AMBER: Color = Color::Rgb(255, 146, 52);
    pub const JADE: Color = Color::Rgb(64, 214, 150);
    pub const ROSE: Color = Color::Rgb(242, 108, 176);
}
