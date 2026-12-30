//! The shared daily screen, in Yahtzee's words.

use crate::app::{Nav, Screen, Services, to_menu};
use crate::daily::{self, Twist};
use crate::game::ROUNDS;
use crate::screens::game::GameScreen;
use crate::sound::sfx;
use arcade::badges::{Collector, announce};
use arcade::daily::{DailySave, Outcome};
use arcade::ui::daily::{DailyAction, DailyScreen as Shared, DailyText};
use arcade::ui::theme;
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub struct DailyScreen(Shared);

impl DailyScreen {
    pub fn new(_s: &Services) -> Self {
        DailyScreen(Shared::new())
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let in_progress = s.save.daily_in_progress();
        let action = self.0.key(k, &s.save.profile.daily, in_progress, s.now);
        match action {
            DailyAction::Nothing => return Nav::Stay,
            DailyAction::Complete => {}
            _ => s.play(sfx::CLICK),
        }
        match action {
            DailyAction::Nothing => {}
            DailyAction::Back => return to_menu(s),
            DailyAction::Continue => {
                s.save.enter_daily();
                return Nav::To(Screen::Game(GameScreen::new(s)));
            }
            DailyAction::Start => {
                let d = &mut s.save.profile.daily;
                d.attempts += 1;
                d.result = None;
                s.save.daily_match = Some(daily::new_match(d.day, d.attempts));
                s.save.enter_daily();
                s.persist();
                return Nav::To(Screen::Game(GameScreen::new(s)));
            }
            DailyAction::Complete => {
                if let Some(paid) = s.save.complete_daily() {
                    s.play(sfx::COINS);
                    let plural = if paid == 1 { "" } else { "s" };
                    s.toast(format!("Daily challenge complete: +{paid} token{plural}"), theme::GOLD);
                    let new = s.save.profile.award_career(s.wall);
                    announce(s, &new);
                    s.persist();
                }
            }
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let d = &s.save.profile.daily;
        let playing = s.save.daily_match.as_ref().filter(|m| m.daily.is_some_and(|t| t.day == d.day));
        let text = DailyText {
            twist: Twist::of(d.day).name(),
            about: daily::about(d.day),
            rules: "A match against the Hard bot. No tokens in play, no XP, and only the last attempt counts.".into(),
            tomorrow: Twist::of(d.day + 1).name(),
            in_progress: playing.map(|m| format!("round {} of {ROUNDS}", m.round.min(ROUNDS))),
            result: d.result.map(|r| {
                let how = if r.won() {
                    format!("you won by {}", r.player - r.bot)
                } else if r.player == r.bot {
                    "a tie".into()
                } else {
                    format!("you lost by {}", r.bot - r.player)
                };
                format!("{how}, {} to {}.", r.player, r.bot)
            }),
            totals: (s.save.profile.stats.daily_completed, s.save.profile.stats.daily_won),
        };
        self.0.render(buf, c, s, d, &text);
    }
}
