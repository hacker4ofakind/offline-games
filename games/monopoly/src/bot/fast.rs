//! The quick policy every player follows inside Monte Carlo rollouts: sound,
//! cheap rules of thumb, no trading and no look-ahead.

use super::common::{self, group_of};
use crate::game::board::{self, Group};
use crate::game::{Action, Game, Phase};

const RESERVE: i64 = 120;

pub fn decide(g: &Game, me: u8) -> Action {
    if g.pending_trade.is_some() {
        return Action::Reject;
    }
    let cash = g.players[me as usize].cash;
    match &g.phase {
        Phase::PreRoll => {
            if let Some(a) = manage(g, me) {
                return a;
            }
            let pl = &g.players[me as usize];
            if pl.in_jail && common::unowned_count(g) >= 8 {
                if !pl.cards.is_empty() {
                    return Action::UseJailCard;
                }
                if cash >= 50 + RESERVE {
                    return Action::PayJail;
                }
            }
            Action::Roll
        }
        Phase::Rolled { .. } => Action::Continue,
        Phase::Buy { pos } => {
            let price = board::price(*pos);
            let completes = g.owned_in_group(me, group_of(*pos)) + 1 == group_of(*pos).members().len();
            if cash - price >= 80 || (completes && cash >= price) {
                Action::Buy
            } else {
                Action::Decline
            }
        }
        Phase::Auction(a) => {
            let bid = a.high + 10;
            if bid <= board::price(a.pos) && bid <= cash - 60 {
                Action::Bid(bid)
            } else {
                Action::Pass
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => common::settle_debt(g, me, p),
        Phase::PostRoll => manage(g, me).unwrap_or(Action::EndTurn),
        Phase::GameOver => Action::EndTurn,
    }
}

fn manage(g: &Game, me: u8) -> Option<Action> {
    let cash = g.players[me as usize].cash;
    // Build where it adds the most rent, keeping a small reserve.
    let mut best: Option<(i64, u8)> = None;
    for grp in Group::STREETS {
        if !g.owns_group(me, grp) {
            continue;
        }
        for &m in grp.members() {
            if g.can_build(me, m).is_ok() && cash - board::house_cost(m) >= RESERVE {
                let sp = board::space(m);
                let h = g.props[m as usize].houses as usize;
                let gain = sp.rent[h + 1] as i64 - if h == 0 { 2 * sp.rent[0] as i64 } else { sp.rent[h] as i64 };
                if best.is_none_or(|(b, _)| gain > b) {
                    best = Some((gain, m));
                }
            }
        }
    }
    if let Some((_, m)) = best {
        return Some(Action::Build(m));
    }
    if cash > 500 {
        for p in board::ownables() {
            if g.props[p as usize].mortgaged
                && g.props[p as usize].owner == Some(me)
                && cash - board::unmortgage_cost(p) >= 400
            {
                return Some(Action::Unmortgage(p));
            }
        }
    }
    None
}
