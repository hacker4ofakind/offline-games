use crate::anim::{ease_out_cubic, progress};
use crate::app::{Nav, Services, render_status_strip};
use crate::game::Difficulty;
use crate::sound::Sfx;
use crate::ui::{self, bold, fg, hints, put, put_right, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use std::time::Instant;

pub struct StatsScreen {
    opened: Instant,
}

impl StatsScreen {
    pub fn new(s: &Services) -> Self {
        StatsScreen { opened: s.now }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        if matches!(
            k.code,
            KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace | KeyCode::Char(' ')
        ) {
            s.play(Sfx::Click);
            return Nav::menu(s);
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, " YAHTZEE  ·  Stats");
        let p = &s.save.profile;
        let st = &p.stats;
        let grow = ease_out_cubic(progress(self.opened, s.now, 700));

        let r = Rect::new(c.x + 6, c.y + 2, 88, 11);
        ui::panel(buf, r, theme::PANEL, Some(("MATCHES", theme::TEXT)), None);
        let (x, y) = (r.x as i32 + 3, r.y as i32 + 2);
        let cols = [26, 36, 46, 56, 66, 76, 84];
        for (i, h) in ["Played", "Won", "Lost", "Tied", "Win %", "Best", "Avg"]
            .iter()
            .enumerate()
        {
            put_right(buf, x + cols[i] - 3, y, h, fg(theme::DIM));
        }
        for (row, d) in Difficulty::ALL.into_iter().enumerate() {
            let ds = &st.by_difficulty[d.index()];
            let yy = y + 2 + row as i32 * 2;
            let color = [theme::GREEN, theme::GOLD, theme::RED][row];
            put(buf, x, yy, &format!("vs {} bot", d.name()), bold(color));
            let rate = if ds.played > 0 {
                ds.wins as f32 / ds.played as f32
            } else {
                0.0
            };
            let avg = if ds.played > 0 {
                ds.total_score as f32 / ds.played as f32
            } else {
                0.0
            };
            let vals = [
                ds.played.to_string(),
                ds.wins.to_string(),
                ds.losses.to_string(),
                ds.ties.to_string(),
                format!("{:.0}%", rate * 100.0 * grow),
                ds.best_score.to_string(),
                format!("{avg:.0}"),
            ];
            for (i, v) in vals.iter().enumerate() {
                put_right(buf, x + cols[i] - 3, yy, v, fg(theme::TEXT));
            }
            ui::bar(buf, x, yy + 1, 18, rate * grow, color, theme::GOLD);
        }

        let r2 = Rect::new(c.x + 6, c.y + 14, 88, 14);
        ui::panel(buf, r2, theme::PANEL, Some(("PROGRESS", theme::TEXT)), None);
        let (x, y) = (r2.x as i32 + 3, r2.y as i32 + 2);
        let left = [
            ("Level", p.level.to_string()),
            (
                "XP towards next level",
                format!("{} / {}", p.xp, p.xp_needed()),
            ),
            ("Total XP earned", st.xp_earned.to_string()),
            ("Tokens now", p.tokens.to_string()),
            (
                "Tokens earned / spent",
                format!("{} / {}", st.tokens_earned, st.tokens_spent),
            ),
            ("Games abandoned", st.abandoned.to_string()),
        ];
        let right = [
            ("Yahtzees rolled", st.yahtzees.to_string()),
            ("Left section bonuses", st.upper_bonuses.to_string()),
            ("Double XP bought", st.double_xp_bought.to_string()),
            (
                "+10 min bought / used",
                format!("{} / {}", st.extra_time_bought, st.extra_time_used),
            ),
            ("5-minute waits taken", st.waits_taken.to_string()),
        ];
        for (i, (k, v)) in left.iter().enumerate() {
            put(buf, x, y + i as i32 * 2, k, fg(theme::DIM));
            put_right(buf, x + 38, y + i as i32 * 2, v, bold(theme::TEXT));
        }
        for (i, (k, v)) in right.iter().enumerate() {
            put(buf, x + 44, y + i as i32 * 2, k, fg(theme::DIM));
            put_right(buf, x + 81, y + i as i32 * 2, v, bold(theme::TEXT));
        }
        hints(buf, c, c.y as i32 + 29, &[("Esc", "back")]);
    }
}
