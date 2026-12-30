//! One-line pills that slide in under the header (a row every screen leaves
//! empty), then fade. A new one waits until the last has been readable for a
//! moment.

use super::{put, theme};
use crate::anim::{self, ease_out_cubic, elapsed_ms};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::collections::VecDeque;
use std::time::Instant;

const SHOW_MS: u64 = 5_000;
const FADE_AT_MS: u64 = 4_400;
/// The least a toast shows when another is waiting.
const MIN_MS: u64 = 1_500;

struct Toast {
    text: String,
    color: Color,
    at: Instant,
}

#[derive(Default)]
pub struct Toasts {
    shown: Option<Toast>,
    waiting: VecDeque<(String, Color)>,
}

impl Toasts {
    pub fn push(&mut self, text: impl Into<String>, color: Color, now: Instant) {
        self.waiting.push_back((text.into(), color));
        self.update(now);
    }

    pub fn update(&mut self, now: Instant) {
        let age = self.shown.as_ref().map(|t| elapsed_ms(t.at, now));
        if age.is_none_or(|a| a >= MIN_MS)
            && let Some((text, color)) = self.waiting.pop_front()
        {
            self.shown = Some(Toast { text, color, at: now });
        } else if age.is_some_and(|a| a > SHOW_MS) {
            self.shown = None;
        }
    }

    pub fn render(&self, buf: &mut Buffer, canvas: Rect, now: Instant) {
        let Some(toast) = &self.shown else { return };
        let age = elapsed_ms(toast.at, now);
        let slide = 1.0 - ease_out_cubic(age as f32 / 320.0);
        let fade = age.saturating_sub(FADE_AT_MS) as f32 / (SHOW_MS - FADE_AT_MS) as f32;
        let text = format!("  {}  ", toast.text);
        let w = text.chars().count() as i32;
        let x = canvas.right() as i32 - w - 1 + (slide * (w + 1) as f32) as i32;
        let bg = anim::mix(toast.color, theme::HEADER_BG, fade);
        let style = Style::new().fg(theme::MODAL_BG).bg(bg).add_modifier(Modifier::BOLD);
        put(buf, x, canvas.y as i32 + 1, &text, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn toasts_take_turns() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let text = |t: &Toasts| t.shown.as_ref().map(|s| s.text.clone()).unwrap_or_default();
        let mut t = Toasts::default();
        t.push("one", theme::GOLD, at(0));
        t.push("two", theme::GOLD, at(100));
        assert_eq!(text(&t), "one", "the first is still fresh");
        t.update(at(1_600));
        assert_eq!(text(&t), "two");
        t.update(at(1_600 + SHOW_MS + 1));
        assert!(t.shown.is_none());
    }
}
