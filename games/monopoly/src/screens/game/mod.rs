//! The match screen. The engine runs ahead instantly; every event it emits
//! (with a snapshot of the board right after it) becomes a step that this
//! screen plays back as animation, so the board always shows a consistent
//! moment in time. Bots think on a worker thread and act only when the
//! animation has caught up.

mod auction;
mod log;
mod remarks;
mod property;
mod render;
mod trade;
mod worker;

use crate::anim::{elapsed_ms, progress};
use crate::app::{ModalKind, Nav, Screen, Services, finish_match};
use crate::bot::advice;
use crate::config::{self, AdviceKind};
use crate::game::board::Group;
use crate::game::cards::DeckKind;
use crate::game::grudge::Foul;
use crate::game::{Action, CollectWhy, Event, HUMAN, Payee, Phase, View};
use crate::match_state::Match;
use crate::screens::results::ResultsScreen;
use crate::sound::Sfx;
use crate::ui::theme;
use crossterm::event::{KeyCode, KeyEvent};
use property::PropertyView;
use rand::RngExt;
use ratatui::style::Color;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};
use trade::{HintState, TradeEditor};
use worker::Worker;


struct Step {
    event: Event,
    view: View,
    /// Whose turn it was.
    owner: u8,
    turn: u32,
}

struct Running {
    step: Step,
    start: Instant,
    end: Instant,
}

enum Mode {
    Board,
    Properties(PropertyView),
    Trade(TradeEditor),
    Pause(usize),
}

struct Popup {
    seat: u8,
    amount: i64,
    at: Instant,
}

struct DiceShow {
    a: u8,
    b: u8,
    shown: (u8, u8),
    start: Instant,
    end: Instant,
    next_flip: Instant,
    player: u8,
}

struct CardShow {
    deck: DeckKind,
    card: u8,
    player: u8,
    start: Instant,
    flip_ms: u64,
}

struct Msg {
    text: String,
    color: Color,
    at: Instant,
}

pub struct GameScreen {
    mode: Mode,
    queue: VecDeque<Step>,
    current: Option<Running>,
    view: View,
    turn_owner: u8,
    turn_seen: u32,
    cash_shown: Vec<f32>,
    popups: Vec<Popup>,
    dice: Option<DiceShow>,
    card: Option<CardShow>,
    /// When each square last got a building, and how long its animation runs.
    built_at: [Option<(Instant, u64)>; 40],
    /// When a hotel on each square was sold back down to houses.
    razed_at: [Option<Instant>; 40],
    sweep: Option<(Group, u8, Instant)>,
    bankrupt_at: Vec<Option<Instant>>,
    go_flash_at: Option<Instant>,
    hop_ticks: i32,
    worker: Worker,
    bot_due: Option<Instant>,
    ff_turn: Option<u32>,
    message: Option<Msg>,
    shake_at: Option<Instant>,
    closing: Option<Instant>,
    game_over_at: Option<Instant>,
    banner_at: Instant,
    fresh_turn: Option<u32>,
    /// When the play session ran out: whose turn it was, and which turn.
    time_up_at: Option<(u8, u32)>,
    rolloff_start: Instant,
    /// Roll-off rounds whose dice sound has played.
    rolloff_sounded: usize,
    log_scroll: usize,
    /// Asking how to go bankrupt: end now, or watch the rest.
    bankrupt_choice: bool,
    auction_bid: i64,
    auction_pos: Option<(u32, u8, i64)>,
    last_frame: Instant,
    /// Advice pressed once, waiting for the press that confirms the price.
    advice_armed: Option<(AdviceKind, Instant)>,
    /// The advisor thinking on its own thread.
    advisor: Option<Receiver<advice::Advice>>,
    /// Background Monte Carlo checks of offers you turned down: whether each
    /// was good for you, and whose it was.
    verdicts: Vec<(u8, Receiver<bool>)>,
    /// What the advisor said about the decision in front of you.
    advisor_note: Option<String>,
    /// The odds were paid for, but you've hidden them for now.
    odds_hidden: bool,
}

impl GameScreen {
    pub fn new(s: &Services) -> Self {
        let now = s.now;
        let m = s.save.current_match.as_ref().expect("a match");
        let view = m.game.view();
        let cash_shown = view.players.iter().map(|p| p.cash as f32).collect();
        let bankrupt_at = view
            .players
            .iter()
            .map(|p| p.bankrupt.then(|| now - Duration::from_secs(10)))
            .collect();
        let dice = (m.game.dice.0 > 0).then(|| DiceShow {
            a: m.game.dice.0,
            b: m.game.dice.1,
            shown: m.game.dice,
            start: now - Duration::from_secs(5),
            end: now - Duration::from_secs(5),
            next_flip: now,
            player: m.game.current(),
        });
        GameScreen {
            mode: Mode::Board,
            queue: VecDeque::new(),
            current: None,
            view,
            turn_owner: m.game.current(),
            turn_seen: m.game.turn_no,
            cash_shown,
            popups: Vec::new(),
            dice,
            card: None,
            built_at: [None; 40],
            razed_at: [None; 40],
            sweep: None,
            bankrupt_at,
            go_flash_at: None,
            hop_ticks: 0,
            worker: Worker::new(&m.game),
            bot_due: None,
            ff_turn: None,
            message: None,
            shake_at: None,
            closing: None,
            game_over_at: None,
            banner_at: now,
            fresh_turn: (m.game.phase == Phase::PreRoll && m.game.manage_count == 0)
                .then_some(m.game.turn_no),
            time_up_at: None,
            rolloff_start: now,
            rolloff_sounded: 0,
            log_scroll: 0,
            bankrupt_choice: false,
            auction_bid: 0,
            auction_pos: None,
            last_frame: now,
            advice_armed: None,
            advisor: None,
            verdicts: Vec::new(),
            advisor_note: None,
            odds_hidden: false,
        }
    }

    fn say(&mut self, text: impl Into<String>, color: Color, now: Instant) {
        self.message = Some(Msg {
            text: text.into(),
            color,
            at: now,
        });
    }

    fn nope(&mut self, text: impl Into<String>, now: Instant) {
        let mut text: String = text.into();
        if let Some(first) = text.get(..1) {
            text = first.to_uppercase() + &text[1..];
        }
        self.say(text, theme::RED, now);
        self.shake_at = Some(now);
    }

    fn idle(&self) -> bool {
        self.current.is_none() && self.queue.is_empty()
    }

