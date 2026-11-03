//! Drawing the match: board on the left; player cards, the action bar and
//! the event log on the right; dice, cards and offers in the board's middle.

use super::{GameScreen, Mode, auction, log};
use crate::anim::{self, ease_in_out, ease_out_back, ease_out_cubic, elapsed_ms, mix, progress, pulse};
use crate::app::{Services, render_status_strip};
use crate::config;
use crate::game::board::{self, Kind};
use crate::game::cards::{self, DeckKind};
use crate::game::{Event, HUMAN, LandMode, Phase};
use crate::match_state::Match;
use crate::ui::board::{BoardDraw, BoardLayout, draw_board, piece, seat_name};
use crate::ui::deed::{DEED_H, DEED_W, draw_deed};
use crate::ui::dice::{DIE_W, DieLook, draw_die};
use crate::ui::{self, bigtext, bold, clip, fg, group_color, put, put_centered, put_right, theme};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::time::Duration;

pub fn panel_width(c: Rect) -> u16 {
    ((c.width as f32 * 0.33) as u16).clamp(51, 72)
}

impl GameScreen {
    pub fn render(&self, buf: &mut Buffer, c: Rect, s: &Services) {
        let Some(m) = s.save.current_match.as_ref() else {
            return;
        };
        let title = format!(
            " MONOPOLY  ·  {}  ·  round {}",
            m.difficulty.name(),
            m.game.human_turns.max(1)
        );
        render_status_strip(buf, c, c.y as i32, s, &title);
        let pw = panel_width(c);
        // Row 1 stays free for toasts, as on every screen.
        let board_area = Rect::new(c.x, c.y + 2, c.width - pw - 1, c.height - 2);
        let layout = BoardLayout::fit(board_area);
        let draw = self.board_draw(m, s);
        draw_board(buf, &layout, &draw);
        self.render_center(buf, layout.center(), m, s);
        self.render_jail_flight(buf, &layout, s);

        let panel = Rect::new(c.right() - pw, c.y + 1, pw, c.height - 1);
        match &self.mode {
            Mode::Properties(pv) => pv.render(buf, panel, m, s),
            _ => self.render_panel(buf, panel, m, s),
        }
        let below = Rect::new(c.x, c.y + 1, c.width, c.height - 1);
        if let Mode::Trade(ed) = &self.mode {
            dim_area(buf, below, 0.7);
            ed.render(buf, c, m, s);
        }
        if let Mode::Pause(sel) = self.mode {
            dim_area(buf, below, 0.6);
            self.render_pause(buf, c, sel, s);
        }
        if let Some(start) = m.wait_started_at {
            dim_area(buf, below, 0.75);
            render_wait(buf, c, start, s);
        }
        if let Some(at) = self.closing {
            let p = ease_in_out(progress(at, s.now, 600));
            dim_area(buf, c, p);
        }
    }

