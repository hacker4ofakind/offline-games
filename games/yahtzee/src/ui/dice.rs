//! Drawing a single die (11 x 5 cells), including the "held" border that
//! grows outward from the middle, the tumbling look and the shrink-away frames.

use super::{bold, fg, put, theme};
use crate::anim::mix;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};

pub const DIE_W: i32 = 11;

/// Pip rows for each face; columns 1, 4 and 7 of the 9-wide interior.
fn pips(face: u8) -> [&'static str; 3] {
    const L: &str = " ●       ";
    const R: &str = "       ● ";
    const C: &str = "    ●    ";
    const LR: &str = " ●     ● ";
    const N: &str = "         ";
    match face {
        1 => [N, C, N],
        2 => [L, N, R],
        3 => [L, C, R],
        4 => [LR, N, LR],
        5 => [LR, C, LR],
        6 => [LR, LR, LR],
        _ => [N, N, N],
    }
}

#[derive(Clone, Copy)]
pub struct DieLook {
    pub face: u8,
    pub border: Color,
    pub pip: Color,
    /// 0..1: how much of the border has turned `accent` (held animation).
    pub accent_progress: f32,
    pub accent: Color,
    /// Single-line border instead of double: used mid-tumble so the die
    /// looks like it's turning.
    pub single_line: bool,
    pub bold_border: bool,
}

impl DieLook {
    pub fn plain(face: u8) -> Self {
        DieLook {
            face,
            border: theme::DIE,
            pip: theme::DIE,
            accent_progress: 0.0,
            accent: theme::GREEN,
            single_line: false,
            bold_border: false,
        }
    }
}

/// The held border grows like the original game: middle of the sides first,
/// then the rest of the sides, the corners, and finally the top and bottom
/// edges closing in from both corners.
fn accent_mask(p: f32) -> (bool, bool, bool, usize) {
    let mid = p > 0.0;
    let sides = p >= 0.18;
    let corners = p >= 0.36;
    let edge = if p >= 1.0 {
        9
    } else if corners {
        (((p - 0.36) / 0.64) * 5.0) as usize
    } else {
        0
    };
    (mid, sides, corners, edge)
}

pub fn draw_die(buf: &mut Buffer, x: i32, y: i32, look: DieLook) {
    let (mid, sides, corners, edge) = accent_mask(look.accent_progress);
    let base = if look.bold_border {
        bold(look.border)
    } else {
        fg(look.border)
    };
    let acc = bold(look.accent);
    let pick = |on: bool| if on { acc } else { base };
    let (tl, tr, bl, br, h, v) = if look.single_line {
        ("╭", "╮", "╰", "╯", "─", "│")
    } else {
        ("╔", "╗", "╚", "╝", "═", "║")
    };

    put(buf, x, y, tl, pick(corners));
    put(buf, x + 10, y, tr, pick(corners));
    put(buf, x, y + 4, bl, pick(corners));
    put(buf, x + 10, y + 4, br, pick(corners));
    for j in 0..9usize {
        let on = edge >= 5 || j < edge || j >= 9 - edge;
        let on = on && edge > 0;
        put(buf, x + 1 + j as i32, y, h, pick(on));
        put(buf, x + 1 + j as i32, y + 4, h, pick(on));
    }
    let rows = pips(look.face);
    for (r, row) in rows.iter().enumerate() {
        let on = if r == 1 { mid } else { sides };
        put(buf, x, y + 1 + r as i32, v, pick(on));
        put(buf, x + 10, y + 1 + r as i32, v, pick(on));
        put(buf, x + 1, y + 1 + r as i32, row, bold(look.pip));
    }
}

/// Empty placeholder before the first roll of a turn.
pub fn draw_empty(buf: &mut Buffer, x: i32, y: i32, color: Color) {
    let st = fg(color);
    put(buf, x, y, "╭─────────╮", st);
    for r in 1..4 {
        put(buf, x, y + r, "│         │", st);
    }
    put(buf, x, y + 2, "│    ?    │", st);
    put(buf, x, y + 4, "╰─────────╯", st);
}

/// Shrinking frames used when leaving a game (stage 1..=4), like the
/// close animation of the original.
pub fn draw_shrunk(buf: &mut Buffer, x: i32, y: i32, face: u8, stage: u8, color: Color) {
    let st = Style::new().fg(color);
    let rows = pips(face);
    let trim = |s: &str, n: usize| -> String { s.chars().skip(n).take(9 - 2 * n).collect() };
    match stage {
        1 | 2 => {
            let n = stage as usize;
            let inner = 9 - 2 * n;
            let off = n as i32;
            put(buf, x + off, y, &format!("╔{}╗", "═".repeat(inner)), st);
            for r in 0..2 {
                put(buf, x + off, y + 1 + r, "║", st);
                put(buf, x + off + 1, y + 1 + r, &trim(rows[r as usize], n), st);
                put(buf, x + off + inner as i32 + 1, y + 1 + r, "║", st);
            }
            put(buf, x + off, y + 3, &format!("╚{}╝", "═".repeat(inner)), st);
        }
        3 | 4 => {
            let inner = if stage == 3 { 3 } else { 1 };
            let off = (11 - inner as i32 - 2) / 2;
            put(buf, x + off, y + 1, &format!("╔{}╗", "═".repeat(inner)), st);
            put(buf, x + off, y + 2, &format!("╚{}╝", "═".repeat(inner)), st);
        }
        _ => {}
    }
}

/// Brief bright flash when a tumbling die lands.
pub fn land_color(base: Color, t: f32) -> Color {
    mix(theme::GOLD, base, t)
}