    fn rolloff_ms(m: &Match) -> u64 {
        m.game.rolloff.len() as u64 * config::ROLLOFF_ROUND_MS + 1800
    }

    /// True right at a turn boundary, which is where a play session may end:
    /// at the start of your next turn, or straight after your own turn if
    /// the time ran out while you were playing it.
    pub fn can_end_session(&self, s: &Services) -> bool {
        let Some(m) = s.save.current_match.as_ref() else {
            return true;
        };
        let g = &m.game;
        if m.wait_started_at.is_some()
            || self.closing.is_some()
            || self.game_over_at.is_some()
            || g.is_over()
            || !self.idle()
            || !m.rolloff_shown
            || g.pending_trade.is_some()
            || self.worker.busy()
            || g.phase != Phase::PreRoll
            || self.fresh_turn != Some(g.turn_no)
        {
            return false;
        }
        // While you watch from the sidelines any turn boundary will do.
        match self.time_up_at {
            Some((owner, turn)) => {
                g.turn_no > turn && (g.current() == HUMAN || owner == HUMAN || g.spectating())
            }
            None => g.current() == HUMAN || g.spectating(),
        }
    }

    pub fn close_for_break(&mut self, s: &mut Services) {
        self.mode = Mode::Board;
        self.worker.cancel();
        self.closing = Some(s.now);
        self.say("Play time is over, saving the match ...", theme::GOLD, s.now);
        s.persist();
    }

    pub fn start_wait(&mut self, s: &mut Services) {
        let wall = s.wall;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        if !m.game.wait_eligible() {
            return;
        }
        m.wait_started_at = Some(wall);
        m.game.tokens.wait_used = true;
        s.save.profile.stats.waits_taken += 1;
        s.persist();
    }

    // ---- per frame ------------------------------------------------------------

    pub fn update(&mut self, s: &mut Services) -> Nav {
        let now = s.now;
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        if let Some(at) = self.closing {
            return if elapsed_ms(at, now) > 650 { Nav::menu(s) } else { Nav::Stay };
        }
        self.poll_advice(s);
        if self.game_over_at.is_some_and(|at| now >= at) {
            return match finish_match(s) {
                Some(reward) => Nav::To(Screen::Results(ResultsScreen::new(reward, s))),
                None => Nav::menu(s),
            };
        }
        let wall = s.wall;
        let tokens = s.save.profile.tokens;
        let Some(m) = s.save.current_match.as_mut() else {
            return Nav::menu(s);
        };
        if m.daily.is_some() {
            // No tokens in a daily challenge, and so no 5-minute wait.
            m.game.tokens.tokens = 0;
            m.game.tokens.wait_used = true;
        } else {
            m.game.tokens.tokens = tokens;
        }
        m.game.grudges.enabled = s.save.settings.grudges;

        // The 5-minute token wait blocks everything.
        if let Some(start) = m.wait_started_at {
            if wall >= start + config::wait_token_ms() {
                m.wait_started_at = None;
                m.game.tokens.tokens += 1;
                s.save.profile.tokens += 1;
                s.save.profile.stats.tokens_earned += 1;
                s.play(Sfx::Alarm);
                self.say("Your token is here! Use it now or keep it.", theme::GOLD, now);
                s.persist();
            }
            return Nav::Stay;
        }

        // The turn-order roll-off plays first.
        if !m.rolloff_shown {
            let el = elapsed_ms(self.rolloff_start, now);
            let round = (el / config::ROLLOFF_ROUND_MS) as usize;
            let sound = round < m.game.rolloff.len() && round >= self.rolloff_sounded;
            if el >= Self::rolloff_ms(m) {
                m.rolloff_shown = true;
                self.banner_at = now;
                s.dirty = true;
            }
            if sound {
                self.rolloff_sounded = round + 1;
                s.play(Sfx::Roll);
            }
            return Nav::Stay;
        }

        // Track when the play session ran out.
        if s.save.pomodoro.time_up() {
            if self.time_up_at.is_none() {
                let m = s.save.current_match.as_ref().unwrap();
                self.time_up_at = Some((m.game.current(), m.game.turn_no));
            }
        } else {
            self.time_up_at = None;
        }

        self.collect_events(s);
        self.advance(s);
        self.glide(dt);

        let Some(m) = s.save.current_match.as_mut() else {
            return Nav::menu(s);
        };
        // A bot's answer that no longer matters (it isn't a bot's move any
        // more) must never leave the worker looking busy.
        // A trade hint is the one question asked on your move.
        let hint_asked = matches!(&self.mode, Mode::Trade(ed) if matches!(ed.hint, HintState::Asking(_)));
        if !hint_asked && self.worker.busy() && m.game.actor().is_none_or(|a| a == HUMAN) {
            self.worker.cancel();
        }
        if self.idle() {
            self.view = m.game.view();
            if m.game.is_over() {
                if self.game_over_at.is_none() {
                    self.game_over_at = Some(now + Duration::from_millis(2_200));
                    s.persist();
                }
            } else if let Some(actor) = m.game.actor()
                && actor != HUMAN
            {
                self.run_bot(s, actor);
            }
        }
        // Keep the auction bid box sensible.
        if let Some(m) = s.save.current_match.as_ref()
            && let Phase::Auction(a) = &m.game.phase
        {
            // Reset on a new auction or a new top bid only, so a half-typed bid survives.
            let key = (m.game.turn_no, a.pos, a.high);
            if self.auction_pos != Some(key) {
                self.auction_pos = Some(key);
                self.auction_bid = (a.high + 10).max(10);
            }
        }
        Nav::Stay
    }

    fn glide(&mut self, dt: f32) {
        let k = 1.0 - (-dt * 5.5).exp();
        for (i, p) in self.view.players.iter().enumerate() {
            let target = p.cash as f32;
            let shown = &mut self.cash_shown[i];
            *shown += (target - *shown) * k;
            if (target - *shown).abs() < 0.6 {
                *shown = target;
            }
        }
        self.popups.retain(|p| p.at.elapsed() < Duration::from_millis(1_800));
    }

