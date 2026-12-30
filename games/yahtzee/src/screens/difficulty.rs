use arcade::anim::{ease_out_back, mix, progress, pulse};
use crate::app::{ModalKind, Nav, Screen, Services, render_status_strip, to_menu};
use crate::game::{Difficulty, Match};
use crate::screens::game::GameScreen;
use crate::sound::sfx;
use arcade::ui::{self, bold, fg, hints, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

pub struct DifficultyScreen {
    selected: usize,
    moved_at: Instant,
}

fn blurb(d: Difficulty) -> [&'static str; 5] {
    match d {
        Difficulty::Easy => [
            "Plays like a beginner:",
            "chases the most common",
            "number, grabs points",
            "greedily and often stops",
            "rolling early.",
        ],
        Difficulty::Medium => [
            "Plans each hold over all",
            "its remaining rolls, but",
            "judges boxes by rules of",
            "thumb and sometimes",
            "slips up.",
        ],
        Difficulty::Hard => [
            "Plays the mathematically",
            "optimal move for every",
            "hold and box. On its last",
            "turn it plays purely to",
            "beat your final score.",
        ],
    }
}

fn avg(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Easy => "~174",
        Difficulty::Medium => "~218",
        Difficulty::Hard => "~246",
    }
}

fn xp_rule(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Easy => "25 XP + 0.25 x margin",
        Difficulty::Medium => "50 XP + 0.5 x margin",
        Difficulty::Hard => "100 XP + 1 x margin",
    }
}

fn color(d: Difficulty) -> ratatui::style::Color {
    match d {
        Difficulty::Easy => theme::GREEN,
        Difficulty::Medium => theme::GOLD,
        Difficulty::Hard => theme::RED,
    }
}

impl DifficultyScreen {
    pub fn new(s: &Services) -> Self {
        let selected = s
            .save
            .current_match
            .as_ref()
            .map_or(1, |m| m.difficulty.index());
        DifficultyScreen {
            selected,
            moved_at: s.now,
        }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.selected = (self.selected + 2) % 3;
                self.moved_at = s.now;
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                self.selected = (self.selected + 1) % 3;
                self.moved_at = s.now;
            }
            KeyCode::Char(c @ '1'..='3') => {
                self.selected = c as usize - '1' as usize;
                self.moved_at = s.now;
            }
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let d = Difficulty::ALL[self.selected];
                if s.save.current_match.is_some() {
                    s.open_modal(ModalKind::AbandonGame(d));
                    return Nav::Stay;
                }
                s.play(sfx::CLICK);
                s.save.current_match = Some(Match::new(d));
                s.persist();
                return Nav::To(Screen::Game(GameScreen::new(s)));
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        render_status_strip(buf, c, c.y as i32, s, "New game");
        put_centered(
            buf,
            c,
            c.y as i32 + 2,
            "Choose your opponent",
            bold(theme::TEXT),
        );
        put_centered(
            buf,
            c,
            c.y as i32 + 3,
            "You always roll first. Winning earns XP; losing costs nothing.",
            fg(theme::DIM),
        );

        let card_w = 30u16;
        let gap = 3u16;
        let total = 3 * card_w + 2 * gap;
        let x0 = c.x + (c.width - total) / 2;
        for (i, d) in Difficulty::ALL.into_iter().enumerate() {
            let sel = i == self.selected;
            let pop = if sel {
                ease_out_back(progress(self.moved_at, s.now, 260))
            } else {
                0.0
            };
            let lift = (pop * 1.0).round() as u16;
            let r = Rect::new(x0 + i as u16 * (card_w + gap), c.y + 5 - lift, card_w, 19);
            let col = color(d);
            let border = if sel {
                mix(col, theme::TEXT, 0.25 * pulse(t, 1.5))
            } else {
                theme::PANEL
            };
            ui::panel(
                buf,
                r,
                border,
                Some((d.name(), if sel { col } else { theme::DIM })),
                None,
            );
            let (x, y) = (r.x as i32 + 2, r.y as i32 + 2);
            let pips = "●".repeat(i + 1) + &"○".repeat(2 - i);
            put(buf, x, y, &pips, bold(col));
            for (j, line) in blurb(d).iter().enumerate() {
                put(
                    buf,
                    x,
                    y + 2 + j as i32,
                    line,
                    fg(if sel { theme::TEXT } else { theme::DIM }),
                );
            }
            put(buf, x, y + 8, "Average score", fg(theme::DIM));
            put(buf, x + 16, y + 8, avg(d), bold(theme::TEXT));
            put(buf, x, y + 10, "Win reward", fg(theme::DIM));
            put(buf, x, y + 11, xp_rule(d), fg(theme::GOLD));
            let st = &s.save.profile.stats.by_difficulty[i];
            put(
                buf,
                x,
                y + 13,
                &format!("Your record: {}W {}L {}T", st.wins, st.losses, st.ties),
                fg(theme::DIM),
            );
            if d == Difficulty::Hard && s.extra.strategy().is_none() {
                let p = s.extra.progress();
                put(buf, x, y + 15, "Preparing strategy", fg(theme::DIM));
                ui::bar(buf, x, y + 16, card_w - 4, p, theme::BOT, theme::RED);
            } else if sel {
                let glow = mix(col, theme::TEXT, pulse(t, 1.2));
                put(buf, x, y + 15, "▶ Press ENTER to play", bold(glow));
            }
        }
        if let Some(m) = &s.save.current_match {
            put_centered(
                buf,
                c,
                c.y as i32 + 26,
                &format!(
                    "You have an unfinished game vs the {} bot (round {}).",
                    m.difficulty.name(),
                    m.round
                ),
                fg(theme::GOLD),
            );
        }
        hints(
            buf,
            c,
            c.y as i32 + 29,
            &[("←→", "choose"), ("Enter", "start"), ("Esc", "back")],
        );
    }
}
