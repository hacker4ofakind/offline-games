use crate::app::{Nav, Services, render_status_strip, to_menu};
use crate::game::BotKind;
use crate::match_state::Difficulty;
use crate::sound::sfx;
use crate::ui::{self, bold, fg, hints, put, put_right, theme};
use arcade::anim::{ease_out_cubic, progress};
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
        if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace | KeyCode::Char(' ')) {
            s.play(sfx::CLICK);
            return to_menu(s);
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, "Stats");
        let p = &s.save.profile;
        let st = &p.stats;
        let b = s.save.settings.board;
        let grow = ease_out_cubic(progress(self.opened, s.now, 700));
        let w = 120u16.min(c.width - 4);
        let x0 = c.x + (c.width - w) / 2;
        let top = c.y + 2 + ((c.height as i32 - 42) / 2).max(0) as u16;

        let r = Rect::new(x0, top, w, 13);
        ui::panel(buf, r, theme::PANEL, Some(("MATCHES", theme::TEXT)), None);
        let (x, y) = (r.x as i32 + 3, r.y as i32 + 2);
        let cols = [34, 46, 58, 70, 84, 100, 114];
        for (i, h) in ["Played", "Won", "Lost", "Abandoned", "Win %", "Best margin", "Fastest"].iter().enumerate() {
            put_right(buf, x + cols[i] - 3, y, h, fg(theme::DIM));
        }
        for (row, d) in Difficulty::ALL.into_iter().enumerate() {
            let ds = &st.by_difficulty[d.index()];
            let yy = y + 2 + row as i32 * 2;
            let color = [theme::GREEN, theme::GOLD, theme::RED, theme::ACCENT][row];
            put(buf, x, yy, d.name(), bold(color));
            let rate = if ds.played > 0 { ds.wins as f32 / ds.played as f32 } else { 0.0 };
            let vals = [
                ds.played.to_string(),
                ds.wins.to_string(),
                ds.losses.to_string(),
                ds.abandoned.to_string(),
                format!("{:.0}%", rate * 100.0 * grow),
                if ds.wins > 0 { b.money(ds.best_margin) } else { "-".into() },
                ds.fastest_win.map_or("-".into(), |r| format!("{r} rounds")),
            ];
            for (i, v) in vals.iter().enumerate() {
                put_right(buf, x + cols[i] - 3, yy, v, fg(theme::TEXT));
            }
            ui::bar(buf, x, yy + 1, 18, rate * grow, color, theme::GOLD);
        }

        let r2 = Rect::new(x0, top + 14, w, 17);
        ui::panel(buf, r2, theme::PANEL, Some(("PROGRESS & PLAY", theme::TEXT)), None);
        let (x, y) = (r2.x as i32 + 3, r2.y as i32 + 2);
        let bankrupted = |k: BotKind| st.bots_bankrupted[k.index()].to_string();
        let left = [
            ("Level", p.level.to_string()),
            ("XP towards next level", format!("{} / {}", p.xp, p.xp_needed())),
            ("Total XP earned", st.xp_earned.to_string()),
            ("Tokens now", p.tokens.to_string()),
            ("Tokens earned / spent", format!("{} / {}", st.tokens_earned, st.tokens_spent)),
            ("Re-rolls / payments skipped", format!("{} / {}", st.rerolls, st.payments_skipped)),
            ("5-minute waits taken", st.waits_taken.to_string()),
        ];
        let mid = [
            (
                "Bots bankrupted (E/M/H)",
                format!(
                    "{} / {} / {}",
                    bankrupted(BotKind::Easy),
                    bankrupted(BotKind::Medium),
                    bankrupted(BotKind::Hard)
                ),
            ),
            ("Properties bought", st.properties_bought.to_string()),
            ("Sets completed", st.sets_completed.to_string()),
            ("Houses / hotels built", format!("{} / {}", st.houses_built, st.hotels_built)),
            ("Rent collected", b.money(st.rent_collected)),
            ("Rent paid", b.money(st.rent_paid)),
            ("Trades made", st.trades_made.to_string()),
        ];
        let right = [
            ("Times in jail", st.times_jailed.to_string()),
            ("Double XP bought", st.double_xp_bought.to_string()),
            ("+10 min bought / used", format!("{} / {}", st.extra_time_bought, st.extra_time_used)),
            ("Head Starts used", st.head_starts_used.to_string()),
            ("Forced Trades used", st.forced_trades_used.to_string()),
            ("Skins owned", format!("{} of {}", p.skins_owned.len(), crate::config::SKINS.len())),
        ];
        let col_w = (w as i32 - 6) / 3;
        for (ci, list) in [&left[..], &mid[..], &right[..]].iter().enumerate() {
            let cx = x + ci as i32 * col_w;
            for (i, (k, v)) in list.iter().enumerate() {
                put(buf, cx, y + i as i32 * 2, k, fg(theme::DIM));
                put_right(buf, cx + col_w - 4, y + i as i32 * 2, v, bold(theme::TEXT));
            }
        }
        hints(buf, c, c.bottom() as i32 - 2, &[("Esc", "back")]);
    }
}