    fn collect_events(&mut self, s: &mut Services) {
        let wall = s.wall;
        let Some(m) = s.save.current_match.as_mut() else {
            return;
        };
        let events = m.game.drain_events();
        if events.is_empty() {
            return;
        }
        let daily = m.daily.is_some();
        let mut xp_msgs = Vec::new();
        let mut new_badges = Vec::new();
        for (event, view) in events {
            if let Event::TurnStart { player } = event {
                self.turn_owner = player;
                self.turn_seen += 1;
                // Saved at every turn boundary (your own moves save at once,
                // the 3-second autosave covers the rest).
                s.dirty = true;
            }
            // A daily challenge counts for nothing outside itself.
            if !daily {
                let stats = &mut s.save.profile.stats;
                match &event {
                    Event::Bought { player: HUMAN, .. } => stats.properties_bought += 1,
                    Event::AuctionEnd { winner: Some(HUMAN), .. } => stats.properties_bought += 1,
                    Event::Built { player: HUMAN, level, .. } => {
                        if *level == 5 {
                            stats.hotels_built += 1;
                        } else {
                            stats.houses_built += 1;
                        }
                    }
                    Event::SetCompleted { player: HUMAN, .. } => stats.sets_completed += 1,
                    Event::Paid { from, to, amount, kind: crate::game::PayKind::Rent, .. } => {
                        if *from == HUMAN {
                            stats.rent_paid += amount;
                        }
                        if *to == Payee::Player(HUMAN) {
                            stats.rent_collected += amount;
                        }
                    }
                    Event::GoToJail { player: HUMAN, .. } => stats.times_jailed += 1,
                    Event::TradeDone { trade, .. } if trade.from == HUMAN || trade.to == HUMAN => {
                        stats.trades_made += 1
                    }
                    Event::Bankrupt { player, creditor: Payee::Player(HUMAN) } => {
                        // Bankrupting a bot pays out right away.
                        if let Some(kind) = m.game.players[*player as usize].bot {
                            stats.bots_bankrupted[kind.index()] += 1;
                            let (xp, ups) = s.save.profile.grant_xp(config::bankrupt_xp(kind), wall);
                            m.bankrupt_xp.push((*player, xp));
                            xp_msgs.push((format!("+{xp} XP: you bankrupted {}!", m.name(*player)), ups));
                        }
                    }
                    _ => {}
                }
            }
            m.recap.note(&event, &view);
            for b in crate::badges::moments(m, &view).into_iter().filter(|_| !daily) {
                if s.save.profile.award(b, wall) {
                    m.badges.push(b);
                    new_badges.push(b);
                }
            }
            let said = remarks::remark(m, &event);
            m.push_log(event.clone());
            if let Some(entry) = m.log.last_mut() {
                entry.remark = said;
            }
            self.queue.push_back(Step {
                event,
                view,
                owner: self.turn_owner,
                turn: self.turn_seen,
            });
        }
        // Totals may have crossed a career tier.
        let career = if daily { Vec::new() } else { s.save.profile.award_career(wall) };
        if let Some(m) = s.save.current_match.as_mut() {
            m.badges.extend(career.iter().copied());
        }
        new_badges.extend(career);
        for b in new_badges {
            s.play(Sfx::LevelUp);
            s.toast(format!("Badge earned: {} {}  ·  +{} tokens", b.icon(), b.name(), b.tokens()), theme::GOLD);
        }
        for (text, ups) in xp_msgs {
            s.toast(text, theme::ACCENT);
            if let Some(up) = ups.last() {
                s.play(Sfx::LevelUp);
                s.toast(
                    format!("Level up! Level {} · +{} tokens", up.level, ups.iter().map(|u| u.tokens).sum::<u64>()),
                    theme::GOLD,
                );
            }
            s.dirty = true;
        }
    }

    fn factor(&self, s: &Services, step: &Step) -> f32 {
        if step.owner == HUMAN {
            1.0
        } else if self.ff_turn == Some(step.turn) {
            0.0
        } else {
            s.save.settings.bot_speed.factor()
        }
    }

    fn duration(&self, s: &Services, step: &Step) -> u64 {
        let f = self.factor(s, step);
        let human = step.owner == HUMAN;
        let base = match &step.event {
            Event::TurnStart { .. } => {
                if human { 0 } else { 450 }
            }
            Event::Dice { .. } => config::DICE_TUMBLE_MS + 220,
            Event::Move { steps, .. } => steps.unsigned_abs() as u64 * config::HOP_MS + 120,
            Event::GoToJail { .. } => config::JAIL_FLIGHT_MS,
            Event::Card { .. } => config::CARD_FLIP_MS + config::CARD_READ_MS,
            Event::Bought { .. } | Event::Collected { .. } | Event::Skipped { .. } => config::BEAT_MS * 2,
            Event::Paid { kind: crate::game::PayKind::Rent, .. } => config::BEAT_MS * 2,
            Event::Paid { .. } | Event::LeftJail { .. } | Event::JailFail { .. } => config::BEAT_MS,
            Event::Built { .. } | Event::Sold { .. } | Event::Mortgaged { .. } | Event::Unmortgaged { .. } => {
                if human && step.event_player() == Some(HUMAN) { 120 } else { config::BEAT_MS }
            }
            Event::AuctionStart { .. } => config::BEAT_MS * 2,
            Event::Bid { .. } => 380,
            Event::AuctionPass { .. } => 260,
            Event::AuctionEnd { .. } => 700,
            Event::TradeProposed { .. } => 500,
            Event::TradeDone { .. } => 900,
            Event::TradeRejected { .. } => 500,
            Event::SetCompleted { .. } => config::SET_SWEEP_MS * 3 / 5,
            Event::InDebt { .. } => config::BEAT_MS,
            Event::Bankrupt { .. } => config::BANKRUPT_FADE_MS,
            _ => 0,
        };
        (base as f32 * f) as u64
    }

    fn advance(&mut self, s: &mut Services) {
        let now = s.now;
        // Hop ticks and the GO flash while a piece moves.
        if let Some(cur) = &self.current
            && let Event::Move { from, steps, .. } = cur.step.event
        {
            let n = steps.unsigned_abs() as i32;
            let total = elapsed_ms(cur.start, cur.end).max(1);
            let hop = ((progress(cur.start, now, total) * n as f32) as i32).min(n);
            while self.hop_ticks < hop {
                self.hop_ticks += 1;
                let pos = (from as i32 + self.hop_ticks * steps.signum() as i32).rem_euclid(40);
                if pos == 0 {
                    self.go_flash_at = Some(now);
                }
                if self.hop_ticks == hop {
                    s.play(Sfx::Move);
                }
            }
        }
        // Tumbling dice faces.
        if let Some(d) = &mut self.dice
            && now < d.end
            && now >= d.next_flip
        {
            let mut rng = rand::rng();
            d.shown = (rng.random_range(1..=6), rng.random_range(1..=6));
            let p = progress(d.start, now, elapsed_ms(d.start, d.end).max(1));
            d.next_flip = now + Duration::from_millis((45.0 + 110.0 * p * p) as u64);
        } else if let Some(d) = &mut self.dice
            && now >= d.end
        {
            d.shown = (d.a, d.b);
        }

        for _ in 0..500 {
            if let Some(cur) = &self.current {
                if now < cur.end {
                    break;
                }
                let cur = self.current.take().unwrap();
                self.view = cur.step.view;
            }
            let Some(step) = self.queue.pop_front() else {
                break;
            };
            let dur = self.duration(s, &step);
            self.start_step(s, &step, dur);
            if dur == 0 {
                self.view = step.view;
            } else {
                self.hop_ticks = 0;
                self.current = Some(Running {
                    step,
                    start: now,
                    end: now + Duration::from_millis(dur),
                });
            }
        }
    }

