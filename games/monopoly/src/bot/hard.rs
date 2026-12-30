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
use crate::game::{Action, BotKind, Game, LandMode, Phase};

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
    let outcomes = markov::next_turn_costs(pl.pos, pl.in_jail, g.rules.double_free, &|sq, d, mode| {
        common::landing_cost(g, me, sq, d, mode)
    });
    let worst = markov::quantile(outcomes, config::HARD_RISK);
    let base = (worst - common::loose_mortgage_value(g, me) / 2).max(config::HARD_MIN_RESERVE);
    let spite = if common::spite_build(g, me) { config::GRUDGE_SPITE_RESERVE } else { 1.0 };
    (base as f64 * common::persona(g, me).reserve * spite) as i64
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
                && let Some(t) = common::kingmaker_offer(g, me, cash - reserve).or_else(|| find_trade(brain, g, me, reserve))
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
        Phase::Buy { pos } => buy(g, me, *pos, reserve),
        Phase::Auction(a) => {
            let limit = common::spite_limit(g, me, auction_limit(brain, g, me));
            if let Some(act) = common::bid_or_raise(g, me, limit, 0) {
                return act;
            }
            // Short of cash for something it badly wants: sell to raise it.
            let worth = (super::medium::value(g, me, a.pos) * 0.85) as i64;
            match common::auction_offer(g, me, worth.max(limit)) {
                Some(t) => Action::Propose(t, false),
                None => Action::Pass,
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => match debt_trade(brain, g, me, p) {
            Some(t) => Action::Propose(t, false),
            None => debt(g, me, p),
        },
        Phase::PostRoll => manage(g, me, reserve).unwrap_or(Action::EndTurn),
        Phase::GameOver => Action::EndTurn,
    }
}

fn leave_jail(g: &Game, me: u8) -> bool {
    if early(g) {
        return true;
    }
    // Late game: stay put unless the board outside is harmless.
    let danger: f64 = markov::next_turn_costs(JAIL, false, g.rules.double_free, &|sq, d, mode| {
        common::landing_cost(g, me, sq, d, mode)
    })
    .iter()
    .map(|(c, p)| *c as f64 * p)
    .sum();
    danger < 25.0
}

