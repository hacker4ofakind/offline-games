//! The board: geometry that grows with the terminal, the 40 cells, the
//! pieces, and the effects drawn onto cells (highlights, GO flash, the sweep
//! across a completed set, houses popping in).

use super::{bigtext, bold, clip, contrast, fg, group_color, put, set_bg, theme};
use arcade::anim::{ease_out_back, mix, pulse};
use crate::config::SKINS;
use crate::game::board::{self, BoardKind, Group, Kind, JAIL};
use crate::game::{HUMAN, View};
use crate::match_state::BOT_NAMES;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

/// A piece's look: glyph and colour.
pub fn piece(seat: u8, skin: Option<usize>) -> (&'static str, Color) {
    if seat == HUMAN {
        return match skin.and_then(|i| SKINS.get(i)) {
            Some(&(glyph, _, (r, g, b), _)) => (glyph, Color::Rgb(r, g, b)),
            None => ("●", theme::PLAYER),
        };
    }
    match seat {
        1 => ("▲", theme::AMBER),
        2 => ("◆", theme::JADE),
        _ => ("♥", theme::ROSE),
    }
}

pub fn seat_name(seat: u8) -> &'static str {
    if seat == HUMAN { "You" } else { BOT_NAMES[(seat as usize - 1) % 3] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Bottom,
    Left,
    Top,
    Right,
    Corner,
}

