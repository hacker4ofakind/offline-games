//! Easy: buys whatever it can afford, keeps almost no reserve, builds late
//! and haphazardly, hardly ever trades, and about a quarter of the time just
//! does something silly. Trades are the exception: it judges them like
//! Medium does (so a fair deal is always taken) but haggles harder.

use super::Brain;
use super::common::{self, group_of};
use crate::config;
use crate::game::board;
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Action, BotKind, Game, Phase};

fn silly(brain: &mut Brain) -> bool {
    brain.rng.chance(config::EASY_RANDOM_CHOICE)
}

pub fn decide(brain: &mut Brain, g: &Game, me: u8) -> Action {
    if let Some(offer) = &g.pending_trade {
        return respond(g, me, offer);
    }
    let cash = g.players[me as usize].cash;
    match &g.phase {
        Phase::PreRoll => {
            if let Some(a) = manage(brain, g, me) {
                return a;
            }
            if g.trades_this_turn == 0
                && g.doubles == 0
                && brain.rng.chance(config::EASY_TRADE_CHANCE)
                && let Some(t) = random_offer(brain, g, me)
            {
                return Action::Propose(t, false);
            }
            let pl = &g.players[me as usize];
            if pl.in_jail {
                let leave = cash > 300;
                let leave = if silly(brain) { !leave } else { leave };
                if leave {
                    if !pl.cards.is_empty() {
                        return Action::UseJailCard;
                    }
                    if cash >= config::JAIL_FINE {
                        return Action::PayJail;
                    }
                }
            }
            Action::Roll
        }
        Phase::Rolled { .. } => Action::Continue,
        Phase::Buy { pos } => {
            let can = cash - board::price(*pos) >= config::EASY_RESERVE;
            if can && !silly(brain) { Action::Buy } else { Action::Decline }
        }
        Phase::Auction(a) => {
            // A limit picked once per auction: somewhere around face value.
            let key = (g.turn_no, a.pos);
            let limit = match brain.auction_limit {
                Some((t, p, l)) if (t, p) == key => l,
                _ => {
                    let l = (board::price(a.pos) as f64 * (0.6 + 0.5 * brain.rng.unit())) as i64;
                    brain.auction_limit = Some((key.0, key.1, l));
                    l
                }
            };
            match common::next_bid(a.high, limit.min(cash - config::EASY_RESERVE)) {
                Some(bid) => Action::Bid(bid),
                None => Action::Pass,
            }
        }
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => {
            // A beginner only thinks of selling to someone when it's that
            // or bankruptcy.
            if common::distress(g, me) == Some(1)
                && let Some(t) = common::debt_offers(g, me, p).into_iter().next()
            {
                return Action::Propose(t, false);
            }
            common::settle_debt(g, me, p)
        }
        Phase::PostRoll => manage(brain, g, me).unwrap_or(Action::EndTurn),
        Phase::GameOver => Action::EndTurn,
    }
}

fn manage(brain: &mut Brain, g: &Game, me: u8) -> Option<Action> {
    let cash = g.players[me as usize].cash;
    if g.turn_no >= config::EASY_BUILD_FROM_TURN {
        let options: Vec<u8> = common::buildable(g, me)
            .into_iter()
            .filter(|&p| cash - board::house_cost(p) >= config::EASY_BUILD_SPARE)
            .collect();
        // Haphazard: any legal spot, and often not at all.
        if !options.is_empty() && !silly(brain) && brain.rng.chance(0.6) {
            let pick = options[brain.rng.below(options.len() as u32) as usize];
            return Some(Action::Build(pick));
        }
    }
    if cash > 700 {
        let mortgaged: Vec<u8> = board::ownables()
            .filter(|&p| g.props[p as usize].owner == Some(me) && g.props[p as usize].mortgaged)
            .collect();
        if let Some(&p) = mortgaged.first() {
            return Some(Action::Unmortgage(p));
        }
    }
    None
}

/// Now and then makes a fair offer for something it has a foot in.
fn random_offer(brain: &mut Brain, g: &Game, me: u8) -> Option<Trade> {
    let wanted: Vec<u8> = board::ownables()
        .filter(|&p| {
            g.props[p as usize].owner.is_some_and(|o| o != me)
                && common::tradeable(g, p)
                && g.owned_in_group(me, group_of(p)) > 0
        })
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let pos = wanted[brain.rng.below(wanted.len() as u32) as usize];
    let owner = g.props[pos as usize].owner?;
    let mut t = Trade::new(me, owner);
    t.get = vec![pos];
    common::make_fair(g, &mut t);
    (t.give_cash <= g.players[me as usize].cash - 100
        && common::trade_gain(g, &t, me) >= 0.0
        && t.validate(g).is_ok()
        && !g.recently_rejected(&t, 30))
    .then_some(t)
}

/// Same reckoning as Medium, but a beginner haggles harder.
fn respond(g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    let gain = common::trade_gain(g, t, me) + common::leverage(g, t, me, BotKind::Easy, true);
    common::haggle(g, me, offer, gain, (gain.abs() * 0.35).max(40.0))
}