    fn board_draw<'a>(&'a self, m: &Match, s: &Services) -> BoardDraw<'a> {
        let now = s.now;
        let mut positions: Vec<(u8, bool)> = self.view.players.iter().map(|p| (p.pos, false)).collect();
        if let Some(cur) = &self.current {
            match cur.step.event {
                Event::Move { player, from, steps, .. } => {
                    let n = steps.unsigned_abs() as f32;
                    let total = elapsed_ms(cur.start, cur.end).max(1);
                    let p = progress(cur.start, now, total) * n;
                    let k = (p.floor() as i32).min(n as i32);
                    let pos = (from as i32 + k * steps.signum() as i32).rem_euclid(40) as u8;
                    let lifted = p.fract() < 0.45 && (k as f32) < n && k > 0;
                    positions[player as usize] = (pos, lifted);
                }
                Event::GoToJail { .. } => {}
                _ => {}
            }
        }
        let mut built = [1.0f32; 40];
        for (i, at) in self.built_at.iter().enumerate() {
            if let Some(at) = at {
                built[i] = progress(*at, now, config::BUILD_POP_MS);
            }
        }
        let fade = self
            .bankrupt_at
            .iter()
            .map(|at| at.map_or(0.0, |at| progress(at, now, config::BANKRUPT_FADE_MS)))
            .collect();
        let sweep = self.sweep.and_then(|(g, who, at)| {
            let p = progress(at, now, config::SET_SWEEP_MS);
            (p < 1.0).then(|| (g, p, mix(piece(who, s.save.profile.skin).1, theme::GOLD, 0.5)))
        });
        BoardDraw {
            view: &self.view,
            board: s.save.settings.board,
            skin: s.save.profile.skin,
            positions,
            highlight: self.highlight(m, s),
            go_flash: self
                .go_flash_at
                .map_or(0.0, |at| 1.0 - progress(at, now, config::GO_FLASH_MS)),
            sweep,
            built,
            fade,
            t: s.t(),
            show_pot: m.game.rules.free_parking,
            hidden: match self.current.as_ref().map(|c| &c.step.event) {
                Some(Event::GoToJail { player, .. }) => Some(*player),
                _ => None,
            },
            odds: self.odds_shown(m).map(|odds| {
                let mut tint = [(0.0, false); 40];
                for (t, o) in tint.iter_mut().zip(odds) {
                    *t = (o.chance as f32, o.cost > 0);
                }
                tint
            }),
        }
    }

    /// Off to jail: the piece flies straight across the board, over
    /// everything, trailing sparks.
    fn render_jail_flight(&self, buf: &mut Buffer, l: &BoardLayout, s: &Services) {
        let Some(cur) = &self.current else { return };
        let Event::GoToJail { player, from, .. } = cur.step.event else { return };
        let total = elapsed_ms(cur.start, cur.end).max(1);
        let p = progress(cur.start, s.now, total);
        let (x0, y0) = l.cell_center(from);
        let (x1, y1) = l.jail_slot();
        let at = |q: f32| -> (i32, i32) {
            let k = ease_in_out(q.clamp(0.0, 1.0));
            (
                (x0 as f32 + (x1 - x0) as f32 * k).round() as i32,
                (y0 as f32 + (y1 - y0) as f32 * k).round() as i32,
            )
        };
        let (glyph, color) = piece(player, s.save.profile.skin);
        // A short hover before take-off, then the flight.
        let q = ((p - 0.12) / 0.88).max(0.0);
        for k in (1..=7).rev() {
            let tq = q - k as f32 * 0.03;
            if tq <= 0.0 {
                continue;
            }
            let (tx, ty) = at(tq);
            let spark = if k <= 2 { "•" } else { "·" };
            let c = mix(mix(color, theme::RED, 0.4), theme::FAINT, k as f32 / 8.0);
            put(buf, tx, ty, spark, bold(c));
        }
        let (x, y) = at(q);
        let flash = if q > 0.0 && q < 1.0 { 0.3 * pulse(s.t(), 0.25) } else { 0.0 };
        put(buf, x, y, glyph, bold(mix(color, theme::TEXT, flash)).bg(theme::MODAL_BG));
    }

    fn highlight(&self, m: &Match, s: &Services) -> Option<(u8, Color)> {
        if let Mode::Properties(pv) = &self.mode {
            return Some((pv.sel, theme::GOLD));
        }
        if !self.idle() {
            return None;
        }
        let g = &m.game;
        let _ = s;
        match &g.phase {
            Phase::Rolled { a, b } if g.actor() == Some(HUMAN) => {
                let me = &g.players[HUMAN as usize];
                if me.in_jail && a != b {
                    return None;
                }
                Some(((me.pos + a + b) % 40, theme::PLAYER))
            }
            Phase::Buy { pos } => Some((*pos, theme::GREEN)),
            Phase::Auction(a) => Some((a.pos, theme::GOLD)),
            _ => None,
        }
    }

    // ---- the middle of the board ------------------------------------------------

    /// The landing odds, while they're paid for and you're about to throw.
    fn odds_shown(&self, m: &Match) -> Option<[crate::bot::advice::Odds; 40]> {
        let g = &m.game;
        let live = m.odds_turn == Some(g.turn_no)
            && !self.odds_hidden
            && self.idle()
            && g.actor() == Some(HUMAN)
            && g.pending_trade.is_none()
            && matches!(g.phase, Phase::PreRoll | Phase::PostRoll);
        live.then(|| crate::bot::advice::landing_odds(g, HUMAN))
    }

    /// The likeliest squares for the next throw.
    fn render_odds(&self, buf: &mut Buffer, r: Rect, odds: &[crate::bot::advice::Odds; 40], m: &Match, s: &Services) {
        let b = s.save.settings.board;
        let mut rows: Vec<(usize, crate::bot::advice::Odds)> =
            odds.iter().copied().enumerate().filter(|(_, o)| o.chance > 0.0).collect();
        rows.sort_by(|a, b| b.1.chance.total_cmp(&a.1.chance));
        rows.truncate((r.height as usize).saturating_sub(4).min(12));
        let w = 46.min(r.width);
        let h = rows.len() as u16 + 4;
        let p = ui::centered(r, w, h);
        ui::panel(buf, p, theme::GOLD, Some(("NEXT THROW", theme::GOLD)), Some(theme::CENTER_BG));
        let x = p.x as i32 + 2;
        let right = p.right() as i32 - 3;
        for (i, (pos, o)) in rows.iter().enumerate() {
            let y = p.y as i32 + 1 + i as i32;
            let pos = *pos as u8;
            let chance = if o.chance < 0.01 { " <1%".to_string() } else { format!("{:>3.0}%", o.chance * 100.0) };
            put(buf, x, y, &chance, bold(theme::TEXT));
            put(buf, x + 5, y, &ui::clip(b.name(pos), w as usize - 22), fg(theme::TEXT));
            let free = board::is_ownable(pos) && m.game.props[pos as usize].owner.is_none();
            let (cost, color) = if o.cost > 0 {
                (format!("pay {}", b.money(o.cost)), theme::RED)
            } else if free {
                ("for sale".to_string(), theme::GREEN)
            } else {
                ("safe".to_string(), theme::DIM)
            };
            put_right(buf, right, y, &cost, fg(color));
        }
        put_centered(buf, p, p.bottom() as i32 - 2, "O hides this", fg(theme::FAINT));
    }

    fn render_center(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        if !m.rolloff_shown {
            self.render_rolloff(buf, r, m, s);
            return;
        }
        let y0 = r.y as i32;
        // Banner: whose turn.
        self.render_banner(buf, r, m, s);

        let card_live = self.card.as_ref().filter(|c| {
            elapsed_ms(c.start, now) < c.flip_ms + config::CARD_READ_MS
                && self.current.as_ref().is_some_and(|cur| matches!(cur.step.event, Event::Card { .. }))
        });
        let g = &m.game;
        let human_offer = g.pending_trade.as_ref().filter(|o| o.trade.to == HUMAN && self.idle());
        let area_y = y0 + 2;
        let area_h = r.height as i32 - 6;
        let area = Rect::new(r.x + 1, area_y as u16, r.width - 2, area_h.max(1) as u16);

        if let Some(c) = card_live {
            self.render_card(buf, area, c, s);
        } else if let Some(offer) = human_offer {
            render_offer(buf, area, m, s, offer);
        } else if let Phase::Auction(a) = &g.phase {
            auction::render(buf, area, m, s, a, self.auction_bid, self.idle());
        } else if let Mode::Properties(pv) = &self.mode {
            let x = r.x as i32 + (r.width as i32 - DEED_W as i32) / 2;
            let y = area_y + (area_h - DEED_H as i32) / 2;
            draw_deed(buf, x, y, pv.sel, s.save.settings.board, &self.view, s.save.profile.skin);
        } else if let (Phase::Buy { pos }, true) = (&g.phase, self.idle() && g.actor() == Some(HUMAN)) {
            self.render_buy(buf, area, m, s, *pos);
        } else if let Some(odds) = self.odds_shown(m) {
            self.render_odds(buf, area, &odds, m, s);
        } else {
            self.render_logo_and_dice(buf, area, m, s);
        }
        if g.is_over() && self.idle() {
            self.render_game_over(buf, r, m, s);
        }
        if self.bankrupt_choice {
            render_bankrupt_choice(buf, area, s, m.daily.is_none());
        }

        // Bottom lines: message, bank and pot.
        self.render_message(buf, r, m, s);
        let b = s.save.settings.board;
        let mut info = format!(
            "Bank: {} houses · {} hotels",
            self.view.houses, self.view.hotels
        );
        if g.rules.free_parking {
            info.push_str(&format!("   ·   Free Parking pot {}", b.money(self.view.pot)));
        }
        let mut rules = Vec::new();
        if !g.rules.auctions {
            rules.push("no auctions");
        } else if g.rules.auction_to_lander {
            rules.push("auction money to the lander");
        }
        if g.rules.go_bonus {
            rules.push("400 on GO");
        }
        if g.rules.double_free {
            rules.push("no rent on doubles");
        }
        let w = r.width as usize - 2;
        put_centered(buf, r, r.bottom() as i32 - 2, &clip(&info, w), fg(theme::DIM).bg(theme::CENTER_BG));
        if !rules.is_empty() {
            let line = format!("House rules: {}", rules.join(" · "));
            put_centered(buf, r, r.bottom() as i32 - 1, &clip(&line, w), fg(theme::FAINT).bg(theme::CENTER_BG));
        }
    }

    fn render_banner(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let p = if self.idle() { m.game.current() } else { self.turn_owner };
        let (_, color) = piece(p, s.save.profile.skin);
        let text = if p == HUMAN {
            format!("YOUR TURN  ·  round {}", m.game.human_turns.max(1))
        } else {
            let pl = &m.game.players[p as usize];
            let kind = pl.bot.map_or("", |k| k.name());
            format!("{}'S TURN  ·  {kind} {}", seat_name(p).to_uppercase(), pl.style.name())
        };
        let slide = 1.0 - ease_out_cubic(progress(self.banner_at, now, 450));
        let w = text.chars().count() as i32 + 8;
        let x = r.x as i32 + (r.width as i32 - w) / 2 + (slide * 30.0) as i32;
        let glow = mix(color, theme::TEXT, 0.2 * pulse(s.t(), 2.0));
        let faded = mix(glow, theme::CENTER_BG, slide);
        put(buf, x, r.y as i32 + 1, &format!("━━  {text}  ━━"), bold(faded).bg(theme::CENTER_BG));
    }

    fn render_logo_and_dice(&self, buf: &mut Buffer, area: Rect, m: &Match, s: &Services) {
        let t = s.t();
        let now = s.now;
        let logo = "MONOPOLY";
        let lw = bigtext::width(logo);
        let band_w = lw + 8;
        let bx = area.x as i32 + (area.width as i32 - band_w) / 2;
        let spare = (area.height as i32 - 17).max(0);
        let by = area.y as i32 + spare / 3;
        for row in 0..7 {
            ui::set_bg(buf, bx, by + row, band_w, theme::LOGO_RED);
        }
        let sweep = (t * 18.0) % 120.0 - 30.0;
        bigtext::draw(buf, bx + 4, by + 1, logo, |col, _| {
            let glint = (1.0 - ((col as f32 - sweep).abs() / 5.0)).max(0.0);
            mix(Color::Rgb(250, 246, 236), theme::GOLD, glint * 0.8)
        });

        // Dice.
        let dy = by + 9;
        let gap = 4;
        let dx = area.x as i32 + (area.width as i32 - (2 * DIE_W + gap)) / 2;
        match &self.dice {
            Some(d) => {
                let tumbling = now < d.end;
                let frame = elapsed_ms(s.start, now) / 60;
                for (i, face) in [d.shown.0, d.shown.1].into_iter().enumerate() {
                    let mut look = DieLook::plain(face);
                    let mut bob = 0;
                    if tumbling {
                        look.single_line = (frame + i as u64).is_multiple_of(2);
                        bob = if (frame / 2 + i as u64).is_multiple_of(2) { -1 } else { 0 };
                        look.pip = mix(theme::DIE, theme::DIM, 0.3);
                    } else {
                        let p = progress(d.end, now, 320);
                        if p < 1.0 {
                            look.border = ui::dice::land_color(theme::DIE, p);
                            look.bold_border = true;
                        } else {
                            let (_, color) = piece(d.player, s.save.profile.skin);
                            look.border = mix(theme::DIE, color, 0.35);
                        }
                        if d.a == d.b {
                            look.border = anim::rainbow(t * 0.7 + i as f32 * 0.3);
                        }
                    }
                    draw_die(buf, dx + i as i32 * (DIE_W + gap), dy + bob, look);
                }
                if !tumbling {
                    let total = format!("{} + {} = {}{}", d.a, d.b, d.a + d.b, if d.a == d.b { "   doubles!" } else { "" });
                    put_centered(buf, area, dy + 6, &total, bold(theme::TEXT).bg(theme::CENTER_BG));
                } else {
                    put_centered(buf, area, dy + 6, "rolling ...", fg(theme::DIM).bg(theme::CENTER_BG));
                }
            }
            None => {
                for i in 0..2 {
                    ui::dice::draw_empty(buf, dx + i * (DIE_W + gap), dy, mix(theme::FAINT, theme::DIM, pulse(t + i as f32, 2.4) * 0.6));
                }
            }
        }
        let _ = m;
    }

    fn render_buy(&self, buf: &mut Buffer, area: Rect, m: &Match, s: &Services, pos: u8) {
        let b = s.save.settings.board;
        let total_w = DEED_W as i32 + 4 + 34;
        let x = area.x as i32 + (area.width as i32 - total_w) / 2;
        let y = area.y as i32 + (area.height as i32 - DEED_H as i32) / 2;
        draw_deed(buf, x, y, pos, b, &self.view, s.save.profile.skin);
        let tx = x + DEED_W as i32 + 4;
        let cash = m.game.players[HUMAN as usize].cash;
        let price = board::price(pos);
        put(buf, tx, y + 2, "FOR SALE", bold(theme::GREEN).bg(theme::CENTER_BG));
        put(buf, tx, y + 4, &clip(b.name(pos), 34), bold(theme::TEXT).bg(theme::CENTER_BG));
        put(buf, tx, y + 5, &format!("Price {}", b.money(price)), fg(theme::TEXT).bg(theme::CENTER_BG));
        put(buf, tx, y + 6, &format!("You have {}", b.money(cash)), fg(theme::DIM).bg(theme::CENTER_BG));
        let grp = board::space(pos).group.unwrap();
        let mine = m.game.owned_in_group(HUMAN, grp);
        let n = grp.members().len();
        if mine + 1 == n {
            put(buf, tx, y + 8, "Completes your set!", bold(theme::GOLD).bg(theme::CENTER_BG));
        } else if mine > 0 {
            put(buf, tx, y + 8, &format!("You'd own {} of {n}", mine + 1), fg(theme::GOLD).bg(theme::CENTER_BG));
        }
        let glow = mix(theme::GREEN, theme::TEXT, pulse(s.t(), 1.4));
        put(buf, tx, y + 10, "Y", bold(glow).bg(theme::CENTER_BG));
        put(buf, tx + 2, y + 10, "buy", fg(theme::TEXT).bg(theme::CENTER_BG));
        put(buf, tx + 8, y + 10, "N", bold(theme::TEXT).bg(theme::CENTER_BG));
        let decline = if m.game.rules.auctions { "auction it" } else { "leave it" };
        put(buf, tx + 10, y + 10, decline, fg(theme::TEXT).bg(theme::CENTER_BG));
        if cash < price {
            put(buf, tx, y + 12, "Not enough cash: P to raise it", fg(theme::RED).bg(theme::CENTER_BG));
        }
    }

    fn render_card(&self, buf: &mut Buffer, area: Rect, c: &super::CardShow, s: &Services) {
        let now = s.now;
        let el = elapsed_ms(c.start, now);
        let full_w: i32 = 50;
        let h: i32 = 11;
        let flip = c.flip_ms.max(1);
        let p = (el as f32 / flip as f32).min(1.0);
        let (front, scale) = if p < 0.5 { (false, 1.0 - 2.0 * p) } else { (true, 2.0 * p - 1.0) };
        let w = ((full_w as f32 * ease_out_cubic(scale)) as i32).max(2);
        let cx = area.x as i32 + area.width as i32 / 2;
        let x = cx - w / 2;
        let y = area.y as i32 + (area.height as i32 - h) / 2;
        let deck_color = match c.deck {
            DeckKind::Chance => Color::Rgb(244, 160, 40),
            DeckKind::Chest => Color::Rgb(86, 150, 236),
        };
        let title = c.deck.title();
        let paper = Color::Rgb(244, 238, 222);
        let bg = if front { paper } else { deck_color };
        let r = Rect::new(x.max(0) as u16, y.max(0) as u16, w as u16, h as u16);
        ui::clear(buf, r, Some(bg));
        // Edge shading sells the turn.
        let edge = mix(bg, Color::Rgb(0, 0, 0), 0.25);
        for row in 0..h {
            ui::set_bg(buf, x, y + row, 1, edge);
            ui::set_bg(buf, x + w - 1, y + row, 1, edge);
        }
        if !front {
            if w > 12 {
                let mark = if c.deck == DeckKind::Chance { "?" } else { "▣" };
                let bw = bigtext::width("?");
                if c.deck == DeckKind::Chance && w > bw + 4 {
                    bigtext::draw(buf, cx - bw / 2, y + 3, "?", |_, _| Color::Rgb(255, 250, 235));
                } else {
                    put(buf, cx, y + 5, mark, bold(Color::Rgb(255, 250, 235)).bg(bg));
                }
            }
            return;
        }
        if w < full_w - 4 {
            return;
        }
        let ink = Color::Rgb(40, 34, 30);
        put_centered(buf, r, y + 1, title, bold(deck_color).bg(paper));
        put_centered(buf, r, y + 2, &"─".repeat(title.len() + 4), fg(mix(deck_color, paper, 0.4)).bg(paper));
        let text = cards::text(c.deck, c.card, s.save.settings.board);
        for (i, line) in ui::wrap(&text, (full_w - 6) as usize).iter().enumerate().take(5) {
            put_centered(buf, r, y + 4 + i as i32, line, Style::new().fg(ink).bg(paper).add_modifier(Modifier::BOLD));
        }
        let by = format!("drawn by {}", seat_name(c.player));
        put_centered(buf, r, y + h - 2, &by, fg(mix(ink, paper, 0.5)).bg(paper));
    }

    fn render_rolloff(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let el = elapsed_ms(self.rolloff_start, now);
        let round_ms = config::ROLLOFF_ROUND_MS;
        let rounds = &m.game.rolloff;
        let ri = ((el / round_ms) as usize).min(rounds.len().saturating_sub(1));
        let in_round = el.saturating_sub(ri as u64 * round_ms);
        let done = el >= rounds.len() as u64 * round_ms;
        put_centered(buf, r, r.y as i32 + 1, "ROLLING FOR TURN ORDER", bold(theme::GOLD).bg(theme::CENTER_BG));
        let sub = if ri > 0 && !done { "a tie: those players roll again" } else { "highest roll goes first" };
        put_centered(buf, r, r.y as i32 + 2, sub, fg(theme::DIM).bg(theme::CENTER_BG));
        let Some(round) = rounds.get(ri) else { return };
        let row_h = 5;
        let top = r.y as i32 + 3;
        let bx = r.x as i32 + (r.width as i32 - (14 + 2 * DIE_W + 2 + 16)) / 2;
        let mut rng = rand::rng();
        for (i, &(p, a, b)) in round.iter().enumerate() {
            let y = top + i as i32 * row_h;
            let (glyph, color) = piece(p, s.save.profile.skin);
            put(buf, bx, y + 2, &format!("{glyph} {}", seat_name(p)), bold(color).bg(theme::CENTER_BG));
            let settle = 650 + i as u64 * 150;
            let tumbling = in_round < settle && !done;
            for (k, face) in [a, b].into_iter().enumerate() {
                let face = if tumbling { rand::RngExt::random_range(&mut rng, 1..=6) } else { face };
                let mut look = DieLook::plain(face);
                look.single_line = tumbling && (elapsed_ms(s.start, now) / 80 + k as u64).is_multiple_of(2);
                look.border = if tumbling { theme::DIM } else { mix(theme::DIE, color, 0.4) };
                draw_die(buf, bx + 14 + k as i32 * (DIE_W + 2), y, look);
            }
            if !tumbling {
                put(buf, bx + 14 + 2 * DIE_W + 4, y + 2, &format!("= {}", a + b), bold(theme::TEXT).bg(theme::CENTER_BG));
            }
        }
        if done {
            let order: Vec<String> = m
                .game
                .order
                .iter()
                .enumerate()
                .map(|(i, &p)| format!("{}. {} {}", i + 1, piece(p, s.save.profile.skin).0, seat_name(p)))
                .collect();
            let line = order.join("    ");
            put_centered(buf, r, r.bottom() as i32 - 3, &line, bold(theme::GOLD).bg(theme::CENTER_BG));
        }
        put_centered(buf, r, r.bottom() as i32 - 2, "any key to skip", fg(theme::FAINT).bg(theme::CENTER_BG));
    }

    fn render_game_over(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let g = &m.game;
        let won = g.winner == Some(HUMAN);
        // A round-limited match you finished: your place, not a bankruptcy.
        let place = (g.rules.round_limit.is_some() && !g.players[HUMAN as usize].bankrupt).then(|| {
            let me = g.net_worth(HUMAN);
            1 + (1..g.players.len() as u8).filter(|&p| g.net_worth(p) > me).count()
        });
        let text = match place {
            Some(p) => ["1ST PLACE", "2ND PLACE", "3RD PLACE", "4TH PLACE"][p - 1],
            None if won => "YOU WIN!",
            None => "BANKRUPT",
        };
        let t = s.t();
        let w = bigtext::width(text);
        let x = r.x as i32 + (r.width as i32 - w) / 2;
        let y = r.y as i32 + r.height as i32 / 2 - 4;
        ui::clear(buf, Rect::new(r.x + 2, (y - 1) as u16, r.width - 4, 8), Some(theme::MODAL_BG));
        bigtext::draw_shadowed(buf, x, y, text, Color::Rgb(30, 30, 40), |col, row| {
            if won {
                anim::rainbow(t * 0.6 + col as f32 * 0.025 + row as f32 * 0.04)
            } else if place.is_some() {
                mix(theme::GOLD, theme::FAINT, 0.2 * pulse(t + col as f32 * 0.05, 3.0))
            } else {
                mix(theme::RED, theme::FAINT, 0.2 * pulse(t + col as f32 * 0.05, 3.0))
            }
        });
        if let Some(limit) = g.rules.round_limit.filter(|_| place.is_some()) {
            let who = match g.winner {
                Some(w) if w != HUMAN => format!("{} is worth the most", seat_name(w)),
                _ => "you're worth the most".to_string(),
            };
            let line = format!("{limit} rounds are up: {who}.");
            put_centered(buf, r, y + 6, &line, bold(theme::TEXT).bg(theme::MODAL_BG));
        } else if !won && let Some(w) = g.winner {
            let (glyph, color) = piece(w, s.save.profile.skin);
            put_centered(buf, r, y + 6, &format!("{glyph} {} wins the match", seat_name(w)), bold(color).bg(theme::MODAL_BG));
        }
    }

    fn render_message(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        let y = r.bottom() as i32 - 4;
        let shake = self.shake_at.map_or(0, |at| {
            let p = progress(at, now, 350);
            if p < 1.0 { ((p * 30.0).sin() * 3.0 * (1.0 - p)) as i32 } else { 0 }
        });
        if let Some(msg) = &self.message
            && elapsed_ms(msg.at, now) < 5_000
        {
            let text = clip(&msg.text, r.width as usize - 2);
            let x = r.x as i32 + (r.width as i32 - text.chars().count() as i32) / 2 + shake;
            put(buf, x, y, &text, bold(msg.color).bg(theme::CENTER_BG));
            return;
        }
        let g = &m.game;
        let (text, color) = if !self.idle() {
            (String::new(), theme::DIM)
        } else if let Some(a) = g.actor()
            && a != HUMAN
        {
            let dots = ".".repeat(1 + (elapsed_ms(s.start, now) / 400 % 3) as usize);
            let what = if g.pending_trade.is_some() { "is considering the offer" } else { "is thinking" };
            (format!("{} {what}{dots}", seat_name(a)), theme::DIM)
        } else {
            (self.preview_text(m, s), theme::TEXT)
        };
        put_centered(buf, r, y, &clip(&text, r.width as usize - 2), fg(color).bg(theme::CENTER_BG));
    }

    /// For the re-roll decision: where these dice would take you.
    fn preview_text(&self, m: &Match, s: &Services) -> String {
        let g = &m.game;
        let b = s.save.settings.board;
        let Phase::Rolled { a, b: d2 } = g.phase else { return String::new() };
        let me = &g.players[HUMAN as usize];
        if me.in_jail && a != d2 {
            return "No doubles: you'd stay in jail".into();
        }
        if !me.in_jail && a == d2 && g.doubles == 2 {
            return "Third doubles in a row: that's jail!".into();
        }
        let dest = (me.pos + a + d2) % 40;
        let sp = board::space(dest);
        let free = a == d2 && !me.in_jail && g.rules.double_free;
        let what = match sp.kind {
            Kind::Street | Kind::Railroad | Kind::Utility if free && g.props[dest as usize].owner != Some(HUMAN) => {
                "doubles: no rent, no buying".to_string()
            }
            Kind::Street | Kind::Railroad | Kind::Utility => match g.props[dest as usize].owner {
                None => format!("for sale at {}", b.money(sp.price as i64)),
                Some(HUMAN) => "yours".into(),
                Some(o) => {
                    let rent = g.rent(dest, a + d2, LandMode::Normal);
                    format!("{}'s: rent {}", seat_name(o), b.money(rent))
                }
            },
            Kind::Tax(t) => format!("pay {}", b.money(t as i64)),
            Kind::GoToJail => "straight to jail".into(),
            Kind::Chance | Kind::Chest => "draw a card".into(),
            Kind::FreeParking if g.rules.free_parking => format!("jackpot {}", b.money(g.pot)),
            _ => "safe".into(),
        };
        format!("→ {} ({what})", b.name(dest))
    }

    // ---- right-hand panel ----------------------------------------------------------

    fn render_panel(&self, buf: &mut Buffer, p: Rect, m: &Match, s: &Services) {
        let players_h = 2 + 4 * m.game.players.len() as u16;
        let actions_h = 9;
        let pr = Rect::new(p.x, p.y + 1, p.width, players_h);
        self.render_players(buf, pr, m, s);
        let ar = Rect::new(p.x, pr.bottom(), p.width, actions_h);
        self.render_actions(buf, ar, m, s);
        let lr = Rect::new(p.x, ar.bottom(), p.width, p.bottom().saturating_sub(ar.bottom()));
        self.render_log(buf, lr, m, s);
    }

    fn render_players(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let now = s.now;
        ui::panel(buf, r, theme::PANEL, Some(("PLAYERS", theme::TEXT)), None);
        let b = s.save.settings.board;
        let current = if self.idle() { m.game.current() } else { self.turn_owner };
        let x = r.x as i32 + 2;
        let right = r.right() as i32 - 3;
        // Seat order until the roll-off has been shown, then turn order.
        let order: Vec<u8> = if m.rolloff_shown { m.game.order.clone() } else { (0..m.game.players.len() as u8).collect() };
        for (row, &seat) in order.iter().enumerate() {
            let y = r.y as i32 + 1 + row as i32 * 4;
            let pl = &self.view.players[seat as usize];
            let (glyph, color) = piece(seat, s.save.profile.skin);
            let fade = self.bankrupt_at[seat as usize].map_or(0.0, |at| progress(at, now, config::BANKRUPT_FADE_MS));
            let c = |col: Color| mix(col, theme::FAINT, fade);
            if seat == current && !pl.bankrupt {
                ui::set_bg(buf, r.x as i32 + 1, y, r.width as i32 - 2, theme::HILITE_BG);
                let bob = (pulse(s.t(), 1.2) * 1.4) as i32;
                put(buf, x - 1 + bob.min(1), y, "▶", bold(theme::GOLD));
            }
            let kind = pl.bot.map_or(String::new(), |k| format!("{} {}", k.name().to_lowercase(), pl.style.name()));
            let mut name_style = bold(c(color));
            if pl.bankrupt {
                name_style = name_style.add_modifier(Modifier::CROSSED_OUT);
            }
            put(buf, x + 1, y, glyph, bold(c(color)));
            put(buf, x + 3, y, seat_name(seat), name_style);
            put(buf, x + 4 + seat_name(seat).len() as i32, y, &kind, fg(c(theme::DIM)));
            if pl.bankrupt {
                put_right(buf, right, y, "BANKRUPT", bold(c(theme::RED)));
            } else {
                let cash = self.cash_shown[seat as usize].round() as i64;
                let moving = (cash - pl.cash).abs() > 0;
                let cash_color = if !moving {
                    theme::TEXT
                } else if cash < pl.cash {
                    theme::GREEN
                } else {
                    theme::RED
                };
                let nw = format!("worth {}", b.money(self.net_worth_view(seat)));
                put_right(buf, right, y, &nw, fg(theme::DIM));
                let cash_s = b.money(cash);
                let cash_right = right - nw.chars().count() as i32 - 2;
                put_right(buf, cash_right, y, &cash_s, bold(cash_color));
                // Floating +/- amounts.
                if let Some(pop) = self.popups.iter().rev().find(|p| p.seat == seat) {
                    let age = pop.at.elapsed().as_millis() as f32 / 1800.0;
                    let txt = if pop.amount >= 0 { format!("+{}", b.money(pop.amount)) } else { b.money(pop.amount) };
                    let col = if pop.amount >= 0 { theme::GREEN } else { theme::RED };
                    let px = cash_right - cash_s.chars().count() as i32 - txt.chars().count() as i32 - 1;
                    put(buf, px, y, &txt, bold(mix(col, theme::MODAL_BG, age.max(0.0))));
                }
            }
            // Property strip, by group.
            let mut px = x + 1;
            for grp in board::Group::ALL {
                for &pos in grp.members() {
                    let prop = self.view.props[pos as usize];
                    let (ch, col) = if prop.owner == Some(seat) {
                        if prop.mortgaged { ("▒", mix(group_color(grp), theme::FAINT, 0.6)) } else { ("█", group_color(grp)) }
                    } else {
                        ("·", theme::FAINT)
                    };
                    put(buf, px, y + 1, ch, fg(c(col)));
                    px += 1;
                }
                px += 1;
            }
            let mut tags = Vec::new();
            if pl.in_jail {
                tags.push((format!("JAIL {}/3", pl.jail_attempts), theme::RED));
            }
            if !pl.cards.is_empty() {
                tags.push((format!("▣{}", pl.cards.len()), theme::GOLD));
            }
            let mut tx = right;
            for (t, col) in tags.iter().rev() {
                put_right(buf, tx, y + 1, t, bold(c(*col)));
                tx -= t.chars().count() as i32 + 1;
            }
            // Summary.
            let sets = m.game.monopolies().iter().filter(|&&(g, o)| o == seat && g.is_street()).count();
            let (houses, hotels) = self.view.props.iter().filter(|p| p.owner == Some(seat)).fold((0, 0), |(h, t), p| {
                if p.houses == 5 { (h, t + 1) } else { (h + p.houses as u32, t) }
            });
            let mortgaged = self.view.props.iter().filter(|p| p.owner == Some(seat) && p.mortgaged).count();
            let summary = if pl.bankrupt {
                "out of the game".to_string()
            } else {
                let mut parts = vec![format!("{sets} set{}", if sets == 1 { "" } else { "s" })];
                if houses > 0 {
                    parts.push(format!("{houses} ▪"));
                }
                if hotels > 0 {
                    parts.push(format!("{hotels} ■"));
                }
                if mortgaged > 0 {
                    parts.push(format!("{mortgaged} mortgaged"));
                }
                parts.push(format!("on {}", clip(b.name(pl.pos), 22)));
                parts.join(" · ")
            };
            put(buf, x + 1, y + 2, &clip(&summary, r.width as usize - 6), fg(c(theme::DIM)));
        }
    }

    fn net_worth_view(&self, seat: u8) -> i64 {
        let pl = &self.view.players[seat as usize];
        let props: i64 = self
            .view
            .props
            .iter()
            .enumerate()
            .filter(|(_, p)| p.owner == Some(seat))
            .map(|(pos, p)| {
                let pos = pos as u8;
                (if p.mortgaged { board::price(pos) / 2 } else { board::price(pos) })
                    + p.houses as i64 * board::house_cost(pos)
            })
            .sum();
        pl.cash + props
    }

    fn render_actions(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        let g = &m.game;
        let human = g.actor() == Some(HUMAN) && self.idle();
        let border = if human { mix(theme::PLAYER, theme::TEXT, 0.2 * pulse(s.t(), 1.6)) } else { theme::PANEL };
        ui::panel(buf, r, border, Some(("ACTIONS", if human { theme::PLAYER } else { theme::TEXT })), None);
        let b = s.save.settings.board;
        let x = r.x as i32 + 2;
        let w = r.width as usize - 4;
        let mut lines: Vec<(String, Color)> = Vec::new();
        let mut keys: Vec<(&str, String)> = Vec::new();
        let tokens = s.save.profile.tokens;
        let token_line = |lines: &mut Vec<(String, Color)>| {
            if g.token_usable() {
                lines.push((format!("Tokens: {tokens} (one per turn)"), theme::GOLD));
            } else if g.wait_eligible() {
                lines.push(("Out of tokens: you may wait 5 min for one (once)".into(), theme::GOLD));
            }
        };
        if !self.idle() {
            if self.turn_owner == HUMAN {
                lines.push(("...".into(), theme::DIM));
                keys.push(("Space", "skip animation".into()));
            } else {
                let speed = s.save.settings.bot_speed.name();
                lines.push((format!("{} is playing (bot speed: {speed})", seat_name(self.turn_owner)), theme::DIM));
                keys.push(("any key", "fast-forward".into()));
            }
        } else if let Some(a) = g.actor()
            && a != HUMAN
        {
            if g.spectating() {
                lines.push(("You're bankrupt: watching the bots finish.".into(), theme::DIM));
                keys.push(("E", "end the match now".into()));
            } else {
                lines.push((format!("{} is playing", seat_name(a)), theme::DIM));
            }
            keys.push(("any key", "fast-forward".into()));
            keys.push(("P", "properties".into()));
        } else if let Some(offer) = &g.pending_trade {
            let name = seat_name(offer.trade.from);
            lines.push((format!("{name} offers you a trade (see the board)."), theme::GOLD));
            keys.push(("Y", "accept".into()));
            keys.push(("N", "reject".into()));
            if offer.depth < config::MAX_TRADE_DEPTH {
                keys.push(("C", "counter".into()));
            }
        } else {
            let me = &g.players[HUMAN as usize];
            match &g.phase {
                Phase::PreRoll => {
                    if me.in_jail {
                        lines.push((format!("You're in jail (try {} of 3).", me.jail_attempts + 1), theme::RED));
                        keys.push(("Space", "roll for doubles".into()));
                        keys.push(("F", format!("pay {}", b.money(config::JAIL_FINE))));
                        if !me.cards.is_empty() {
                            keys.push(("C", "use your card".into()));
                        }
                    } else if g.doubles > 0 {
                        lines.push(("Doubles! Roll again.".into(), theme::GOLD));
                        keys.push(("Space", "roll".into()));
                    } else {
                        lines.push(("Your turn.".into(), theme::PLAYER));
                        keys.push(("Space", "roll".into()));
                    }
                    keys.push(("P", "properties".into()));
                    keys.push(("T", "trade".into()));
                }
                Phase::Rolled { a, b: d2 } => {
                    lines.push((format!("You rolled {a} + {d2}. Keep it or throw again?"), theme::TEXT));
                    token_line(&mut lines);
                    keys.push(("Space", "move".into()));
                    if g.token_usable() {
                        keys.push(("E", "re-roll (1 token)".into()));
                    }
                    if g.wait_eligible() {
                        keys.push(("W", "wait 5 min for a token".into()));
                    }
                }
                Phase::Buy { pos } => {
                    lines.push((format!("Buy {} for {}?", b.name(*pos), b.money(board::price(*pos))), theme::GREEN));
                    keys.push(("Y", "buy".into()));
                    keys.push(("N", if g.rules.auctions { "auction".into() } else { "decline".into() }));
                    keys.push(("P", "properties".into()));
                }
                Phase::Auction(_) => {
                    lines.push(("Auction: your bid.".into(), theme::GOLD));
                    lines.push(("Short of cash? Mortgage (P) or trade (T) first.".into(), theme::DIM));
                    keys.push(("↑↓", "±10".into()));
                    keys.push(("←→", "±100".into()));
                    keys.push(("Enter", "bid".into()));
                    keys.push(("N", "drop out".into()));
                    keys.push(("P", "properties".into()));
                    keys.push(("T", "trade".into()));
                }
                Phase::Pay(p) => {
                    lines.push((pay_text(m, s, p), theme::RED));
                    token_line(&mut lines);
                    keys.push(("Space", "pay".into()));
                    if g.token_usable() {
                        keys.push(("S", "skip it (1 token)".into()));
                    }
                    if g.wait_eligible() {
                        keys.push(("W", "wait 5 min for a token".into()));
                    }
                }
                Phase::Debt(p) => {
                    lines.push((format!("{} You have {}.", pay_text(m, s, p), b.money(me.cash)), theme::RED));
                    let can = me.cash + g.raisable(HUMAN);
                    if self.bankrupt_choice {
                        lines.clear();
                        lines.push(("Declare bankruptcy? Everything goes to your creditor.".into(), theme::RED));
                        keys.push(("B", "bankrupt, end the match".into()));
                        keys.push(("S", "bankrupt, watch the rest".into()));
                        keys.push(("Esc", "not yet".into()));
                    } else if can < p.amount {
                        lines.push((format!("Even selling everything to the bank only raises {}.", b.money(can)), theme::RED));
                        lines.push(("A trade might still save you.".into(), theme::TEXT));
                        keys.push(("T", "trade".into()));
                        keys.push(("B", "declare bankruptcy".into()));
                    } else {
                        lines.push((format!("Sell, mortgage or trade to raise {}.", b.money(p.amount - me.cash)), theme::TEXT));
                        keys.push(("A", "auto-raise".into()));
                        keys.push(("P", "properties".into()));
                        keys.push(("T", "trade".into()));
                        keys.push(("Space", "pay".into()));
                    }
                    if p.kind.skippable() && g.token_usable() {
                        keys.push(("S", "skip it (1 token)".into()));
                    }
                }
                Phase::PostRoll => {
                    if g.doubles > 0 && !me.in_jail {
                        lines.push(("Doubles: you roll again.".into(), theme::GOLD));
                        keys.push(("Space", "next roll".into()));
                    } else {
                        lines.push(("Build, trade, or end your turn.".into(), theme::TEXT));
                        keys.push(("Space", "end turn".into()));
                    }
                    if g.reroll_possible(HUMAN) {
                        token_line(&mut lines);
                        if g.token_usable() {
                            keys.push(("E", "roll again (1 token)".into()));
                        }
                        if g.wait_eligible() {
                            keys.push(("W", "wait 5 min for a token".into()));
                        }
                    }
                    keys.push(("P", "properties".into()));
                    keys.push(("T", "trade".into()));
                }
                Phase::GameOver => lines.push(("The match is over.".into(), theme::GOLD)),
            }
        }
        if human && !self.bankrupt_choice && m.daily.is_none() {
            if self.advisor.is_some() {
                lines.push(("The advisor is thinking ...".into(), theme::DIM));
            } else if let Some(note) = &self.advisor_note {
                lines.push((note.clone(), theme::ACCENT));
            } else if crate::bot::advice::has_a_choice(g, HUMAN) {
                keys.push(("H", "advisor".into()));
            }
            if matches!(g.phase, Phase::PreRoll | Phase::PostRoll) && g.pending_trade.is_none() {
                keys.push(("O", "odds".into()));
            }
        }
        let mut y = r.y as i32 + 1;
        for (text, color) in &lines {
            for l in ui::wrap(text, w) {
                if y < r.bottom() as i32 - 3 {
                    put(buf, x, y, &l, fg(*color));
                    y += 1;
                }
            }
        }
        // Keys, wrapped onto as many lines as needed.
        let mut ky = r.bottom() as i32 - 3;
        let mut kx = x;
        if !self.bankrupt_choice {
            keys.push(("Esc", "menu".into()));
        }
        for (k, d) in &keys {
            let len = k.chars().count() + d.chars().count() + 3;
            if kx + len as i32 > r.right() as i32 - 2 {
                ky += 1;
                kx = x;
            }
            if ky >= r.bottom() as i32 - 1 {
                break;
            }
            let glow = if human { mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.4)) } else { theme::TEXT };
            put(buf, kx, ky, k, bold(glow));
            put(buf, kx + k.chars().count() as i32 + 1, ky, d, fg(theme::DIM));
            kx += len as i32;
        }
    }

    fn render_log(&self, buf: &mut Buffer, r: Rect, m: &Match, s: &Services) {
        if r.height < 3 {
            return;
        }
        let title = if self.log_scroll > 0 { "EVENT LOG (scrolled: PgDn)" } else { "EVENT LOG" };
        ui::panel(buf, r, theme::PANEL, Some((title, theme::TEXT)), None);
        let b = s.save.settings.board;
        let skin = s.save.profile.skin;
        let w = r.width as usize - 4;
        let hidden = self.queue.len();
        let shown = m.log.len().saturating_sub(hidden);
        let rows = r.height as usize - 2;
        // Build wrapped lines from the newest backwards.
        let mut lines: Vec<Vec<(String, Color)>> = Vec::new();
        let need = rows + self.log_scroll;
        for entry in m.log[..shown].iter().rev() {
            let segs = log::describe(&entry.event, b, skin);
            if segs.is_empty() {
                continue;
            }
            // Newest first, so a remark goes in before the line it follows.
            if let Some(r) = &entry.remark {
                let (_, color) = piece(r.player, skin);
                let said = vec![(format!("  {}: \"{}\"", seat_name(r.player), r.text), mix(color, theme::DIM, 0.45))];
                for l in wrap_segments(&said, w).into_iter().rev() {
                    lines.push(l);
                }
            }
            let wrapped = wrap_segments(&segs, w);
            for l in wrapped.into_iter().rev() {
                lines.push(l);
            }
            if lines.len() >= need {
                break;
            }
        }
        let start = self.log_scroll.min(lines.len().saturating_sub(rows));
        let visible: Vec<_> = lines.iter().skip(start).take(rows).collect();
        let newest_age = self
            .current
            .as_ref()
            .map(|c| c.start.elapsed())
            .unwrap_or(Duration::from_secs(9));
        for (i, segs) in visible.iter().enumerate() {
            let y = r.bottom() as i32 - 2 - i as i32;
            let mut x = r.x as i32 + 2;
            let fresh = i == 0 && start == 0 && newest_age < Duration::from_millis(400);
            let age_fade = if i > rows / 2 { (i - rows / 2) as f32 / rows as f32 } else { 0.0 };
            for (text, color) in segs.iter() {
                let mut col = mix(*color, theme::FAINT, age_fade);
                if fresh {
                    col = mix(theme::GOLD, col, newest_age.as_millis() as f32 / 400.0);
                }
                put(buf, x, y, text, fg(col));
                x += text.chars().count() as i32;
            }
        }
    }

    fn render_pause(&self, buf: &mut Buffer, c: Rect, sel: usize, s: &Services) {
        let r = ui::centered(c, 46, 10);
        ui::panel(buf, r, theme::GOLD, Some(("PAUSED", theme::GOLD)), Some(theme::MODAL_BG));
        let items = [
            "Resume".to_string(),
            "Save & exit to main menu".to_string(),
            format!("Bot speed: {}", s.save.settings.bot_speed.name()),
            format!("Sound: {}", if s.sound.muted { "off" } else { "on" }),
        ];
        for (i, it) in items.iter().enumerate() {
            let y = r.y as i32 + 2 + i as i32;
            if i == sel {
                ui::set_bg(buf, r.x as i32 + 2, y, r.width as i32 - 4, theme::HILITE_BG);
                put(buf, r.x as i32 + 3, y, "▶", bold(theme::GOLD).bg(theme::HILITE_BG));
                put(buf, r.x as i32 + 6, y, it, bold(theme::TEXT).bg(theme::HILITE_BG));
            } else {
                put(buf, r.x as i32 + 6, y, it, fg(theme::DIM));
            }
        }
        put_centered(buf, r, r.bottom() as i32 - 3, "The match is saved as you play.", fg(theme::FAINT));
        put_centered(buf, r, r.bottom() as i32 - 2, "Quit the game from the main menu.", fg(theme::FAINT));
    }
}

