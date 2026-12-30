//! The trade editor: pick a bot, then any mix of properties, cash and jail
//! cards on each side. Also used to write counter-offers.

use crate::app::Services;
use crate::bot::advice::{self, Hint};
use crate::config::{self, AdviceKind};
use crate::game::board;
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Action, Game, HUMAN};
use crate::match_state::Match;
use crate::ui::board::{piece, seat_name};
use crate::ui::{self, bold, clip, fg, group_color, hints, put, put_right, theme};
use arcade::anim::{mix, pulse};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

pub enum Outcome {
    None,
    Close,
    Send(Action),
}

/// The paid hint on this offer.
pub enum HintState {
    None,
    /// Pressed once: showing the price, waiting for the second press.
    Armed,
    Note(String),
    Asking(Trade),
    Done(Trade, Hint),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Cash,
    Cards,
    Prop(u8),
}

pub struct TradeEditor {
    partner: u8,
    give: Vec<u8>,
    get: Vec<u8>,
    give_cash: i64,
    get_cash: i64,
    give_cards: u8,
    get_cards: u8,
    col: usize,
    row: usize,
    /// Countering an offer at this depth (partner fixed).
    counter: Option<u8>,
    forced_available: bool,
    forced: bool,
    pub hint: HintState,
}

impl TradeEditor {
    pub fn new(g: &Game, forced_available: bool) -> TradeEditor {
        let partner = g.alive().find(|&p| p != HUMAN).unwrap_or(1);
        TradeEditor {
            partner,
            give: Vec::new(),
            get: Vec::new(),
            give_cash: 0,
            get_cash: 0,
            give_cards: 0,
            get_cards: 0,
            col: 0,
            row: 0,
            counter: None,
            forced_available,
            forced: false,
            hint: HintState::None,
        }
    }

    /// Start from the bot's offer, seen from your side.
    pub fn counter(g: &Game, offer: &TradeOffer) -> TradeEditor {
        let t = offer.trade.reversed();
        let mut e = TradeEditor::new(g, false);
        e.partner = t.to;
        e.give = t.give;
        e.get = t.get;
        e.give_cash = t.give_cash;
        e.get_cash = t.get_cash;
        e.give_cards = t.give_cards;
        e.get_cards = t.get_cards;
        e.counter = Some(offer.depth);
        e
    }

    /// The depth this offer reaches the bot at.
    pub fn depth(&self) -> u8 {
        self.counter.map_or(0, |d| d + 1)
    }

    /// The bot's real answer to the hint's question.
    pub fn answered(&mut self, answer: &Action) {
        if let HintState::Asking(t) = &self.hint {
            let t = t.clone();
            let hint = advice::read_answer(&t, answer);
            self.hint = HintState::Done(t, hint);
        }
    }

    pub fn trade(&self) -> Trade {
        Trade {
            from: HUMAN,
            to: self.partner,
            give: self.give.clone(),
            get: self.get.clone(),
            give_cash: self.give_cash,
            get_cash: self.get_cash,
            give_cards: self.give_cards,
            get_cards: self.get_cards,
        }
    }

    fn rows(&self, g: &Game, col: usize) -> Vec<Row> {
        let owner = if col == 0 { HUMAN } else { self.partner };
        let mut v = vec![Row::Cash];
        if !g.players[owner as usize].cards.is_empty() {
            v.push(Row::Cards);
        }
        v.extend(board::ownables().filter(|&p| g.props[p as usize].owner == Some(owner)).map(Row::Prop));
        v
    }

    fn switch_partner(&mut self, g: &Game, dir: i32) {
        if self.counter.is_some() {
            return;
        }
        let bots: Vec<u8> = g.alive().filter(|&p| p != HUMAN).collect();
        if bots.is_empty() {
            return;
        }
        let i = bots.iter().position(|&p| p == self.partner).unwrap_or(0) as i32;
        self.partner = bots[(i + dir).rem_euclid(bots.len() as i32) as usize];
        self.get.clear();
        self.get_cash = 0;
        self.get_cards = 0;
        if self.col == 1 {
            self.row = 0;
        }
    }

