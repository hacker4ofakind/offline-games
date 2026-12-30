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
    let style = common::persona(g, me);
    let reserve = style.easy_reserve;
    match &g.phase {
        Phase::PreRoll => {
            if let Some(a) = manage(brain, g, me) {
                return a;
            }
            if g.trades_this_turn == 0
                && g.doubles == 0
                && brain.rng.chance(style.easy_trade_chance)
                && let Some(t) = common::kingmaker_offer(g, me, cash - 100).or_else(|| random_offer(brain, g, me))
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
        Phase::Buy { pos } => {
            if common::spite_buy(g, me, *pos) {
                return Action::Buy;
            }
            let can = cash - board::price(*pos) >= reserve;
            if can && !silly(brain) { Action::Buy } else { Action::Decline }
        }
        Phase::Auction(a) => {
            // A limit picked once per auction: somewhere around face value.
            let key = (g.turn_no, a.pos);
            let limit = match brain.auction_limit {
                Some((t, p, l)) if (t, p) == key => l,
                _ => {
                    let l = (board::price(a.pos) as f64 * (0.6 + 0.5 * brain.rng.unit()) * style.auction) as i64;
                    brain.auction_limit = Some((key.0, key.1, l));
                    l
                }
            };
            match common::next_bid(a.high, common::spite_limit(g, me, limit).min(cash - reserve)) {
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
    let style = common::persona(g, me);
    if g.turn_no >= style.easy_build_from {
        // A set it can't build on for a mortgage comes first if it's keen.
        if style.easy_always_builds
            && let Some(p) = board::ownables().find(|&p| {
                g.props[p as usize].owner == Some(me)
                    && g.props[p as usize].mortgaged
                    && g.owns_group(me, group_of(p))
                    && cash >= board::unmortgage_cost(p)
            })
        {
            return Some(Action::Unmortgage(p));
        }
        let options: Vec<u8> = common::buildable(g, me)
            .into_iter()
            .filter(|&p| cash - board::house_cost(p) >= style.easy_build_spare)
            .collect();
        // Out for revenge: right where you're about to land.
        if common::spite_build(g, me)
            && let Some(&p) = options
                .iter()
                .max_by(|&&a, &&b| common::your_landing_chance(g, a).total_cmp(&common::your_landing_chance(g, b)))
        {
            return Some(Action::Build(p));
        }
        // Haphazard: any legal spot, and often not at all.
        if !options.is_empty() && (style.easy_always_builds || (!silly(brain) && brain.rng.chance(0.6))) {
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
    let mut offers = common::foothold_offers(g, me, g.players[me as usize].cash - 100);
    if offers.is_empty() {
        return None;
    }
    let pick = brain.rng.below(offers.len() as u32) as usize;
    Some(offers.swap_remove(pick).1)
}

/// Same reckoning as Medium, but a beginner haggles harder.
fn respond(g: &Game, me: u8, offer: &TradeOffer) -> Action {
    let t = &offer.trade;
    let gain = common::trade_gain(g, t, me) + common::leverage(g, t, me, BotKind::Easy, true);
    let margin = (gain.abs() * 0.35).max(40.0) * common::persona(g, me).haggle_margin;
    common::haggle(g, me, offer, gain, margin)
}
