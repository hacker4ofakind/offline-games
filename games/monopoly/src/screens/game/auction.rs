//! The auction: bidders, the current bid, and your bid box.

use crate::app::Services;
use crate::game::{Action, Auction, HUMAN};
use crate::match_state::Match;
use crate::ui::board::{piece, seat_name};
use crate::ui::deed::{DEED_H, DEED_W, draw_deed};
use crate::ui::{bold, fg, put, theme};
use arcade::anim::{mix, pulse};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

/// Your keys while it's your bid. `bid` is the amount in the box.
pub fn key(k: KeyEvent, bid: &mut i64, a: &Auction, cash: i64) -> Option<Action> {
    let min = a.high + 1;
    let legal = |b: i64| b.clamp(min.min(cash.max(1)), cash.max(min));
    // Typing and Backspace may leave a partial number below the minimum;
    // stepping and bidding bring it back into the legal range.
    match k.code {
        KeyCode::Up | KeyCode::Char('+' | '=') => *bid = legal(*bid + 10),
        KeyCode::Down | KeyCode::Char('-') => *bid = legal(*bid - 10),
        KeyCode::PageUp | KeyCode::Right => *bid = legal(*bid + 100),
        KeyCode::PageDown | KeyCode::Left => *bid = legal(*bid - 100),
        KeyCode::Char(c @ '0'..='9') => {
            let d = c as i64 - '0' as i64;
            *bid = (if *bid >= 100_000 { d } else { *bid * 10 + d }).min(cash.max(min));
        }
        KeyCode::Backspace => *bid /= 10,
        KeyCode::Enter | KeyCode::Char(' ') => {
            *bid = legal(*bid);
            return Some(Action::Bid(*bid));
        }
        KeyCode::Char('n' | 'N' | 'x' | 'X') => return Some(Action::Pass),
        _ => {}
    }
    None
}

pub fn render(buf: &mut Buffer, area: Rect, m: &Match, s: &Services, a: &Auction, bid: i64, idle: bool) {
    let b = s.save.settings.board;
    let skin = s.save.profile.skin;
    let total_w = DEED_W as i32 + 4 + 36;
    let x = area.x as i32 + (area.width as i32 - total_w) / 2;
    let y = area.y as i32 + (area.height as i32 - DEED_H as i32) / 2;
    draw_deed(buf, x, y, a.pos, b, &m.game.view(), skin);
    let tx = x + DEED_W as i32 + 4;
    let bg = theme::CENTER_BG;
    let glow = mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.2));
    put(buf, tx, y, "AUCTION", bold(glow).bg(bg));
    let high = match a.leader {
        Some(l) => format!("Top bid {} by {}", b.money(a.high), seat_name(l)),
        None => "No bids yet".into(),
    };
    put(buf, tx, y + 2, &high, bold(theme::TEXT).bg(bg));
    // Everyone still in, the one to bid marked.
    let mut row = y + 4;
    for p in m.game.alive() {
        let (glyph, color) = piece(p, skin);
        let in_ = a.bidders.contains(&p);
        let turn = a.bidders.get(a.turn) == Some(&p);
        let mark = if turn { "▶" } else { " " };
        let status = if !in_ {
            "out".to_string()
        } else if a.leader == Some(p) {
            "leading".to_string()
        } else {
            "in".to_string()
        };
        let col = if in_ { color } else { theme::FAINT };
        put(buf, tx, row, mark, bold(theme::GOLD).bg(bg));
        put(buf, tx + 2, row, &format!("{glyph} {:<6}", seat_name(p)), bold(col).bg(bg));
        put(buf, tx + 12, row, &status, fg(if in_ { theme::DIM } else { theme::FAINT }).bg(bg));
        put(buf, tx + 22, row, &b.money(m.game.players[p as usize].cash), fg(theme::DIM).bg(bg));
        row += 1;
    }
    let my_turn = idle && a.bidders.get(a.turn) == Some(&HUMAN);
    if my_turn {
        put(buf, tx, row + 1, "Your bid:", fg(theme::TEXT).bg(bg));
        put(buf, tx + 10, row + 1, &format!("[ {} ]", b.money(bid)), bold(glow).bg(bg));
        put(buf, tx, row + 3, "↑↓ ±10  ←→ ±100  0-9 ⌫ type", fg(theme::DIM).bg(bg));
        put(buf, tx, row + 4, "Enter bid   N drop out", fg(theme::DIM).bg(bg));
        put(buf, tx, row + 5, "P mortgage   T trade", fg(theme::DIM).bg(bg));
    } else if a.bidders.contains(&HUMAN) {
        put(buf, tx, row + 1, "Waiting for the others ...", fg(theme::DIM).bg(bg));
    } else {
        put(buf, tx, row + 1, "You're out of this one.", fg(theme::DIM).bg(bg));
    }
}