    pub fn key(&mut self, k: KeyEvent, g: &Game) -> Outcome {
        let rows = self.rows(g, self.col);
        self.row = self.row.min(rows.len() - 1);
        let row = rows[self.row];
        if matches!(self.hint, HintState::Armed | HintState::Note(_)) {
            self.hint = HintState::None;
        }
        let cash = if self.col == 0 { &mut self.give_cash } else { &mut self.get_cash };
        match k.code {
            KeyCode::Esc => return Outcome::Close,
            KeyCode::Up | KeyCode::Char('k') => self.row = (self.row + rows.len() - 1) % rows.len(),
            KeyCode::Down | KeyCode::Char('j') => self.row = (self.row + 1) % rows.len(),
            KeyCode::Left | KeyCode::Right => {
                self.col = 1 - self.col;
                self.row = self.row.min(self.rows(g, self.col).len() - 1);
            }
            KeyCode::BackTab | KeyCode::Char('[') => self.switch_partner(g, -1),
            KeyCode::Tab | KeyCode::Char(']') => self.switch_partner(g, 1),
            KeyCode::Char(c @ '0'..='9') if row == Row::Cash => {
                let d = c as i64 - '0' as i64;
                if *cash < 100_000 {
                    *cash = *cash * 10 + d;
                }
            }
            KeyCode::Backspace if row == Row::Cash => *cash /= 10,
            KeyCode::Char('+' | '=') if row == Row::Cash => *cash += 10,
            KeyCode::Char('-') if row == Row::Cash => *cash = (*cash - 10).max(0),
            KeyCode::Char(' ') => match row {
                Row::Cash => *cash = 0,
                Row::Cards => {
                    let owner = if self.col == 0 { HUMAN } else { self.partner };
                    let have = g.players[owner as usize].cards.len() as u8;
                    let n = if self.col == 0 { &mut self.give_cards } else { &mut self.get_cards };
                    *n = (*n + 1) % (have + 1);
                }
                Row::Prop(p) => {
                    let list = if self.col == 0 { &mut self.give } else { &mut self.get };
                    if let Some(i) = list.iter().position(|&x| x == p) {
                        list.remove(i);
                    } else {
                        list.push(p);
                    }
                }
            },
            KeyCode::Char('f' | 'F') if self.forced_available && self.counter.is_none() => {
                self.forced = !self.forced;
            }
            KeyCode::Enter => {
                let t = self.trade();
                return Outcome::Send(match self.counter {
                    Some(_) => Action::Counter(t),
                    None => Action::Propose(t, self.forced),
                });
            }
            _ => {}
        }
        Outcome::None
    }

