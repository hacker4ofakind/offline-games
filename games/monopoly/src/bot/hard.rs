//! Hard: the real thing.
//!
//! * Property income comes from the Markov landing table: expected rent per
//!   opponent turn, for every building level.
//! * The cash reserve is the rent it could be charged on its next turn that
//!   it isn't willing to risk, from enumerating every way that turn can go.
//! * It builds wherever the next house earns the most per dollar, mortgages
//!   idle property to fund that, and holds at four houses to starve rivals of
//!   houses when the bank runs low.
//! * It leaves jail fast while there's land to buy and sits tight later.
//! * Trades and auction bids are judged by Monte Carlo: hundreds of parallel
//!   playouts with and without the deal, comparing its chance of winning.
//!   Every opponent is treated alike.

use super::Brain;
use super::common::{self, group_of};
use super::markov::{self, JailStrategy};
use super::rollout::{self, Variant};
use crate::config;
use crate::game::board::{self, Group, Kind, JAIL};
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Action, Game, LandMode, Phase};

fn early(g: &Game) -> bool {
    common::unowned_count(g) > config::HARD_EARLY_UNOWNED
}

/// Opponents leave jail quickly early on and stay in later.
fn land(g: &Game) -> &'static [f64; 40] {
    let strategy = if early(g) { JailStrategy::Short } else { JailStrategy::Long };
    markov::tables().land(strategy)
}

/// Rent an owner would charge at `pos` with `houses` buildings.
fn rent_with(g: &Game, owner: u8, pos: u8, houses: u8) -> f64 {
    let sp = board::space(pos);
    match sp.kind {
        Kind::Street => {
            if houses == 0 {
                let base = sp.rent[0] as f64;
                if g.owns_group(owner, sp.group.unwrap()) { base * 2.0 } else { base }
            } else {
                sp.rent[houses as usize] as f64
            }
        }
        _ => g.rent(pos, 7, LandMode::Normal) as f64,
    }
}

/// Expected income per round from `pos` at a building level.
fn income(g: &Game, me: u8, pos: u8, houses: u8) -> f64 {
    let opponents = common::opponents(g, me).count() as f64;
    land(g)[pos as usize] * rent_with(g, me, pos, houses) * opponents
}

pub fn reserve(g: &Game, me: u8) -> i64 {
    let pl = &g.players[me as usize];
    let outcomes = markov::next_turn_costs(pl.pos, pl.in_jail, &|sq, d, mode| {
        common::landing_cost(g, me, sq, d, mode)
    });
    let worst = markov::quantile(outcomes, config::HARD_RISK);
    (worst - common::loose_mortgage_value(g, me) / 2).max(config::HARD_MIN_RESERVE)
}

pub fn decide(brain: &mut Brain, g: &Game, me: u8) -> Action {
    if let Some(offer) = &g.pending_trade {
        return respond(brain, g, me, offer);
    }
    let cash = g.players[me as usize].cash;
    let reserve = reserve(g, me);
    match &g.phase {
        Phase::PreRoll => {
            if let Some(a) = manage(g, me, reserve) {
                return a;
            }
            if g.trades_this_turn == 0
                && g.doubles == 0
                && let Some(t) = find_trade(brain, g, me, reserve)
            {
                return Action::Propose(t, false);
            }
            let pl = &g.players[me as usize];
            if pl.in_jail && leave_jail(g, me) {
                if !pl.cards.is_empty() {
                    return Action::UseJailCard;
                }
                if cash - config::JAIL_FINE >= reserve {
                    return Action::PayJail;
                }
            }
            Action::Roll
        }
        Phase::Rolled { .. } => Action::Continue,
        Phase::Buy { pos } => buy(g, me, *pos, reserve),
        Phase::Auction(a) => {
            let limit = auction_limit(brain, g, me);
            match common::next_bid(a.high, limit) {
                Some(bid) => Action::Bid(bid),
                None => Action::Pass,
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => debt(g, me, p),
        Phase::PostRoll => manage(g, me, reserve).unwrap_or(Action::EndTurn),
        Phase::GameOver => Action::EndTurn,
    }
}

fn leave_jail(g: &Game, me: u8) -> bool {
    if early(g) {
        return true;
    }
    // Late game: stay put unless the board outside is harmless.
    let danger: f64 = markov::next_turn_costs(JAIL, false, &|sq, d, mode| {
        common::landing_cost(g, me, sq, d, mode)
    })
    .iter()
    .map(|(c, p)| *c as f64 * p)
    .sum();
    danger < 25.0
}

fn buy(g: &Game, me: u8, pos: u8, reserve: i64) -> Action {
    let cash = g.players[me as usize].cash;
    let price = board::price(pos);
    let grp = group_of(pos);
    let n = grp.members().len();
    let completes = g.owned_in_group(me, grp) + 1 == n;
    let blocks = common::opponents(g, me).any(|o| g.owned_in_group(o, grp) + 1 == n);
    let cushion = if grp == Group::Utility { 100 } else { 0 };
    if cash - price >= reserve + cushion {
        return Action::Buy;
    }
    let strategic = completes || blocks || (early(g) && grp != Group::Utility);
    if strategic {
        if cash >= price && cash - price >= config::HARD_MIN_RESERVE / 2 {
            return Action::Buy;
        }
        if let Some(a) = common::mortgage_loose_for(g, me, price + config::HARD_MIN_RESERVE / 2) {
            return a;
        }
    }
    Action::Decline
}

/// Sells or mortgages whatever earns least per dollar raised.
fn debt(g: &Game, me: u8, p: &crate::game::Payment) -> Action {
    let cash = g.players[me as usize].cash;
    if cash >= p.amount {
        return Action::Pay;
    }
    if cash + g.raisable(me) < p.amount {
        return Action::Bankrupt;
    }
    let mortgage = board::ownables()
        .filter(|&q| g.can_mortgage(me, q).is_ok())
        .map(|q| (income(g, me, q, 0) / board::mortgage_value(q) as f64, Action::Mortgage(q)));
    let sell = board::ownables()
        .filter(|&q| g.can_sell(me, q).is_ok())
        .map(|q| {
            let h = g.props[q as usize].houses;
            let lost = income(g, me, q, h) - income(g, me, q, h - 1);
            (lost / (board::house_cost(q) / 2) as f64, Action::Sell(q))
        });
    mortgage
        .chain(sell)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, a)| a)
        .unwrap_or_else(|| common::settle_debt(g, me, p))
}

