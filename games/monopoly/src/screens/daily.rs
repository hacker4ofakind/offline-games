//! Today's daily challenge: the twist, the attempts, the latest result with
//! Complete or Try again, the streak, and the last two weeks.

use crate::app::{Nav, Screen, Services, render_status_strip, to_menu};
use crate::config;
use crate::daily::{self, Twist};
use crate::screens::game::GameScreen;
use crate::sound::sfx;
use crate::ui::{self, bold, fg, hints, put, put_centered, put_right, theme};
use arcade::anim::{mix, pulse};
use chrono::Datelike;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

pub struct DailyScreen {
    /// `R` pressed once over a result it would cancel.
    retry_armed: Option<Instant>,
}

impl DailyScreen {
    pub fn new(_s: &Services) -> Self {
        DailyScreen { retry_armed: None }
    }

    fn in_progress(s: &Services) -> bool {
        let d = &s.save.profile.daily;
        s.save.daily_match.as_ref().is_some_and(|m| m.daily.is_some_and(|t| t.day == d.day))
    }

    fn start(s: &mut Services) -> Nav {
        let d = &mut s.save.profile.daily;
        d.attempts += 1;
        d.result = None;
        s.save.daily_match = Some(daily::new_match(d.day, d.attempts));
        s.save.enter_daily();
        s.persist();
        Nav::To(Screen::Game(GameScreen::new(s)))
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let d = s.save.profile.daily.clone();
        let armed = self.retry_armed.take().is_some_and(|at| s.now.duration_since(at).as_millis() < 4_000);
        match k.code {
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                to_menu(s)
            }
            KeyCode::Enter | KeyCode::Char(' ') if Self::in_progress(s) => {
                s.play(sfx::CLICK);
                s.save.enter_daily();
                Nav::To(Screen::Game(GameScreen::new(s)))
            }
            KeyCode::Enter | KeyCode::Char(' ') if d.attempts == 0 && !d.completed => {
                s.play(sfx::CLICK);
                Self::start(s)
            }
            KeyCode::Char('c' | 'C') if d.result.is_some() && !d.completed => {
                if let Some(paid) = s.save.profile.complete_daily() {
                    s.play(sfx::COINS);
                    s.toast(format!("Daily challenge complete: +{paid} tokens"), theme::GOLD);
                    for b in s.save.profile.award_career(s.wall) {
                        s.toast(
                            format!("Badge earned: {} {}  ·  +{} tokens", b.icon(), b.name(), b.tokens()),
                            theme::GOLD,
                        );
                    }
                    s.persist();
                }
                Nav::Stay
            }
            KeyCode::Char('r' | 'R') if d.result.is_some() && d.can_retry() => {
                if armed {
                    s.play(sfx::CLICK);
                    Self::start(s)
                } else {
                    self.retry_armed = Some(s.now);
                    Nav::Stay
                }
            }
            _ => Nav::Stay,
        }
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, "Daily challenge");
        let d = &s.save.profile.daily;
        let b = s.save.settings.board;
        let twist = Twist::of(d.day);
        let w = 96u16.min(c.width - 4);
        let x0 = c.x + (c.width - w) / 2;
        let top = c.y + 3 + ((c.height as i32 - 40) / 2).max(0) as u16;

        // Today.
        let date = daily::date(d.day);
        let title = format!("{}  ·  {}", date.format("%A %-d %B"), twist.name());
        let r = Rect::new(x0, top, w, 9);
        ui::panel(buf, r, theme::GOLD, Some((&title, theme::GOLD)), None);
        let (x, y) = (r.x as i32 + 3, r.y as i32 + 2);
        for (i, line) in ui::wrap(&twist.about(), w as usize - 6).iter().enumerate().take(2) {
            put(buf, x, y + i as i32, line, bold(theme::TEXT));
        }
        let rules = format!(
            "{} rounds against the Hard lineup. No advice, tokens, Head Start or Forced Trade.",
            config::DAILY.rounds
        );
        put(buf, x, y + 3, &rules, fg(theme::DIM));
        let mut tries = String::from("Attempts ");
        for i in 0..config::DAILY.attempts {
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
        ui::panel(buf, r2, theme::PANEL, Some(("TODAY", theme::TEXT)), None);
        let (x, y) = (r2.x as i32 + 3, r2.y as i32 + 2);
        let mut keys: Vec<(&str, &str)> = Vec::new();
        if d.completed {
            let paid = d.history.last().filter(|h| h.day == d.day).map_or(0, |h| h.tokens);
            put(
                buf,
                x,
                y,
                &format!("Done for today: +{paid} tokens. Come back tomorrow for {}.", Twist::of(d.day + 1).name()),
                bold(theme::GREEN),
            );
        } else if Self::in_progress(s) {
            let m = s.save.daily_match.as_ref().unwrap();
            put(
                buf,
                x,
                y,
                &format!(
                    "Attempt {} is in progress, round {} of {}.",
                    d.attempts,
                    m.game.human_turns.max(1),
                    config::DAILY.rounds
                ),
                fg(theme::TEXT),
            );
            keys.push(("Enter", "continue"));
        } else if let Some(res) = &d.result {
            let place = ["1st", "2nd", "3rd", "4th"][res.place as usize - 1];
            put(
                buf,
                x,
                y,
                &format!(
                    "Attempt {}: {place} place, worth {} (peak {} vs the bots' {}).",
                    d.attempts,
                    b.money(res.net_worth),
                    b.money(res.peak),
                    b.money(res.bots_peak)
                ),
                fg(theme::TEXT),
            );
            let total = res.tokens + d.streak_bonus();
            put(
                buf,
                x,
                y + 1,
                &format!("Complete now for {total} tokens ({} + {} streak bonus).", res.tokens, d.streak_bonus()),
                bold(theme::GOLD),
            );
            keys.push(("C", "complete"));
            if d.can_retry() {
                let armed = self.retry_armed.is_some_and(|at| s.now.duration_since(at).as_millis() < 4_000);
                if armed {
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
        ui::panel(buf, r3, theme::PANEL, Some(("LAST TWO WEEKS", theme::TEXT)), None);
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
        let st = &s.save.profile.stats;
        put_centered(
            buf,
            r3,
            r3.y as i32 + 4,
            &format!("Completed {}  ·  finished on top {}", st.daily_completed, st.daily_won),
            fg(theme::DIM),
        );

        keys.push(("Esc", "back"));
        hints(buf, c, c.bottom() as i32 - 2, &keys);
    }
}