    pub fn render(&self, buf: &mut Buffer, c: Rect, m: &Match, s: &Services) {
        let g = &m.game;
        let b = s.save.settings.board;
        let skin = s.save.profile.skin;
        let w = (c.width - 10).min(124);
        let h = (c.height - 4).min(40);
        let r = ui::centered(c, w, h);
        let title = if self.counter.is_some() { "COUNTER-OFFER" } else { "PROPOSE A TRADE" };
        ui::panel(buf, r, theme::GOLD, Some((title, theme::GOLD)), Some(theme::MODAL_BG));
        let x0 = r.x as i32 + 3;
        let mut y = r.y as i32 + 2;

        // Partner tabs.
        put(buf, x0, y, "With:", fg(theme::DIM));
        let mut tx = x0 + 7;
        for p in g.alive().filter(|&p| p != HUMAN) {
            let (glyph, color) = piece(p, skin);
            let kind = g.players[p as usize].bot.map_or("", |k| k.name());
            let label = format!(" {glyph} {} ({kind}) ", seat_name(p));
            let style = if p == self.partner {
                bold(theme::MODAL_BG).bg(color)
            } else if self.counter.is_some() {
                fg(theme::FAINT)
            } else {
                fg(color)
            };
            put(buf, tx, y, &label, style);
            tx += label.chars().count() as i32 + 2;
        }
        if self.counter.is_none() {
            put(buf, tx + 1, y, "Tab to switch", fg(theme::FAINT));
        }
        y += 2;

        let col_w = (r.width as i32 - 10) / 2;
        for col in 0..2 {
            let cx = x0 + col as i32 * (col_w + 4);
            let owner = if col == 0 { HUMAN } else { self.partner };
            let heading =
                if col == 0 { "YOU GIVE".to_string() } else { format!("YOU GET (from {})", seat_name(owner)) };
            let active = col == self.col;
            put(buf, cx, y, &heading, bold(if col == 0 { theme::RED } else { theme::GREEN }));
            let rows = self.rows(g, col);
            let max_rows = (r.bottom() as i32 - 8 - (y + 2)).max(1) as usize;
            let sel = if active { self.row.min(rows.len() - 1) } else { usize::MAX };
            let first = sel.saturating_sub(max_rows.saturating_sub(1)).min(rows.len().saturating_sub(max_rows));
            let first = if active { first } else { 0 };
            for (i, row) in rows.iter().enumerate().skip(first).take(max_rows) {
                let ry = y + 2 + (i - first) as i32;
                let is_sel = i == sel;
                if is_sel {
                    ui::set_bg(buf, cx - 1, ry, col_w + 1, theme::HILITE_BG);
                    let glow = mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.2));
                    put(buf, cx - 2, ry, "▶", bold(glow));
                }
                match *row {
                    Row::Cash => {
                        let v = if col == 0 { self.give_cash } else { self.get_cash };
                        let have = g.players[owner as usize].cash;
                        put(buf, cx, ry, "Cash", fg(theme::TEXT));
                        let field = format!("[{:>8}]", b.money(v));
                        put(buf, cx + 12, ry, &field, bold(if v > have { theme::RED } else { theme::GOLD }));
                        put(buf, cx + 24, ry, &format!("of {}", b.money(have)), fg(theme::DIM));
                    }
                    Row::Cards => {
                        let n = if col == 0 { self.give_cards } else { self.get_cards };
                        let have = g.players[owner as usize].cards.len();
                        put(buf, cx, ry, &format!("Jail cards  [{n}] of {have}"), fg(theme::TEXT));
                    }
                    Row::Prop(p) => {
                        let list = if col == 0 { &self.give } else { &self.get };
                        let on = list.contains(&p);
                        let prop = g.props[p as usize];
                        let locked = !tradeable(g, p);
                        let mark = if on { "[x]" } else { "[ ]" };
                        let grp = board::space(p).group.unwrap();
                        put(buf, cx, ry, mark, bold(if on { theme::GREEN } else { theme::DIM }));
                        put(buf, cx + 4, ry, "█", fg(group_color(grp)));
                        let name_style = if locked {
                            fg(theme::FAINT)
                        } else if on {
                            bold(theme::TEXT)
                        } else {
                            fg(theme::TEXT)
                        };
                        put(buf, cx + 6, ry, &clip(b.name(p), (col_w - 20).max(8) as usize), name_style);
                        let tag = if locked {
                            "buildings".to_string()
                        } else if prop.mortgaged {
                            format!("mortg. {}", b.money(board::price(p)))
                        } else {
                            b.money(board::price(p))
                        };
                        put_right(buf, cx + col_w - 1, ry, &tag, fg(theme::DIM));
                    }
                }
            }
            if rows.len() > max_rows {
                put(buf, cx, y + 2 + max_rows as i32, "  ... more (scroll with ↑↓)", fg(theme::FAINT));
            }
        }

        // Summary and checks.
        let t = self.trade();
        let fy = r.bottom() as i32 - 6;
        put(buf, x0, fy - 1, &"─".repeat(r.width as usize - 6), fg(theme::FAINT));
        let face =
            format!("Face value: you give {}  ·  you get {}", b.money(t.face_given()), b.money(t.face_received()));
        put(buf, x0, fy, &face, fg(theme::TEXT));
        let (fee_me, _) = t.fees(g);
        if fee_me > 0 {
            put_right(
                buf,
                r.right() as i32 - 4,
                fy,
                &format!("you'd pay {} mortgage interest", b.money(fee_me)),
                fg(theme::DIM),
            );
        }
        if self.forced_available && self.counter.is_none() {
            let ok = t.forced_allowed();
            let (txt, col) = if self.forced {
                if ok {
                    ("FORCED TRADE ON: the bot must accept (F to turn off)".to_string(), theme::ACCENT)
                } else {
                    (
                        format!(
                            "FORCED TRADE ON, but you may get at most {} for this",
                            b.money((t.face_given() as f64 * config::FORCED_TRADE_MAX_RATIO) as i64)
                        ),
                        theme::RED,
                    )
                }
            } else {
                ("F: use your Forced Trade (once per match, up to 1.5x face value)".to_string(), theme::DIM)
            };
            put(buf, x0, fy + 1, &txt, bold(col));
        }
        let check = match t.validate(g) {
            Ok(()) => ("Ready to send.".to_string(), theme::GREEN),
            Err(e) => {
                let mut e = e.to_string();
                e.replace_range(..1, &e[..1].to_uppercase());
                (e, theme::DIM)
            }
        };
        put(buf, x0, fy + 2, &check.0, fg(check.1));
        let hint = match &self.hint {
            HintState::Armed => {
                let k = AdviceKind::Hint;
                Some((format!("Hint: {} tokens, {} XP. Press H again.", k.tokens(), k.xp(m.difficulty)), theme::GOLD))
            }
            HintState::Note(n) => Some((n.clone(), theme::RED)),
            HintState::Asking(_) => Some(("Asking ...".to_string(), theme::DIM)),
            HintState::Done(old, h) if *old == t => Some(match h {
                Hint::Accept => (format!("{} would accept this.", seat_name(self.partner)), theme::GREEN),
                Hint::Close => (format!("{} is close to saying yes.", seat_name(self.partner)), theme::GOLD),
                Hint::Far => (format!("{} is far from saying yes.", seat_name(self.partner)), theme::RED),
            }),
            _ => None,
        };
        if let Some((text, color)) = hint {
            put_right(buf, r.right() as i32 - 4, fy + 2, &text, bold(color));
        }
        hints(
            buf,
            r,
            r.bottom() as i32 - 2,
            &[
                ("↑↓", "choose"),
                ("←→", "side"),
                ("Tab", "player"),
                ("Space", "toggle"),
                ("0-9 +/-", "cash"),
                ("H", "hint"),
                ("Enter", if self.counter.is_some() { "send counter" } else { "send offer" }),
                ("Esc", "cancel"),
            ],
        );
    }
}

/// Whether a property could go into a trade at all right now.
fn tradeable(g: &Game, p: u8) -> bool {
    let grp = board::space(p).group.unwrap();
    !(grp.is_street() && g.group_has_buildings(grp))
}
