//! Match setup: difficulty (which bots you face) and this match's house rules.

use crate::app::{ModalKind, Nav, Screen, Services, begin_match, render_status_strip, to_menu};
use crate::config;
use crate::game::Rules;
use crate::match_state::Difficulty;
use crate::screens::game::GameScreen;
use crate::sound::sfx;
use crate::ui::board::piece;
use crate::ui::{self, bold, fg, hints, put, put_centered, theme};
use arcade::anim::{ease_out_back, mix, progress, pulse};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::time::Instant;

pub struct SetupScreen {
    selected: usize,
    moved_at: Instant,
    /// 0 = the difficulty row, 1.. = a house rule (in `rule_rows` order).
    focus: usize,
    rules: Rules,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleRow {
    FreeParking,
    NoAuctions,
    AuctionToLander,
    GoBonus,
    DoubleFree,
}

fn color(d: Difficulty) -> Color {
    match d {
        Difficulty::Easy => theme::GREEN,
        Difficulty::Medium => theme::GOLD,
        Difficulty::Hard => theme::RED,
        Difficulty::ExtraHard => theme::ACCENT,
    }
}

fn blurb(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Easy => "A gentle table: two beginners and one sensible player.",
        Difficulty::Medium => "One of each: a beginner, a sensible player and a shark.",
        Difficulty::Hard => "Two sensible players and a shark.",
        Difficulty::ExtraHard => "Three sharks. They don't gang up on you, but they don't need to.",
    }
}

impl SetupScreen {
    pub fn new(s: &Services) -> Self {
        let selected = s.save.current_match.as_ref().map_or(1, |m| m.difficulty.index());
        SetupScreen {
            selected,
            moved_at: s.now,
            focus: 0,
            // The new-match defaults (daily challenges keep `Rules::default()`).
            rules: Rules { go_bonus: true, auction_to_lander: true, ..Rules::default() },
        }
    }

