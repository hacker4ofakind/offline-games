//! Helpers every bot uses: set bookkeeping, portfolio values, debts.

use crate::config;
use crate::game::board::{self, Group, Kind};
use crate::game::trade::{Trade, TradeOffer};
use crate::game::grudge::Mood;
use crate::game::{Action, BotKind, Game, HUMAN, LandMode, Payment, Phase, Style};

/// How `me`'s personality bends its play.
pub fn persona(g: &Game, me: u8) -> config::Personality {
    config::personality(g.players[me as usize].style)
}

/// A count of turns scaled by a personality factor, at least 1.
pub fn scaled(turns: u32, factor: f64) -> u32 {
    ((turns as f64 * factor).round() as u32).max(1)
}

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
            v += price * 0.12;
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
    portfolio(&after, who) - portfolio(&before, who)
        + (cash - fee) as f64
        + cards as f64 * crate::config::JAIL_CARD_FACE_VALUE as f64
}

/// How much a bot wants the other side to come out ahead in an offer it
/// makes, by its own reckoning: a little sweetener so fair deals get taken.
pub const SWEETENER: f64 = 25.0;

/// Moves `extra` worth of cash towards `who` (negative: away from them):
/// first by cutting what they pay, then by paying them more.
pub fn shift_cash(t: &mut Trade, who: u8, extra: i64) {
    let (pays, gets) = if who == t.from {
        (&mut t.give_cash, &mut t.get_cash)
    } else {
        (&mut t.get_cash, &mut t.give_cash)
    };
    if extra >= 0 {
        let cut = extra.min(*pays);
        *pays -= cut;
        *gets += extra - cut;
    } else {
        let e = -extra;
        let cut = e.min(*gets);
        *gets -= cut;
        *pays += e - cut;
    }
}

pub fn round10_up(x: f64) -> i64 {
    (x / 10.0).ceil() as i64 * 10
}

/// Sets the cash in an offer `me` makes so the partner gains `SWEETENER`
/// by `trade_gain`. This is the same reckoning bots use when they answer
/// offers, so a bot pays the premium for a set it completes, just as it
/// charges one for a set it gives away.
pub fn make_fair(g: &Game, t: &mut Trade) {
    let partner = t.to;
    let gain = trade_gain(g, t, partner);
    let extra = round10_up(SWEETENER - gain - trader_premium(g, t.from, t));
    shift_cash(t, partner, extra);
}

/// Answers an offer by a value that moves one-for-one with cash. Anything
/// at or above break-even is accepted, every time. Below it, the bot asks
/// for the shortfall plus a margin that halves with each round of haggling,
/// so meeting it halfway works. Once haggling is under way it also lets a
/// small difference go, as people do to close a deal.
pub fn haggle(g: &Game, me: u8, offer: &TradeOffer, gain: f64, margin: f64) -> Action {
    let t = &offer.trade;
    let style = persona(g, me);
    let face = (t.face_given() + t.face_received()) as f64;
    let mut tolerance = if offer.depth >= 1 {
        (0.08 * face).max(15.0) * style.haggle_slack
    } else {
        style.first_offer_slack * face
    };
    let (mut gain, mut margin) = (gain, margin);
    let partner = partner_of(t, me);
    let sore = partner == HUMAN && mood(g, me) >= Mood::Wary;
    let kind = g.players[me as usize].style;
    // A Wary Trader charges you extra and lets nothing go.
    if sore && kind == Style::Trader {
        gain -= trader_premium(g, me, t);
        margin *= config::GRUDGE_TRADER_MARGIN;
        tolerance = 0.0;
    }
    // When you're hated, the bots go easy on each other.
    if !g.is_human(partner) && g.grudges.hated() {
        tolerance += config::GRUDGE_GANG_UP_SLACK * face;
    }
    // A Wary Hoarder gives you a flat yes or no.
    let no_counters = sore && kind == Style::Hoarder;
    if gain >= -tolerance {
        return Action::Accept;
    }
    if no_counters || offer.depth + 1 > crate::config::MAX_TRADE_DEPTH {
        return Action::Reject;
    }
    let shrink = 0.5f64.powi((offer.depth / 2) as i32);
    let need = -gain;
    for ask in [round10_up(need + (margin * shrink).max(10.0)), round10_up(need)] {
        let mut c = offer.trade.reversed();
        shift_cash(&mut c, me, ask);
        if c.validate(g).is_ok() {
            return Action::Counter(c);
        }
    }
    Action::Reject
}

