//! The shared daily screen, in Monopoly's words.

use crate::app::{Nav, Screen, Services, to_menu};
use crate::config;
use crate::daily::{self, Twist};
use crate::screens::game::GameScreen;
use crate::sound::sfx;
use crate::ui::theme;
use arcade::badges::{Collector, announce};
use arcade::daily::DailySave;
use arcade::ui::daily::{DailyAction, DailyScreen as Shared, DailyText};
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
                    s.toast(format!("Daily challenge complete: +{paid} tokens"), theme::GOLD);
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
        let b = s.save.settings.board;
        let twist = Twist::of(d.day);
        let playing = s.save.daily_match.as_ref().filter(|m| m.daily.is_some_and(|t| t.day == d.day));
        let text = DailyText {
            twist: twist.name(),
            about: twist.about(),
            rules: format!(
                "{} rounds against the Hard lineup. No advice, tokens, Head Start or Forced Trade.",
                config::DAILY.rounds
            ),
            tomorrow: Twist::of(d.day + 1).name(),
            in_progress: playing.map(|m| format!("round {} of {}", m.game.human_turns.max(1), config::DAILY.rounds)),
            result: d.result.map(|r| {
                format!(
                    "{} place, worth {} (peak {} vs the bots' {}).",
                    ["1st", "2nd", "3rd", "4th"][r.place as usize - 1],
                    b.money(r.net_worth),
                    b.money(r.peak),
                    b.money(r.bots_peak)
                )
            }),
            totals: (s.save.profile.stats.daily_completed, s.save.profile.stats.daily_won),
        };
        self.0.render(buf, c, s, d, &text);
    }
}