    /// The house rules on offer: the auction-money rule only with auctions
    /// on. "No auctions", off by default, sits at the bottom.
    fn rule_rows(&self) -> Vec<RuleRow> {
        let mut v = vec![RuleRow::FreeParking];
        if self.rules.auctions {
            v.push(RuleRow::AuctionToLander);
        }
        v.extend([RuleRow::GoBonus, RuleRow::DoubleFree, RuleRow::NoAuctions]);
        v
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let rows = self.rule_rows();
        let n = rows.len() + 1;
        match k.code {
            // The arrows always pick the table, whichever row has focus.
            KeyCode::Left | KeyCode::Char('h') => {
                self.selected = (self.selected + 3) % 4;
                self.moved_at = s.now;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                self.selected = (self.selected + 1) % 4;
                self.moved_at = s.now;
            }
            KeyCode::Char(c @ '1'..='4') => {
                self.selected = c as usize - '1' as usize;
                self.moved_at = s.now;
                self.focus = 0;
            }
            KeyCode::Up | KeyCode::Char('k') => self.focus = (self.focus + n - 1) % n,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.focus = (self.focus + 1) % n,
            KeyCode::Char(' ') if self.focus > 0 => {
                s.play(sfx::CLICK);
                let r = &mut self.rules;
                match rows[self.focus - 1] {
                    RuleRow::FreeParking => r.free_parking = !r.free_parking,
                    RuleRow::NoAuctions => {
                        r.auctions = !r.auctions;
                        // The row list changes length; keep focus on this (last) row.
                        self.focus = self.rule_rows().len();
                    }
                    RuleRow::AuctionToLander => r.auction_to_lander = !r.auction_to_lander,
                    RuleRow::GoBonus => r.go_bonus = !r.go_bonus,
                    RuleRow::DoubleFree => r.double_free = !r.double_free,
                }
            }
            KeyCode::Esc | KeyCode::Backspace => {
                s.play(sfx::CLICK);
                return to_menu(s);
            }
            KeyCode::Enter => {
                let d = Difficulty::ALL[self.selected];
                if s.save.current_match.is_some() {
                    s.open_modal(ModalKind::AbandonMatch(d, self.rules));
                    return Nav::Stay;
                }
                s.play(sfx::CLICK);
                begin_match(s, d, self.rules);
                return Nav::To(Screen::Game(GameScreen::new(s)));
            }
            _ => {}
        }
        Nav::Stay
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let t = s.t();
        let b = s.save.settings.board;
        render_status_strip(buf, c, c.y as i32, s, "New match");
        let top = c.y as i32 + 2 + ((c.height as i32 - 40) / 2).max(0);
        put_centered(buf, c, top + 1, "Choose your table", bold(theme::TEXT));
        put_centered(
            buf,
            c,
            top + 2,
            &format!(
                "Always you against three bots, everyone starting with {}. Win by being the last one standing.",
                b.money(config::STARTING_CASH)
            ),
            fg(theme::DIM),
        );

        let card_w = 36u16;
        let gap = 2u16;
        let total = 4 * card_w + 3 * gap;
        let x0 = c.x + (c.width.saturating_sub(total)) / 2;
        for (i, d) in Difficulty::ALL.into_iter().enumerate() {
            let sel = i == self.selected;
            let pop = if sel { ease_out_back(progress(self.moved_at, s.now, 260)) } else { 0.0 };
            let lift = pop.round() as i32;
            let r = Rect::new(x0 + i as u16 * (card_w + gap), (top + 4 - lift) as u16, card_w, 18);
            let col = color(d);
            let border = if sel && self.focus == 0 {
                mix(col, theme::TEXT, 0.25 * pulse(t, 1.5))
            } else if sel {
                col
            } else {
                theme::PANEL
            };
            ui::panel(buf, r, border, Some((d.name(), if sel { col } else { theme::DIM })), None);
            let (x, y) = (r.x as i32 + 2, r.y as i32 + 2);
            let pips = "●".repeat(i + 1) + &"○".repeat(3 - i);
            put(buf, x, y, &pips, bold(col));
            for (j, line) in ui::wrap(blurb(d), card_w as usize - 4).iter().enumerate() {
                put(buf, x, y + 2 + j as i32, line, fg(if sel { theme::TEXT } else { theme::DIM }));
            }
            put(buf, x, y + 5, "Your opponents", fg(theme::DIM));
            for (j, kind) in d.lineup().iter().enumerate() {
                let seat = j as u8 + 1;
                let (glyph, pc) = piece(seat, None);
                let kc = match kind {
                    crate::game::BotKind::Easy => theme::GREEN,
                    crate::game::BotKind::Medium => theme::GOLD,
                    crate::game::BotKind::Hard => theme::RED,
                };
                put(buf, x + 1, y + 6 + j as i32, glyph, bold(pc));
                put(buf, x + 3, y + 6 + j as i32, crate::match_state::BOT_NAMES[j], fg(theme::TEXT));
                put(buf, x + 10, y + 6 + j as i32, kind.name(), bold(kc));
                put(buf, x + 17, y + 6 + j as i32, config::BOT_STYLES[j].name(), fg(theme::DIM));
            }
            put(buf, x, y + 10, "Win", fg(theme::DIM));
            put(buf, x + 4, y + 10, &format!("{} XP", config::win_base_xp(d)), bold(theme::GOLD));
            put(buf, x, y + 11, &format!("+{} XP per 100 margin", config::margin_xp_per_100(d)), fg(theme::GOLD));
            put(buf, x, y + 12, &format!("+{} XP per round under 100", config::speed_bonus_mult(d)), fg(theme::GOLD));
            let st = &s.save.profile.stats.by_difficulty[i];
            put(buf, x, y + 14, &format!("Your record: {}W {}L", st.wins, st.losses), fg(theme::DIM));
        }

        // House rules.
        let ry = top + 24;
        let rw = 104i32;
        let rx = c.x as i32 + (c.width as i32 - rw) / 2;
        let rr = Rect::new(rx as u16, ry as u16, rw as u16, 9);
        ui::panel(
            buf,
            rr,
            if self.focus > 0 { theme::GOLD } else { theme::PANEL },
            Some(("HOUSE RULES FOR THIS MATCH", theme::TEXT)),
            None,
        );
        let go_rule = format!("{} for landing exactly on GO", b.money(config::GO_LANDING_SALARY));
        let r = &self.rules;
        let rules: Vec<(bool, &str, &str)> = self
            .rule_rows()
            .into_iter()
            .map(|row| match row {
                RuleRow::FreeParking => (
                    r.free_parking,
                    "Free Parking jackpot",
                    "taxes and card fines go into a pot for whoever lands there",
                ),
                RuleRow::NoAuctions => (!r.auctions, "No auctions", "a declined property just stays with the bank"),
                RuleRow::AuctionToLander => (
                    r.auction_to_lander,
                    "Auction money to the lander",
                    "the top bid goes to whoever declined it, not the bank",
                ),
                RuleRow::GoBonus => (r.go_bonus, go_rule.as_str(), ""),
                RuleRow::DoubleFree => (
                    r.double_free,
                    "No rent on doubles",
                    "landing from a doubles throw costs nothing, but you can't buy there",
                ),
            })
            .collect();
        for (i, (on, name, info)) in rules.iter().enumerate() {
            let y = ry + 2 + i as i32;
            let focused = self.focus == i + 1;
            if focused {
                ui::set_bg(buf, rx + 1, y, rw - 2, theme::HILITE_BG);
                put(buf, rx + 2, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
            }
            let mark = if *on { "[x]" } else { "[ ]" };
            put(buf, rx + 4, y, mark, bold(if *on { theme::GREEN } else { theme::DIM }));
            put(buf, rx + 8, y, name, if focused { bold(theme::TEXT) } else { fg(theme::TEXT) });
            if !info.is_empty() {
                let off = name.chars().count() as i32;
                put(buf, rx + 8 + off, y, &format!(": {info}"), fg(theme::DIM));
            }
        }
        let p = &s.save.profile;
        let extra = if p.head_start_items > 0 {
            (
                format!(
                    "Head Start: you'll begin with {} (you own {}).",
                    b.money(config::STARTING_CASH + config::HEAD_START_CASH),
                    p.head_start_items
                ),
                theme::GOLD,
            )
        } else {
            ("No Head Start owned (the shop sells them).".to_string(), theme::FAINT)
        };
        put(buf, rx + 4, ry + 7, &extra.0, fg(extra.1));
        if let Some(m) = &s.save.current_match {
            put_centered(
                buf,
                c,
                ry + 10,
                &format!(
                    "You have a saved {} match (round {}): starting a new one counts it as a loss.",
                    m.difficulty.name(),
                    m.game.human_turns.max(1)
                ),
                fg(theme::GOLD),
            );
        }
        hints(
            buf,
            c,
            c.bottom() as i32 - 2,
            &[("←→", "table"), ("↑↓", "rules"), ("Space", "toggle rule"), ("Enter", "start"), ("Esc", "back")],
        );
    }
}