    fn start_step(&mut self, s: &mut Services, step: &Step, dur: u64) {
        let now = s.now;
        let human_turn = step.owner == HUMAN;
        if !matches!(step.event, Event::TurnStart { .. }) {
            self.fresh_turn = None;
        }
        match &step.event {
            Event::TurnStart { player } => {
                self.banner_at = now;
                self.fresh_turn = Some(step.turn_no_hint());
                self.bankrupt_choice = false;
                if *player == HUMAN {
                    self.ff_turn = None;
                }
            }
            Event::Dice { player, a, b, .. } => {
                let tumble = (config::DICE_TUMBLE_MS as f32 * self.factor(s, step)) as u64;
                self.dice = Some(DiceShow {
                    a: *a,
                    b: *b,
                    shown: (*a, *b),
                    start: now,
                    end: now + Duration::from_millis(tumble.min(dur)),
                    next_flip: now,
                    player: *player,
                });
                if dur > 0 || human_turn {
                    s.play(Sfx::Roll);
                }
            }
            Event::Salary { player, amount } => {
                self.popups.push(Popup { seat: *player, amount: *amount, at: now });
                self.go_flash_at = Some(now);
                if *player == HUMAN {
                    s.play(Sfx::CashIn);
                }
            }
            Event::GoToJail { .. } => s.play(Sfx::Jail),
            Event::Card { player, deck, card } => {
                self.card = Some(CardShow {
                    deck: *deck,
                    card: *card,
                    player: *player,
                    start: now,
                    flip_ms: (config::CARD_FLIP_MS as f32 * self.factor(s, step)) as u64,
                });
                if dur > 0 || human_turn {
                    s.play(Sfx::Card);
                }
            }
            Event::Bought { player, price, .. } => {
                self.popups.push(Popup { seat: *player, amount: -price, at: now });
                if *player == HUMAN {
                    s.play(Sfx::Coins);
                }
            }
            Event::Paid { from, to, amount, .. } => {
                self.popups.push(Popup { seat: *from, amount: -amount, at: now });
                if let Payee::Player(t) = to {
                    self.popups.push(Popup { seat: *t, amount: *amount, at: now });
                    if *t == HUMAN {
                        s.play(Sfx::CashIn);
                    }
                }
            }
            Event::Collected { player, amount, why } => {
                self.popups.push(Popup { seat: *player, amount: *amount, at: now });
                if *player == HUMAN || *why == CollectWhy::Pot {
                    s.play(Sfx::CashIn);
                }
            }
            Event::Skipped { .. } => s.play(Sfx::Coins),
            Event::Built { pos, player, level } => {
                let ms = if *level == 5 { config::HOTEL_ANIM_MS } else { config::BUILD_POP_MS };
                self.built_at[*pos as usize] = Some((now, ms));
                self.razed_at[*pos as usize] = None;
                if dur > 0 || *player == HUMAN {
                    s.play(Sfx::Build);
                }
            }
            Event::Sold { player, pos, refund, .. } => {
                if self.view.props[*pos as usize].houses == 5 {
                    self.razed_at[*pos as usize] = Some(now);
                    self.built_at[*pos as usize] = None;
                }
                self.popups.push(Popup { seat: *player, amount: *refund, at: now });
            }
            Event::Mortgaged { player, amount, .. } => {
                self.popups.push(Popup { seat: *player, amount: *amount, at: now });
            }
            Event::Unmortgaged { player, cost, .. } => {
                self.popups.push(Popup { seat: *player, amount: -cost, at: now });
            }
            Event::AuctionEnd { winner: Some(w), amount, .. } => {
                self.popups.push(Popup { seat: *w, amount: -amount, at: now });
                s.play(Sfx::Deal);
            }
            Event::TradeDone { trade, .. } => {
                s.play(Sfx::Deal);
                if trade.from == HUMAN || trade.to == HUMAN {
                    let other = if trade.from == HUMAN { trade.to } else { trade.from };
                    let name = crate::ui::board::seat_name(other);
                    self.say(format!("Deal! The trade with {name} went through."), theme::GREEN, now);
                }
            }
            Event::TradeRejected { trade } if trade.from == HUMAN => {
                let name = crate::ui::board::seat_name(trade.to);
                self.say(format!("{name} turned your offer down."), theme::BOT, now);
            }
            Event::TradeProposed { trade, depth } if trade.to == HUMAN => {
                let name = crate::ui::board::seat_name(trade.from);
                let what = if *depth == 0 { "offers you a trade" } else { "makes a counter-offer" };
                self.say(format!("{name} {what}: Y accept · N reject · C counter"), theme::GOLD, now);
            }
            Event::SetCompleted { group, player } => {
                self.sweep = Some((*group, *player, now));
            }
            Event::InDebt { player: HUMAN, amount } => {
                let m = s.save.current_match.as_ref().unwrap();
                let money = s.save.settings.board.money(*amount);
                let _ = m;
                self.say(format!("You owe {money}: sell, mortgage or trade (P, A to auto-raise, T)"), theme::RED, now);
            }
            Event::Bankrupt { player, .. } => {
                if let Some(slot) = self.bankrupt_at.get_mut(*player as usize) {
                    *slot = Some(now);
                }
                s.play(Sfx::Bankrupt);
            }
            _ => {}
        }
    }