fn buy(g: &Game, me: u8, pos: u8, reserve: i64) -> Action {
    if common::spite_buy(g, me, pos) {
        return Action::Buy;
    }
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

/// In debt: the sale offer (if any) that the rollouts say beats raising the
/// money from the bank, or going bankrupt.
fn debt_trade(brain: &mut Brain, g: &Game, me: u8, p: &crate::game::Payment) -> Option<Trade> {
    let mut offers = common::debt_offers(g, me, p);
    if offers.is_empty() {
        return None;
    }
    offers.truncate(4);
    let mut variants = vec![Variant::Base];
    variants.extend(offers.iter().cloned().map(Variant::Trade));
    let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
    let best = (1..vals.len()).max_by(|&a, &b| vals[a].total_cmp(&vals[b]))?;
    (vals[best] > vals[0]).then(|| offers.swap_remove(best - 1))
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
    let spite = common::spite_build(g, me);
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
            // Out for revenge: right where you're about to land is worth more.
            let revenge = if spite { 1.0 + 6.0 * common::your_landing_chance(g, m) } else { 1.0 };
            builds.push((revenge * gain / board::house_cost(m) as f64, m));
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

/// Whether the other side might plausibly take it, by the same reckoning
/// the other bots use: no lowballing.
fn plausible(g: &Game, t: &Trade) -> bool {
    common::trade_gain(g, t, t.to) >= 0.0
}

fn find_trade(brain: &mut Brain, g: &Game, me: u8, reserve: i64) -> Option<Trade> {
    let cash = g.players[me as usize].cash;
    let spare = cash - reserve;
    let mut targets: Vec<u8> = common::opponents(g, me).collect();
    let cooldown = common::scaled(config::HARD_TRADE_COOLDOWN, common::persona(g, me).trade_cooldown);
    targets.retain(|&o| !brain.looked_recently(g, o, cooldown));
    let wide = common::persona(g, me).foothold_trades;
    for owner in targets {
        let (_, candidates) = trade_candidates(g, me, owner, spare, wide);
        if candidates.is_empty() {
            continue;
        }
        brain.trade_looked[owner as usize] = g.turn_no;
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

/// What looking at every player for a deal came to.
#[derive(Clone, Debug, PartialEq)]
pub enum TradeSearch {
    Found(Trade),
    /// No deal helps a set of yours or theirs.
    NoDeals,
    /// There are deals, but none you could afford or that hasn't just been
    /// turned down.
    OutOfReach,
    /// The best deal's change in the chance of winning, too small to matter.
    NotWorthIt(f64),
}

/// For the advisor: looks at every opponent, deals on sets only just started
/// included, and only a clear gain in the chance of winning counts.
pub fn search_trades(brain: &mut Brain, g: &Game, me: u8) -> TradeSearch {
    let spare = g.players[me as usize].cash - reserve(g, me);
    let mut any_shape = false;
    let mut candidates = Vec::new();
    for owner in common::opponents(g, me) {
        let (shapes, found) = trade_candidates(g, me, owner, spare, true);
        any_shape |= shapes > 0;
        candidates.extend(found);
    }
    if candidates.is_empty() {
        return if any_shape { TradeSearch::OutOfReach } else { TradeSearch::NoDeals };
    }
    let mut variants = vec![Variant::Base];
    variants.extend(candidates.iter().cloned().map(Variant::Trade));
    let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
    let best = (1..vals.len()).max_by(|&a, &b| vals[a].total_cmp(&vals[b])).expect("candidates");
    let edge = vals[best] - vals[0];
    if edge > config::HARD_TRADE_EDGE {
        TradeSearch::Found(candidates.swap_remove(best - 1))
    } else {
        TradeSearch::NotWorthIt(edge)
    }
}

/// The deals with `owner` worth judging: how many shapes there were at all,
/// and the few that are affordable and fair, best on paper first.
fn trade_candidates(g: &Game, me: u8, owner: u8, spare: i64, wide: bool) -> (usize, Vec<Trade>) {
    {
        let mut shapes: Vec<Trade> = Vec::new();
        // Buy the piece that completes one of my sets, for cash or a swap.
        for (want, o) in common::set_completers(g, me) {
            if o != owner || !common::tradeable(g, want) {
                continue;
            }
            let mut t = Trade::new(me, owner);
            t.get = vec![want];
            shapes.push(t);
            for q in board::ownables() {
                if g.props[q as usize].owner == Some(me)
                    && common::tradeable(g, q)
                    && !g.owns_group(me, group_of(q))
                    && group_of(q) != group_of(want)
                {
                    let mut t = Trade::new(me, owner);
                    t.give = vec![q];
                    t.get = vec![want];
                    shapes.push(t);
                }
            }
        }
        // Traders also consider pieces of sets they've only started.
        if wide {
            for q in board::ownables() {
                if g.props[q as usize].owner == Some(owner)
                    && common::tradeable(g, q)
                    && g.owned_in_group(me, group_of(q)) > 0
                {
                    let mut t = Trade::new(me, owner);
                    t.get = vec![q];
                    shapes.push(t);
                }
            }
        }
        // Sell them the piece they need.
        for (have, o) in common::set_completers(g, owner) {
            if o == me && common::tradeable(g, have) {
                let mut t = Trade::new(me, owner);
                t.give = vec![have];
                shapes.push(t);
            }
        }
        let shape_count = shapes.len();
        // Each shape at a fair price, and a little more generous.
        let mut candidates: Vec<Trade> = Vec::new();
        for shape in shapes {
            let mut fair = shape.clone();
            common::make_fair(g, &mut fair);
            let mut kind = fair.clone();
            common::shift_cash(&mut kind, owner, 100);
            candidates.push(fair);
            candidates.push(kind);
        }
        candidates.retain(|t| {
            t.give_cash <= spare.max(0)
                && t.validate(g).is_ok()
                && !g.recently_rejected(t, 60)
                && plausible(g, t)
                && common::may_offer(g, me, t)
        });
        // Keep the batch small: the ones that look best on paper.
        candidates.sort_by(|a, b| common::trade_gain(g, b, me).total_cmp(&common::trade_gain(g, a, me)));
        candidates.truncate(5);
        (shape_count, candidates)
    }
}

/// The deal apart from its cash, as seen by `me` (the side answering).
fn deal_key(t: &Trade) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut give = t.give.clone();
    let mut get = t.get.clone();
    give.sort();
    get.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (t.from, t.to, give, get, t.give_cards, t.get_cards).hash(&mut h);
    h.finish()
}

/// Net cash `me` (the answering side, `t.to`) receives.
fn net_cash(t: &Trade) -> i64 {
    t.give_cash - t.get_cash
}

/// How much more net cash than this offer gives it the Hard bot needs to be
/// better off (negative: it would take less). Measured once per deal by
/// Monte Carlo at several cash levels, fitted with a straight line so small
/// differences in noise can't flip its answer, then remembered.
fn shortfall(brain: &mut Brain, g: &Game, me: u8, t: &Trade) -> Option<i64> {
    let key = deal_key(t);
    brain.haggle_memo.retain(|m| g.turn_no.saturating_sub(m.1) < 4);
    if let Some(&(_, _, need)) = brain.haggle_memo.iter().find(|m| m.0 == key) {
        return Some(need - net_cash(t));
    }
    let mut extras = Vec::new();
    let mut variants = vec![Variant::Base];
    for e in [-300i64, -100, 0, 100, 300, 600] {
        let mut c = t.reversed();
        common::shift_cash(&mut c, me, e);
        if c.validate(g).is_ok() {
            extras.push(e as f64);
            variants.push(Variant::Trade(c));
        }
    }
    if extras.is_empty() {
        return None;
    }
    let vals = rollout::evaluate(g, me, &variants, brain.rollouts, brain.rng.next_u64());
    let deltas: Vec<f64> = vals[1..].iter().map(|v| v - vals[0]).collect();
    let n = extras.len() as f64;
    let (mx, my) = (extras.iter().sum::<f64>() / n, deltas.iter().sum::<f64>() / n);
    let var: f64 = extras.iter().map(|x| (x - mx).powi(2)).sum();
    let cov: f64 = extras.iter().zip(&deltas).map(|(x, y)| (x - mx) * (y - my)).sum();
    // Win chance per dollar; never let noise make money worthless.
    let slope = if var > 0.0 { (cov / var).max(1.0 / 20_000.0) } else { 1.0 / 3_000.0 };
    let at_zero = my - slope * mx;
    let short = ((config::HARD_TRADE_EDGE - at_zero) / slope).ceil() as i64;
    brain.haggle_memo.push((key, g.turn_no, net_cash(t) + short));
    Some(short)
}

fn respond(brain: &mut Brain, g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    if common::trade_gain(g, t, me) < -2500.0 {
        return Action::Reject;
    }
    let Some(short) = shortfall(brain, g, me, t) else {
        return Action::Reject;
    };
    // The same rules as everyone: take it at break-even, otherwise ask for
    // the shortfall plus a margin that halves each round.
    let gain = -(short as f64) + common::leverage(g, t, me, BotKind::Hard, false);
    let margin = (gain.abs() * 0.15).max(20.0) * common::persona(g, me).haggle_margin;
    common::haggle(g, me, offer, gain, margin)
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
    // It may mortgage loose property to pay (the rollouts do the same).
    let budget = cash + common::loose_mortgage_value(g, me) - config::HARD_MIN_RESERVE;
    let mut prices = Vec::new();
    for mult in [0.4, 0.7, 1.0, 1.3, 1.7, 2.2] {
        let p = (price as f64 * mult) as i64 / 10 * 10;
        if p <= budget && p > a.high {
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
            .map_or(0, |p| (p as f64 * common::persona(g, me).auction) as i64 / 10 * 10)
    };
    brain.auction_limit = Some((g.turn_no, a.pos, limit));
    limit
}
