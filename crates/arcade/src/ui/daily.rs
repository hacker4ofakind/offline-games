//! Today's daily challenge: the twist, the attempts, the latest result with
//! Complete or Try again, the streak, and the last two weeks. The game says
//! what the twist and results read like, and starts its own matches.

use super::{bold, fg, hints, panel, put, put_centered, put_right, theme, wrap};
use crate::anim::{mix, pulse};
use crate::app::{Game, Services, render_status_strip};
use crate::daily::{self, DailyState, Outcome};
use chrono::Datelike;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

const ARMED_MS: u128 = 4_000;

pub struct DailyScreen {
    /// `R` pressed once over a result it would cancel.
    retry_armed: Option<Instant>,
}

/// What a key asked the game to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DailyAction {
    Nothing,
    Back,
    /// Carry on with the unfinished attempt.
    Continue,
    /// Start the next attempt.
    Start,
    Complete,
}

/// The game's own words.
pub struct DailyText {
    pub twist: &'static str,
    pub about: String,
    pub rules: String,
    pub tomorrow: &'static str,
    /// "round 4 of 20", while an attempt is in progress.
    pub in_progress: Option<String>,
    /// How the latest finished attempt went.
    pub result: Option<String>,
    /// (completed, won) over all time.
    pub totals: (u32, u32),
}

impl DailyScreen {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        DailyScreen { retry_armed: None }
    }

    pub fn key<R: Outcome>(&mut self, k: KeyEvent, d: &DailyState<R>, in_progress: bool, now: Instant) -> DailyAction {
        let armed = self.retry_armed.take().is_some_and(|at| now.duration_since(at).as_millis() < ARMED_MS);
        match k.code {
            KeyCode::Esc | KeyCode::Backspace => DailyAction::Back,
            KeyCode::Enter | KeyCode::Char(' ') if in_progress => DailyAction::Continue,
            KeyCode::Enter | KeyCode::Char(' ') if d.attempts == 0 && !d.completed => DailyAction::Start,
            KeyCode::Char('c' | 'C') if d.result.is_some() && !d.completed => DailyAction::Complete,
            KeyCode::Char('r' | 'R') if d.result.is_some() && d.can_retry() => {
                if armed {
                    return DailyAction::Start;
                }
                self.retry_armed = Some(now);
                DailyAction::Nothing
            }
            _ => DailyAction::Nothing,
        }
    }

    pub fn render<G: Game, R: Outcome>(
        &self,
        buf: &mut Buffer,
        c: Rect,
        s: &Services<G>,
        d: &DailyState<R>,
        text: &DailyText,
    ) {
        render_status_strip(buf, c, c.y as i32, s, "Daily challenge");
        let w = 96u16.min(c.width - 4);
        let x0 = c.x + (c.width - w) / 2;
        let top = c.y + 3 + ((c.height as i32 - 40) / 2).max(0) as u16;

        // Today.
        let title = format!("{}  ·  {}", daily::date(d.day).format("%A %-d %B"), text.twist);
        let r = Rect::new(x0, top, w, 9);
        panel(buf, r, theme::GOLD, Some((&title, theme::GOLD)), None);
        let (x, y) = (r.x as i32 + 3, r.y as i32 + 2);
        for (i, line) in wrap(&text.about, w as usize - 6).iter().enumerate().take(2) {
            put(buf, x, y + i as i32, line, bold(theme::TEXT));
        }
        put(buf, x, y + 3, &text.rules, fg(theme::DIM));
        let mut tries = String::from("Attempts ");
        for i in 0..R::ATTEMPTS {
            tries.push_str(if i < d.attempts { "● " } else { "○ " });
        }
        put(buf, x, y + 5, &tries, fg(theme::ACCENT));
        let streak = if d.completed { d.streak } else { d.streak_if_completed().saturating_sub(1) };
        put_right(
            buf,
            r.right() as i32 - 4,
            y + 5,
            &format!("Streak: {streak} day{}", if streak == 1 { "" } else { "s" }),
            bold(theme::GOLD),
        );

        // Where today stands, and what you can do.
        let r2 = Rect::new(x0, top + 10, w, 8);
        panel(buf, r2, theme::PANEL, Some(("TODAY", theme::TEXT)), None);
        let (x, y) = (r2.x as i32 + 3, r2.y as i32 + 2);
        let mut keys: Vec<(&str, &str)> = Vec::new();
        if d.completed {
            let paid = d.history.last().filter(|h| h.day == d.day).map_or(0, |h| h.tokens);
            let line = format!("Done for today: +{paid} tokens. Come back tomorrow for {}.", text.tomorrow);
            put(buf, x, y, &line, bold(theme::GREEN));
        } else if let Some(at) = &text.in_progress {
            put(buf, x, y, &format!("Attempt {} is in progress, {at}.", d.attempts), fg(theme::TEXT));
            keys.push(("Enter", "continue"));
        } else if let (Some(res), Some(how)) = (&d.result, &text.result) {
            put(buf, x, y, &format!("Attempt {}: {how}", d.attempts), fg(theme::TEXT));
            let total = res.tokens() + d.streak_bonus();
            let pays =
                format!("Complete now for {total} tokens ({} + {} streak bonus).", res.tokens(), d.streak_bonus());
            put(buf, x, y + 1, &pays, bold(theme::GOLD));
            keys.push(("C", "complete"));
            if d.can_retry() {
                if self.retry_armed.is_some_and(|at| s.now.duration_since(at).as_millis() < ARMED_MS) {
                    let warn =
                        format!("Press R again: attempt {} cancels this result ({total} tokens).", d.attempts + 1);
                    put(buf, x, y + 3, &warn, bold(mix(theme::RED, theme::TEXT, 0.3 * pulse(s.t(), 1.5))));
                }
                keys.push(("R", "try again"));
            } else {
                put(buf, x, y + 3, "No attempts left: complete it to collect.", fg(theme::DIM));
            }
        } else if d.attempts == 0 {
            put(buf, x, y, "Ready when you are. Each attempt has its own dice.", fg(theme::TEXT));
            keys.push(("Enter", "start attempt 1"));
        } else {
            put(buf, x, y, "Your last attempt was dropped at midnight.", fg(theme::DIM));
        }

        // The last two weeks.
        let r3 = Rect::new(x0, top + 19, w, 6);
        panel(buf, r3, theme::PANEL, Some(("LAST TWO WEEKS", theme::TEXT)), None);
        let cell = ((w as i32 - 6) / 14).max(4);
        for i in 0..14 {
            let day = d.day - 13 + i as i64;
            let cx = r3.x as i32 + 3 + i * cell;
            let name = &daily::date(day).weekday().to_string()[..2];
            put(buf, cx, r3.y as i32 + 2, name, fg(if day == d.day { theme::GOLD } else { theme::DIM }));
            let (mark, color) = match d.history.iter().find(|h| h.day == day) {
                Some(h) if h.won => ("★".to_string(), theme::GOLD),
                Some(h) => (format!("{}", h.place), theme::GREEN),
                None if day == d.day => ("·".to_string(), theme::TEXT),
                None => ("·".to_string(), theme::FAINT),
            };
            put(buf, cx, r3.y as i32 + 3, &mark, bold(color));
        }
        let totals = format!("Completed {}  ·  finished on top {}", text.totals.0, text.totals.1);
        put_centered(buf, r3, r3.y as i32 + 4, &totals, fg(theme::DIM));

        keys.push(("Esc", "back"));
        hints(buf, c, c.bottom() as i32 - 2, &keys);
    }
}
