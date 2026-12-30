//! Settings: bot speed and sound.

use crate::app::{Nav, Services, render_status_strip, to_menu};
use crate::sound::sfx;
use arcade::anim::{mix, pulse};
use arcade::ui::{self, bold, fg, hints, put, put_centered, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const ROWS: usize = 3;

pub struct SettingsScreen {
    row: usize,
}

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
        match self.row {
            0 => st.set_bot_speed(st.bot_speed().step(dir)),
            1 => {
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
        let r = Rect::new(c.x + 6, c.y + 6, 88, 12);
        ui::panel(buf, r, theme::PANEL, Some(("SETTINGS", theme::TEXT)), None);
        let x = r.x as i32 + 4;
        let rows: [(&str, String, &str); ROWS] = [
            (
                "Bot speed",
                st.bot_speed().name().into(),
                "How long the bot takes over its turns. F changes it during a match.",
            ),
            ("Sound", if st.audio.muted { "off".into() } else { "on".into() }, "M turns it on or off anywhere."),
            ("Volume", format!("{}%", (st.audio.volume * 100.0).round()), "Of every sound in the game."),
        ];
        for (i, (label, value, info)) in rows.iter().enumerate() {
            let y = r.y as i32 + 2 + i as i32 * 3;
            let sel = i == self.row;
            if sel {
                ui::set_bg(buf, r.x as i32 + 1, y, r.width as i32 - 2, theme::HILITE_BG);
                put(buf, x - 2, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
            }
            put(buf, x, y, label, if sel { bold(theme::TEXT) } else { fg(theme::TEXT) });
            let glow = if sel { mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.3)) } else { theme::GOLD };
            put(buf, x + 14, y, &format!("◀ {value} ▶"), bold(glow));
            put(buf, x + 14, y + 1, info, fg(theme::DIM));
        }
        put_centered(buf, c, r.bottom() as i32 + 1, "Settings also apply to a saved match.", fg(theme::FAINT));
        hints(buf, c, c.y as i32 + 29, &[("↑↓", "choose"), ("←→", "change"), ("Esc", "back")]);
    }
}
