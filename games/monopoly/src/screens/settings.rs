//! Global settings: board, bot speed, sound.

use crate::app::{Nav, Services, render_status_strip, to_menu};
use crate::game::board::BoardKind;
use crate::save::BotSpeed;
use crate::sound::sfx;
use crate::ui::{self, bold, fg, group_color, hints, put, put_centered, theme};
use arcade::anim::{mix, pulse};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub struct SettingsScreen {
    row: usize,
}

const ROWS: usize = 5;

impl SettingsScreen {
    pub fn new(_s: &Services) -> Self {
        SettingsScreen { row: 0 }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let dir: i32 = match k.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.row = (self.row + ROWS - 1) % ROWS;
                return Nav::Stay;
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.row = (self.row + 1) % ROWS;
                return Nav::Stay;
            }
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            KeyCode::Left | KeyCode::Char('h') => -1,
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter | KeyCode::Char(' ') => 1,
            _ => return Nav::Stay,
        };
        let st = &mut s.save.settings;
        let cycle = |i: usize, n: usize| (i as i32 + dir).rem_euclid(n as i32) as usize;
        match self.row {
            0 => {
                let i = BoardKind::ALL.iter().position(|&b| b == st.board).unwrap_or(0);
                st.board = BoardKind::ALL[cycle(i, 3)];
            }
            1 => {
                let i = BotSpeed::ALL.iter().position(|&b| b == st.bot_speed).unwrap_or(0);
                st.bot_speed = BotSpeed::ALL[cycle(i, 3)];
            }
            2 => st.grudges = !st.grudges,
            3 => {
                st.audio.muted = !st.audio.muted;
                s.sound.audio = st.audio;
            }
            _ => {
                st.audio.volume = (st.audio.volume + dir as f32 * 0.1).clamp(0.0, 1.0);
                s.sound.audio = st.audio;
            }
        }
        s.dirty = true;
        s.play(sfx::CLICK);
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, "Settings");
        let st = &s.save.settings;
        let w = 96u16;
        let top = c.y as i32 + 3 + ((c.height as i32 - 40) / 2).max(0);
        let r = Rect::new(c.x + (c.width - w) / 2, top as u16, w, 25);
        ui::panel(buf, r, theme::PANEL, Some(("SETTINGS", theme::TEXT)), None);
        let x = r.x as i32 + 4;
        let vol = format!("{}%", (st.audio.volume * 100.0).round());
        let rows: [(&str, String, &str); ROWS] = [
            ("Board", st.board.title().to_string(), "Names and currency only: prices and rules are the same."),
            (
                "Bot speed",
                st.bot_speed.name().to_string(),
                "How fast bots animate. Any key fast-forwards a bot's turn.",
            ),
            (
                "Grudges",
                if st.grudges { "on".into() } else { "off".into() },
                "Dodge the bots with tokens or play dirty, and they turn on you.",
            ),
            ("Sound", if st.audio.muted { "off".into() } else { "on".into() }, "M toggles it outside a match too."),
            ("Volume", vol, ""),
        ];
        for (i, (label, value, info)) in rows.iter().enumerate() {
            let y = r.y as i32 + 2 + i as i32 * 3;
            let sel = i == self.row;
            if sel {
                ui::set_bg(buf, r.x as i32 + 1, y, w as i32 - 2, theme::HILITE_BG);
                put(buf, x - 2, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
            }
            put(buf, x, y, label, if sel { bold(theme::TEXT) } else { fg(theme::TEXT) });
            let glow = if sel { mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.3)) } else { theme::GOLD };
            put(buf, x + 14, y, &format!("◀ {value} ▶"), bold(glow));
            put(buf, x + 14, y + 1, info, fg(theme::DIM));
        }
        // A taste of the chosen board.
        let b = st.board;
        let py = r.y as i32 + 18;
        put(buf, x, py, "Preview", fg(theme::DIM));
        let samples = [1u8, 11, 24, 39];
        for (i, &pos) in samples.iter().enumerate() {
            let g = crate::game::board::space(pos).group.unwrap();
            let yy = py + 1 + i as i32;
            put(buf, x + 2, yy, "██", fg(group_color(g)));
            put(buf, x + 5, yy, b.name(pos), fg(theme::TEXT));
            put(buf, x + 42, yy, &b.money(crate::game::board::price(pos)), fg(theme::GOLD));
        }
        put(buf, x + 52, py + 1, &ui::clip(&format!("Transport: {}", b.name(5)), 38), fg(theme::DIM));
        put(buf, x + 52, py + 2, &format!("Currency: {}", b.currency()), fg(theme::DIM));
        put_centered(
            buf,
            c,
            r.bottom() as i32 + 1,
            "Settings apply everywhere, including a saved match.",
            fg(theme::FAINT),
        );
        hints(buf, c, c.bottom() as i32 - 2, &[("↑↓", "choose"), ("←→", "change"), ("Esc", "back")]);
    }
}
