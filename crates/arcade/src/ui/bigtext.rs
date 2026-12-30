//! A 5-row block font for titles, banners and countdown clocks.

use super::put;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Style};

fn glyph(ch: char) -> &'static [&'static str; 5] {
    match ch.to_ascii_uppercase() {
        'A' => &[" ███ ", "█   █", "█████", "█   █", "█   █"],
        'C' => &[" ████", "█    ", "█    ", "█    ", " ████"],
        'D' => &["████ ", "█   █", "█   █", "█   █", "████ "],
        'B' => &["████ ", "█   █", "████ ", "█   █", "████ "],
        'E' => &["█████", "█    ", "████ ", "█    ", "█████"],
        'F' => &["█████", "█    ", "████ ", "█    ", "█    "],
        'G' => &[" ████", "█    ", "█  ██", "█   █", " ████"],
        'H' => &["█   █", "█   █", "█████", "█   █", "█   █"],
        'I' => &["███", " █ ", " █ ", " █ ", "███"],
        'J' => &["  ███", "   █ ", "   █ ", "█  █ ", " ██  "],
        'K' => &["█   █", "█  █ ", "███  ", "█  █ ", "█   █"],
        'L' => &["█    ", "█    ", "█    ", "█    ", "█████"],
        'M' => &["█   █", "██ ██", "█ █ █", "█   █", "█   █"],
        'N' => &["█   █", "██  █", "█ █ █", "█  ██", "█   █"],
        'O' => &[" ███ ", "█   █", "█   █", "█   █", " ███ "],
        'P' => &["████ ", "█   █", "████ ", "█    ", "█    "],
        'Q' => &[" ███ ", "█   █", "█ █ █", "█  █ ", " ██ █"],
        'R' => &["████ ", "█   █", "████ ", "█  █ ", "█   █"],
        'S' => &[" ████", "█    ", " ███ ", "    █", "████ "],
        'T' => &["█████", "  █  ", "  █  ", "  █  ", "  █  "],
        'U' => &["█   █", "█   █", "█   █", "█   █", " ███ "],
        'V' => &["█   █", "█   █", "█   █", " █ █ ", "  █  "],
        'W' => &["█   █", "█   █", "█ █ █", "██ ██", "█   █"],
        'X' => &["█   █", " █ █ ", "  █  ", " █ █ ", "█   █"],
        'Y' => &["█   █", " █ █ ", "  █  ", "  █  ", "  █  "],
        'Z' => &["█████", "   █ ", "  █  ", " █   ", "█████"],
        '0' => &[" ███ ", "█  ██", "█ █ █", "██  █", " ███ "],
        '1' => &["  █  ", " ██  ", "  █  ", "  █  ", " ███ "],
        '2' => &[" ███ ", "█   █", "  ██ ", " █   ", "█████"],
        '3' => &["████ ", "    █", " ███ ", "    █", "████ "],
        '4' => &["█   █", "█   █", "█████", "    █", "    █"],
        '5' => &["█████", "█    ", "████ ", "    █", "████ "],
        '6' => &[" ███ ", "█    ", "████ ", "█   █", " ███ "],
        '7' => &["█████", "    █", "   █ ", "  █  ", "  █  "],
        '8' => &[" ███ ", "█   █", " ███ ", "█   █", " ███ "],
        '9' => &[" ███ ", "█   █", " ████", "    █", " ███ "],
        ':' => &[" ", "█", " ", "█", " "],
        '!' => &["█", "█", "█", " ", "█"],
        '+' => &["     ", "  █  ", " ███ ", "  █  ", "     "],
        _ => &["   ", "   ", "   ", "   ", "   "],
    }
}

pub fn width(text: &str) -> i32 {
    let n = text.chars().count() as i32;
    text.chars()
        .map(|c| glyph(c)[0].chars().count() as i32)
        .sum::<i32>()
        + (n - 1).max(0)
}

/// Draws `text` with its top-left at (x, y). `color(col, row)` picks each
/// block's colour, `col` being the absolute column within the text.
pub fn draw(buf: &mut Buffer, x: i32, y: i32, text: &str, color: impl Fn(i32, i32) -> Color) {
    let mut cx = 0;
    for ch in text.chars() {
        let g = glyph(ch);
        let w = g[0].chars().count() as i32;
        for (row, line) in g.iter().enumerate() {
            for (i, c) in line.chars().enumerate() {
                if c != ' ' {
                    let col = cx + i as i32;
                    put(
                        buf,
                        x + col,
                        y + row as i32,
                        "█",
                        Style::new().fg(color(col, row as i32)),
                    );
                }
            }
        }
        cx += w + 1;
    }
}

/// Draws with a one-cell drop shadow.
pub fn draw_shadowed(
    buf: &mut Buffer,
    x: i32,
    y: i32,
    text: &str,
    shadow: Color,
    color: impl Fn(i32, i32) -> Color,
) {
    draw(buf, x + 1, y + 1, text, |_, _| shadow);
    draw(buf, x, y, text, color);
}
