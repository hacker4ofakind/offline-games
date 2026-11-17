//! The rules engine: pure game state and transitions, no UI and no timing.
//!
//! The engine always rests at a decision point. `actor()` says who has to
//! decide, `apply()` performs one decision and runs every automatic step that
//! follows it (moving, paying, drawing cards ...) up to the next decision.
//! With `record` on, every step leaves an `Event` plus a snapshot of the
//! board right after it, which the UI replays as animation.

pub mod board;
pub mod cards;
pub mod grudge;
pub mod rng;
pub mod trade;

#[cfg(test)]
mod tests;

use crate::config;
use board::{Group, Kind, JAIL, RAILROADS, UTILITIES};
use cards::{Deck, DeckKind, Effect};
use rng::Rng;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use trade::{Trade, TradeOffer};

/// The human always sits in seat 0.
pub const HUMAN: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BotKind {
    Easy,
    Medium,
    Hard,
}

impl BotKind {
    pub fn name(self) -> &'static str {
        match self {
            BotKind::Easy => "Easy",
            BotKind::Medium => "Medium",
            BotKind::Hard => "Hard",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// A bot's personality, on top of its difficulty: it shifts how much cash the
/// bot keeps, how keenly it builds, bids and trades, and what it says in the
/// log. Bots-only games (tests, rollouts) use `Balanced`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Balanced,
    /// Spends on houses early and bids up land it can build on.
    Builder,
    /// Looks for deals twice as often and meets you sooner when haggling.
    Trader,
    /// Sits on a big cash cushion, builds little and bargains hard.
    Hoarder,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Balanced => "balanced",
            Style::Builder => "builder",
            Style::Trader => "trader",
            Style::Hoarder => "hoarder",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub cash: i64,
    pub pos: u8,
    pub in_jail: bool,
    /// Failed doubles attempts during the current stay.
    pub jail_attempts: u8,
    /// Get Out of Jail Free cards held, by the deck they go back to.
    pub cards: Vec<DeckKind>,
    pub bankrupt: bool,
    /// `None` = the human.
    pub bot: Option<BotKind>,
    #[serde(default)]
    pub style: Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prop {
    pub owner: Option<u8>,
    /// 0..=4 houses, 5 = hotel.
    pub houses: u8,
    pub mortgaged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rules {
    pub free_parking: bool,
    pub auctions: bool,
    pub go_bonus: bool,
    /// The landing from a doubles throw (the one that earns another throw)
    /// is free: no rent there, and no buying either. Missing from older
    /// saves, whose matches keep playing without it.
    #[serde(default)]
    pub double_free: bool,
    /// The winning auction bid goes to whoever landed there and declined
    /// it, instead of to the bank (unless they win it themselves).
    #[serde(default)]
    pub auction_to_lander: bool,
    /// The match ends when the human's turn after this many would start;
    /// the richest player wins (the daily challenge).
    #[serde(default)]
    pub round_limit: Option<u32>,
    /// "Last in line": the human can't buy from the bank (or bid) until the
    /// last player in the turn order has passed GO.
    #[serde(default)]
    pub last_in_line: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            free_parking: true,
            auctions: true,
            go_bonus: false,
            double_free: true,
            auction_to_lander: false,
            round_limit: None,
            last_in_line: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payee {
    Bank,
    Player(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PayKind {
    Rent,
    Tax,
    Card,
    JailFine,
    /// 10% interest on mortgaged property received.
    Interest,
}

impl PayKind {
    /// What a token may cancel: rent, tax and card payments.
    pub fn skippable(self) -> bool {
        matches!(self, PayKind::Rent | PayKind::Tax | PayKind::Card)
    }

    fn feeds_pot(self) -> bool {
        matches!(self, PayKind::Tax | PayKind::Card)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payment {
    pub from: u8,
    pub to: Payee,
    pub amount: i64,
    pub kind: PayKind,
    /// The space it's for (rent, tax), for messages.
    pub pos: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Auction {
    pub pos: u8,
    pub high: i64,
    pub leader: Option<u8>,
    /// Still bidding, in bidding order.
    pub bidders: Vec<u8>,
    pub turn: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Start of a turn (or an extra roll after doubles): manage, trade, roll,
    /// or get out of jail.
    PreRoll,
    Buy { pos: u8 },
    Auction(Auction),
    /// The human may cancel this payment with a token.
    Pay(Payment),
    /// The payer must raise the money or go bankrupt.
    Debt(Payment),
    /// Landing resolved: manage, trade, then end the turn (or roll again).
    PostRoll,
    GameOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum After {
    PostRoll,
    /// Third failed jail roll: after paying the fine, move by these steps.
    LeaveJail(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandMode {
    Normal,
    /// "Nearest railroad" card: double rent.
    CardRailroad,
    /// "Nearest utility" card: ten times a fresh throw.
    CardUtility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiceWhy {
    Move,
    Jail,
    Utility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeaveHow {
    Paid,
    Card,
    Doubles,
    /// Third failed attempt: fine paid, moving anyway.
    Forced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollectWhy {
    Card,
    Pot,
    /// The winning bid of an auction you started (house rule).
    Auction,
}

/// The human's token situation, mirrored from the profile by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenState {
    pub tokens: u64,
    /// `turn_no` of the turn a token was last used in.
    pub used_turn: Option<u32>,
    /// `human_turns` when the last token was spent.
    pub ran_out_at: Option<u32>,
    pub wait_used: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeMemo {
    pub from: u8,
    pub to: u8,
    pub key: u64,
    pub turn: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    TurnStart { player: u8 },
    Dice { player: u8, a: u8, b: u8, why: DiceWhy },
    Rerolled { player: u8 },
    Move { player: u8, from: u8, to: u8, steps: i8, passed_go: bool },
    Salary { player: u8, amount: i64 },
    GoToJail { player: u8, from: u8, three_doubles: bool },
    /// Landed on a property from a doubles throw with the house rule on:
    /// no rent (owned) or no buying (unowned).
    FreeLanding { player: u8, pos: u8, unowned: bool },
    /// Landed on an unowned property the human may not buy yet ("last in
    /// line"); it stays with the bank. `waiting` is who must pass GO first.
    LockedOut { player: u8, pos: u8, waiting: u8 },
    LeftJail { player: u8, how: LeaveHow },
    JailFail { player: u8, attempt: u8 },
    Card { player: u8, deck: DeckKind, card: u8 },
    Bought { player: u8, pos: u8, price: i64 },
    Declined { player: u8, pos: u8 },
    Paid { from: u8, to: Payee, amount: i64, kind: PayKind, pos: u8 },
    Collected { player: u8, amount: i64, why: CollectWhy },
    Skipped { player: u8, amount: i64, kind: PayKind },
    Built { player: u8, pos: u8, level: u8 },
    Sold { player: u8, pos: u8, level: u8, refund: i64 },
    Mortgaged { player: u8, pos: u8, amount: i64 },
    Unmortgaged { player: u8, pos: u8, cost: i64 },
    AuctionStart { pos: u8 },
    Bid { player: u8, amount: i64 },
    AuctionPass { player: u8 },
    AuctionEnd { pos: u8, winner: Option<u8>, amount: i64 },
    TradeProposed { trade: Trade, depth: u8 },
    TradeDone { trade: Trade, forced: bool },
    TradeRejected { trade: Trade },
    SetCompleted { player: u8, group: Group },
    InDebt { player: u8, amount: i64 },
    Bankrupt { player: u8, creditor: Payee },
    GameOver { winner: Option<u8> },
    /// A bot's mood towards you got worse (shown only as its remark).
    Mood { player: u8, mood: grudge::Mood },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Roll,
    PayJail,
    UseJailCard,
    /// After the landing, once the turn would be over: spend a token to throw again.
    Reroll,
    Buy,
    Decline,
    Bid(i64),
    Pass,
    /// Pay the pending payment (also settles a debt once the cash is there).
    Pay,
    SkipPayment,
    Bankrupt,
    /// The human goes bankrupt but keeps watching the bots play it out.
    BankruptWatch,
    EndTurn,
    Build(u8),
    Sell(u8),
    Mortgage(u8),
    Unmortgage(u8),
    Propose(Trade, bool),
    Accept,
    Reject,
    Counter(Trade),
}

/// What the board looks like at one moment: what the UI draws.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub players: Vec<Player>,
    pub props: Vec<Prop>,
    pub pot: i64,
    pub houses: u8,
    pub hotels: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    pub players: Vec<Player>,
    pub props: Vec<Prop>,
    /// Turn order (player indices), decided by the roll-off.
    pub order: Vec<u8>,
    pub turn_idx: usize,
    pub phase: Phase,
    after: After,
    pub queue: VecDeque<Payment>,
    pub dice: (u8, u8),
    /// Doubles thrown in a row this turn.
    pub doubles: u8,
    /// Doubles thrown this turn in all, which is what the three-doubles rule
    /// counts: a token re-roll carries on the same turn's throws.
    #[serde(default)]
    pub doubles_total: u8,
    pub chance: Deck,
    pub chest: Deck,
    /// Free Parking jackpot.
    pub pot: i64,
    /// Buildings left in the bank.
    pub houses: u8,
    pub hotels: u8,
    pub rules: Rules,
    pub rng: Rng,
    /// Turns started so far (every player's).
    pub turn_no: u32,
    /// The human's turns so far: the match's round counter.
    pub human_turns: u32,
    pub tokens: TokenState,
    /// How the bots feel about you.
    #[serde(default)]
    pub grudges: grudge::Grudges,
    pub pending_trade: Option<TradeOffer>,
    pub trade_memory: Vec<TradeMemo>,
    pub trades_this_turn: u8,
    /// Trades each bot has proposed in the current auction or debt.
    #[serde(default)]
    pub crisis_trades: Vec<u8>,
    /// Highest net worth each player ever reached.
    pub peak_nw: Vec<i64>,
    /// Who has passed GO at least once.
    #[serde(default)]
    pub passed_go: Vec<bool>,
    /// Build/sell/mortgage actions this turn (bots are capped).
    pub manage_count: u32,
    /// Roll-off rounds: (player, die, die).
    pub rolloff: Vec<Vec<(u8, u8, u8)>>,
    pub winner: Option<u8>,
    pub forced_used: bool,
    /// The current move came from a doubles throw under the
    /// `double_free` rule.
    #[serde(default)]
    pub free_landing: bool,
    /// The match ends as soon as the human is out.
    pub ends_with_human: bool,
    #[serde(skip)]
    pub record: bool,
    #[serde(skip)]
    pub events: Vec<(Event, View)>,
}

/// Ranks players by a dice roll-off; ties roll again among themselves.
fn rolloff(rng: &mut Rng, group: Vec<u8>, rounds: &mut Vec<Vec<(u8, u8, u8)>>) -> Vec<u8> {
    if group.len() <= 1 {
        return group;
    }
    let mut rolls: Vec<(u8, u8, u8)> = group.iter().map(|&p| (p, rng.die(), rng.die())).collect();
    rounds.push(rolls.clone());
    rolls.sort_by_key(|&(p, a, b)| (std::cmp::Reverse(a + b), p));
    let mut order = Vec::new();
    let mut i = 0;
    while i < rolls.len() {
        let total = rolls[i].1 + rolls[i].2;
        let tied: Vec<u8> = rolls[i..]
            .iter()
            .take_while(|r| r.1 + r.2 == total)
            .map(|r| r.0)
            .collect();
        i += tied.len();
        order.extend(rolloff(rng, tied, rounds));
    }
    order
}

impl Game {
    pub fn new(seed: u64, seats: Vec<Option<BotKind>>, rules: Rules, cash: Vec<i64>) -> Game {
        let mut rng = Rng::new(seed);
        let n = seats.len();
        let players: Vec<Player> = seats
            .iter()
            .zip(cash)
            .map(|(&bot, cash)| Player {
                cash,
                pos: 0,
                in_jail: false,
                jail_attempts: 0,
                cards: Vec::new(),
                bankrupt: false,
                bot,
                style: Style::Balanced,
            })
            .collect();
        let mut rounds = Vec::new();
        let order = rolloff(&mut rng, (0..n as u8).collect(), &mut rounds);
        let chance = Deck::new(DeckKind::Chance, &mut rng);
        let chest = Deck::new(DeckKind::Chest, &mut rng);
        let peak_nw = players.iter().map(|p| p.cash).collect();
        let ends_with_human = seats.iter().any(Option::is_none);
        let mut g = Game {
            players,
            props: vec![Prop::default(); 40],
            order,
            turn_idx: 0,
            phase: Phase::PreRoll,
            after: After::PostRoll,
            queue: VecDeque::new(),
            dice: (0, 0),
            doubles: 0,
            doubles_total: 0,
            chance,
            chest,
            pot: 0,
            houses: config::BANK_HOUSES,
            hotels: config::BANK_HOTELS,
            rules,
            rng,
            turn_no: 0,
            human_turns: 0,
            tokens: TokenState::default(),
            grudges: grudge::Grudges::default(),
            pending_trade: None,
            trade_memory: Vec::new(),
            trades_this_turn: 0,
            crisis_trades: Vec::new(),
            peak_nw,
            passed_go: vec![false; n],
            manage_count: 0,
            rolloff: rounds,
            winner: None,
            forced_used: false,
            free_landing: false,
            ends_with_human,
            record: false,
            events: Vec::new(),
        };
        g.start_turn();
        g
    }

    // ---- queries ---------------------------------------------------------------

    pub fn current(&self) -> u8 {
        self.order[self.turn_idx]
    }

    pub fn is_human(&self, p: u8) -> bool {
        self.players[p as usize].bot.is_none()
    }

    pub fn alive(&self) -> impl Iterator<Item = u8> + '_ {
        (0..self.players.len() as u8).filter(|&p| !self.players[p as usize].bankrupt)
    }

    pub fn is_over(&self) -> bool {
        self.phase == Phase::GameOver
    }

    /// Who has to decide next.
    pub fn actor(&self) -> Option<u8> {
        if self.phase == Phase::GameOver {
            return None;
        }
        if let Some(offer) = &self.pending_trade {
            return Some(offer.trade.to);
        }
        Some(match &self.phase {
            Phase::Auction(a) => a.bidders[a.turn],
            Phase::Pay(p) | Phase::Debt(p) => p.from,
            _ => self.current(),
        })
    }

    /// Whether `who` may sell or mortgage right now. During an auction
    /// that's the bidder whose turn it is.
    pub fn can_manage(&self, who: u8) -> bool {
        self.pending_trade.is_none()
            && self.actor() == Some(who)
            && matches!(
                self.phase,
                Phase::PreRoll | Phase::PostRoll | Phase::Buy { .. } | Phase::Debt(_) | Phase::Auction(_)
            )
    }

    /// Whether `who` may also build and lift mortgages (not mid-auction,
    /// where you can only raise cash).
    pub fn can_spend(&self, who: u8) -> bool {
        self.can_manage(who) && !matches!(self.phase, Phase::Auction(_))
    }

    /// Whether `who` may offer a trade: on their own turn, when it's their
    /// bid in an auction, or while they owe money.
    pub fn can_propose(&self, who: u8) -> bool {
        self.pending_trade.is_none()
            && self.actor() == Some(who)
            && matches!(
                self.phase,
                Phase::PreRoll | Phase::PostRoll | Phase::Auction(_) | Phase::Debt(_)
            )
    }

    /// Mid-auction or in debt: bots count offers made now separately from
    /// their once-a-turn ones.
    pub fn in_crisis(&self) -> bool {
        matches!(self.phase, Phase::Auction(_) | Phase::Debt(_))
    }

    pub fn crisis_trades(&self, who: u8) -> u8 {
        self.crisis_trades.get(who as usize).copied().unwrap_or(0)
    }

    fn reset_crisis_trades(&mut self) {
        self.crisis_trades = vec![0; self.players.len()];
    }

    fn enter_debt(&mut self, p: Payment) {
        self.emit(Event::InDebt {
            player: p.from,
            amount: p.amount,
        });
        self.reset_crisis_trades();
        self.phase = Phase::Debt(p);
    }

    pub fn owns_group(&self, who: u8, g: Group) -> bool {
        g.members()
            .iter()
            .all(|&m| self.props[m as usize].owner == Some(who))
    }

    pub fn group_has_buildings(&self, g: Group) -> bool {
        g.members().iter().any(|&m| self.props[m as usize].houses > 0)
    }

    pub fn owned_in_group(&self, who: u8, g: Group) -> usize {
        g.members()
            .iter()
            .filter(|&&m| self.props[m as usize].owner == Some(who))
            .count()
    }

    /// Every complete group and its owner.
    pub fn monopolies(&self) -> Vec<(Group, u8)> {
        Group::ALL
            .iter()
            .filter_map(|&g| {
                let owner = self.props[g.members()[0] as usize].owner?;
                self.owns_group(owner, g).then_some((g, owner))
            })
            .collect()
    }

    pub fn rent(&self, pos: u8, dice_total: u8, mode: LandMode) -> i64 {
        let prop = self.props[pos as usize];
        let Some(owner) = prop.owner else { return 0 };
        if prop.mortgaged {
            return 0;
        }
        let sp = board::space(pos);
        match sp.kind {
            Kind::Street => {
                let g = sp.group.unwrap();
                if prop.houses == 0 {
                    let base = sp.rent[0] as i64;
                    if self.owns_group(owner, g) { base * 2 } else { base }
                } else {
                    sp.rent[prop.houses as usize] as i64
                }
            }
            Kind::Railroad => {
                let n = self.owned_in_group(owner, Group::Railroad) as u32;
                let r = 25i64 << (n.max(1) - 1);
                if mode == LandMode::CardRailroad { r * 2 } else { r }
            }
            Kind::Utility => {
                let n = self.owned_in_group(owner, Group::Utility);
                let mult = if mode == LandMode::CardUtility || n == 2 { 10 } else { 4 };
                mult * dice_total as i64
            }
            _ => 0,
        }
    }

    pub fn net_worth(&self, p: u8) -> i64 {
        let pl = &self.players[p as usize];
        if pl.bankrupt {
            return 0;
        }
        let props: i64 = self
            .props
            .iter()
            .enumerate()
            .filter(|(_, pr)| pr.owner == Some(p))
            .map(|(pos, pr)| {
                let pos = pos as u8;
                let land = if pr.mortgaged { board::price(pos) / 2 } else { board::price(pos) };
                land + pr.houses as i64 * board::house_cost(pos)
            })
            .sum();
        pl.cash + props
    }

    /// Cash that selling every building and mortgaging everything would raise.
    pub fn raisable(&self, p: u8) -> i64 {
        self.props
            .iter()
            .enumerate()
            .filter(|(_, pr)| pr.owner == Some(p))
            .map(|(pos, pr)| {
                let pos = pos as u8;
                let b = pr.houses as i64 * board::house_cost(pos) / 2;
                let m = if pr.mortgaged { 0 } else { board::mortgage_value(pos) };
                b + m
            })
            .sum()
    }

    pub fn token_usable(&self) -> bool {
        self.tokens.tokens > 0 && self.tokens.used_turn != Some(self.turn_no)
    }

    /// Whether `who` could spend a token to throw again: once the move is
    /// fully settled, when the turn would otherwise be over (a doubles throw
    /// gets its free throw instead, and jail ends the turn).
    pub fn reroll_possible(&self, who: u8) -> bool {
        self.is_human(who)
            && self.pending_trade.is_none()
            && self.phase == Phase::PostRoll
            && self.actor() == Some(who)
            && self.doubles == 0
            && !self.players[who as usize].in_jail
    }

    /// The once-per-match "wait 5 minutes for a token", offered during your
    /// turn right after the one in which you spent your last token.
    pub fn wait_eligible(&self) -> bool {
        !self.tokens.wait_used
            && self.tokens.tokens == 0
            && self.tokens.used_turn != Some(self.turn_no)
            && self
                .tokens
                .ran_out_at
                .is_some_and(|n| n + 1 == self.human_turns)
    }

    fn prompt_human(&self, p: u8) -> bool {
        self.is_human(p) && (self.token_usable() || self.wait_eligible())
    }

    pub fn view(&self) -> View {
        View {
            players: self.players.clone(),
            props: self.props.clone(),
            pot: self.pot,
            houses: self.houses,
            hotels: self.hotels,
        }
    }

    pub fn drain_events(&mut self) -> Vec<(Event, View)> {
        std::mem::take(&mut self.events)
    }

    fn emit(&mut self, e: Event) {
        if self.record {
            let v = self.view();
            self.events.push((e, v));
        }
    }

    fn deck(&mut self, kind: DeckKind) -> &mut Deck {
        match kind {
            DeckKind::Chance => &mut self.chance,
            DeckKind::Chest => &mut self.chest,
        }
    }

    // ---- building rules ---------------------------------------------------------

    pub fn can_build(&self, who: u8, pos: u8) -> Result<(), &'static str> {
        let sp = board::space(pos);
        if sp.kind != Kind::Street {
            return Err("you can only build on streets");
        }
        let prop = self.props[pos as usize];
        if prop.owner != Some(who) {
            return Err("you don't own that");
        }
        let g = sp.group.unwrap();
        if !self.owns_group(who, g) {
            return Err("you need the whole colour set first");
        }
        if g.members().iter().any(|&m| self.props[m as usize].mortgaged) {
            return Err("lift the mortgages in this set first");
        }
        if prop.houses >= 5 {
            return Err("it already has a hotel");
        }
        let min = g.members().iter().map(|&m| self.props[m as usize].houses).min().unwrap();
        if prop.houses > min {
            return Err("build evenly: the other streets in the set come first");
        }
        if prop.houses == 4 {
            if self.hotels == 0 {
                return Err("the bank has no hotels left");
            }
        } else if self.houses == 0 {
            return Err("housing shortage: the bank has no houses left");
        }
        if self.players[who as usize].cash < board::house_cost(pos) {
            return Err("not enough cash");
        }
        Ok(())
    }

    pub fn can_sell(&self, who: u8, pos: u8) -> Result<(), &'static str> {
        let prop = self.props[pos as usize];
        if prop.owner != Some(who) {
            return Err("you don't own that");
        }
        if prop.houses == 0 {
            return Err("there are no buildings to sell");
        }
        let g = board::space(pos).group.unwrap();
        let max = g.members().iter().map(|&m| self.props[m as usize].houses).max().unwrap();
        if prop.houses < max {
            return Err("sell evenly: the other streets in the set come first");
        }
        Ok(())
    }

    pub fn can_mortgage(&self, who: u8, pos: u8) -> Result<(), &'static str> {
        let prop = self.props[pos as usize];
        if !board::is_ownable(pos) || prop.owner != Some(who) {
            return Err("you don't own that");
        }
        if prop.mortgaged {
            return Err("it's already mortgaged");
        }
        let g = board::space(pos).group.unwrap();
        if g.is_street() && self.group_has_buildings(g) {
            return Err("sell the buildings in this set first");
        }
        Ok(())
    }

    pub fn can_unmortgage(&self, who: u8, pos: u8) -> Result<(), &'static str> {
        let prop = self.props[pos as usize];
        if prop.owner != Some(who) {
            return Err("you don't own that");
        }
        if !prop.mortgaged {
            return Err("it isn't mortgaged");
        }
        if self.players[who as usize].cash < board::unmortgage_cost(pos) {
            return Err("not enough cash");
        }
        Ok(())
    }

    fn build(&mut self, who: u8, pos: u8) -> Result<(), &'static str> {
        self.can_build(who, pos)?;
        let prop = &mut self.props[pos as usize];
        if prop.houses == 4 {
            self.hotels -= 1;
            self.houses += 4;
        } else {
            self.houses -= 1;
        }
        prop.houses += 1;
        let level = prop.houses;
        self.players[who as usize].cash -= board::house_cost(pos);
        self.emit(Event::Built {
            player: who,
            pos,
            level,
        });
        Ok(())
    }

    fn sell(&mut self, who: u8, pos: u8) -> Result<(), &'static str> {
        self.can_sell(who, pos)?;
        let half = board::house_cost(pos) / 2;
        let level = self.props[pos as usize].houses;
        let (new_level, refund) = if level == 5 {
            // Breaking a hotel needs four houses from the bank. In a housing
            // shortage it can only go down to as many as the bank has.
            let h = self.houses.min(4);
            self.houses -= h;
            self.hotels += 1;
            (h, (5 - h) as i64 * half)
        } else {
            self.houses += 1;
            (level - 1, half)
        };
        self.props[pos as usize].houses = new_level;
        self.players[who as usize].cash += refund;
        self.emit(Event::Sold {
            player: who,
            pos,
            level: new_level,
            refund,
        });
        Ok(())
    }

    fn mortgage(&mut self, who: u8, pos: u8) -> Result<(), &'static str> {
        self.can_mortgage(who, pos)?;
        self.props[pos as usize].mortgaged = true;
        let amount = board::mortgage_value(pos);
        self.players[who as usize].cash += amount;
        self.emit(Event::Mortgaged {
            player: who,
            pos,
            amount,
        });
        Ok(())
    }

    fn unmortgage(&mut self, who: u8, pos: u8) -> Result<(), &'static str> {
        self.can_unmortgage(who, pos)?;
        self.props[pos as usize].mortgaged = false;
        let cost = board::unmortgage_cost(pos);
        self.players[who as usize].cash -= cost;
        self.emit(Event::Unmortgaged {
            player: who,
            pos,
            cost,
        });
        Ok(())
    }

    /// The next thing to sell or mortgage when raising cash: mortgage loose
    /// properties first, then whole idle sets, and only then sell buildings
    /// (cheapest houses first).
    pub fn liquidation_step(&self, p: u8) -> Option<Action> {
        let owned: Vec<u8> = board::ownables()
            .filter(|&pos| self.props[pos as usize].owner == Some(p))
            .collect();
        let mortgageable = |pos: &&u8| self.can_mortgage(p, **pos).is_ok();
        let in_set = |pos: u8| self.owns_group(p, board::space(pos).group.unwrap());
        if let Some(&pos) = owned
            .iter()
            .filter(mortgageable)
            .filter(|&&pos| !in_set(pos))
            .min_by_key(|&&pos| board::price(pos))
        {
            return Some(Action::Mortgage(pos));
        }
        if let Some(&pos) = owned
            .iter()
            .filter(mortgageable)
            .min_by_key(|&&pos| board::price(pos))
        {
            return Some(Action::Mortgage(pos));
        }
        owned
            .iter()
            .filter(|&&pos| self.can_sell(p, pos).is_ok())
            .min_by_key(|&&pos| (board::house_cost(pos), std::cmp::Reverse(pos)))
            .map(|&pos| Action::Sell(pos))
    }

    fn manage(&mut self, who: u8, a: &Action) -> Result<(), &'static str> {
        match *a {
            Action::Build(pos) => self.build(who, pos),
            Action::Sell(pos) => self.sell(who, pos),
            Action::Mortgage(pos) => self.mortgage(who, pos),
            Action::Unmortgage(pos) => self.unmortgage(who, pos),
            _ => Err("not a property action"),
        }
    }

    // ---- applying decisions ---------------------------------------------------

    pub fn apply(&mut self, who: u8, action: Action) -> Result<(), &'static str> {
        let r = self.apply_inner(who, action);
        if r.is_ok() {
            self.update_peaks();
        }
        r
    }

    fn apply_inner(&mut self, who: u8, action: Action) -> Result<(), &'static str> {
        if self.phase == Phase::GameOver {
            return Err("the game is over");
        }
        if let Some(offer) = self.pending_trade.clone() {
            if who != offer.trade.to {
                return Err("waiting for an answer to a trade");
            }
            return self.answer_trade(who, offer, action);
        }
        match action {
            Action::Build(_) | Action::Sell(_) | Action::Mortgage(_) | Action::Unmortgage(_) => {
                if !self.can_manage(who) {
                    return Err("you can't do that right now");
                }
                if matches!(action, Action::Build(_) | Action::Unmortgage(_)) && !self.can_spend(who) {
                    return Err("mid-auction you can only raise cash: sell or mortgage");
                }
                // Never while in debt: the bot has to be able to raise the
                // money, and selling and mortgaging run out by themselves.
                let in_debt = matches!(self.phase, Phase::Debt(_));
                if !self.is_human(who) && !in_debt && self.manage_count >= config::BOT_MANAGE_CAP {
                    return Err("enough property changes this turn");
                }
                self.manage(who, &action)?;
                self.manage_count += 1;
                Ok(())
            }
            Action::Propose(t, forced) => self.propose(who, t, forced),
            _ => {
                if self.actor() != Some(who) {
                    return Err("it isn't your turn");
                }
                self.decide(who, action)
            }
        }
    }

    fn decide(&mut self, who: u8, action: Action) -> Result<(), &'static str> {
        let phase = self.phase.clone();
        // A round-limited match ends with you: there's nothing to watch.
        let watch = action == Action::BankruptWatch && self.rules.round_limit.is_none();
        let w = who as usize;
        match (phase, action) {
            (Phase::PreRoll, Action::Roll) => {
                let why = if self.players[w].in_jail { DiceWhy::Jail } else { DiceWhy::Move };
                let (a, b) = self.roll_dice(who, why);
                self.resolve_roll(who, a, b);
            }
            (Phase::PreRoll, Action::PayJail) => {
                if !self.players[w].in_jail {
                    return Err("you're not in jail");
                }
                if self.players[w].cash < config::JAIL_FINE {
                    return Err("not enough cash for the fine");
                }
                self.players[w].cash -= config::JAIL_FINE;
                self.emit(Event::Paid {
                    from: who,
                    to: Payee::Bank,
                    amount: config::JAIL_FINE,
                    kind: PayKind::JailFine,
                    pos: JAIL,
                });
                self.release(who, LeaveHow::Paid);
            }
            (Phase::PreRoll, Action::UseJailCard) => {
                if !self.players[w].in_jail {
                    return Err("you're not in jail");
                }
                let Some(deck) = self.players[w].cards.pop() else {
                    return Err("you have no Get Out of Jail Free card");
                };
                self.deck(deck).return_jail_card();
                self.release(who, LeaveHow::Card);
            }
            (Phase::PostRoll, Action::Reroll) => {
                if !self.reroll_possible(who) {
                    return Err("you can only roll again once your turn would be over");
                }
                if !self.token_usable() {
                    return Err("no token to spend this turn");
                }
                self.spend_token();
                self.grudge_rerolled();
                self.emit(Event::Rerolled { player: who });
                self.manage_count = 0;
                let (a, b) = self.roll_dice(who, DiceWhy::Move);
                self.resolve_roll(who, a, b);
            }
            (Phase::Buy { pos }, Action::Buy) => {
                let price = board::price(pos);
                if self.players[w].cash < price {
                    return Err("not enough cash");
                }
                let before = self.monopolies();
                self.players[w].cash -= price;
                self.props[pos as usize].owner = Some(who);
                self.emit(Event::Bought {
                    player: who,
                    pos,
                    price,
                });
                self.announce_new_sets(&before);
                self.resume();
            }
            (Phase::Buy { pos }, Action::Decline) => {
                self.emit(Event::Declined { player: who, pos });
                if self.rules.auctions {
                    self.start_auction(pos);
                } else {
                    self.resume();
                }
            }
            (Phase::Auction(mut a), Action::Bid(amount)) => {
                if amount <= a.high {
                    return Err("bid more than the current bid");
                }
                if amount > self.players[w].cash {
                    return Err("you can't bid more cash than you have");
                }
                a.high = amount;
                a.leader = Some(who);
                a.turn = (a.turn + 1) % a.bidders.len();
                self.emit(Event::Bid {
                    player: who,
                    amount,
                });
                self.continue_auction(a);
            }
            (Phase::Auction(mut a), Action::Pass) => {
                a.bidders.remove(a.turn);
                if a.turn >= a.bidders.len() {
                    a.turn = 0;
                }
                self.emit(Event::AuctionPass { player: who });
                self.continue_auction(a);
            }
            (Phase::Pay(p), Action::Pay) => {
                if self.players[w].cash >= p.amount {
                    self.queue.pop_front();
                    self.transfer(&p);
                    self.resume();
                } else {
                    self.enter_debt(p);
                }
            }
            (Phase::Pay(p) | Phase::Debt(p), Action::SkipPayment) => {
                if !p.kind.skippable() || !self.is_human(who) || !self.token_usable() {
                    return Err("no token to spend this turn");
                }
                self.spend_token();
                self.queue.pop_front();
                self.emit(Event::Skipped {
                    player: who,
                    amount: p.amount,
                    kind: p.kind,
                });
                if let Payee::Player(owner) = p.to {
                    match p.kind {
                        PayKind::Rent if p.amount >= config::GRUDGE_RENT_FROM => {
                            self.add_grudge(Some(owner), grudge::Foul::SkippedRent(p.amount))
                        }
                        PayKind::Card => self.add_grudge(Some(owner), grudge::Foul::SkippedCard),
                        _ => {}
                    }
                }
                self.resume();
            }
            (Phase::Debt(p), Action::Pay) => {
                if self.players[w].cash < p.amount {
                    return Err("not enough cash yet: sell or mortgage something");
                }
                self.queue.pop_front();
                self.transfer(&p);
                self.resume();
            }
            (Phase::Debt(p), Action::Bankrupt | Action::BankruptWatch) => {
                if self.players[w].cash + self.raisable(who) >= p.amount {
                    return Err("you can still raise the money");
                }
                if watch && self.is_human(who) {
                    self.ends_with_human = false;
                }
                self.queue.pop_front();
                self.go_bankrupt(who, p.to);
                self.after_bankruptcy(who);
            }
            (Phase::PostRoll, Action::EndTurn) => {
                if self.doubles > 0 && !self.players[w].in_jail {
                    self.phase = Phase::PreRoll;
                    self.manage_count = 0;
                } else {
                    self.next_turn();
                }
            }
            _ => return Err("that isn't possible right now"),
        }
        Ok(())
    }

    fn spend_token(&mut self) {
        self.tokens.tokens = self.tokens.tokens.saturating_sub(1);
        self.tokens.used_turn = Some(self.turn_no);
        if self.tokens.tokens == 0 {
            self.tokens.ran_out_at = Some(self.human_turns);
        }
    }

    // ---- turn flow ----------------------------------------------------------------

    fn start_turn(&mut self) {
        let p = self.current();
        self.turn_no += 1;
        if self.is_human(p) {
            self.human_turns += 1;
        }
        self.doubles = 0;
        self.doubles_total = 0;
        self.free_landing = false;
        self.manage_count = 0;
        self.trades_this_turn = 0;
        self.after = After::PostRoll;
        self.phase = Phase::PreRoll;
        self.emit(Event::TurnStart { player: p });
    }

    fn next_turn(&mut self) {
        if self.phase == Phase::GameOver {
            return;
        }
        let n = self.order.len();
        for _ in 0..n {
            self.turn_idx = (self.turn_idx + 1) % n;
            if !self.players[self.current() as usize].bankrupt {
                break;
            }
        }
        // Out of rounds: the richest player wins.
        if let Some(limit) = self.rules.round_limit
            && self.is_human(self.current())
            && self.human_turns >= limit
        {
            self.winner = self.alive().max_by_key(|&p| (self.net_worth(p), std::cmp::Reverse(p)));
            self.phase = Phase::GameOver;
            self.pending_trade = None;
            self.queue.clear();
            self.emit(Event::GameOver { winner: self.winner });
            return;
        }
        self.start_turn();
    }

    /// Under "last in line": who `p` is waiting on to pass GO before it may
    /// buy. Only the human waits, and a bankrupt player can't hold it up.
    pub fn waiting_for(&self, p: u8) -> Option<u8> {
        if !self.rules.last_in_line || !self.is_human(p) {
            return None;
        }
        let last = *self.order.last()?;
        let passed = self.passed_go.get(last as usize).copied().unwrap_or(false);
        (!passed && !self.players[last as usize].bankrupt).then_some(last)
    }

    fn roll_dice(&mut self, p: u8, why: DiceWhy) -> (u8, u8) {
        let (a, b) = (self.rng.die(), self.rng.die());
        if why != DiceWhy::Utility {
            self.dice = (a, b);
        }
        self.emit(Event::Dice {
            player: p,
            a,
            b,
            why,
        });
        (a, b)
    }

    fn release(&mut self, p: u8, how: LeaveHow) {
        let pl = &mut self.players[p as usize];
        pl.in_jail = false;
        pl.jail_attempts = 0;
        self.emit(Event::LeftJail { player: p, how });
    }

    fn resolve_roll(&mut self, p: u8, a: u8, b: u8) {
        let w = p as usize;
        let steps = a + b;
        if self.players[w].in_jail {
            self.free_landing = false;
            if a == b {
                self.doubles = 0;
                self.release(p, LeaveHow::Doubles);
                self.move_by(p, steps, LandMode::Normal);
            } else {
                self.players[w].jail_attempts += 1;
                let attempt = self.players[w].jail_attempts;
                self.emit(Event::JailFail { player: p, attempt });
                if attempt >= config::MAX_JAIL_ATTEMPTS {
                    self.after = After::LeaveJail(steps);
                    self.queue.push_back(Payment {
                        from: p,
                        to: Payee::Bank,
                        amount: config::JAIL_FINE,
                        kind: PayKind::JailFine,
                        pos: JAIL,
                    });
                    self.resume();
                } else {
                    self.phase = Phase::PostRoll;
                }
            }
            return;
        }
        if a == b {
            self.doubles += 1;
            self.doubles_total += 1;
            if self.doubles_total >= 3 {
                self.send_to_jail(p, true);
                return;
            }
        } else {
            self.doubles = 0;
        }
        self.free_landing = a == b && self.rules.double_free;
        self.move_by(p, steps, LandMode::Normal);
    }

    fn move_by(&mut self, p: u8, steps: u8, mode: LandMode) {
        let w = p as usize;
        let from = self.players[w].pos;
        let to = (from + steps) % 40;
        let passed_go = from as u16 + steps as u16 >= 40;
        self.players[w].pos = to;
        self.emit(Event::Move {
            player: p,
            from,
            to,
            steps: steps as i8,
            passed_go,
        });
        if passed_go {
            let amount = if to == 0 && self.rules.go_bonus {
                config::GO_LANDING_SALARY
            } else {
                config::GO_SALARY
            };
            self.players[w].cash += amount;
            if self.passed_go.len() < self.players.len() {
                self.passed_go.resize(self.players.len(), false);
            }
            self.passed_go[w] = true;
            self.emit(Event::Salary { player: p, amount });
        }
        self.land(p, to, mode);
    }

    fn advance_to(&mut self, p: u8, target: u8, mode: LandMode) {
        let from = self.players[p as usize].pos;
        let steps = (target + 40 - from) % 40;
        if steps == 0 {
            self.land(p, target, mode);
        } else {
            self.move_by(p, steps, mode);
        }
    }

    fn send_to_jail(&mut self, p: u8, three_doubles: bool) {
        let pl = &mut self.players[p as usize];
        let from = pl.pos;
        pl.pos = JAIL;
        pl.in_jail = true;
        pl.jail_attempts = 0;
        self.doubles = 0;
        self.doubles_total = 0;
        self.emit(Event::GoToJail {
            player: p,
            from,
            three_doubles,
        });
        self.after = After::PostRoll;
        self.resume();
    }

    fn land(&mut self, p: u8, pos: u8, mode: LandMode) {
        self.grudge_landed(p, pos);
        let sp = board::space(pos);
        match sp.kind {
            Kind::Street | Kind::Railroad | Kind::Utility => {
                let prop = self.props[pos as usize];
                match prop.owner {
                    None if self.free_landing => {
                        self.emit(Event::FreeLanding { player: p, pos, unowned: true });
                        self.resume();
                    }
                    None => match self.waiting_for(p) {
                        Some(waiting) => {
                            self.emit(Event::LockedOut { player: p, pos, waiting });
                            self.resume();
                        }
                        None => self.phase = Phase::Buy { pos },
                    },
                    Some(o) if o == p || prop.mortgaged => self.resume(),
                    Some(_) if self.free_landing => {
                        self.emit(Event::FreeLanding { player: p, pos, unowned: false });
                        self.resume();
                    }
                    Some(o) => {
                        let dice = if mode == LandMode::CardUtility {
                            let (a, b) = self.roll_dice(p, DiceWhy::Utility);
                            a + b
                        } else {
                            self.dice.0 + self.dice.1
                        };
                        let amount = self.rent(pos, dice, mode);
                        self.queue.push_back(Payment {
                            from: p,
                            to: Payee::Player(o),
                            amount,
                            kind: PayKind::Rent,
                            pos,
                        });
                        self.resume();
                    }
                }
            }
            Kind::Tax(amount) => {
                self.queue.push_back(Payment {
                    from: p,
                    to: Payee::Bank,
                    amount: amount as i64,
                    kind: PayKind::Tax,
                    pos,
                });
                self.resume();
            }
            Kind::Chance => self.draw(p, DeckKind::Chance),
            Kind::Chest => self.draw(p, DeckKind::Chest),
            Kind::GoToJail => self.send_to_jail(p, false),
            Kind::FreeParking => {
                if self.rules.free_parking && self.pot > 0 {
                    let amount = std::mem::take(&mut self.pot);
                    self.players[p as usize].cash += amount;
                    self.emit(Event::Collected {
                        player: p,
                        amount,
                        why: CollectWhy::Pot,
                    });
                }
                self.resume();
            }
            Kind::Go | Kind::Jail => self.resume(),
        }
    }

    fn draw(&mut self, p: u8, kind: DeckKind) {
        let card = self.deck(kind).draw();
        self.emit(Event::Card {
            player: p,
            deck: kind,
            card,
        });
        let pos = self.players[p as usize].pos;
        match cards::effect(kind, card) {
            Effect::AdvanceTo(t) => self.advance_to(p, t, LandMode::Normal),
            Effect::NearestRailroad => {
                self.advance_to(p, board::nearest(pos, &RAILROADS), LandMode::CardRailroad)
            }
            Effect::NearestUtility => {
                self.advance_to(p, board::nearest(pos, &UTILITIES), LandMode::CardUtility)
            }
            Effect::Collect(n) => {
                self.players[p as usize].cash += n;
                self.emit(Event::Collected {
                    player: p,
                    amount: n,
                    why: CollectWhy::Card,
                });
                self.resume();
            }
            Effect::Pay(n) => {
                self.queue.push_back(Payment {
                    from: p,
                    to: Payee::Bank,
                    amount: n,
                    kind: PayKind::Card,
                    pos,
                });
                self.resume();
            }
            Effect::JailFree => {
                self.players[p as usize].cards.push(kind);
                self.resume();
            }
            Effect::Back3 => {
                let to = (pos + 37) % 40;
                self.players[p as usize].pos = to;
                self.emit(Event::Move {
                    player: p,
                    from: pos,
                    to,
                    steps: -3,
                    passed_go: false,
                });
                self.land(p, to, LandMode::Normal);
            }
            Effect::GoToJail => self.send_to_jail(p, false),
            Effect::Repairs { house, hotel } => {
                let amount: i64 = self
                    .props
                    .iter()
                    .filter(|pr| pr.owner == Some(p))
                    .map(|pr| match pr.houses {
                        5 => hotel,
                        h => h as i64 * house,
                    })
                    .sum();
                if amount > 0 {
                    self.queue.push_back(Payment {
                        from: p,
                        to: Payee::Bank,
                        amount,
                        kind: PayKind::Card,
                        pos,
                    });
                }
                self.resume();
            }
            Effect::PayEach(n) => {
                let others: Vec<u8> = self.alive().filter(|&q| q != p).collect();
                for q in others {
                    self.queue.push_back(Payment {
                        from: p,
                        to: Payee::Player(q),
                        amount: n,
                        kind: PayKind::Card,
                        pos,
                    });
                }
                self.resume();
            }
            Effect::CollectEach(n) => {
                let others: Vec<u8> = self.alive().filter(|&q| q != p).collect();
                for q in others {
                    self.queue.push_back(Payment {
                        from: q,
                        to: Payee::Player(p),
                        amount: n,
                        kind: PayKind::Card,
                        pos,
                    });
                }
                self.resume();
            }
        }
    }

    /// Settles queued payments, then carries on with the turn.
    fn resume(&mut self) {
        if self.phase == Phase::GameOver || self.process_payments() {
            return;
        }
        match std::mem::replace(&mut self.after, After::PostRoll) {
            After::PostRoll => self.phase = Phase::PostRoll,
            After::LeaveJail(steps) => {
                let p = self.current();
                self.release(p, LeaveHow::Forced);
                self.move_by(p, steps, LandMode::Normal);
            }
        }
    }

    /// True if it stopped at a decision (a token prompt or a debt).
    fn process_payments(&mut self) -> bool {
        while let Some(p) = self.queue.front().cloned() {
            let payee_out =
                matches!(p.to, Payee::Player(t) if self.players[t as usize].bankrupt);
            if self.players[p.from as usize].bankrupt || payee_out || p.amount <= 0 {
                self.queue.pop_front();
                continue;
            }
            if p.kind.skippable() && self.prompt_human(p.from) {
                self.phase = Phase::Pay(p);
                return true;
            }
            if self.players[p.from as usize].cash >= p.amount {
                self.queue.pop_front();
                self.transfer(&p);
                continue;
            }
            self.enter_debt(p);
            return true;
        }
        false
    }

    fn transfer(&mut self, p: &Payment) {
        self.players[p.from as usize].cash -= p.amount;
        match p.to {
            Payee::Player(t) => self.players[t as usize].cash += p.amount,
            Payee::Bank => {
                if self.rules.free_parking && p.kind.feeds_pot() {
                    self.pot += p.amount;
                }
            }
        }
        self.emit(Event::Paid {
            from: p.from,
            to: p.to,
            amount: p.amount,
            kind: p.kind,
            pos: p.pos,
        });
    }

    fn start_auction(&mut self, pos: u8) {
        let n = self.order.len();
        let bidders: Vec<u8> = (1..=n)
            .map(|k| self.order[(self.turn_idx + k) % n])
            .filter(|&q| !self.players[q as usize].bankrupt && self.waiting_for(q).is_none())
            .collect();
        self.emit(Event::AuctionStart { pos });
        self.reset_crisis_trades();
        self.continue_auction(Auction {
            pos,
            high: 0,
            leader: None,
            bidders,
            turn: 0,
        });
    }

    fn continue_auction(&mut self, a: Auction) {
        let done = a.bidders.is_empty() || (a.bidders.len() == 1 && a.leader == Some(a.bidders[0]));
        if !done {
            self.phase = Phase::Auction(a);
            return;
        }
        let winner = a.leader.filter(|w| a.bidders.contains(w));
        if let Some(w) = winner {
            let before = self.monopolies();
            self.players[w as usize].cash -= a.high;
            self.props[a.pos as usize].owner = Some(w);
            self.emit(Event::AuctionEnd {
                pos: a.pos,
                winner,
                amount: a.high,
            });
            if let Some(lander) = self.auction_payee(w) {
                self.players[lander as usize].cash += a.high;
                self.emit(Event::Collected {
                    player: lander,
                    amount: a.high,
                    why: CollectWhy::Auction,
                });
            }
            self.announce_new_sets(&before);
        } else {
            self.emit(Event::AuctionEnd {
                pos: a.pos,
                winner: None,
                amount: 0,
            });
        }
        self.phase = Phase::PostRoll;
        self.resume();
    }

    /// Who gets the winning bid instead of the bank: under the house rule,
    /// the player who landed there, unless they won it themselves.
    pub fn auction_payee(&self, winner: u8) -> Option<u8> {
        let lander = self.current();
        (self.rules.auction_to_lander && lander != winner && !self.players[lander as usize].bankrupt)
            .then_some(lander)
    }

    // ---- trades ------------------------------------------------------------------

    pub fn trade_key(t: &Trade) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        t.hash(&mut h);
        h.finish()
    }

