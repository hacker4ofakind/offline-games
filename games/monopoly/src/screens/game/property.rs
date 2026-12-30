//! Property detail: every deed on the board, with building, selling and
//! mortgaging for your own. The selected deed shows in the board's middle.

use crate::app::Services;
use crate::game::board::{self, Group};
use crate::game::{Action, Game, HUMAN, Phase};
use crate::match_state::Match;
use crate::ui::board::{draw_hotel_anim, piece, seat_name};
use crate::ui::{self, bold, clip, fg, group_color, put, put_right, theme};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub enum Outcome {
    None,
    Close,
    AutoRaise,
    Act(Action),
}

pub struct PropertyView {
    pub sel: u8,
}

fn order() -> Vec<u8> {
    Group::ALL.iter().flat_map(|g| g.members().iter().copied()).collect()
}

impl PropertyView {
    pub fn new(start: u8) -> Self {
        let sel = if board::is_ownable(start) {
            start
        } else {
            // The next deed along the board.
            (1..40).map(|k| (start + k) % 40).find(|&p| board::is_ownable(p)).unwrap_or(1)
        };
        PropertyView { sel }
    }

    pub fn key(&mut self, k: KeyEvent, g: &Game) -> Outcome {
        let order = order();
        let i = order.iter().position(|&p| p == self.sel).unwrap_or(0);
        let group_of = |p: u8| board::space(p).group.unwrap();
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.sel = order[(i + order.len() - 1) % order.len()],
            KeyCode::Down | KeyCode::Char('j') => self.sel = order[(i + 1) % order.len()],
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                let g0 = group_of(self.sel);
                let gi = Group::ALL.iter().position(|&x| x == g0).unwrap();
                self.sel = Group::ALL[(gi + 1) % Group::ALL.len()].members()[0];
            }
            KeyCode::Left | KeyCode::Char('h') => {
                let g0 = group_of(self.sel);
                let gi = Group::ALL.iter().position(|&x| x == g0).unwrap();
                self.sel = Group::ALL[(gi + Group::ALL.len() - 1) % Group::ALL.len()].members()[0];
            }
            KeyCode::Char('b' | 'B') => return Outcome::Act(Action::Build(self.sel)),
            KeyCode::Char('s' | 'S') => return Outcome::Act(Action::Sell(self.sel)),
            KeyCode::Char('m' | 'M') => {
                return Outcome::Act(if g.props[self.sel as usize].mortgaged {
                    Action::Unmortgage(self.sel)
                } else {
                    Action::Mortgage(self.sel)
                });
            }
            KeyCode::Char('a' | 'A') => return Outcome::AutoRaise,
            KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('p' | 'P') | KeyCode::Enter => {
                return Outcome::Close;
            }
            _ => {}
        }
        Outcome::None
    }

    pub fn render(&self, buf: &mut Buffer, p: Rect, m: &Match, s: &Services, built: &[f32; 40], razed: &[f32; 40]) {
        let g = &m.game;
        let b = s.save.settings.board;
        let r = Rect::new(p.x, p.y + 1, p.width, p.height - 1);
        ui::panel(buf, r, theme::GOLD, Some(("PROPERTIES", theme::GOLD)), Some(theme::MODAL_BG));
        let x = r.x as i32 + 2;
        let right = r.right() as i32 - 3;
        let mut y = r.y as i32 + 1;
        let skin = s.save.profile.skin;
        let gap = i32::from(r.height >= 28 + 9 + 8);
        for (gi, grp) in Group::ALL.iter().enumerate() {
            if gi > 0 {
                y += gap;
            }
            for &pos in grp.members() {
                let prop = g.props[pos as usize];
                let sel = pos == self.sel;
                if sel {
                    ui::set_bg(buf, r.x as i32 + 1, y, r.width as i32 - 2, theme::HILITE_BG);
                    put(buf, x - 1, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
                }
                put(buf, x + 1, y, "█", fg(group_color(*grp)));
                let name_style = if prop.mortgaged {
                    fg(theme::FAINT)
                } else if sel {
                    bold(theme::TEXT)
                } else {
                    fg(theme::TEXT)
                };
                put(buf, x + 3, y, &clip(b.name(pos), 24), name_style);
                let bld = match prop.houses {
                    0 => String::new(),
                    5 => "■".into(),
                    n => "▪".repeat(n as usize),
                };
                // Buildings are left-aligned here, so the hotel lands in the slot's first column.
                if !draw_hotel_anim(buf, x + 28, 0, y, prop.houses, built[pos as usize], razed[pos as usize]) {
                    put(buf, x + 28, y, &bld, bold(if prop.houses == 5 { theme::HOTEL } else { theme::HOUSE }));
                }
                match prop.owner {
                    Some(o) => {
                        let (glyph, color) = piece(o, skin);
                        let tag = if prop.mortgaged {
                            format!("{glyph} mortg.")
                        } else {
                            format!("{glyph} {}", seat_name(o))
                        };
                        put_right(buf, right, y, &tag, bold(if prop.mortgaged { theme::FAINT } else { color }));
                    }
                    None => put_right(buf, right, y, &b.money(board::price(pos)), fg(theme::DIM)),
                }
                y += 1;
            }
        }
        // What you can do with the selected one.
        let pos = self.sel;
        let prop = g.props[pos as usize];
        let ay = r.bottom() as i32 - 5;
        put(buf, x, ay - 1, &"─".repeat(r.width as usize - 4), fg(theme::FAINT));
        let can_manage = g.can_manage(HUMAN);
        let can_spend = g.can_spend(HUMAN);
        if let Phase::Debt(p) = &g.phase
            && p.from == HUMAN
        {
            let line = format!(
                "You owe {} · cash {} · A: auto-raise",
                b.money(p.amount),
                b.money(g.players[HUMAN as usize].cash)
            );
            put(buf, x, ay, &clip(&line, r.width as usize - 4), bold(theme::RED));
        } else {
            put(buf, x, ay, &format!("Your cash: {}", b.money(g.players[HUMAN as usize].cash)), fg(theme::TEXT));
        }
        if prop.owner == Some(HUMAN) {
            let opt = |ok: Result<(), &'static str>,
                       spends: bool,
                       key: &str,
                       text: String|
             -> (String, ratatui::style::Style) {
                match ok {
                    Ok(()) if can_spend || (can_manage && !spends) => (format!("{key} {text}"), bold(theme::GOLD)),
                    Ok(()) if can_manage => (format!("{key} {text} (not mid-auction)"), fg(theme::FAINT)),
                    Ok(()) => (format!("{key} {text} (your turn only)"), fg(theme::FAINT)),
                    Err(e) => (format!("{key} {text}: {e}"), fg(theme::FAINT)),
                }
            };
            let cost = board::house_cost(pos);
            let mut lines = Vec::new();
            if board::space(pos).kind == board::Kind::Street {
                let what = if prop.houses == 4 { "hotel" } else { "house" };
                lines.push(opt(g.can_build(HUMAN, pos), true, "B", format!("build a {what} ({})", b.money(cost))));
                lines.push(opt(g.can_sell(HUMAN, pos), false, "S", format!("sell one (+{})", b.money(cost / 2))));
            }
            if prop.mortgaged {
                lines.push(opt(
                    g.can_unmortgage(HUMAN, pos),
                    true,
                    "M",
                    format!("lift mortgage ({})", b.money(board::unmortgage_cost(pos))),
                ));
            } else {
                lines.push(opt(
                    g.can_mortgage(HUMAN, pos),
                    false,
                    "M",
                    format!("mortgage (+{})", b.money(board::mortgage_value(pos))),
                ));
            }
            for (i, (text, style)) in lines.iter().enumerate() {
                put(buf, x, ay + 1 + i as i32, &clip(text, r.width as usize - 4), *style);
            }
        } else {
            let owner = match prop.owner {
                Some(o) => format!("Owned by {}.", seat_name(o)),
                None => "Still with the bank.".into(),
            };
            put(buf, x, ay + 1, &owner, fg(theme::DIM));
        }
        put(buf, x, r.bottom() as i32 - 1, " ↑↓ choose · ←→ set · Esc back ", fg(theme::DIM).bg(theme::MODAL_BG));
    }
}
