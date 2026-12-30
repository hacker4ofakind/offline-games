//! Medium: rule-of-thumb property values (set completion, colour tiers), a
//! sensible cash reserve, building up to three houses, and fair one-for-one
//! swaps that complete sets, paying the same premium for its own sets that it
//! charges for other people's.

use super::Brain;
use super::common::{self, group_of, tier};
use crate::config;
use crate::game::board;
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Action, BotKind, Game, Phase};

pub fn reserve(g: &Game, me: u8) -> i64 {
    let base = (config::MEDIUM_BASE_RESERVE + common::max_opponent_rent(g, me) * 3 / 10)
        .clamp(config::MEDIUM_BASE_RESERVE, config::MEDIUM_MAX_RESERVE);
    let spite = if common::spite_build(g, me) { config::GRUDGE_SPITE_RESERVE } else { 1.0 };
    (base as f64 * common::persona(g, me).reserve * spite) as i64
}

pub fn decide(brain: &mut Brain, g: &Game, me: u8) -> Action {
    if let Some(offer) = &g.pending_trade {
        return respond(g, me, offer);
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
                && let Some(t) = common::kingmaker_offer(g, me, cash - reserve)
                    .or_else(|| swap_offer(brain, g, me))
                    .or_else(|| foothold_offer(brain, g, me))
            {
                return Action::Propose(t, false);
            }
            let pl = &g.players[me as usize];
            if pl.in_jail && common::unowned_count(g) >= 8 {
                if !pl.cards.is_empty() {
                    return Action::UseJailCard;
                }
                if cash - config::JAIL_FINE >= reserve {
                    return Action::PayJail;
                }
            }
            Action::Roll
        }
        Phase::Buy { pos } => {
            if common::spite_buy(g, me, *pos) {
                return Action::Buy;
            }
            let price = board::price(*pos);
            let grp = group_of(*pos);
            let n = grp.members().len();
            let completes = g.owned_in_group(me, grp) + 1 == n;
            let blocks = common::opponents(g, me).any(|o| g.owned_in_group(o, grp) + 1 == n);
            let buy = (completes && cash >= price)
                || cash - price >= reserve
                || (blocks && cash - price >= 50);
            if buy { Action::Buy } else { Action::Decline }
        }
        Phase::Auction(a) => {
            let worth = (value(g, me, a.pos) * 0.85 * common::persona(g, me).auction) as i64;
            let worth = common::spite_limit(g, me, worth);
            if let Some(act) = common::bid_or_raise(g, me, worth, 50) {
                return act;
            }
            match common::auction_offer(g, me, worth) {
                Some(t) => Action::Propose(t, false),
                None => Action::Pass,
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => match common::debt_offers(g, me, p).into_iter().next() {
            Some(t) => Action::Propose(t, false),
            None => common::settle_debt(g, me, p),
        },
        Phase::PostRoll => manage(g, me, reserve).unwrap_or(Action::EndTurn),
        Phase::GameOver => Action::EndTurn,
    }
}

/// What a property is worth to `who` by rules of thumb.
pub fn value(g: &Game, who: u8, pos: u8) -> f64 {
    let grp = group_of(pos);
    let n = grp.members().len();
    let price = board::price(pos) as f64;
    let mine = g.owned_in_group(who, grp);
    let mut v = price * tier(grp);
    if mine + 1 == n {
        v += price * 1.0;
    } else if mine + 2 == n && n > 2 {
        v += price * 0.25;
    }
    if common::opponents(g, who).any(|o| g.owned_in_group(o, grp) + 1 == n) {
        v += price * 0.5;
    }
    v
}

fn manage(g: &Game, me: u8, reserve: i64) -> Option<Action> {
    let cash = g.players[me as usize].cash;
    // Build up to three houses (by personality) on the best sets, evenly.
    let style = common::persona(g, me);
    let target = style.medium_houses;
    let mut options = common::buildable(g, me);
    options.sort_by(|&a, &b| {
        let (ha, hb) = (g.props[a as usize].houses, g.props[b as usize].houses);
        ha.cmp(&hb)
            .then(tier(group_of(b)).total_cmp(&tier(group_of(a))))
    });
    // Out for revenge: right where you're about to land first.
    if common::spite_build(g, me) {
        options.sort_by(|&a, &b| common::your_landing_chance(g, b).total_cmp(&common::your_landing_chance(g, a)));
    }
    let can_build_more = !options.is_empty();
    for &p in &options {
        let cost = board::house_cost(p);
        let h = g.props[p as usize].houses;
        let limit = if h < target { reserve } else { config::MEDIUM_RICH };
        if cash - cost >= limit {
            return Some(Action::Build(p));
        }
    }
    // Keen builders turn idle land into houses.
    if style.mortgage_to_build
        && let Some(&p) = options.iter().find(|&&p| g.props[p as usize].houses < target)
        && let Some(a) = common::mortgage_loose_for(g, me, board::house_cost(p) + reserve)
    {
        return Some(a);
    }
    // Lift mortgages when comfortable, sets first.
    let mut mortgaged: Vec<u8> = board::ownables()
        .filter(|&p| g.props[p as usize].owner == Some(me) && g.props[p as usize].mortgaged)
        .collect();
    mortgaged.sort_by_key(|&p| !g.owns_group(me, group_of(p)));
    // Don't lift what it just mortgaged to build.
    if style.mortgage_to_build && can_build_more {
        mortgaged.retain(|&p| g.owns_group(me, group_of(p)));
    }
    mortgaged
        .into_iter()
        .find(|&p| cash - board::unmortgage_cost(p) >= reserve + 150)
        .map(Action::Unmortgage)
}

/// For the property that completes one of its sets: a one-for-one swap
/// (ideally a piece that completes the partner's set too), or a straight
/// purchase, with the cash set so the deal is fair by its own reckoning.
fn swap_offer(brain: &mut Brain, g: &Game, me: u8) -> Option<Trade> {
    let spare = g.players[me as usize].cash - reserve(g, me);
    let cooldown = common::scaled(config::MEDIUM_TRADE_COOLDOWN, common::persona(g, me).trade_cooldown);
    for (want, owner) in common::set_completers(g, me) {
        if !common::tradeable(g, want) || brain.looked_recently(g, owner, cooldown) {
            continue;
        }
        brain.trade_looked[owner as usize] = g.turn_no;
        let theirs: Vec<u8> = common::set_completers(g, owner)
            .into_iter()
            .filter(|&(p, o)| o == me && common::tradeable(g, p))
            .map(|(p, _)| p)
            .collect();
        let mut gives: Vec<Option<u8>> = if theirs.is_empty() {
            // Otherwise something from a group they already have a foot in.
            board::ownables()
                .filter(|&p| {
                    g.props[p as usize].owner == Some(me)
                        && common::tradeable(g, p)
                        && !g.owns_group(me, group_of(p))
                        && group_of(p) != group_of(want)
                        && g.owned_in_group(owner, group_of(p)) > 0
                })
                .map(Some)
                .collect()
        } else {
            theirs.into_iter().map(Some).collect()
        };
        gives.push(None);
        let best = gives
            .into_iter()
            .filter_map(|give| {
                let mut t = Trade::new(me, owner);
                t.give = give.into_iter().collect();
                t.get = vec![want];
                common::make_fair(g, &mut t);
                let mine = common::trade_gain(g, &t, me);
                (mine >= common::SWEETENER
                    && t.give_cash <= spare
                    && t.validate(g).is_ok()
                    && !g.recently_rejected(&t, 40)
                    && common::may_offer(g, me, &t))
                .then_some((mine, t))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, t)) = best {
            return Some(t);
        }
    }
    None
}

/// Traders also buy pieces of sets they've only started, the best one for
/// them from someone they haven't asked lately.
fn foothold_offer(brain: &mut Brain, g: &Game, me: u8) -> Option<Trade> {
    let style = common::persona(g, me);
    if !style.foothold_trades {
        return None;
    }
    let cooldown = common::scaled(config::MEDIUM_TRADE_COOLDOWN, style.trade_cooldown);
    let spare = g.players[me as usize].cash - reserve(g, me);
    let t = common::foothold_offers(g, me, spare)
        .into_iter()
        .filter(|(_, t)| !brain.looked_recently(g, t.to, cooldown))
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    brain.trade_looked[t.to as usize] = g.turn_no;
    Some(t)
}

fn respond(g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    let gain = common::trade_gain(g, t, me) + common::leverage(g, t, me, BotKind::Medium, true);
    let margin = (gain.abs() * 0.2).max(20.0) * common::persona(g, me).haggle_margin;
    common::haggle(g, me, offer, gain, margin)
}