/// How badly `who` needs cash right now: `None` when not in debt, else the
/// index into the `DEBT_*` tables (1 = facing bankruptcy).
pub fn distress(g: &Game, who: u8) -> Option<usize> {
    let Phase::Debt(p) = &g.phase else { return None };
    let cash = g.players[who as usize].cash;
    if p.from != who || cash >= p.amount {
        return None;
    }
    Some(usize::from(cash + g.raisable(who) < p.amount))
}

/// Net cash `who` receives in a trade.
pub fn net_cash(t: &Trade, who: u8) -> i64 {
    if who == t.from { t.get_cash - t.give_cash } else { t.give_cash - t.get_cash }
}

/// Face value of the properties and jail cards `who` hands over.
fn assets_given(t: &Trade, who: u8) -> i64 {
    let (props, cards) = if who == t.from { (&t.give, t.give_cards) } else { (&t.get, t.get_cards) };
    props.iter().map(|&p| board::price(p)).sum::<i64>() + cards as i64 * config::JAIL_CARD_FACE_VALUE
}

/// How the situation changes what a deal is worth to `me`, in cash. In debt
/// it values cash more, so it gives way a little (`submit`; Hard leaves that
/// to its rollouts, which already see the debt). Against a partner in debt,
/// Medium and Hard squeeze them for a discount, as people do.
pub fn leverage(g: &Game, t: &Trade, me: u8, kind: BotKind, submit: bool) -> f64 {
    let partner = if me == t.from { t.to } else { t.from };
    let mut adj = -persona(g, me).sell_premium * assets_given(t, me) as f64;
    if submit && let Some(d) = distress(g, me) {
        adj += net_cash(t, me).max(0) as f64 * (config::DEBT_CASH_WEIGHT[d] - 1.0);
    }
    if kind != BotKind::Easy
        && let Some(d) = distress(g, partner)
    {
        adj -= config::DEBT_SQUEEZE[d] * assets_given(t, partner) as f64;
    }
    // A partner who can't buy from the bank yet has nowhere else to go.
    if kind != BotKind::Easy && g.waiting_for(partner).is_some() {
        let theirs = if partner == t.from { &t.get } else { &t.give };
        adj += config::LOCKOUT_SQUEEZE * theirs.iter().map(|&p| board::price(p)).sum::<i64>() as f64;
    }
    adj
}

