//! The main-menu list. Its last entry is always the way out, and during a
//! break the only one that works.

use super::{bold, fg, put, set_bg, theme};
use crate::anim::{self, elapsed_ms, pulse};
use crate::app::{Game, Services};
use crate::sound::sfx;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use std::time::Instant;

const CLOSE_MS: u64 = 520;

pub struct MenuList {
    selected: usize,
    moved_at: Instant,
    closing: Option<Instant>,
}

impl MenuList {
    /// `len` entries, the way out included.
    pub fn new<G: Game>(len: usize, s: &Services<G>) -> Self {
        MenuList { selected: if s.on_break() { len - 1 } else { 0 }, moved_at: s.now, closing: None }
    }

    /// Returns true once the closing animation has finished: time to quit.
    pub fn update<G: Game>(&mut self, len: usize, s: &Services<G>) -> bool {
        self.selected = if s.on_break() { len - 1 } else { self.selected.min(len - 1) };
        self.closing.is_some_and(|at| elapsed_ms(at, s.now) > CLOSE_MS)
    }

    /// 0..=1 through the closing animation.
    pub fn closing<G: Game>(&self, s: &Services<G>) -> Option<f32> {
        self.closing.map(|at| anim::progress(at, s.now, CLOSE_MS - 20))
    }

    /// The entry that was chosen, if any. The way out is handled here.
    pub fn key<G: Game>(&mut self, k: KeyEvent, len: usize, s: &mut Services<G>) -> Option<usize> {
        if self.closing.is_some() {
            return None;
        }
        let step = match k.code {
            KeyCode::Up | KeyCode::Char('k') => len - 1,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => 1,
            KeyCode::Enter | KeyCode::Char(' ') => {
                if s.on_break() {
                    self.selected = len - 1;
                }
                s.play(sfx::CLICK);
                if self.selected == len - 1 {
                    s.persist();
                    self.closing = Some(s.now);
                    return None;
                }
                return Some(self.selected);
            }
            _ => return None,
        };
        if !s.on_break() {
            self.selected = (self.selected + step) % len;
            self.moved_at = s.now;
        }
        None
    }

    /// Draws the entries `width` wide, centred in `c`, from row `y` down.
    pub fn render<G: Game>(&self, buf: &mut Buffer, c: Rect, y: i32, width: i32, labels: &[String], s: &Services<G>) {
        let x = c.x as i32 + (c.width as i32 - width) / 2;
        for (i, label) in labels.iter().enumerate() {
            let y = y + i as i32;
            let sel = i == self.selected;
            if sel {
                let grow = anim::ease_out_cubic(anim::progress(self.moved_at, s.now, 180));
                let w = (width as f32 * (0.4 + 0.6 * grow)) as i32;
                set_bg(buf, x + (width - w) / 2, y, w, theme::HILITE_BG);
                let bob = (pulse(s.t(), 1.2) * 1.5) as i32;
                put(buf, x + 2 + bob, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
            }
            let style = if s.on_break() && i + 1 < labels.len() {
                Style::new().fg(theme::FAINT).add_modifier(Modifier::CROSSED_OUT)
            } else if sel {
                bold(theme::TEXT)
            } else {
                fg(theme::DIM)
            };
            put(buf, x + 6, y, label, style);
        }
    }
}