    fn run_bot(&mut self, s: &mut Services, bot: u8) {
        let now = s.now;
        if self.worker.busy() {
            let Some(action) = self.worker.poll() else { return };
            let Some(m) = s.save.current_match.as_mut() else { return };
            if m.game.actor() != Some(bot) {
                return;
            }
            if m.game.apply(bot, action).is_err() {
                let fb = crate::bot::fallback(&m.game, bot);
                let _ = m.game.apply(bot, fb);
            }
            s.dirty = true;
            // Queue the animations at once, so no frame draws the board as
            // idle at the new phase (that lit the landing cell before the dice).
            self.collect_events(s);
            return;
        }
        if matches!(self.mode, Mode::Pause(_)) || s.modal.is_some() {
            return;
        }
        let Some(m) = s.save.current_match.as_ref() else { return };
        let speed = if self.ff_turn == Some(self.turn_seen) && m.game.current() != HUMAN {
            0.0
        } else {
            s.save.settings.bot_speed.factor()
        };
        // Answering you happens at a human pace even on Instant.
        let think = if m.game.pending_trade.is_some() && m.game.pending_trade.as_ref().unwrap().trade.from == HUMAN {
            700
        } else {
            (config::BOT_THINK_MS as f32 * speed) as u64
        };
        match self.bot_due {
            None => self.bot_due = Some(now + Duration::from_millis(think)),
            Some(due) if now >= due => {
                self.bot_due = None;
                self.worker.ask(&m.game, bot);
            }
            Some(_) => {}
        }
    }

    // ---- input ----------------------------------------------------------------

    /// Applies a decision of yours, with the token and item bookkeeping.
    fn act(&mut self, s: &mut Services, action: Action) -> bool {
        let now = s.now;
        let forced = matches!(action, Action::Propose(_, true));
        let Some(m) = s.save.current_match.as_mut() else {
            return false;
        };
        let before = m.game.tokens.tokens;
        let what = action.clone();
        // Turning down a bot's offer: was it good for you? Checked like the
        // Hard bot would, in the background, on the board as it was.
        let declined = match (&action, &m.game.pending_trade) {
            (Action::Reject, Some(o)) if o.trade.to == HUMAN && m.game.grudges.enabled => {
                Some((o.trade.from, o.trade.clone(), m.game.clone()))
            }
            _ => None,
        };
        match m.game.apply(HUMAN, action) {
            Ok(()) => {
                if m.game.tokens.tokens < before {
                    let p = &mut s.save.profile;
                    p.tokens = p.tokens.saturating_sub(1);
                    p.stats.tokens_spent += 1;
                    match what {
                        Action::Reroll => p.stats.rerolls += 1,
                        Action::SkipPayment => p.stats.payments_skipped += 1,
                        _ => {}
                    }
                }
                if let Some((bot, t, mut game)) = declined {
                    game.record = false;
                    game.events.clear();
                    game.pending_trade = None;
                    let (tx, rx) = channel();
                    let seed = rand::random::<u64>();
                    std::thread::spawn(move || {
                        use crate::bot::rollout::{self, Variant};
                        let vals = rollout::evaluate(&game, HUMAN, &[Variant::Base, Variant::Trade(t)], config::HARD_ROLLOUTS, seed);
                        let _ = tx.send(vals[1] - vals[0] > config::GRUDGE_GOOD_TRADE_EDGE);
                    });
                    self.verdicts.push((bot, rx));
                }
                if forced {
                    s.save.profile.forced_trade_items = s.save.profile.forced_trade_items.saturating_sub(1);
                    s.save.profile.stats.forced_trades_used += 1;
                }
                self.message = None;
                self.advisor_note = None;
                s.persist();
                // As for bots: queue the animations before the next draw.
                self.collect_events(s);
                true
            }
            Err(e) => {
                self.nope(e, now);
                false
            }
        }
    }

    pub fn key(&mut self, k: KeyEvent, s: &mut Services) -> Nav {
        let now = s.now;
        let Some(m) = s.save.current_match.as_ref() else {
            return Nav::menu(s);
        };
        // During the token wait nothing at all is possible.
        if m.wait_started_at.is_some() || self.closing.is_some() || self.game_over_at.is_some() {
            return Nav::Stay;
        }
        if !m.rolloff_shown {
            self.rolloff_start = now - Duration::from_millis(Self::rolloff_ms(m));
            return Nav::Stay;
        }
        match std::mem::replace(&mut self.mode, Mode::Board) {
            Mode::Pause(sel) => self.pause_key(sel, k, s),
            Mode::Properties(pv) => {
                self.mode = Mode::Properties(pv);
                self.property_key(k, s);
                Nav::Stay
            }
            Mode::Trade(ed) => {
                self.mode = Mode::Trade(ed);
                self.trade_key(k, s);
                Nav::Stay
            }
            Mode::Board => {
                self.board_key(k, s);
                Nav::Stay
            }
        }
    }

    fn skip_current(&mut self, now: Instant) {
        if let Some(cur) = &mut self.current {
            cur.end = now;
        }
        if let Some(c) = &mut self.card {
            c.start = now - Duration::from_millis(c.flip_ms + config::CARD_READ_MS);
        }
    }

