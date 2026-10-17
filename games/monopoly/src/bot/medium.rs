//! Medium: rule-of-thumb property values (set completion, colour tiers), a
//! sensible cash reserve, building up to three houses, and fair one-for-one
//! swaps that complete sets.

use super::Brain;
use super::common::{self, group_of, tier};
use crate::config;
use crate::game::board;
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Action, Game, Phase};

pub fn reserve(g: &Game, me: u8) -> i64 {
    (config::MEDIUM_BASE_RESERVE + common::max_opponent_rent(g, me) * 3 / 10)
        .clamp(config::MEDIUM_BASE_RESERVE, config::MEDIUM_MAX_RESERVE)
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
                && let Some(t) = swap_offer(brain, g, me)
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
        Phase::Rolled { .. } => Action::Continue,
        Phase::Buy { pos } => {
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
            let worth = value(g, me, a.pos) * 0.85;
            let bid = a.high + 10;
            if (bid as f64) <= worth && cash - bid >= 50 {
                Action::Bid(bid)
            } else {
                Action::Pass
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => common::settle_debt(g, me, p),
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
    // Build up to three houses on the best sets, evenly.
    let mut options = common::buildable(g, me);
    options.sort_by(|&a, &b| {
        let (ha, hb) = (g.props[a as usize].houses, g.props[b as usize].houses);
        ha.cmp(&hb)
            .then(tier(group_of(b)).total_cmp(&tier(group_of(a))))
    });
    for p in options {
        let cost = board::house_cost(p);
        let h = g.props[p as usize].houses;
        let limit = if h < config::MEDIUM_HOUSE_TARGET { reserve } else { config::MEDIUM_RICH };
        if cash - cost >= limit {
            return Some(Action::Build(p));
        }
    }
    // Lift mortgages when comfortable, sets first.
    let mut mortgaged: Vec<u8> = board::ownables()
        .filter(|&p| g.props[p as usize].owner == Some(me) && g.props[p as usize].mortgaged)
        .collect();
    mortgaged.sort_by_key(|&p| !g.owns_group(me, group_of(p)));
    mortgaged
        .into_iter()
        .find(|&p| cash - board::unmortgage_cost(p) >= reserve + 150)
        .map(Action::Unmortgage)
}

/// One-for-one: the property that completes my set for one of mine, ideally
/// one that completes theirs, with cash evening out the prices.
fn swap_offer(brain: &mut Brain, g: &Game, me: u8) -> Option<Trade> {
    for (want, owner) in common::set_completers(g, me) {
        if !common::tradeable(g, want) || brain.looked_recently(g, owner, config::MEDIUM_TRADE_COOLDOWN) {
            continue;
        }
        let theirs: Vec<u8> = common::set_completers(g, owner)
            .into_iter()
            .filter(|&(p, o)| o == me && common::tradeable(g, p))
            .map(|(p, _)| p)
            .collect();
        let candidates: Vec<u8> = if theirs.is_empty() {
            // Otherwise something from a group they already have a foot in.
            board::ownables()
                .filter(|&p| {
                    g.props[p as usize].owner == Some(me)
                        && common::tradeable(g, p)
                        && !g.owns_group(me, group_of(p))
                        && group_of(p) != group_of(want)
                        && g.owned_in_group(owner, group_of(p)) > 0
                })
                .collect()
        } else {
            theirs
        };
        let Some(&give) = candidates
            .iter()
            .min_by_key(|&&p| (board::price(p) - board::price(want)).abs())
        else {
            continue;
        };
        brain.trade_looked[owner as usize] = g.turn_no;
        let mut t = Trade::new(me, owner);
        t.give = vec![give];
        t.get = vec![want];
        let diff = board::price(want) - board::price(give);
        if diff > 0 {
            t.give_cash = diff;
        } else {
            t.get_cash = -diff;
        }
        if t.validate(g).is_ok() && !g.recently_rejected(&t, 40) {
            return Some(t);
        }
    }
    None
}

fn respond(g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    let gain = common::trade_gain(g, t, me);
    if gain >= 0.0 {
        return Action::Accept;
    }
    // Close enough: ask for the difference in cash.
    if offer.depth == 0 && gain > -400.0 {
        let mut c = t.reversed();
        c.get_cash += ((-gain).ceil() as i64 + 9) / 10 * 10;
        if c.validate(g).is_ok() {
            return Action::Counter(c);
        }
    }
    Action::Reject
}
