//! Drawing primitives on top of ratatui's `Buffer`. Screens draw directly
//! into cells with these, which keeps pixel-exact control for animations.

pub mod bigtext;
pub mod dice;

use crate::anim::mix;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

pub const CANVAS_W: u16 = 100;
pub const CANVAS_H: u16 = 30;

pub mod theme {
    use ratatui::style::Color;
    pub const TEXT: Color = Color::Rgb(226, 229, 238);
    pub const DIM: Color = Color::Rgb(128, 134, 152);
    pub const FAINT: Color = Color::Rgb(74, 79, 94);
    pub const TRACK: Color = Color::Rgb(44, 48, 62);
    pub const PANEL: Color = Color::Rgb(78, 86, 110);
    pub const HEADER_BG: Color = Color::Rgb(28, 31, 44);
    pub const HILITE_BG: Color = Color::Rgb(38, 50, 78);
    pub const MODAL_BG: Color = Color::Rgb(22, 24, 34);
    pub const GOLD: Color = Color::Rgb(255, 198, 66);
    pub const GREEN: Color = Color::Rgb(88, 222, 132);
    pub const RED: Color = Color::Rgb(242, 98, 98);
    pub const PLAYER: Color = Color::Rgb(92, 192, 255);
    pub const BOT: Color = Color::Rgb(255, 142, 92);
    pub const ACCENT: Color = Color::Rgb(182, 142, 255);
    pub const CALM: Color = Color::Rgb(120, 170, 220);
    pub const DIE: Color = Color::Rgb(232, 232, 240);
}

pub fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

pub fn bold(c: Color) -> Style {
    Style::new().fg(c).add_modifier(Modifier::BOLD)
}

/// Writes a string at (x, y), clipping anything outside the buffer. All
/// glyphs used by the game are single-width.
pub fn put(buf: &mut Buffer, x: i32, y: i32, s: &str, style: Style) {
    let a = buf.area;
    if y < a.y as i32 || y >= a.bottom() as i32 {
        return;
    }
    for (i, ch) in s.chars().enumerate() {
        let cx = x + i as i32;
        if cx >= a.x as i32
            && cx < a.right() as i32
            && let Some(cell) = buf.cell_mut((cx as u16, y as u16))
        {
            cell.set_char(ch).set_style(style);
        }
    }
}

/// Like `put`, but with a colour per character.
pub fn put_colored(
    buf: &mut Buffer,
    x: i32,
    y: i32,
    s: &str,
    color: impl Fn(usize) -> Color,
    modifier: Modifier,
) {
    for (i, ch) in s.chars().enumerate() {
        let mut tmp = [0u8; 4];
        put(
            buf,
            x + i as i32,
            y,
            ch.encode_utf8(&mut tmp),
            Style::new().fg(color(i)).add_modifier(modifier),
        );
    }
}

pub fn put_centered(buf: &mut Buffer, area: Rect, y: i32, s: &str, style: Style) {
    let x = area.x as i32 + (area.width as i32 - s.chars().count() as i32) / 2;
    put(buf, x, y, s, style);
}

pub fn put_right(buf: &mut Buffer, right_x: i32, y: i32, s: &str, style: Style) {
    put(buf, right_x - s.chars().count() as i32 + 1, y, s, style);
}

pub fn set_bg(buf: &mut Buffer, x: i32, y: i32, w: i32, bg: Color) {
    let a = buf.area;
    if y < a.y as i32 || y >= a.bottom() as i32 {
        return;
    }
    for cx in x.max(a.x as i32)..(x + w).min(a.right() as i32) {
        if let Some(cell) = buf.cell_mut((cx as u16, y as u16)) {
            cell.set_bg(bg);
        }
    }
}

/// Blanks a rectangle (and optionally paints its background).
pub fn clear(buf: &mut Buffer, r: Rect, bg: Option<Color>) {
    let r = r.intersection(buf.area);
    for y in r.top()..r.bottom() {
        for x in r.left()..r.right() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.reset();
                if let Some(bg) = bg {
                    cell.set_bg(bg);
                }
            }
        }
    }
}

/// Rounded panel with an optional title, interior cleared.
pub fn panel(
    buf: &mut Buffer,
    r: Rect,
    border: Color,
    title: Option<(&str, Color)>,
    bg: Option<Color>,
) {
    clear(buf, r, bg);
    let (x0, y0) = (r.x as i32, r.y as i32);
    let (x1, y1) = (r.right() as i32 - 1, r.bottom() as i32 - 1);
    let st = Style::new().fg(border);
    let horiz: String = "─".repeat(r.width.saturating_sub(2) as usize);
    put(buf, x0, y0, &format!("╭{horiz}╮"), st);
    put(buf, x0, y1, &format!("╰{horiz}╯"), st);
    for y in y0 + 1..y1 {
        put(buf, x0, y, "│", st);
        put(buf, x1, y, "│", st);
    }
    if let Some((t, c)) = title {
        put(buf, x0 + 2, y0, &format!(" {t} "), bold(c));
    }
}

/// Smooth progress bar with 1/8-cell precision and a colour gradient.
pub fn bar(buf: &mut Buffer, x: i32, y: i32, width: u16, frac: f32, from: Color, to: Color) {
    const PARTIAL: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];
    let frac = frac.clamp(0.0, 1.0);
    let eighths = (frac * width as f32 * 8.0).round() as u32;
    for i in 0..width as u32 {
        let color = mix(
            from,
            to,
            if width > 1 {
                i as f32 / (width - 1) as f32
            } else {
                1.0
            },
        );
        let filled = eighths.saturating_sub(i * 8).min(8);
        let (ch, style) = match filled {
            8 => ('█', Style::new().fg(color)),
            0 => ('█', Style::new().fg(theme::TRACK)),
            n => (PARTIAL[n as usize], Style::new().fg(color).bg(theme::TRACK)),
        };
        let mut tmp = [0u8; 4];
        put(buf, x + i as i32, y, ch.encode_utf8(&mut tmp), style);
    }
}

/// Centres a `w` x `h` rectangle inside `area`.
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

pub fn fmt_mmss(ms: u64) -> String {
    let secs = ms.div_ceil(1000);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// "5 min" style, rounding down (how far you are *into* something).
pub fn fmt_min_floor(ms: u64) -> String {
    format!("{} min", ms / 60_000)
}

/// Key-hint footer: segments alternate key / description.
pub fn hints(buf: &mut Buffer, area: Rect, y: i32, items: &[(&str, &str)]) {
    let total: usize = items
        .iter()
        .map(|(k, d)| k.chars().count() + d.chars().count() + 4)
        .sum();
    let mut x = area.x as i32 + (area.width as i32 - total as i32 + 3) / 2;
    for (i, (k, d)) in items.iter().enumerate() {
        put(buf, x, y, k, bold(theme::TEXT));
        x += k.chars().count() as i32 + 1;
        put(buf, x, y, d, fg(theme::DIM));
        x += d.chars().count() as i32;
        if i + 1 < items.len() {
            put(buf, x + 1, y, "·", fg(theme::FAINT));
            x += 3;
        }
    }
}
