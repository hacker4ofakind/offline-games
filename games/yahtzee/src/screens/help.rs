use crate::app::{Nav, Services, render_status_strip, to_menu};
use crate::sound::sfx;
use arcade::ui::{self, bold, fg, hints, put, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;

pub struct HelpScreen {
    scroll: usize,
}

/// (text, colour). Lines starting with '#' are headings.
const TEXT: &[&str] = &[
    "# The game",
    "You and a bot take turns for 13 rounds; you always go first. Each turn you",
    "roll five dice up to three times. After each roll, hold the dice you like",
    "(1-5) and reroll the rest (SPACE). You can score at any point, even right",
    "after the first roll: pick a box (arrow keys) and press ENTER. Every box is",
    "used exactly once, so sometimes you'll have to write a 0.",
    "",
    "# Left section",
    "Ones..Sixes: that number x how many dice show it (three 4s = 12 in Fours).",
    "Reach 63 points here (three of each number) for a 35 point bonus. The bars",
    "under the section show both players' progress; (+n)/(-n) is how far ahead",
    "or behind the \"three of each\" pace you are.",
    "",
    "# Right section",
    "3 of a kind / 4 of a kind ... sum of all dice",
    "House (3 of one number + 2 of another) ... 25",
    "Small straight (1-4, 2-5 or 3-6) ... 30",
    "Big straight (1-5 or 2-6) ... 40",
    "Yahtzee (all five the same) ... 50",
    "Any ... sum of all dice",
    "",
    "# XP, levels and tokens",
    "Winning gives XP based on the difficulty and how much you won by. Losing",
    "gives 0 but never takes anything away. Each level needs more XP than the",
    "last, and every level-up gives tokens (more at higher levels).",
    "",
    "# Tokens during a match",
    "Once your three rolls are used, press T to spend a token on a 4th roll",
    "(max once per turn, as many turns as you like).",
    "If you spend your last token, then on your NEXT turn only you can press W",
    "to wait 5 minutes for a free 4th roll, once per match. The wait fully",
    "blocks the game, and closing the game doesn't skip it.",
    "",
    "# Badges",
    "Each badge pays its tokens once. Some are for wins, some for moments in any",
    "match, and career badges count everything you ever did. The Badges screen",
    "shows what each one needs.",
    "",
    "# Daily challenge",
    "A match against Hard with a twist that depends on the weekday. You get three",
    "attempts and only the last one counts; press C on the Daily screen to collect",
    "its tokens. It has its own save slot, so your match waits for you. There are",
    "no 4th rolls for tokens, no XP and no match badges in it.",
    "",
    "# Shop",
    "Double XP (30 tokens): twice the XP from wins for 20 minutes of real time.",
    "+10 minutes of play (100 tokens): kept until your play session ends, then",
    "you're asked whether to use it.",
    "",
    "# Play sessions",
    "The game runs 40-minute play sessions followed by a 20-minute break. When",
    "time runs out during a match, you finish your turn, the game is saved and",
    "you return to the main menu, where you can only leave until the break is over.",
    "If you quit and come back within 15 minutes, your session continues where",
    "it was. After 15 minutes or more away, a fresh session starts.",
    "",
    "# Keys",
    "SPACE roll  ·  1-5 hold  ·  arrows choose box  ·  ENTER score",
    "T token roll  ·  W wait for token  ·  F bot speed  ·  M sound  ·  ESC menu",
    "Ctrl+C does nothing. To quit: ESC > Save & exit, then the last entry in the menu.",
];

const VISIBLE: usize = 24;

impl HelpScreen {
    pub fn new(_s: &Services) -> Self {
        HelpScreen { scroll: 0 }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let max = TEXT.len().saturating_sub(VISIBLE);
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll = (self.scroll + 1).min(max),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(VISIBLE),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll = (self.scroll + VISIBLE).min(max),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        render_status_strip(buf, c, c.y as i32, s, "How to play");
        let r = Rect::new(c.x + 8, c.y + 2, 84, VISIBLE as u16 + 2);
        ui::panel(buf, r, theme::PANEL, Some(("HOW TO PLAY", theme::GOLD)), None);
        for (i, line) in TEXT.iter().skip(self.scroll).take(VISIBLE).enumerate() {
            let y = r.y as i32 + 1 + i as i32;
            if let Some(h) = line.strip_prefix("# ") {
                put(buf, r.x as i32 + 3, y, h, bold(theme::GOLD));
            } else {
                put(buf, r.x as i32 + 3, y, line, fg(theme::TEXT));
            }
        }
        // Scrollbar.
        let max = TEXT.len().saturating_sub(VISIBLE).max(1);
        let thumb = r.y as i32 + 1 + ((self.scroll as f32 / max as f32) * (VISIBLE as f32 - 3.0)) as i32;
        for y in 0..VISIBLE as i32 {
            let on = (r.y as i32 + 1 + y) >= thumb && (r.y as i32 + 1 + y) < thumb + 3;
            put(
                buf,
                r.right() as i32 - 2,
                r.y as i32 + 1 + y,
                if on { "┃" } else { "│" },
                fg(if on { theme::GOLD } else { Color::Rgb(50, 54, 68) }),
            );
        }
        hints(buf, c, c.y as i32 + 29, &[("↑↓", "scroll"), ("Esc", "back")]);
    }
}