fn shortage_mode(g: &Game, me: u8) -> bool {
    if g.houses <= config::HARD_SHORTAGE_HOUSES {
        return true;
    }
    // A rival with a set that still needs houses: don't hand any back.
    g.monopolies().iter().any(|&(grp, o)| {
        o != me
            && grp.is_street()
            && grp.members().iter().any(|&m| g.props[m as usize].houses < 4)
    })
}

fn could_build(g: &Game, me: u8, pos: u8) -> bool {
    matches!(g.can_build(me, pos), Ok(()) | Err("not enough cash"))
}

fn manage(g: &Game, me: u8, reserve: i64) -> Option<Action> {
    let cash = g.players[me as usize].cash;
    let hold_at_four = shortage_mode(g, me);
    let mut builds: Vec<(f64, u8)> = Vec::new();
    for grp in Group::STREETS {
        if !g.owns_group(me, grp) {
            continue;
        }
        for &m in grp.members() {
            let h = g.props[m as usize].houses;
            if !could_build(g, me, m) || (h == 4 && hold_at_four) {
                continue;
            }
            let gain = income(g, me, m, h + 1) - income(g, me, m, h);
            builds.push((gain / board::house_cost(m) as f64, m));
        }
    }
    builds.sort_by(|a, b| b.0.total_cmp(&a.0));
    if let Some(&(roi, m)) = builds.first() {
        let cost = board::house_cost(m);
        if cash - cost >= reserve {
            return Some(Action::Build(m));
        }
        // Mortgage idle property to pay for it, if that land earns far less.
        let candidate = board::ownables()
            .filter(|&q| {
                g.can_mortgage(me, q).is_ok() && !g.owns_group(me, group_of(q))
            })
            .map(|q| (income(g, me, q, 0) / board::mortgage_value(q) as f64, q))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((loss, q)) = candidate
            && roi > 2.0 * loss
            && cash + board::mortgage_value(q) - cost >= reserve
        {
            return Some(Action::Mortgage(q));
        }
        return None;
    }
    // Nothing to build: lift mortgages, best earners first.
    board::ownables()
        .filter(|&q| g.props[q as usize].owner == Some(me) && g.props[q as usize].mortgaged)
        .filter(|&q| cash - board::unmortgage_cost(q) >= reserve + 150)
        .max_by(|&a, &b| {
            let va = income(g, me, a, 0) + if g.owns_group(me, group_of(a)) { 50.0 } else { 0.0 };
            let vb = income(g, me, b, 0) + if g.owns_group(me, group_of(b)) { 50.0 } else { 0.0 };
            va.total_cmp(&vb)
        })
        .map(Action::Unmortgage)
}

/// Whether the other side might plausibly take it.
fn plausible(g: &Game, t: &Trade) -> bool {
    let partner = t.to;
    match g.players[partner as usize].bot {
        Some(crate::game::BotKind::Medium) => common::trade_gain(g, t, partner) > -150.0,
        _ => t.face_given() as f64 >= t.face_received() as f64 * 0.85,
    }
}