    fn board_key(&mut self, k: KeyEvent, s: &mut Services) {
        let now = s.now;
        let m = s.save.current_match.as_ref().unwrap();
        let g = &m.game;
        if self.bankrupt_choice {
            match k.code {
                KeyCode::Char('b' | 'B') => {
                    self.bankrupt_choice = false;
                    self.act(s, Action::Bankrupt);
                }
                KeyCode::Char('s' | 'S') => {
                    self.bankrupt_choice = false;
                    if self.act(s, Action::BankruptWatch) {
                        self.say("You're out. Watching the bots play it out: E ends it any time.", theme::DIM, now);
                    }
                }
                KeyCode::Esc => {
                    self.bankrupt_choice = false;
                    s.play(Sfx::Click);
                }
                _ => {}
            }
            return;
        }
        if g.spectating() && matches!(k.code, KeyCode::Char('e' | 'E')) {
            self.worker.cancel();
            let m = s.save.current_match.as_mut().unwrap();
            m.game.stop_spectating();
            s.persist();
            return;
        }
        // On your bid PgUp/PgDn change the bid instead of scrolling the log.
        let bidding = self.idle()
            && g.pending_trade.is_none()
            && g.actor() == Some(HUMAN)
            && matches!(g.phase, Phase::Auction(_));
        match k.code {
            KeyCode::Esc => {
                s.play(Sfx::Click);
                self.mode = Mode::Pause(0);
                return;
            }
            KeyCode::PageUp | KeyCode::PageDown if bidding => {}
            KeyCode::PageUp => {
                self.log_scroll += 5;
                return;
            }
            KeyCode::PageDown => {
                self.log_scroll = self.log_scroll.saturating_sub(5);
                return;
            }
            _ => {}
        }
        let bots_turn = g.current() != HUMAN;
        if !self.idle() || g.actor() != Some(HUMAN) {
            if matches!(k.code, KeyCode::Char('p' | 'P')) && g.actor() != Some(HUMAN) {
                self.mode = Mode::Properties(PropertyView::new(g.players[HUMAN as usize].pos));
                return;
            }
            let ours = self.current.as_ref().is_some_and(|c| c.step.owner == HUMAN);
            if ours {
                if matches!(k.code, KeyCode::Char(' ') | KeyCode::Enter) {
                    self.skip_current(now);
                }
            } else if bots_turn {
                // Any key fast-forwards the bot's turn.
                if self.ff_turn != Some(self.turn_seen) {
                    self.ff_turn = Some(self.turn_seen);
                    self.say("Fast-forwarding ...", theme::DIM, now);
                }
                self.skip_current(now);
                self.bot_due = Some(now);
            } else if !self.idle() {
                self.skip_current(now);
            }
            return;
        }

        // Your decision.
        if matches!(k.code, KeyCode::Char('h' | 'H' | 'o' | 'O')) {
            self.advice_key(k, s);
            return;
        }
        if self.advisor.is_some() {
            self.say("The advisor is thinking ...", theme::DIM, now);
            return;
        }
        if let Some(offer) = &g.pending_trade {
            let offer = offer.clone();
            match k.code {
                KeyCode::Char('y' | 'Y') => {
                    self.act(s, Action::Accept);
                }
                KeyCode::Char('n' | 'N') => {
                    self.act(s, Action::Reject);
                }
                KeyCode::Char('c' | 'C') => {
                    if offer.depth + 1 > config::MAX_TRADE_DEPTH {
                        self.nope("No more counter-offers on this one: accept or reject.", now);
                    } else {
                        let m = s.save.current_match.as_ref().unwrap();
                        self.mode = Mode::Trade(TradeEditor::counter(&m.game, &offer));
                    }
                }
                _ => self.say("Y accept · N reject · C counter-offer", theme::GOLD, now),
            }
            return;
        }
        let me = &g.players[HUMAN as usize];
        let phase = g.phase.clone();
        let open_props = matches!(k.code, KeyCode::Char('p' | 'P'));
        if open_props {
            let start = match &phase {
                Phase::Buy { pos } => *pos,
                _ => me.pos,
            };
            self.mode = Mode::Properties(PropertyView::new(start));
            return;
        }
        let tokens = s.save.profile.tokens;
        match phase {
            Phase::PreRoll => match k.code {
                KeyCode::Char(' ' | 'r' | 'R') => {
                    self.act(s, Action::Roll);
                }
                KeyCode::Char('f' | 'F') if me.in_jail => {
                    self.act(s, Action::PayJail);
                }
                KeyCode::Char('c' | 'C') if me.in_jail => {
                    self.act(s, Action::UseJailCard);
                }
                KeyCode::Char('t' | 'T') => self.open_trade(s),
                _ => {}
            },
            Phase::Buy { pos } => match k.code {
                KeyCode::Char('y' | 'Y' | 'b' | 'B') | KeyCode::Enter => {
                    if me.cash < crate::game::board::price(pos) {
                        self.nope("Not enough cash: press P to mortgage or sell something first.", now);
                    } else {
                        self.act(s, Action::Buy);
                    }
                }
                KeyCode::Char('n' | 'N') => {
                    self.act(s, Action::Decline);
                }
                _ => {}
            },
            Phase::Auction(a) => {
                if matches!(k.code, KeyCode::Char('t' | 'T')) {
                    self.open_trade(s);
                } else if matches!(k.code, KeyCode::Enter | KeyCode::Char(' '))
                    && self.auction_bid <= a.high
                    && me.cash > a.high
                {
                    // Too low: don't bid for them. Snap the box up and say so.
                    self.auction_bid = a.high + 1;
                    let b = s.save.settings.board;
                    let msg = format!(
                        "Your bid has to beat {}. Set to {}; press Enter to bid it.",
                        b.money(a.high),
                        b.money(a.high + 1)
                    );
                    self.nope(&msg, s.now);
                } else if let Some(action) = auction::key(k, &mut self.auction_bid, &a, me.cash) {
                    self.act(s, action);
                }
            }
            Phase::Pay(_) => match k.code {
                KeyCode::Char(' ') | KeyCode::Enter => {
                    self.act(s, Action::Pay);
                }
                KeyCode::Char('s' | 'S') => self.skip_payment(s),
                KeyCode::Char('w' | 'W') => self.offer_wait(s),
                _ => {}
            },
            Phase::Debt(p) => match k.code {
                KeyCode::Char(' ') | KeyCode::Enter => {
                    self.act(s, Action::Pay);
                }
                KeyCode::Char('a' | 'A') => self.auto_raise(s),
                KeyCode::Char('t' | 'T') => self.open_trade(s),
                KeyCode::Char('s' | 'S') if p.kind.skippable() => self.skip_payment(s),
                KeyCode::Char('w' | 'W') if p.kind.skippable() => self.offer_wait(s),
                KeyCode::Char('b' | 'B') => {
                    if me.cash + g.raisable(HUMAN) >= p.amount {
                        self.nope("You can still raise the money: press A or P.", now);
                    } else {
                        self.bankrupt_choice = true;
                        s.play(Sfx::Click);
                    }
                }
                _ => {}
            },
            Phase::PostRoll => match k.code {
                KeyCode::Char(' ') | KeyCode::Enter => {
                    self.act(s, Action::EndTurn);
                }
                KeyCode::Char('t' | 'T') => self.open_trade(s),
                KeyCode::Char('e' | 'E') => {
                    if !g.reroll_possible(HUMAN) {
                        self.nope("Roll again once your turn would be over (doubles roll again for free).", now);
                    } else if g.token_usable() {
                        self.act(s, Action::Reroll);
                    } else if tokens == 0 {
                        self.nope("You have no tokens. Level up to earn some.", now);
                    } else {
                        self.nope("Only one token per turn.", now);
                    }
                }
                KeyCode::Char('w' | 'W') if g.reroll_possible(HUMAN) => self.offer_wait(s),
                _ => {}
            },
            Phase::GameOver => {}
        }
    }

