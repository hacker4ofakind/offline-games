//! Helpers every bot uses: set bookkeeping, portfolio values, debts.

use crate::game::board::{self, Group, Kind};
use crate::game::trade::Trade;
use crate::game::{Action, Game, LandMode, Payment};

/// Rough desirability of a colour group (orange and red land most often and
/// have the best rent for the money).
pub fn tier(g: Group) -> f64 {
    match g {
        Group::Brown => 0.8,
        Group::LightBlue => 1.1,
        Group::Pink => 1.15,
        Group::Orange => 1.35,
        Group::Red => 1.25,
        Group::Yellow => 1.15,
        Group::Green => 1.0,
        Group::DarkBlue => 1.05,
        Group::Railroad => 1.0,
        Group::Utility => 0.7,
    }
}

pub fn group_of(pos: u8) -> Group {
    board::space(pos).group.expect("ownable")
}

pub fn opponents(g: &Game, me: u8) -> impl Iterator<Item = u8> + '_ {
    g.alive().filter(move |&p| p != me)
}

pub fn unowned_count(g: &Game) -> usize {
    board::ownables()
        .filter(|&p| g.props[p as usize].owner.is_none())
        .count()
}

/// Ownership after a trade.
pub fn owners_after(g: &Game, t: Option<&Trade>) -> Vec<Option<u8>> {
    let mut o: Vec<Option<u8>> = g.props.iter().map(|p| p.owner).collect();
    if let Some(t) = t {
        for &p in &t.give {
            o[p as usize] = Some(t.to);
        }
        for &p in &t.get {
            o[p as usize] = Some(t.from);
        }
    }
    o
}

/// Heuristic worth of `who`'s holdings: tiered prices, bonuses for complete
/// and nearly complete sets, and a penalty for every set an opponent holds.
pub fn portfolio(owners: &[Option<u8>], who: u8) -> f64 {
    let mut v = 0.0;
    for grp in Group::ALL {
        let members = grp.members();
        let price: f64 = members.iter().map(|&m| board::price(m) as f64).sum();
        let mine = members.iter().filter(|&&m| owners[m as usize] == Some(who)).count();
        for &m in members {
            if owners[m as usize] == Some(who) {
                v += board::price(m) as f64 * tier(grp);
            }
        }
        let n = members.len();
        if mine == n {
            v += price * if grp.is_street() { 1.2 * tier(grp) } else { 0.5 };
        } else if mine + 1 == n && n > 2 {
            v += price * 0.2;
        }
        // Someone else's set is a threat to everyone else.
        let first = owners[members[0] as usize];
        if let Some(o) = first
            && o != who
            && members.iter().all(|&m| owners[m as usize] == Some(o))
            && grp.is_street()
        {
            v -= price * 0.5 * tier(grp);
        }
    }
    v
}

/// What `who` gains from a trade by `portfolio` value plus cash and cards.
pub fn trade_gain(g: &Game, t: &Trade, who: u8) -> f64 {
    let before = owners_after(g, None);
    let after = owners_after(g, Some(t));
    let (cash, cards) = if who == t.from {
        (t.get_cash - t.give_cash, t.get_cards as i64 - t.give_cards as i64)
    } else {
        (t.give_cash - t.get_cash, t.give_cards as i64 - t.get_cards as i64)
    };
    let (fee_from, fee_to) = t.fees(g);
    let fee = if who == t.from { fee_from } else { fee_to };
    portfolio(&after, who) - portfolio(&before, who) + (cash - fee) as f64 + cards as f64 * 40.0
}

/// Positions where `me` could put a building right now.
pub fn buildable(g: &Game, me: u8) -> Vec<u8> {
    let mut v = Vec::new();
    for grp in Group::STREETS {
        if g.owns_group(me, grp) {
            for &m in grp.members() {
                if g.can_build(me, m).is_ok() {
                    v.push(m);
                }
            }
        }
    }
    v
}

/// The most rent any opponent could charge `me` on one landing right now.
pub fn max_opponent_rent(g: &Game, me: u8) -> i64 {
    board::ownables()
        .filter(|&p| g.props[p as usize].owner.is_some_and(|o| o != me))
        .map(|p| g.rent(p, 7, LandMode::Normal))
        .max()
        .unwrap_or(0)
}

/// What `me` pays when landing on `sq` (rent to others, taxes).
pub fn landing_cost(g: &Game, me: u8, sq: u8, dice: u8, mode: LandMode) -> i64 {
    match board::space(sq).kind {
        Kind::Tax(t) => t as i64,
        Kind::Street | Kind::Railroad | Kind::Utility => match g.props[sq as usize].owner {
            Some(o) if o != me => g.rent(sq, dice, mode),
            _ => 0,
        },
        _ => 0,
    }
}

/// Mortgage value of properties outside complete sets (cheap to give up).
pub fn loose_mortgage_value(g: &Game, me: u8) -> i64 {
    board::ownables()
        .filter(|&p| {
            g.props[p as usize].owner == Some(me)
                && !g.props[p as usize].mortgaged
                && !g.owns_group(me, group_of(p))
        })
        .map(board::mortgage_value)
        .sum()
}

/// The next bid up to `limit`: bigger jumps while far below it, $10 steps
/// near the end. `None` once the price is past the limit.
pub fn next_bid(high: i64, limit: i64) -> Option<i64> {
    if limit <= high {
        return None;
    }
    let step = ((limit - high) / 3 / 10 * 10).clamp(10, 50);
    Some((high + step).min(limit))
}

/// Pays a debt, raising money first, or goes bankrupt if it can't be done.
pub fn settle_debt(g: &Game, me: u8, p: &Payment) -> Action {
    if g.players[me as usize].cash >= p.amount {
        return Action::Pay;
    }
    if g.players[me as usize].cash + g.raisable(me) < p.amount {
        return Action::Bankrupt;
    }
    g.liquidation_step(me).unwrap_or(Action::Bankrupt)
}

/// For buying: raise cash by mortgaging loose properties (never ones in a
/// set) until `need` is covered.
pub fn mortgage_loose_for(g: &Game, me: u8, need: i64) -> Option<Action> {
    if g.players[me as usize].cash >= need || loose_mortgage_value(g, me) + g.players[me as usize].cash < need {
        return None;
    }
    board::ownables()
        .filter(|&p| {
            g.props[p as usize].owner == Some(me)
                && g.can_mortgage(me, p).is_ok()
                && !g.owns_group(me, group_of(p))
        })
        .min_by_key(|&p| board::price(p))
        .map(Action::Mortgage)
}

/// A property that would give `who` a complete set if it got it, and who
/// owns it (everything else in the group already belongs to `who`).
pub fn set_completers(g: &Game, who: u8) -> Vec<(u8, u8)> {
    let mut v = Vec::new();
    for grp in Group::ALL {
        let members = grp.members();
        let missing: Vec<u8> = members
            .iter()
            .copied()
            .filter(|&m| g.props[m as usize].owner != Some(who))
            .collect();
        if missing.len() == 1
            && members.len() > 1
            && let Some(o) = g.props[missing[0] as usize].owner
            && !g.players[o as usize].bankrupt
            && !(grp.is_street() && g.group_has_buildings(grp))
        {
            v.push((missing[0], o));
        }
    }
    v
}

/// Whether a property can be part of a trade (no buildings in its set).
pub fn tradeable(g: &Game, pos: u8) -> bool {
    let grp = group_of(pos);
    !(grp.is_street() && g.group_has_buildings(grp))
}