fn find_trade(brain: &mut Brain, g: &Game, me: u8, reserve: i64) -> Option<Trade> {
    let cash = g.players[me as usize].cash;
    let spare = cash - reserve;
    let mut targets: Vec<u8> = common::opponents(g, me).collect();
    targets.retain(|&o| !brain.looked_recently(g, o, config::HARD_TRADE_COOLDOWN));
    for owner in targets {
        let mut candidates: Vec<Trade> = Vec::new();
        // Buy the piece that completes one of my sets.
        for (want, o) in common::set_completers(g, me) {
            if o != owner || !common::tradeable(g, want) {
                continue;
            }
            let price = board::price(want);
            for mult in [1.0, 1.6, 2.4] {
                let c = (price as f64 * mult) as i64 / 10 * 10;
                if c <= spare {
                    let mut t = Trade::new(me, owner);
                    t.get = vec![want];
                    t.give_cash = c;
                    candidates.push(t);
                }
            }
            for q in board::ownables() {
                if g.props[q as usize].owner == Some(me)
                    && common::tradeable(g, q)
                    && !g.owns_group(me, group_of(q))
                    && group_of(q) != group_of(want)
                {
                    let mut t = Trade::new(me, owner);
                    t.give = vec![q];
                    t.get = vec![want];
                    t.give_cash = (price - board::price(q)).max(0).min(spare.max(0));
                    candidates.push(t);
                }
            }
        }
        // Sell them the piece they need, at a price.
        for (have, o) in common::set_completers(g, owner) {
            if o != me || !common::tradeable(g, have) {
                continue;
            }
            let their_cash = g.players[owner as usize].cash;
            for mult in [2.0, 3.0] {
                let c = ((board::price(have) as f64 * mult) as i64).min(their_cash - 50) / 10 * 10;
                if c > board::price(have) {
                    let mut t = Trade::new(me, owner);
                    t.give = vec![have];
                    t.get_cash = c;
                    candidates.push(t);
                }
            }
        }
        candidates.retain(|t| t.validate(g).is_ok() && !g.recently_rejected(t, 60) && plausible(g, t));
        if candidates.is_empty() {
            continue;
        }
        brain.trade_looked[owner as usize] = g.turn_no;
        // Keep the batch small: the plausible ones that look best on paper.
        candidates.sort_by(|a, b| common::trade_gain(g, b, me).total_cmp(&common::trade_gain(g, a, me)));
        candidates.truncate(5);
        let mut variants = vec![Variant::Base];
        variants.extend(candidates.iter().cloned().map(Variant::Trade));
        let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
        let best = (1..vals.len()).max_by(|&a, &b| vals[a].total_cmp(&vals[b]))?;
        if vals[best] - vals[0] > config::HARD_TRADE_EDGE {
            return Some(candidates[best - 1].clone());
        }
        return None;
    }
    None
}

fn respond(brain: &mut Brain, g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    if common::trade_gain(g, t, me) < -2000.0 {
        return Action::Reject;
    }
    let mut variants = vec![Variant::Base, Variant::Trade(t.clone())];
    let mut asks = Vec::new();
    if offer.depth == 0 {
        let their_cash = g.players[t.from as usize].cash - t.give_cash;
        for extra in [50, 150, 300, 600] {
            if extra <= their_cash {
                let mut more = t.clone();
                more.give_cash += extra;
                asks.push(more.clone());
                variants.push(Variant::Trade(more));
            }
        }
    }
    let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
    if vals[1] - vals[0] > config::HARD_TRADE_EDGE {
        return Action::Accept;
    }
    for (i, more) in asks.iter().enumerate() {
        if vals[2 + i] - vals[0] > config::HARD_TRADE_EDGE {
            let counter = more.reversed();
            if counter.validate(g).is_ok() {
                return Action::Counter(counter);
            }
        }
    }
    Action::Reject
}

/// The most worth paying: the highest price at which winning the property
/// still beats letting the strongest rival bidder have it.
fn auction_limit(brain: &mut Brain, g: &Game, me: u8) -> i64 {
    let Phase::Auction(a) = &g.phase else { return 0 };
    if let Some((turn, pos, limit)) = brain.auction_limit
        && (turn, pos) == (g.turn_no, a.pos)
    {
        return limit;
    }
    let cash = g.players[me as usize].cash;
    let price = board::price(a.pos);
    let rival = a
        .bidders
        .iter()
        .copied()
        .filter(|&b| b != me)
        .max_by_key(|&b| g.net_worth(b));
    let mut variants = vec![match rival {
        Some(r) => Variant::Award {
            pos: a.pos,
            who: r,
            price: (price * 9 / 10).min(g.players[r as usize].cash),
        },
        None => Variant::Base,
    }];
    let mut prices = Vec::new();
    for mult in [0.4, 0.7, 1.0, 1.3, 1.7, 2.2] {
        let p = (price as f64 * mult) as i64 / 10 * 10;
        if p <= cash - config::HARD_MIN_RESERVE && p > a.high {
            prices.push(p);
            variants.push(Variant::Award { pos: a.pos, who: me, price: p });
        }
    }
    let limit = if prices.is_empty() {
        0
    } else {
        let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
        prices
            .iter()
            .enumerate()
            .filter(|(i, _)| vals[i + 1] >= vals[0] + 0.002)
            .map(|(_, &p)| p)
            .max()
            .unwrap_or(0)
    };
    brain.auction_limit = Some((g.turn_no, a.pos, limit));
    limit
}