    /// Takes the tokens now and writes down the XP for the end of the match.
    /// The tokens don't count as the turn's token, or towards the 5-minute
    /// wait, so nothing here goes through `spend_token`.
    fn pay_advice(&mut self, s: &mut Services, kind: AdviceKind) -> bool {
        if s.save.profile.tokens < kind.tokens() {
            self.nope(format!("{} costs {} tokens.", kind.name(), kind.tokens()), s.now);
            return false;
        }
        let p = &mut s.save.profile;
        p.tokens -= kind.tokens();
        p.stats.tokens_spent += kind.tokens();
        p.stats.advice_used += 1;
        let tokens = p.tokens;
        let m = s.save.current_match.as_mut().unwrap();
        m.game.tokens.tokens = tokens;
        m.advice.used += 1;
        m.advice.xp += kind.xp(m.difficulty);
        // The advisor only counts once it answers (it's refunded otherwise).
        let foul = match kind {
            AdviceKind::Odds => Some(Foul::Odds),
            AdviceKind::Hint => Some(Foul::Hint),
            AdviceKind::Advisor => None,
        };
        if let Some(f) = foul {
            m.game.add_grudge(None, f);
        }
        s.play(Sfx::Coins);
        s.persist();
        true
    }

    /// Undoes `pay_advice`, as if it had never been used.
    fn refund_advice(s: &mut Services, kind: AdviceKind) {
        let p = &mut s.save.profile;
        p.tokens += kind.tokens();
        p.stats.tokens_spent = p.stats.tokens_spent.saturating_sub(kind.tokens());
        p.stats.advice_used = p.stats.advice_used.saturating_sub(1);
        let tokens = p.tokens;
        if let Some(m) = s.save.current_match.as_mut() {
            m.game.tokens.tokens = tokens;
            m.advice.used = m.advice.used.saturating_sub(1);
            m.advice.xp = m.advice.xp.saturating_sub(kind.xp(m.difficulty));
        }
        s.play(Sfx::Coins);
        s.persist();
    }