pub fn side(pos: u8) -> Side {
    match pos {
        0 | 10 | 20 | 30 => Side::Corner,
        1..=9 => Side::Bottom,
        11..=19 => Side::Left,
        21..=29 => Side::Top,
        _ => Side::Right,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoardLayout {
    pub x: i32,
    pub y: i32,
    /// Corner width / height, edge cell width (top & bottom rows) and side
    /// cell height (left & right columns).
    pub wc: i32,
    pub hc: i32,
    pub we: i32,
    pub he: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl BoardLayout {
    /// The biggest board that fits `area`, centred in it.
    pub fn fit(area: Rect) -> BoardLayout {
        let (w, h) = (area.width as i32, area.height as i32);
        let he = ((h - 2 - 14) / 9).max(3);
        let hc = ((h - 2 - 9 * he) / 2).max(7);
        let we = ((w - 10 - 26) / 9).max(8);
        let wc = ((w - 10 - 9 * we) / 2).max(13);
        let mut l = BoardLayout {
            x: 0,
            y: 0,
            wc,
            hc,
            we,
            he,
        };
        l.x = area.x as i32 + (w - l.width()).max(0) / 2;
        l.y = area.y as i32 + (h - l.height()).max(0) / 2;
        l
    }

    pub fn width(&self) -> i32 {
        2 * self.wc + 9 * self.we + 10
    }

    pub fn height(&self) -> i32 {
        2 * self.hc + 9 * self.he + 2
    }

    fn right_x(&self) -> i32 {
        self.x + self.wc + 1 + 9 * (self.we + 1)
    }

    fn bottom_y(&self) -> i32 {
        self.y + self.hc + 1 + 9 * self.he + 1
    }

    fn side_y(&self) -> i32 {
        self.y + self.hc + 1
    }

    pub fn cell(&self, pos: u8) -> Cell {
        let p = pos as i32 % 40;
        let (rx, by, sy) = (self.right_x(), self.bottom_y(), self.side_y());
        let (x, y, w, h) = match p {
            0 => (rx, by, self.wc, self.hc),
            1..=9 => (self.x + self.wc + 1 + (9 - p) * (self.we + 1), by, self.we, self.hc),
            10 => (self.x, by, self.wc, self.hc),
            11..=19 => (self.x, sy + (19 - p) * self.he, self.wc, self.he),
            20 => (self.x, self.y, self.wc, self.hc),
            21..=29 => (self.x + self.wc + 1 + (p - 21) * (self.we + 1), self.y, self.we, self.hc),
            30 => (rx, self.y, self.wc, self.hc),
            _ => (rx, sy + (p - 31) * self.he, self.wc, self.he),
        };
        Cell { x, y, w, h }
    }

    /// The middle of a cell.
    pub fn cell_center(&self, pos: u8) -> (i32, i32) {
        let c = self.cell(pos);
        (c.x + c.w / 2, c.y + c.h / 2)
    }

    /// Where a jailed piece sits, behind the bars (first slot).
    pub fn jail_slot(&self) -> (i32, i32) {
        let c = self.cell(JAIL);
        let pad = ((c.h - 7) / 2).max(0);
        (c.x + c.w - 9, c.y + pad + 2)
    }

    /// The open middle of the board.
    pub fn center(&self) -> Rect {
        Rect::new(
            (self.x + self.wc + 1) as u16,
            self.side_y() as u16,
            (9 * (self.we + 1) - 1) as u16,
            (9 * self.he) as u16,
        )
    }
}

/// Everything the board drawing needs for one frame.
pub struct BoardDraw<'a> {
    pub view: &'a View,
    pub board: BoardKind,
    pub skin: Option<usize>,
    /// Per seat: where its piece is drawn, and whether it's mid-hop (lifted).
    pub positions: Vec<(u8, bool)>,
    /// A cell to pick out (selection, landing preview, buy offer).
    pub highlight: Option<(u8, Color)>,
    /// 0..1 strength of the GO flash.
    pub go_flash: f32,
    /// A completed set being swept: group, progress 0..1, colour.
    pub sweep: Option<(Group, f32, Color)>,
    /// Per position: house pop-in progress (1 = settled).
    pub built: [f32; 40],
    /// Same for a hotel being sold back down to houses.
    pub razed: [f32; 40],
    /// Per seat: 0 = visible, 1 = faded out (bankrupt).
    pub fade: Vec<f32>,
    pub t: f32,
    pub show_pot: bool,
    /// A seat drawn elsewhere this frame (flying to jail).
    pub hidden: Option<u8>,
    /// The landing odds overlay: (chance, whether landing there costs).
    pub odds: Option<[(f32, bool); 40]>,
}

fn fill(buf: &mut Buffer, c: Cell, bg: Color) {
    if c.w <= 0 || c.h <= 0 || c.x < 0 || c.y < 0 {
        return;
    }
    super::clear(buf, Rect::new(c.x as u16, c.y as u16, c.w as u16, c.h as u16), Some(bg));
}

fn center_text(buf: &mut Buffer, x: i32, w: i32, y: i32, s: &str, style: Style) {
    let s = clip(s, w.max(0) as usize);
    let len = s.chars().count() as i32;
    put(buf, x + (w - len) / 2, y, &s, style);
}

pub fn draw_board(buf: &mut Buffer, l: &BoardLayout, d: &BoardDraw) {
    let whole = Cell {
        x: l.x,
        y: l.y,
        w: l.width(),
        h: l.height(),
    };
    fill(buf, whole, theme::BOARD_BG);
    let c = l.center();
    fill(
        buf,
        Cell {
            x: c.x as i32,
            y: c.y as i32,
            w: c.width as i32,
            h: c.height as i32,
        },
        theme::CENTER_BG,
    );
    for pos in 0..40u8 {
        draw_cell(buf, l, d, pos);
    }
    draw_pieces(buf, l, d);
}

fn cell_bg(l: &BoardLayout, d: &BoardDraw, pos: u8) -> Color {
    let _ = l;
    let mut bg = match side(pos) {
        Side::Left | Side::Right if pos.is_multiple_of(2) => theme::CELL_BG2,
        _ => theme::CELL_BG,
    };
    if pos == 0 && d.go_flash > 0.0 {
        bg = mix(bg, theme::GOLD, d.go_flash * 0.7);
    }
    if let Some((g, p, color)) = d.sweep
        && let Some(i) = g.members().iter().position(|&m| m == pos)
    {
        let n = g.members().len() as f32;
        let head = p * (n + 1.5) - 0.5;
        let k = (1.0 - (head - i as f32).abs() / 1.2).max(0.0);
        let settle = if p > 0.75 { (p - 0.75) * 4.0 } else { 0.0 };
        bg = mix(bg, color, (k * 0.75).max(0.25 * (1.0 - settle)));
    }
    if let Some(odds) = &d.odds {
        let (chance, costs) = odds[pos as usize];
        if chance > 0.0 {
            let color = if costs { theme::RED } else { theme::GREEN };
            bg = mix(bg, color, 0.15 + (chance / 0.2).min(1.0) * 0.5);
        }
    }
    if let Some((h, color)) = d.highlight
        && h == pos
    {
        bg = mix(bg, color, 0.28 + 0.18 * pulse(d.t, 1.2));
    }
    bg
}

fn draw_cell(buf: &mut Buffer, l: &BoardLayout, d: &BoardDraw, pos: u8) {
    let c = l.cell(pos);
    let bg = cell_bg(l, d, pos);
    fill(buf, c, bg);
    let sp = board::space(pos);
    let s = side(pos);
    if s == Side::Corner {
        draw_corner(buf, c, d, pos, bg);
        return;
    }
    let band = sp.group.filter(|g| g.is_street()).map(group_color);
    let prop = d.view.props[pos as usize];
    let label = d.board.cell_label(pos);
    let money = |n: i64| d.board.money(n);
    // What goes on the "owner" line.
    let owner_line: Option<(String, Style)> = match (sp.kind, prop.owner) {
        (Kind::Street | Kind::Railroad | Kind::Utility, Some(o)) => {
            let (glyph, color) = piece(o, d.skin);
            let fade = d.fade.get(o as usize).copied().unwrap_or(0.0);
            if prop.mortgaged {
                Some((
                    format!("{glyph} mortg."),
                    Style::new().fg(theme::FAINT).add_modifier(Modifier::ITALIC),
                ))
            } else {
                Some((
                    format!("{glyph} {}", seat_name(o)),
                    bold(mix(color, theme::FAINT, fade)),
                ))
            }
        }
        (Kind::Street | Kind::Railroad | Kind::Utility, None) => {
            Some((money(sp.price as i64), fg(theme::DIM)))
        }
        (Kind::Tax(t), _) => Some((format!("Pay {}", money(t as i64)), fg(theme::DIM))),
        _ => None,
    };
    let houses = houses_text(prop.houses);
    let pop = d.built[pos as usize];
    let razed = d.razed[pos as usize];

    match s {
        Side::Bottom | Side::Top => {
            let band_row = if s == Side::Bottom { c.y } else { c.y + c.h - 1 };
            if let Some(b) = band {
                set_bg(buf, c.x, band_row, c.w, b);
            }
            let top = if s == Side::Bottom { c.y + 1 } else { c.y };
            let rows = c.h - 1;
            let pad = ((rows - 6) / 2).max(0);
            let y0 = top + pad;
            match sp.kind {
                Kind::Chance => draw_chance(buf, c.x, c.w, y0, pos),
                Kind::Chest => draw_chest(buf, c.x, c.w, y0),
                _ => {
                    for (i, line) in label.lines().take(3).enumerate() {
                        center_text(buf, c.x, c.w, y0 + i as i32, line, bold(theme::TEXT));
                    }
                    if matches!(sp.kind, Kind::Tax(_)) {
                        let name = d.board.name(pos);
                        for (i, w) in name.split(' ').take(2).enumerate() {
                            center_text(buf, c.x, c.w, y0 + i as i32, &w.to_uppercase(), bold(theme::TEXT));
                        }
                        center_text(buf, c.x, c.w, y0 + 2, "◈", fg(theme::GOLD));
                    }
                }
            }
            match sp.kind {
                Kind::Railroad => center_text(buf, c.x, c.w, y0 + 3, "═╪═╪═", fg(theme::DIM)),
                Kind::Utility => center_text(buf, c.x, c.w, y0 + 3, "≈≈≈", fg(theme::CALM)),
                _ => {
                    // The 4-house slot, and the hotel's column inside it.
                    let x4 = c.x + (c.w - 4) / 2;
                    let k = (c.w - 1) / 2 - (c.w - 4) / 2;
                    if !draw_hotel_anim(buf, x4, k, y0 + 3, prop.houses, pop, razed) {
                        draw_houses(buf, c.x + (c.w - houses.0) / 2, y0 + 3, prop.houses, pop);
                    }
                }
            }
            if let Some((text, style)) = &owner_line {
                center_text(buf, c.x, c.w, y0 + 4, text, *style);
            }
        }
        Side::Left | Side::Right => {
            let (band_x, tx) = if s == Side::Left { (c.x + c.w - 1, c.x) } else { (c.x, c.x + 1) };
            let tw = c.w - 1;
            if let Some(b) = band {
                for row in 0..c.h {
                    set_bg(buf, band_x, c.y + row, 1, b);
                }
            }
            let pad = ((c.h - 3) / 2).max(0);
            let y0 = c.y + pad;
            let icon = |glyph: &str, text: &str| -> String {
                if text.chars().count() + 2 <= tw as usize { format!("{glyph} {text}") } else { text.to_string() }
            };
            let (name, name_style) = match sp.kind {
                Kind::Chance => ("? CHANCE".to_string(), bold(chance_color(pos))),
                Kind::Chest => (icon("▣", "Comm. Chest"), bold(theme::CALM)),
                Kind::Utility => (icon("↯", label), bold(theme::TEXT)),
                Kind::Railroad => (icon("═", label), bold(theme::TEXT)),
                _ => (label.to_string(), bold(theme::TEXT)),
            };
            put(buf, tx, y0, &clip(&name, tw as usize), name_style);
            if let Some((text, style)) = &owner_line {
                put(buf, tx, y0 + 1, &clip(text, (tw - 1 - houses.0).max(1) as usize), *style);
            }
            // Buildings are right-aligned here, so the hotel lands in the slot's last column.
            if !draw_hotel_anim(buf, tx + tw - 4, 3, y0 + 1, prop.houses, pop, razed) {
                draw_houses(buf, tx + tw - houses.0, y0 + 1, prop.houses, pop);
            }
        }
        Side::Corner => {}
    }
}

/// (width, glyphs) of a building row.
fn houses_text(h: u8) -> (i32, String) {
    match h {
        0 => (0, String::new()),
        5 => (1, "■".into()),
        n => (n as i32, "▪".repeat(n as usize)),
    }
}

/// The hotel build/sell animation over a 4-wide slot starting at `x`, where
/// the hotel itself sits `k` columns in (0..=3). Building (`built` < 1 on a
/// hotel) turns 4 houses into the hotel; selling one (`razed` < 1) plays it
/// backwards. When the hotel sits at an edge of the slot, the houses go one
/// at a time towards that edge and the last one becomes the hotel; when it
/// sits inside (centred cells), the houses squeeze to the middle two first.
/// Returns false when no frame applies, so the caller draws the buildings as usual.
pub fn draw_hotel_anim(buf: &mut Buffer, x: i32, k: i32, y: i32, h: u8, built: f32, razed: f32) -> bool {
    // Each frame: the slot's 4 columns, with 'h' for a house and 'H' for the hotel.
    let frames: &[&str] = match k {
        0 => &["hhhh", "hhh ", "hh  ", "h   ", "H   "],
        3 => &["hhhh", " hhh", "  hh", "   h", "   H"],
        1 => &["hhhh", " hh ", " H  "],
        _ => &["hhhh", " hh ", "  H "],
    };
    let n = frames.len();
    let (frame, tint) = if razed < 1.0 {
        // Backwards from the hotel; the actual houses take over for the last frame.
        let i = (razed * (n - 1) as f32) as usize;
        if i >= n - 1 {
            return false;
        }
        (frames[n - 1 - i], 1.0)
    } else if h == 5 && built < 1.0 {
        // One extra beat at the end for the usual hotel pop.
        let f = built * (n + 1) as f32;
        let i = f as usize;
        if i >= n {
            return false;
        }
        (frames[i], f - (n - 1) as f32)
    } else {
        return false;
    };
    for (i, ch) in frame.chars().enumerate() {
        let (glyph, style) = match ch {
            'h' => ("▪", bold(theme::HOUSE)),
            'H' => ("■", bold(mix(Color::Rgb(255, 255, 255), theme::HOTEL, tint))),
            _ => (" ", Style::default()),
        };
        put(buf, x + i as i32, y, glyph, style);
    }
    true
}

fn draw_houses(buf: &mut Buffer, x: i32, y: i32, h: u8, pop: f32) {
    if h == 0 {
        return;
    }
    let popping = pop < 1.0;
    if h == 5 {
        let color = if popping { mix(Color::Rgb(255, 255, 255), theme::HOTEL, ease_out_back(pop)) } else { theme::HOTEL };
        put(buf, x, y, "■", bold(color));
        if popping && pop < 0.6 {
            put(buf, x + 1, y, "✦", bold(theme::GOLD));
        }
        return;
    }
    for i in 0..h as i32 {
        let newest = i == h as i32 - 1;
        let (glyph, color) = if newest && popping {
            let g = if pop < 0.35 { "▫" } else { "▪" };
            (g, mix(Color::Rgb(255, 255, 255), theme::HOUSE, pop))
        } else {
            ("▪", theme::HOUSE)
        };
        put(buf, x + i, y, glyph, bold(color));
    }
    if popping && pop < 0.6 {
        put(buf, x + h as i32, y, "✦", bold(theme::GOLD));
    }
}

fn chance_color(pos: u8) -> Color {
    match pos {
        7 => Color::Rgb(236, 92, 70),
        22 => Color::Rgb(90, 156, 244),
        _ => Color::Rgb(244, 172, 44),
    }
}

fn draw_chance(buf: &mut Buffer, x: i32, w: i32, y: i32, pos: u8) {
    let col = chance_color(pos);
    center_text(buf, x, w, y, "CHANCE", bold(theme::TEXT));
    center_text(buf, x, w, y + 1, "▄▀▀▄", bold(col));
    center_text(buf, x, w, y + 2, "  ▄▀", bold(col));
    center_text(buf, x, w, y + 3, "  ▄ ", bold(col));
}

fn draw_chest(buf: &mut Buffer, x: i32, w: i32, y: i32) {
    center_text(buf, x, w, y, "COMMUN.", bold(theme::TEXT));
    center_text(buf, x, w, y + 1, "CHEST", bold(theme::TEXT));
    center_text(buf, x, w, y + 2, "╭━━╮", fg(theme::CALM));
    center_text(buf, x, w, y + 3, "┣▪▪┫", fg(theme::CALM));
}

fn draw_corner(buf: &mut Buffer, c: Cell, d: &BoardDraw, pos: u8, bg: Color) {
    let pad = ((c.h - 7) / 2).max(0);
    let y = c.y + pad;
    let money = |n: i64| d.board.money(n);
    match pos {
        0 => {
            center_text(
                buf,
                c.x,
                c.w,
                y,
                &format!("COLLECT {}", money(crate::config::GO_SALARY)),
                bold(mix(theme::GOLD, theme::DIM, 0.3)),
            );
            let gx = c.x + (c.w - bigtext::width("GO")) / 2;
            let flash = d.go_flash;
            bigtext::draw(buf, gx, y + 1, "GO", |_, _| mix(theme::LOGO_RED, theme::GOLD, flash));
        }
        10 => {
            let bx = c.x + c.w - 10;
            put(buf, bx, y, "╔════════╗", fg(theme::DIM));
            put(buf, bx, y + 1, "║IN  JAIL║", bold(Color::Rgb(250, 140, 60)));
            put(buf, bx, y + 1, "║", fg(theme::DIM));
            put(buf, bx + 9, y + 1, "║", fg(theme::DIM));
            put(buf, bx, y + 2, "║ │ │ │ │║", fg(theme::FAINT));
            put(buf, bx + 9, y + 2, "║", fg(theme::DIM));
            put(buf, bx, y + 2, "║", fg(theme::DIM));
            put(buf, bx, y + 3, "╚════════╝", fg(theme::DIM));
            center_text(buf, c.x, c.w, y + 4, "JUST VISITING", bold(theme::TEXT));
        }
        20 => {
            center_text(buf, c.x, c.w, y, "FREE", bold(theme::TEXT));
            center_text(buf, c.x, c.w, y + 1, "PARKING", bold(theme::TEXT));
            center_text(buf, c.x, c.w, y + 2, "▄█▀▀█▄", fg(theme::CALM));
            center_text(buf, c.x, c.w, y + 3, "▀◉▀▀◉▀", fg(theme::DIM));
            if d.show_pot {
                let glow = if d.view.pot > 0 { mix(theme::GOLD, theme::TEXT, 0.3 * pulse(d.t, 2.0)) } else { theme::FAINT };
                center_text(buf, c.x, c.w, y + 4, &format!("Pot {}", money(d.view.pot)), bold(glow));
            }
        }
        _ => {
            // Diagonal like the officer's arm: "GO TO" top-left, "JAIL" bottom-right.
            let x = c.x + (c.w - OFFICER_W) / 2;
            draw_pixels(buf, x, y, &OFFICER, officer_color, bg);
            put(buf, x, y, "GO TO", bold(theme::TEXT));
            put(buf, x + OFFICER_W - 4, y + 5, "JAIL", bold(theme::TEXT));
        }
    }
}

const OFFICER_W: i32 = 13;

/// A police officer in profile, pointing down-left at Jail.
/// Each text row is two pixel rows (half blocks). The top-left and
/// bottom-right stay clear for "GO TO" and "JAIL".
const OFFICER: [&str; 12] = [
    ".......BBBB..",
    "......BBBBBB.",
    "......BGBBBBB",
    "....KKKKKKKK.",
    "......SSSSS..",
    "......SESSS..",
    ".....SSSSSS..",
    "......SSSSS..",
    "....BBBBBBBBB",
    "..SSWB.BBBBBB",
    ".SSS.........",
    "S............",
];

fn officer_color(p: u8) -> Option<Color> {
    Some(match p {
        b'B' => Color::Rgb(56, 98, 200),
        b'K' => Color::Rgb(28, 42, 104),
        b'G' => theme::GOLD,
        b'S' => Color::Rgb(240, 196, 150),
        b'E' => Color::Rgb(30, 30, 40),
        b'W' => Color::Rgb(235, 235, 240),
        _ => return None,
    })
}

/// Draws pixel art two pixel rows per text row with half blocks.
fn draw_pixels(buf: &mut Buffer, x: i32, y: i32, rows: &[&str], color: fn(u8) -> Option<Color>, bg: Color) {
    for (r, pair) in rows.chunks(2).enumerate() {
        let top = pair[0].as_bytes();
        let bottom = pair.get(1).map_or(&[][..], |s| s.as_bytes());
        for i in 0..top.len().max(bottom.len()) {
            let t = top.get(i).copied().and_then(color);
            let b = bottom.get(i).copied().and_then(color);
            let (glyph, style) = match (t, b) {
                (None, None) => continue,
                (Some(t), None) => ("▀", fg(t).bg(bg)),
                (None, Some(b)) => ("▄", fg(b).bg(bg)),
                (Some(t), Some(b)) if t == b => ("█", fg(t).bg(bg)),
                (Some(t), Some(b)) => ("▀", fg(t).bg(b)),
            };
            put(buf, x + i as i32, y + r as i32, glyph, style);
        }
    }
}

fn draw_pieces(buf: &mut Buffer, l: &BoardLayout, d: &BoardDraw) {
    let mut at: Vec<Vec<(u8, bool)>> = vec![Vec::new(); 40];
    let mut jailed: Vec<u8> = Vec::new();
    for (seat, &(pos, lifted)) in d.positions.iter().enumerate() {
        let seat = seat as u8;
        let pl = &d.view.players[seat as usize];
        let fade = d.fade.get(seat as usize).copied().unwrap_or(0.0);
        if fade >= 1.0 || d.hidden == Some(seat) {
            continue;
        }
        if pl.in_jail && pos == JAIL && !lifted {
            jailed.push(seat);
        } else {
            at[pos as usize].push((seat, lifted));
        }
    }
    let style_for = |seat: u8, bg: Color| -> Style {
        let (_, color) = piece(seat, d.skin);
        let fade = d.fade.get(seat as usize).copied().unwrap_or(0.0);
        bold(mix(color, bg, fade)).bg(bg)
    };
    for pos in 0..40u8 {
        if at[pos as usize].is_empty() {
            continue;
        }
        let c = l.cell(pos);
        let bg = cell_bg(l, d, pos);
        let n = at[pos as usize].len() as i32;
        let (row, x0, w) = match side(pos) {
            Side::Bottom | Side::Top => {
                let top = if side(pos) == Side::Bottom { c.y + 1 } else { c.y };
                let pad = ((c.h - 1 - 6) / 2).max(0);
                (top + pad + 5, c.x, c.w)
            }
            Side::Left => (c.y + ((c.h - 3) / 2).max(0) + 2, c.x, c.w - 1),
            Side::Right => (c.y + ((c.h - 3) / 2).max(0) + 2, c.x + 1, c.w - 1),
            Side::Corner => {
                let pad = ((c.h - 7) / 2).max(0);
                let r = if pos == JAIL { c.y + pad + 5 } else { c.y + pad + 6 };
                let r = if pos == 20 { c.y + pad + 5 } else { r };
                (r.min(c.y + c.h - 1), c.x, c.w)
            }
        };
        let gap = if 2 * n - 1 <= w { 2 } else { 1 };
        let span = (n - 1) * gap + 1;
        let mut x = x0 + (w - span) / 2;
        for &(seat, lifted) in &at[pos as usize] {
            let (glyph, _) = piece(seat, d.skin);
            let y = if lifted { row - 1 } else { row };
            put(buf, x, y, glyph, style_for(seat, bg));
            x += gap;
        }
    }
    if !jailed.is_empty() {
        let c = l.cell(JAIL);
        let pad = ((c.h - 7) / 2).max(0);
        let bx = c.x + c.w - 10;
        let bg = cell_bg(l, d, JAIL);
        for (i, &seat) in jailed.iter().enumerate() {
            let (glyph, _) = piece(seat, d.skin);
            put(buf, bx + 1 + 2 * i as i32, c.y + pad + 2, glyph, style_for(seat, bg));
        }
    }
}

/// Text colour that reads on a group colour band.
pub fn on_band(g: Group) -> Color {
    contrast(group_color(g))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fits_and_cells_dont_overlap() {
        for (w, h) in [(108u16, 44u16), (140, 60), (200, 80)] {
            let l = BoardLayout::fit(Rect::new(0, 0, w, h));
            assert!(l.width() <= w as i32 && l.height() <= h as i32, "{w}x{h}");
            let mut seen = std::collections::HashSet::new();
            for pos in 0..40 {
                let c = l.cell(pos);
                for y in c.y..c.y + c.h {
                    for x in c.x..c.x + c.w {
                        assert!(seen.insert((x, y)), "overlap at {pos}");
                        assert!(x >= 0 && y >= 0 && x < w as i32 && y < h as i32);
                    }
                }
            }
            let cen = l.center();
            for y in cen.y..cen.bottom() {
                for x in cen.x..cen.right() {
                    assert!(!seen.contains(&(x as i32, y as i32)));
                }
            }
        }
        let l = BoardLayout::fit(Rect::new(0, 1, 108, 44));
        assert_eq!((l.wc, l.we, l.hc, l.he), (13, 8, 7, 3));
    }
}