/// Offers to sell one of `me`'s properties for cash, best first. Each is
/// priced at what the buyer should find fair, less `discount` x face value
/// (and no more than the buyer has), and only ones `me` would take by its
/// own reckoning with cash worth `weight` are kept. Deals that leave `me`
/// able to reach `target` come first: in cash alone, or with `raisable` also
/// counting what mortgaging and selling the rest could raise.
pub fn cash_offers(g: &Game, me: u8, target: i64, raisable: bool, discount: f64, weight: f64, skip: &[u8]) -> Vec<Trade> {
    let cash = g.players[me as usize].cash;
    let mut v: Vec<(bool, f64, Trade)> = Vec::new();
    for o in opponents(g, me).filter(|o| !skip.contains(o)) {
        let budget = g.players[o as usize].cash / 10 * 10;
        if budget <= 0 {
            continue;
        }
        for p in board::ownables().filter(|&p| g.props[p as usize].owner == Some(me) && tradeable(g, p)) {
            let mut t = Trade::new(me, o);
            t.give = vec![p];
            make_fair(g, &mut t);
            if t.give_cash > 0 || t.get_cash <= 0 {
                continue;
            }
            let fair = t.get_cash;
            let mut reach = cash;
            if raisable {
                let lost = if g.props[p as usize].mortgaged { 0 } else { board::mortgage_value(p) };
                reach += g.raisable(me) - lost;
            }
            // The discount, but never so deep that the sale stops reaching
            // the target when the fair price would.
            let discounted = fair - round10_up(discount * board::price(p) as f64);
            let needed = round10_up((target - reach) as f64);
            t.get_cash = discounted.max(needed.min(fair)).min(budget);
            if t.get_cash <= 0 {
                continue;
            }
            let mine = trade_gain(g, &t, me) + (weight - 1.0) * t.get_cash as f64;
            if mine < 0.0 || t.validate(g).is_err() || g.recently_rejected(&t, 10) || !may_offer(g, me, &t) {
                continue;
            }
            v.push((reach + t.get_cash >= target, mine, t));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    v.into_iter().map(|(_, _, t)| t).collect()
}

/// In debt: an offer that sells something for cash (at a discount, it needs
/// the money), if one would help. Facing bankruptcy any sale that saves it
/// will do; otherwise only one that covers the debt, else it mortgages.
pub fn debt_offers(g: &Game, me: u8, p: &Payment) -> Vec<Trade> {
    let Some(d) = distress(g, me) else { return Vec::new() };
    if g.crisis_trades(me) >= config::BOT_CRISIS_TRADES {
        return Vec::new();
    }
    let broke = d == 1;
    let offers = cash_offers(g, me, p.amount, broke, config::DEBT_OFFER_DISCOUNT[d], config::DEBT_CASH_WEIGHT[d], &[]);
    let covers = |t: &Trade| {
        let mut reach = g.players[me as usize].cash + t.get_cash;
        if broke {
            let lost: i64 = t.give.iter().filter(|&&q| !g.props[q as usize].mortgaged).map(|&q| board::mortgage_value(q)).sum();
            reach += g.raisable(me) - lost;
        }
        reach >= p.amount
    };
    offers.into_iter().filter(covers).collect()
}

/// Mid-auction, short of cash for a property worth `worth` to it: sell
/// something at a fair price to a player who is out of the bidding (never
/// fund a rival bidder), enough to bid on.
pub fn auction_offer(g: &Game, me: u8, worth: i64) -> Option<Trade> {
    let Phase::Auction(a) = &g.phase else { return None };
    let cash = g.players[me as usize].cash;
    let budget = cash + loose_mortgage_value(g, me);
    let want = a.high + 10;
    if worth < want + 30 || budget >= want + 50 || g.crisis_trades(me) >= config::BOT_CRISIS_TRADES {
        return None;
    }
    let rivals: Vec<u8> = a.bidders.iter().copied().filter(|&b| b != me).collect();
    cash_offers(g, me, want + 50 - loose_mortgage_value(g, me), false, 0.0, 1.0, &rivals)
        .into_iter()
        .find(|t| cash + t.get_cash + loose_mortgage_value(g, me) >= want + 50)
}

/// A bid in an auction for up to `limit`, mortgaging loose property first
/// when the bid needs more cash than it has (keeping `keep` in hand).
pub fn bid_or_raise(g: &Game, me: u8, limit: i64, keep: i64) -> Option<Action> {
    let Phase::Auction(a) = &g.phase else { return None };
    let cash = g.players[me as usize].cash;
    let budget = cash - keep + loose_mortgage_value(g, me);
    let bid = next_bid(a.high, limit.min(budget))?;
    if bid <= cash - keep {
        return Some(Action::Bid(bid));
    }
    mortgage_loose_for(g, me, bid + keep)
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

/// Fair offers to buy a piece of a set `me` already has a foot in, paying at
/// most `spare`, each with what `me` makes on it.
pub fn foothold_offers(g: &Game, me: u8, spare: i64) -> Vec<(f64, Trade)> {
    board::ownables()
        .filter(|&p| {
            g.props[p as usize].owner.is_some_and(|o| o != me)
                && tradeable(g, p)
                && g.owned_in_group(me, group_of(p)) > 0
        })
        .filter_map(|p| {
            let mut t = Trade::new(me, g.props[p as usize].owner?);
            t.get = vec![p];
            make_fair(g, &mut t);
            let mine = trade_gain(g, &t, me);
            (t.give_cash <= spare
                && mine >= 0.0
                && t.validate(g).is_ok()
                && !g.recently_rejected(&t, 30)
                && may_offer(g, me, &t))
                .then_some((mine, t))
        })
        .collect()
}

/// Whether a property can be part of a trade (no buildings in its set).
pub fn tradeable(g: &Game, pos: u8) -> bool {
    let grp = group_of(pos);
    !(grp.is_street() && g.group_has_buildings(grp))
}

// ---- Grudges: how each personality treats you once it holds one ------------------

/// How `me` feels about you.
pub fn mood(g: &Game, me: u8) -> Mood {
    g.grudges.mood(me)
}

fn partner_of(t: &Trade, me: u8) -> u8 {
    if me == t.from { t.to } else { t.from }
}

/// Whether `me` hands over a street (a piece of a colour set).
fn gives_street(t: &Trade, me: u8) -> bool {
    let props = if me == t.from { &t.give } else { &t.get };
    props.iter().any(|&p| group_of(p).is_street())
}

/// Whether `me` won't do this deal with you at all, whatever the price.
pub fn refuses(g: &Game, me: u8, t: &Trade) -> bool {
    if partner_of(t, me) != HUMAN || g.is_human(me) {
        return false;
    }
    let m = mood(g, me);
    match g.players[me as usize].style {
        // Hot-headed: no streets for you once Wary, nothing at all as a Nemesis.
        Style::Builder => m >= Mood::Nemesis || (m >= Mood::Wary && gives_street(t, me)),
        Style::Trader => m >= Mood::Nemesis,
        // Cold: stops dealing with you once Hostile, even when it's good for it.
        Style::Hoarder => m >= Mood::Hostile,
        Style::Balanced => false,
    }
}

/// Whether `me` would put this offer to its partner.
pub fn may_offer(g: &Game, me: u8, t: &Trade) -> bool {
    if refuses(g, me, t) {
        return false;
    }
    // A Hostile Trader has found other partners.
    !(t.to == HUMAN && g.players[me as usize].style == Style::Trader && mood(g, me) >= Mood::Hostile)
}

/// The Wary Trader's premium on what it hands you, in cash.
fn trader_premium(g: &Game, me: u8, t: &Trade) -> f64 {
    let wary = partner_of(t, me) == HUMAN
        && !g.is_human(me)
        && g.players[me as usize].style == Style::Trader
        && mood(g, me) >= Mood::Wary;
    if wary { config::GRUDGE_TRADER_PREMIUM * assets_given(t, me) as f64 } else { 0.0 }
}

/// An auction limit raised to keep the property from you while you're still
/// bidding: a Hostile Builder or a Nemesis Hoarder.
pub fn spite_limit(g: &Game, me: u8, limit: i64) -> i64 {
    let Phase::Auction(a) = &g.phase else { return limit };
    if !a.bidders.contains(&HUMAN) || g.is_human(me) {
        return limit;
    }
    let factor = match (g.players[me as usize].style, mood(g, me)) {
        (Style::Builder, m) if m >= Mood::Hostile => config::GRUDGE_BUILDER_DENY,
        (Style::Hoarder, Mood::Nemesis) => config::GRUDGE_HOARDER_DENY,
        _ => return limit,
    };
    limit.max((board::price(a.pos) as f64 * factor) as i64 / 10 * 10)
}

/// A Nemesis Hoarder buys anything in a set you've started, if it can pay.
pub fn spite_buy(g: &Game, me: u8, pos: u8) -> bool {
    g.players[me as usize].style == Style::Hoarder
        && mood(g, me) == Mood::Nemesis
        && g.owned_in_group(HUMAN, group_of(pos)) > 0
        && g.players[me as usize].cash >= board::price(pos)
}

/// A Nemesis Builder builds hardest where you're about to land.
pub fn spite_build(g: &Game, me: u8) -> bool {
    g.players[me as usize].style == Style::Builder
        && mood(g, me) == Mood::Nemesis
        && !g.players[HUMAN as usize].bankrupt
}

/// The chance your next throw lands you on `pos`.
pub fn your_landing_chance(g: &Game, pos: u8) -> f64 {
    let from = g.players[HUMAN as usize].pos;
    let d = (pos as i32 - from as i32).rem_euclid(40);
    if (2..=12).contains(&d) { (6 - (d - 7).abs()) as f64 / 36.0 } else { 0.0 }
}

/// A Hostile Trader sets other bots up against you: it sells one of them the
/// piece that completes their set at a fair price (a Nemesis even pays them
/// to take it), as long as that bot isn't ahead of you.
pub fn kingmaker_offer(g: &Game, me: u8, spare: i64) -> Option<Trade> {
    if g.is_human(me)
        || g.players[me as usize].style != Style::Trader
        || mood(g, me) < Mood::Hostile
        || g.players[HUMAN as usize].bankrupt
    {
        return None;
    }
    let yours = g.net_worth(HUMAN);
    for b in opponents(g, me).filter(|&b| b != HUMAN && g.net_worth(b) <= yours) {
        for (piece, owner) in set_completers(g, b) {
            if owner != me || !tradeable(g, piece) || !group_of(piece).is_street() {
                continue;
            }
            let mut t = Trade::new(me, b);
            t.give = vec![piece];
            make_fair(g, &mut t);
            if mood(g, me) == Mood::Nemesis {
                shift_cash(&mut t, b, round10_up(config::GRUDGE_KINGMAKER_GIFT * board::price(piece) as f64));
            }
            if net_cash(&t, me) >= -spare.max(0) && t.validate(g).is_ok() && !g.recently_rejected(&t, 30) {
                return Some(t);
            }
        }
    }
    None
}