    /// `O` and `H` on your decision: the first press shows the price, the
    /// second pays.
    fn advice_key(&mut self, k: KeyEvent, s: &mut Services) {
        let now = s.now;
        let m = s.save.current_match.as_ref().unwrap();
        if m.daily.is_some() {
            self.nope("No advice in the daily challenge.", now);
            return;
        }
        let kind = if matches!(k.code, KeyCode::Char('h' | 'H')) { AdviceKind::Advisor } else { AdviceKind::Odds };
        if kind == AdviceKind::Odds {
            if !matches!(m.game.phase, Phase::PreRoll | Phase::PostRoll) || m.game.pending_trade.is_some() {
                self.nope("The odds are for when you're about to throw.", now);
                return;
            }
            // Already paid this turn: it just shows and hides.
            if m.odds_turn == Some(m.game.turn_no) {
                self.odds_hidden = !self.odds_hidden;
                return;
            }
        } else if self.advisor.is_some() {
            return;
        } else if !advice::has_a_choice(&m.game, HUMAN) {
            self.nope("Nothing to decide here: this just has to be paid.", now);
            return;
        } else if self.advisor_note.is_some() {
            self.nope("The advisor has already answered: see ACTIONS.", now);
            return;
        }
        let confirmed = self
            .advice_armed
            .is_some_and(|(armed, at)| armed == kind && elapsed_ms(at, now) < config::ADVICE_CONFIRM_MS);
        if !confirmed {
            self.advice_armed = Some((kind, now));
            let (tokens, xp) = (kind.tokens(), kind.xp(m.difficulty));
            self.say(format!("{}: {tokens} tokens and {xp} XP. Press again to pay.", kind.name()), theme::GOLD, now);
            return;
        }
        self.advice_armed = None;
        if !self.pay_advice(s, kind) {
            return;
        }
        let m = s.save.current_match.as_mut().unwrap();
        match kind {
            AdviceKind::Odds => {
                m.odds_turn = Some(m.game.turn_no);
                self.odds_hidden = false;
            }
            _ => {
                let game = m.game.clone();
                let seed = rand::random::<u64>();
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(advice::advise(&game, HUMAN, seed));
                });
                self.advisor = Some(rx);
            }
        }
        self.message = None;
    }

    /// Picks up the advisor's answer and the bot's answer to a trade hint.
    fn poll_advice(&mut self, s: &mut Services) {
        let mut good = Vec::new();
        self.verdicts.retain(|(bot, rx)| match rx.try_recv() {
            Ok(verdict) => {
                if verdict {
                    good.push(*bot);
                }
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        if !good.is_empty()
            && let Some(m) = s.save.current_match.as_mut()
        {
            for bot in good {
                m.game.add_grudge(Some(bot), Foul::DeclinedGoodDeal);
            }
            self.collect_events(s);
        }
        if let Some(rx) = &self.advisor {
            match rx.try_recv() {
                Ok(answer) => {
                    self.advisor = None;
                    let b = s.save.settings.board;
                    self.advisor_note = Some(match answer {
                        advice::Advice::Do(action, limit) => {
                            if let Some(m) = s.save.current_match.as_mut() {
                                m.game.add_grudge(None, Foul::Advisor);
                            }
                            log::advice_text(&action, limit, b)
                        }
                        advice::Advice::NoGoodTrade(why) => {
                            Self::refund_advice(s, AdviceKind::Advisor);
                            log::no_trade_text(&why)
                        }
                    });
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.advisor = None,
            }
        }
        if let Mode::Trade(ed) = &mut self.mode
            && matches!(ed.hint, HintState::Asking(_))
            && let Some(answer) = self.worker.poll()
        {
            ed.answered(&answer);
        }
    }

    /// `H` in the trade editor: the bot's own brain answers a copy of the
    /// game, so the hint can't disagree with what it would really say.
    fn hint_key(&mut self, s: &mut Services) {
        let Mode::Trade(ed) = &mut self.mode else { return };
        let m = s.save.current_match.as_ref().unwrap();
        if m.daily.is_some() {
            ed.hint = HintState::Note("No advice in the daily challenge.".into());
            return;
        }
        let t = ed.trade();
        match &ed.hint {
            HintState::Asking(_) => return,
            HintState::Done(old, _) if *old == t => return,
            HintState::Armed => {}
            _ => {
                ed.hint = match t.validate(&m.game) {
                    Ok(()) => HintState::Armed,
                    Err(_) => HintState::Note("Finish the offer first.".into()),
                };
                return;
            }
        }
        let tokens = AdviceKind::Hint.tokens();
        if s.save.profile.tokens < tokens {
            ed.hint = HintState::Note(format!("A hint costs {tokens} tokens."));
            return;
        }
        let mut game = m.game.clone();
        game.pending_trade = Some(crate::game::trade::TradeOffer { trade: t.clone(), depth: ed.depth() });
        let bot = t.to;
        ed.hint = HintState::Asking(t);
        self.worker.ask(&game, bot);
        self.pay_advice(s, AdviceKind::Hint);
    }

    fn skip_payment(&mut self, s: &mut Services) {
        let m = s.save.current_match.as_ref().unwrap();
        if m.game.token_usable() {
            self.act(s, Action::SkipPayment);
        } else if s.save.profile.tokens == 0 {
            self.nope("You have no tokens to skip it with.", s.now);
        } else {
            self.nope("Only one token per turn.", s.now);
        }
    }

    fn offer_wait(&mut self, s: &mut Services) {
        let m = s.save.current_match.as_ref().unwrap();
        if m.game.wait_eligible() {
            s.open_modal(ModalKind::WaitToken);
        } else if m.game.tokens.wait_used {
            self.nope("You already used the 5-minute wait this match.", s.now);
        } else {
            self.nope("The wait is only offered the turn after you spend your last token.", s.now);
        }
    }

    fn auto_raise(&mut self, s: &mut Services) {
        for _ in 0..60 {
            let m = s.save.current_match.as_ref().unwrap();
            let Phase::Debt(p) = &m.game.phase else { return };
            if m.game.players[HUMAN as usize].cash >= p.amount {
                self.say("Raised enough: press SPACE to pay.", theme::GREEN, s.now);
                return;
            }
            let Some(a) = m.game.liquidation_step(HUMAN) else {
                self.nope("Nothing left to sell or mortgage.", s.now);
                return;
            };
            if !self.act(s, a) {
                return;
            }
        }
    }

    fn open_trade(&mut self, s: &mut Services) {
        let m = s.save.current_match.as_ref().unwrap();
        if !m.game.can_propose(HUMAN) {
            self.nope("You can trade on your turn, on your bid in an auction, or while you owe money.", s.now);
            return;
        }
        let forced = s.save.profile.forced_trade_items > 0 && !m.game.forced_used && m.daily.is_none();
        self.mode = Mode::Trade(TradeEditor::new(&m.game, forced));
        s.play(Sfx::Click);
    }

    fn property_key(&mut self, k: KeyEvent, s: &mut Services) {
        let Mode::Properties(pv) = &mut self.mode else { return };
        let out = pv.key(k, &s.save.current_match.as_ref().unwrap().game);
        match out {
            property::Outcome::None => {}
            property::Outcome::Close => self.mode = Mode::Board,
            property::Outcome::AutoRaise => self.auto_raise(s),
            property::Outcome::Act(a) => {
                let m = s.save.current_match.as_ref().unwrap();
                if !m.game.can_manage(HUMAN) {
                    self.nope("You can manage property during your own turn.", s.now);
                } else if self.act(s, a) {
                    s.play(Sfx::Click);
                }
            }
        }
    }

    fn trade_key(&mut self, k: KeyEvent, s: &mut Services) {
        if matches!(k.code, KeyCode::Char('h' | 'H')) {
            self.hint_key(s);
            return;
        }
        let Mode::Trade(ed) = &mut self.mode else { return };
        let out = ed.key(k, &s.save.current_match.as_ref().unwrap().game);
        // Leaving: a hint still being worked out must not reach the game.
        if !matches!(out, trade::Outcome::None) {
            if matches!(ed.hint, HintState::Asking(_)) {
                ed.hint = HintState::None;
            }
            self.worker.cancel();
        }
        match out {
            trade::Outcome::None => {}
            trade::Outcome::Close => self.mode = Mode::Board,
            trade::Outcome::Send(action) => {
                if self.act(s, action) {
                    self.mode = Mode::Board;
                    s.play(Sfx::Click);
                }
            }
        }
    }

    fn pause_key(&mut self, sel: usize, k: KeyEvent, s: &mut Services) -> Nav {
        const N: usize = 4;
        self.mode = Mode::Pause(sel);
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.mode = Mode::Pause((sel + N - 1) % N),
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => self.mode = Mode::Pause((sel + 1) % N),
            KeyCode::Esc => self.mode = Mode::Board,
            KeyCode::Enter | KeyCode::Char(' ') => {
                s.play(Sfx::Click);
                match sel {
                    0 => self.mode = Mode::Board,
                    1 => {
                        self.mode = Mode::Board;
                        self.worker.cancel();
                        s.persist();
                        self.closing = Some(s.now);
                        self.say("Match saved.", theme::GREEN, s.now);
                    }
                    2 => {
                        let all = crate::save::BotSpeed::ALL;
                        let i = all.iter().position(|&b| b == s.save.settings.bot_speed).unwrap_or(0);
                        s.save.settings.bot_speed = all[(i + 1) % all.len()];
                        s.dirty = true;
                    }
                    _ => {
                        let muted = !s.sound.muted;
                        s.sound.muted = muted;
                        s.save.settings.muted = muted;
                        s.dirty = true;
                    }
                }
            }
            _ => {}
        }
        Nav::Stay
    }
}

impl Step {
    fn turn_no_hint(&self) -> u32 {
        // TurnStart steps are numbered by the screen; the engine's turn_no is
        // what `can_end_session` compares against, and the two advance
        // together from the moment the screen opens.
        self.turn
    }

    fn event_player(&self) -> Option<u8> {
        match &self.event {
            Event::Built { player, .. }
            | Event::Sold { player, .. }
            | Event::Mortgaged { player, .. }
            | Event::Unmortgaged { player, .. } => Some(*player),
            _ => None,
        }
    }
}

#[cfg(test)]
impl GameScreen {
    /// Whether an animation step is still playing or queued.
    pub fn test_hint_asking(&self) -> bool {
        matches!(&self.mode, Mode::Trade(ed) if matches!(ed.hint, HintState::Asking(_)))
    }

    pub fn test_busy(&self) -> bool {
        !self.idle()
    }

    pub fn test_current(&self) -> Option<&Event> {
        self.current.as_ref().map(|c| &c.step.event)
    }

    pub fn test_mode(&self) -> &'static str {
        match self.mode {
            Mode::Board => "board",
            Mode::Properties(_) => "properties",
            Mode::Trade(_) => "trade",
            Mode::Pause(_) => "pause",
        }
    }

    pub fn test_bot_thinking(&self) -> bool {
        self.worker.busy()
    }
}