fn pay_text(m: &Match, s: &Services, p: &crate::game::Payment) -> String {
    let b = s.save.settings.board;
    let amount = b.money(p.amount);
    match (p.kind, p.to) {
        (crate::game::PayKind::Rent, crate::game::Payee::Player(o)) => {
            format!("Pay {amount} rent to {} for {}.", seat_name(o), b.name(p.pos))
        }
        (crate::game::PayKind::Tax, _) => format!("Pay {amount} {}.", b.name(p.pos)),
        (_, crate::game::Payee::Player(o)) => format!("Pay {amount} to {}.", seat_name(o)),
        _ => {
            let _ = m;
            format!("Pay {amount}.")
        }
    }
}

/// Word-wraps coloured segments into lines of at most `w` cells.
pub fn wrap_segments(segs: &[(String, Color)], w: usize) -> Vec<Vec<(String, Color)>> {
    // Words keep the space in front of them, so colours stay put.
    let mut words: Vec<(String, Color)> = Vec::new();
    for (text, color) in segs {
        let mut cur = String::new();
        for ch in text.chars() {
            if ch == ' ' && !cur.trim().is_empty() {
                words.push((std::mem::take(&mut cur), *color));
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            words.push((cur, *color));
        }
    }
    let mut lines: Vec<Vec<(String, Color)>> = vec![Vec::new()];
    let mut len = 0usize;
    for (mut word, color) in words {
        if len + word.chars().count() > w && len > 0 {
            lines.push(Vec::new());
            len = 0;
            word = word.trim_start().to_string();
        }
        let word: String = word.chars().take(w.saturating_sub(len)).collect();
        len += word.chars().count();
        lines.last_mut().unwrap().push((word, color));
    }
    lines
}

fn render_offer(buf: &mut Buffer, area: Rect, m: &Match, s: &Services, offer: &crate::game::trade::TradeOffer) {
    let t = &offer.trade;
    let b = s.save.settings.board;
    let w = (area.width as i32 - 4).min(74);
    let h = (area.height as i32).min(19);
    let r = Rect::new((area.x as i32 + (area.width as i32 - w) / 2) as u16, (area.y as i32 + (area.height as i32 - h) / 2) as u16, w as u16, h as u16);
    let (glyph, color) = piece(t.from, s.save.profile.skin);
    let title = if offer.depth == 0 {
        format!("{glyph} {} OFFERS YOU A TRADE", seat_name(t.from).to_uppercase())
    } else {
        format!("{glyph} {} COUNTERS", seat_name(t.from).to_uppercase())
    };
    let pop = ease_out_back(1.0);
    let _ = pop;
    ui::panel(buf, r, color, Some((&title, color)), Some(theme::MODAL_BG));
    let col_w = (w - 6) / 2;
    let lx = r.x as i32 + 2;
    let rx = lx + col_w + 2;
    let y = r.y as i32 + 2;
    put(buf, lx, y, "YOU GIVE", bold(theme::RED));
    put(buf, rx, y, "YOU GET", bold(theme::GREEN));
    let list = |props: &[u8], cash: i64, cards: u8| -> Vec<(String, Color)> {
        let mut v: Vec<(String, Color)> = props
            .iter()
            .map(|&p| {
                let mort = if m.game.props[p as usize].mortgaged { " (mortgaged)" } else { "" };
                let col = board::space(p).group.map(group_color).unwrap_or(theme::TEXT);
                (format!("█ {}{mort}", b.name(p)), col)
            })
            .collect();
        if cash > 0 {
            v.push((format!("  {} cash", b.money(cash)), theme::GOLD));
        }
        if cards > 0 {
            v.push((format!("  {cards} Get Out of Jail Free card(s)"), theme::GOLD));
        }
        if v.is_empty() {
            v.push(("  nothing".into(), theme::DIM));
        }
        v
    };
    // The offer is from them: what they get is what you give.
    for (i, (text, col)) in list(&t.get, t.get_cash, t.get_cards).iter().enumerate() {
        let (block, rest) = text.split_at(text.char_indices().nth(2).map_or(0, |(i, _)| i));
        put(buf, lx, y + 2 + i as i32, block, fg(*col));
        put(buf, lx + 2, y + 2 + i as i32, &clip(rest, col_w as usize - 2), fg(theme::TEXT));
    }
    for (i, (text, col)) in list(&t.give, t.give_cash, t.give_cards).iter().enumerate() {
        let (block, rest) = text.split_at(text.char_indices().nth(2).map_or(0, |(i, _)| i));
        put(buf, rx, y + 2 + i as i32, block, fg(*col));
        put(buf, rx + 2, y + 2 + i as i32, &clip(rest, col_w as usize - 2), fg(theme::TEXT));
    }
    let face = format!(
        "Face value: you give {}  ·  you get {}",
        b.money(t.face_received()),
        b.money(t.face_given())
    );
    put_centered(buf, r, r.bottom() as i32 - 4, &face, fg(theme::DIM));
    let glow = mix(theme::GOLD, theme::TEXT, pulse(s.t(), 1.4));
    let mut keys = vec![("Y", "accept"), ("N", "reject")];
    if offer.depth < config::MAX_TRADE_DEPTH {
        keys.push(("C", "counter-offer"));
    }
    let total: i32 = keys.iter().map(|(k, d)| (k.len() + d.len() + 4) as i32).sum();
    let mut kx = r.x as i32 + (w - total) / 2;
    for (k, d) in keys {
        put(buf, kx, r.bottom() as i32 - 2, k, bold(glow));
        put(buf, kx + 2, r.bottom() as i32 - 2, d, fg(theme::TEXT));
        kx += (k.len() + d.len() + 4) as i32;
    }
}

/// The three ways out when the debt can't be paid.
fn render_bankrupt_choice(buf: &mut Buffer, area: Rect, s: &Services, can_watch: bool) {
    let r = ui::centered(area, 60, 11);
    ui::panel(buf, r, theme::RED, Some(("BANKRUPT?", theme::RED)), Some(theme::MODAL_BG));
    put_centered(buf, r, r.y as i32 + 2, "Selling everything still can't cover this debt.", fg(theme::TEXT));
    let glow = mix(theme::GOLD, theme::TEXT, 0.3 * pulse(s.t(), 1.3));
    let mut options = vec![("B", "Declare bankruptcy: the match ends now")];
    if can_watch {
        options.push(("S", "Declare bankruptcy and watch the bots finish"));
    }
    options.push(("Esc", "Not yet: go back"));
    for (i, (k, d)) in options.iter().enumerate() {
        let y = r.y as i32 + 4 + i as i32 * 2;
        put(buf, r.x as i32 + 4, y, k, bold(glow));
        put(buf, r.x as i32 + 10, y, d, fg(theme::TEXT));
    }
}

fn dim_area(buf: &mut Buffer, c: Rect, p: f32) {
    for y in c.top()..c.bottom() {
        for x in c.left()..c.right() {
            if let Some(cell) = buf.cell_mut((x, y)) {
                let fgc = cell.fg;
                let bgc = cell.bg;
                cell.set_fg(mix(fgc, Color::Rgb(0, 0, 0), p * 0.8));
                if let Color::Rgb(..) = bgc {
                    cell.set_bg(mix(bgc, Color::Rgb(0, 0, 0), p * 0.8));
                }
            }
        }
    }
}

/// Full block while waiting 5 minutes for a token.
fn render_wait(buf: &mut Buffer, c: Rect, start: u64, s: &Services) {
    let total = config::wait_token_ms();
    let elapsed = s.wall.saturating_sub(start).min(total);
    let r = ui::centered(c, 70, 16);
    ui::panel(buf, r, theme::GOLD, Some(("WAITING FOR YOUR TOKEN", theme::GOLD)), Some(theme::MODAL_BG));
    let t = s.t();
    let clock = ui::fmt_mmss(total - elapsed);
    let w = bigtext::width(&clock);
    let x = r.x as i32 + (r.width as i32 - w) / 2;
    bigtext::draw(buf, x, r.y as i32 + 2, &clock, |col, row| {
        mix(theme::GOLD, theme::BOT, 0.5 + 0.5 * ((t * 2.0 + col as f32 * 0.2 + row as f32 * 0.3).sin()))
    });
    let frac = elapsed as f32 / total.max(1) as f32;
    let hx = r.x as i32 + 6;
    let hy = r.y as i32 + 2;
    let top = ((1.0 - frac) * 2.0).ceil() as usize;
    let bot = (frac * 2.0).ceil() as usize;
    let sand = |filled: bool| if filled { bold(theme::GOLD) } else { fg(theme::FAINT) };
    put(buf, hx, hy, "▁▁▁▁▁", fg(theme::DIM));
    put(buf, hx, hy + 1, "╲███╱", sand(top >= 2));
    put(buf, hx, hy + 2, " ╲█╱ ", sand(top >= 1));
    put(buf, hx, hy + 3, " ╱·╲ ", sand((elapsed / 500).is_multiple_of(2) && frac < 1.0));
    put(buf, hx, hy + 4, "╱███╲", sand(bot >= 1));
    put(buf, hx, hy + 5, "▔▔▔▔▔", fg(theme::DIM));
    ui::bar(buf, r.x as i32 + 4, r.y as i32 + 8, r.width - 8, frac, theme::BOT, theme::GOLD);
    put_centered(buf, r, r.y as i32 + 10, "Rest your eyes for a moment. Nothing else is possible:", fg(theme::TEXT));
    put_centered(buf, r, r.y as i32 + 11, "no moves, no menu, and the bots wait too.", fg(theme::TEXT));
    put_centered(buf, r, r.y as i32 + 12, "Closing the game won't skip it.", fg(theme::TEXT));
    put_centered(buf, r, r.y as i32 + 14, &format!("{} of 5 min waited", ui::fmt_min_floor(elapsed)), fg(theme::DIM));
}