    /// Whether this exact offer was turned down within the last `turns` turns.
    pub fn recently_rejected(&self, t: &Trade, turns: u32) -> bool {
        let key = Self::trade_key(t);
        self.trade_memory
            .iter()
            .any(|m| m.key == key && m.from == t.from && self.turn_no.saturating_sub(m.turn) < turns)
    }

    fn propose(&mut self, who: u8, t: Trade, forced: bool) -> Result<(), &'static str> {
        if !self.can_propose(who) {
            return Err("you can trade on your turn, on your bid in an auction, or while you owe money");
        }
        if t.from != who {
            return Err("that isn't your offer");
        }
        let crisis = self.in_crisis();
        if !self.is_human(who) {
            if crisis && self.crisis_trades(who) >= config::BOT_CRISIS_TRADES {
                return Err("enough trading for now");
            }
            if !crisis && self.trades_this_turn >= config::BOT_TRADES_PER_TURN {
                return Err("enough trading this turn");
            }
        }
        t.validate(self)?;
        if forced {
            if !self.is_human(who) || self.forced_used {
                return Err("no Forced Trade available this match");
            }
            if !t.forced_allowed() {
                return Err("a Forced Trade can get you at most 1.5x the face value you give");
            }
        }
        if crisis {
            if self.crisis_trades.len() < self.players.len() {
                self.reset_crisis_trades();
            }
            self.crisis_trades[who as usize] += 1;
        } else {
            self.trades_this_turn += 1;
        }
        if forced {
            self.forced_used = true;
            self.add_grudge(Some(t.to), grudge::Foul::ForcedTrade);
            self.execute_trade(&t);
            self.emit(Event::TradeDone { trade: t, forced: true });
            return Ok(());
        }
        self.emit(Event::TradeProposed {
            trade: t.clone(),
            depth: 0,
        });
        self.pending_trade = Some(TradeOffer { trade: t, depth: 0 });
        Ok(())
    }

    fn answer_trade(&mut self, who: u8, offer: TradeOffer, action: Action) -> Result<(), &'static str> {
        match action {
            Action::Accept => {
                self.pending_trade = None;
                if self.is_human(who) {
                    self.grudge_answered(offer.trade.from, true);
                }
                let t = offer.trade;
                if t.validate(self).is_ok() {
                    self.execute_trade(&t);
                    self.emit(Event::TradeDone { trade: t, forced: false });
                } else {
                    self.emit(Event::TradeRejected { trade: t });
                }
                self.update_peaks();
                Ok(())
            }
            Action::Reject => {
                self.pending_trade = None;
                self.remember_rejection(&offer.trade);
                self.emit(Event::TradeRejected { trade: offer.trade.clone() });
                if self.is_human(who) {
                    self.grudge_answered(offer.trade.from, false);
                }
                Ok(())
            }
            Action::Counter(t) => {
                if offer.depth + 1 > config::MAX_TRADE_DEPTH {
                    return Err("no more counter-offers on this trade");
                }
                if t.from != who || t.to != offer.trade.from {
                    return Err("a counter-offer goes back to whoever offered");
                }
                t.validate(self)?;
                self.remember_rejection(&offer.trade);
                self.emit(Event::TradeProposed {
                    trade: t.clone(),
                    depth: offer.depth + 1,
                });
                self.pending_trade = Some(TradeOffer {
                    trade: t,
                    depth: offer.depth + 1,
                });
                Ok(())
            }
            _ => Err("answer the trade offer first"),
        }
    }

    fn remember_rejection(&mut self, t: &Trade) {
        self.trade_memory.push(TradeMemo {
            from: t.from,
            to: t.to,
            key: Self::trade_key(t),
            turn: self.turn_no,
        });
        if self.trade_memory.len() > 64 {
            self.trade_memory.remove(0);
        }
    }

    fn announce_new_sets(&mut self, before: &[(Group, u8)]) {
        for (g, owner) in self.monopolies() {
            if !before.contains(&(g, owner)) {
                self.emit(Event::SetCompleted { player: owner, group: g });
            }
        }
    }

    // ---- bankruptcy -----------------------------------------------------------------

    fn go_bankrupt(&mut self, d: u8, creditor: Payee) {
        let before = self.monopolies();
        // Buildings go back to the bank for half price; that cash is part of
        // what the creditor receives.
        for pos in 0..40u8 {
            let pr = self.props[pos as usize];
            if pr.owner == Some(d) && pr.houses > 0 {
                if pr.houses == 5 {
                    self.hotels += 1;
                } else {
                    self.houses += pr.houses;
                }
                self.players[d as usize].cash += pr.houses as i64 * board::house_cost(pos) / 2;
                self.props[pos as usize].houses = 0;
            }
        }
        let cash = std::mem::take(&mut self.players[d as usize].cash);
        let cards = std::mem::take(&mut self.players[d as usize].cards);
        self.players[d as usize].bankrupt = true;
        self.players[d as usize].in_jail = false;
        let mut interest = 0;
        match creditor {
            Payee::Player(c) => {
                self.players[c as usize].cash += cash;
                for pos in 0..40u8 {
                    if self.props[pos as usize].owner == Some(d) {
                        self.props[pos as usize].owner = Some(c);
                        if self.props[pos as usize].mortgaged {
                            interest += board::mortgage_interest(pos);
                        }
                    }
                }
                self.players[c as usize].cards.extend(cards);
            }
            Payee::Bank => {
                for pr in self.props.iter_mut().filter(|pr| pr.owner == Some(d)) {
                    *pr = Prop::default();
                }
                for deck in cards {
                    self.deck(deck).return_jail_card();
                }
            }
        }
        if self
            .pending_trade
            .as_ref()
            .is_some_and(|o| o.trade.from == d || o.trade.to == d)
        {
            self.pending_trade = None;
        }
        self.queue
            .retain(|p| p.from != d && p.to != Payee::Player(d));
        self.emit(Event::Bankrupt {
            player: d,
            creditor,
        });
        if let Payee::Player(c) = creditor {
            if interest > 0 {
                self.force_pay(c, interest);
            }
            self.announce_new_sets(&before);
        }
        self.check_game_over();
    }

    /// Mortgage interest on inherited property: raised automatically if need be.
    fn force_pay(&mut self, c: u8, amount: i64) {
        while self.players[c as usize].cash < amount {
            let Some(a) = self.liquidation_step(c) else { break };
            if self.manage(c, &a).is_err() {
                break;
            }
        }
        let pay = amount.min(self.players[c as usize].cash);
        self.players[c as usize].cash -= pay;
        self.emit(Event::Paid {
            from: c,
            to: Payee::Bank,
            amount: pay,
            kind: PayKind::Interest,
            pos: 0,
        });
    }

    fn after_bankruptcy(&mut self, d: u8) {
        if self.phase == Phase::GameOver {
            return;
        }
        if d == self.current() {
            self.queue.clear();
            self.after = After::PostRoll;
            self.next_turn();
        } else {
            self.resume();
        }
    }

    fn check_game_over(&mut self) -> bool {
        let alive: Vec<u8> = self.alive().collect();
        let human_out = self.ends_with_human
            && self.players.iter().any(|p| p.bot.is_none() && p.bankrupt);
        if human_out || alive.len() <= 1 {
            self.winner = if human_out { None } else { alive.first().copied() };
            self.phase = Phase::GameOver;
            self.pending_trade = None;
            self.queue.clear();
            self.emit(Event::GameOver {
                winner: self.winner,
            });
            return true;
        }
        false
    }

    fn update_peaks(&mut self) {
        for p in 0..self.players.len() as u8 {
            if !self.players[p as usize].bankrupt {
                let nw = self.net_worth(p);
                let peak = &mut self.peak_nw[p as usize];
                *peak = (*peak).max(nw);
            }
        }
    }

    /// Whether the human went bankrupt and is watching the bots finish.
    pub fn spectating(&self) -> bool {
        !self.ends_with_human && self.players.iter().any(|p| p.bot.is_none() && p.bankrupt)
    }

    /// Stops watching: the match ends here (as the loss it already is).
    pub fn stop_spectating(&mut self) {
        if self.spectating() && self.phase != Phase::GameOver {
            self.winner = None;
            self.phase = Phase::GameOver;
            self.pending_trade = None;
            self.queue.clear();
            self.emit(Event::GameOver { winner: None });
        }
    }

    /// Rollouts: carry out a trade without asking anyone.
    pub fn sim_trade(&mut self, t: &Trade) -> bool {
        if t.validate(self).is_err() {
            return false;
        }
        self.execute_trade(t);
        true
    }

    /// Rollouts: settle an auction (or skip it) and carry on with the turn.
    pub fn sim_award(&mut self, pos: u8, who: Option<u8>, price: i64) -> bool {
        if let Some(w) = who {
            if self.players[w as usize].cash < price || self.props[pos as usize].owner.is_some() {
                return false;
            }
            self.players[w as usize].cash -= price;
            self.props[pos as usize].owner = Some(w);
            if matches!(self.phase, Phase::Auction(_))
                && let Some(lander) = self.auction_payee(w)
            {
                self.players[lander as usize].cash += price;
            }
        }
        if matches!(self.phase, Phase::Auction(_) | Phase::Buy { .. }) {
            self.phase = Phase::PostRoll;
            self.resume();
        }
        true
    }

    /// Rollouts: mortgage without the turn checks (to raise a bid).
    pub fn sim_mortgage(&mut self, who: u8, pos: u8) -> bool {
        self.mortgage(who, pos).is_ok()
    }

    /// For rollouts: forget hidden information (deck order) and the human.
    pub fn for_simulation(&self, seed: u64) -> Game {
        let mut g = self.clone();
        g.record = false;
        g.events.clear();
        g.rng = Rng::new(seed);
        let mut rng = Rng::new(seed ^ 0xD1B5_4A32_D192_ED03);
        g.chance.reshuffle(&mut rng);
        g.chest.reshuffle(&mut rng);
        g.ends_with_human = false;
        g.tokens = TokenState::default();
        for p in &mut g.players {
            if p.bot.is_none() {
                p.bot = Some(BotKind::Medium);
            }
        }
        g
    }
}
