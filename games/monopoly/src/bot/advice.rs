//! Paid help for the human, built on the Hard bot's tools: where the next
//! throw can land, what Hard would do, and how close an offer is.

use super::hard::{self, TradeSearch};
use super::markov::resolve;
use super::{Brain, common, decide};
use crate::config;
use crate::game::board::{self, Kind};
use crate::game::trade::Trade;
use crate::game::{Action, BotKind, Game, Phase};

/// One square the next throw can end on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Odds {
    pub chance: f64,
    /// The most landing here could cost.
    pub cost: i64,
}

/// Where `who`'s next throw can end, cards and Go To Jail included.
pub fn landing_odds(g: &Game, who: u8) -> [Odds; 40] {
    let pl = &g.players[who as usize];
    let mut odds = [Odds::default(); 40];
    let last_try = pl.in_jail && pl.jail_attempts + 1 >= 3;
    for a in 1..=6u8 {
        for b in 1..=6u8 {
            let doubles = a == b;
            if pl.in_jail && !doubles && !last_try {
                odds[pl.pos as usize].chance += 1.0 / 36.0;
                continue;
            }
            let mut moves = Vec::new();
            resolve((pl.pos + a + b) % 40, 1.0 / 36.0, &mut moves);
            for (sq, q, jailed, mode) in moves {
                let free =
                    doubles && !pl.in_jail && g.rules.double_free && !matches!(board::space(sq).kind, Kind::Tax(_));
                let cost = if jailed || free { 0 } else { common::landing_cost(g, who, sq, a + b, mode) };
                let o = &mut odds[sq as usize];
                o.chance += q;
                o.cost = o.cost.max(cost);
            }
        }
    }
    odds
}

/// Whether the advisor has anything to say. Rent you can pay has only one
/// answer, so it stays quiet until you're really short.
pub fn has_a_choice(g: &Game, who: u8) -> bool {
    if g.pending_trade.is_some() {
        return true;
    }
    match &g.phase {
        Phase::Pay(_) => false,
        Phase::Debt(p) => g.players[who as usize].cash < p.amount,
        _ => true,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Advice {
    /// What Hard would do, and the most it would bid if there's an auction on.
    Do(Action, Option<i64>),
    /// Only a routine move is left and no trade is worth making: not worth
    /// charging for.
    NoGoodTrade(TradeSearch),
}

/// What Hard would do in `who`'s place. When that's only to roll or end the
/// turn, it looks for a trade instead. Runs its rollouts, so call it off the
/// UI thread.
pub fn advise(g: &Game, who: u8, seed: u64) -> Advice {
    let mut sim = g.clone();
    sim.record = false;
    sim.events.clear();
    let mut brain = Brain::new(BotKind::Hard, seed);
    let action = decide(&mut brain, &sim, who);
    let routine = match action {
        Action::EndTurn => true,
        Action::Roll => !sim.players[who as usize].in_jail,
        _ => false,
    };
    if routine {
        return match hard::search_trades(&mut brain, &sim, who) {
            TradeSearch::Found(t) => Advice::Do(Action::Propose(t, false), None),
            none => Advice::NoGoodTrade(none),
        };
    }
    let limit = matches!(sim.phase, Phase::Auction(_)).then(|| brain.auction_limit.map_or(0, |a| a.2));
    Advice::Do(action, limit)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Accept,
    Close,
    Far,
}

/// How a bot's answer to `offer` reads: without saying what it wants, only
/// whether the gap is small next to the size of the deal.
pub fn read_answer(offer: &Trade, answer: &Action) -> Hint {
    match answer {
        Action::Accept => Hint::Accept,
        Action::Counter(c) => {
            let gap = common::net_cash(c, offer.to) - common::net_cash(offer, offer.to);
            let face = (offer.face_given() + offer.face_received()) as f64;
            let close = (face * config::ADVICE_HINT_CLOSE).max(config::ADVICE_HINT_CLOSE_MIN);
            if gap.abs() as f64 <= close { Hint::Close } else { Hint::Far }
        }
        _ => Hint::Far,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{HUMAN, Rules};

    fn table() -> Game {
        let mut g = Game::new(
            5,
            vec![None, Some(BotKind::Easy), Some(BotKind::Medium), Some(BotKind::Hard)],
            Rules::default(),
            vec![1500; 4],
        );
        g.turn_idx = g.order.iter().position(|&p| p == HUMAN).unwrap();
        g.phase = Phase::PreRoll;
        g
    }

    #[test]
    fn the_odds_add_up_and_see_the_rent() {
        let mut g = table();
        g.players[0].pos = 28; // A seven lands on the Short Line.
        g.props[35].owner = Some(1);
        let odds = landing_odds(&g, HUMAN);
        let total: f64 = odds.iter().map(|o| o.chance).sum();
        assert!((total - 1.0).abs() < 1e-9, "{total}");
        assert!((odds[35].chance - 6.0 / 36.0).abs() < 0.03, "seven is the likeliest throw");
        assert!(odds[35].cost > 0, "an owned square costs rent");
        assert_eq!(odds[32].cost, 0, "nobody owns this one");
    }

    #[test]
    fn in_jail_only_doubles_get_you_out() {
        let mut g = table();
        g.players[0].pos = board::JAIL;
        g.players[0].in_jail = true;
        let odds = landing_odds(&g, HUMAN);
        assert!(odds[board::JAIL as usize].chance >= 5.0 / 6.0);
        assert!(odds[13].chance == 0.0, "a three can't be thrown as doubles");
        g.players[0].jail_attempts = 2;
        assert!(landing_odds(&g, HUMAN)[13].chance > 0.0, "the last try moves you anyway");
    }

    #[test]
    fn doubles_cost_no_rent_under_the_house_rule() {
        let mut g = table();
        // Baltic Avenue, two away: only double ones get there.
        g.players[0].pos = 1;
        g.props[3].owner = Some(1);
        assert_eq!(landing_odds(&g, HUMAN)[3].cost, 0);
        g.rules.double_free = false;
        assert!(landing_odds(&g, HUMAN)[3].cost > 0);
    }

    #[test]
    fn the_advisor_gives_a_legal_answer() {
        let mut g = table();
        g.players[0].pos = 37;
        g.phase = Phase::Buy { pos: 39 };
        let Advice::Do(action, limit) = advise(&g, HUMAN, 3) else { panic!("a real decision") };
        assert!(matches!(action, Action::Buy | Action::Decline | Action::Mortgage(_)), "{action:?}");
        assert_eq!(limit, None);
    }

    #[test]
    fn rent_you_can_pay_has_no_advice_but_a_debt_does() {
        use crate::game::{PayKind, Payee, Payment};
        let mut g = table();
        let p = Payment { from: HUMAN, to: Payee::Player(1), amount: 500, kind: PayKind::Rent, pos: 39 };
        g.phase = Phase::Pay(p.clone());
        assert!(!has_a_choice(&g, HUMAN));
        g.phase = Phase::Debt(p);
        g.players[0].cash = 100;
        assert!(has_a_choice(&g, HUMAN), "what to raise the money from");
        g.players[0].cash = 500;
        assert!(!has_a_choice(&g, HUMAN), "the money is raised: just pay");
    }

    #[test]
    fn with_nothing_to_do_it_says_why_there_is_no_trade() {
        let mut g = table();
        g.phase = Phase::PostRoll;
        assert_eq!(advise(&g, HUMAN, 3), Advice::NoGoodTrade(TradeSearch::NoDeals));

        // Boardwalk would finish your set, but neither of you has any money.
        g.props[37].owner = Some(HUMAN);
        g.props[39].owner = Some(1);
        g.players[0].cash = 0;
        g.players[1].cash = 0;
        assert_eq!(advise(&g, HUMAN, 3), Advice::NoGoodTrade(TradeSearch::OutOfReach));
    }

    #[test]
    fn with_nothing_to_do_it_finds_a_deal_worth_making() {
        // Two oranges and the money for the third, with rivals to charge.
        let mut g = table();
        g.phase = Phase::PostRoll;
        g.players[0].cash = 1500;
        g.props[16].owner = Some(HUMAN);
        g.props[18].owner = Some(HUMAN);
        g.props[19].owner = Some(1);
        let Advice::Do(Action::Propose(t, false), _) = advise(&g, HUMAN, 3) else { panic!("should find it") };
        assert_eq!((t.from, t.to), (HUMAN, 1));
        assert!(t.get.contains(&19), "{t:?}");
    }

    #[test]
    fn answers_read_as_near_or_far() {
        let mut offer = Trade::new(HUMAN, 1);
        offer.get = vec![39];
        offer.give_cash = 400;
        assert_eq!(read_answer(&offer, &Action::Accept), Hint::Accept);
        assert_eq!(read_answer(&offer, &Action::Reject), Hint::Far);
        let counter = |cash: i64| {
            let mut c = offer.reversed();
            c.get_cash = cash;
            Action::Counter(c)
        };
        assert_eq!(read_answer(&offer, &counter(450)), Hint::Close);
        assert_eq!(read_answer(&offer, &counter(900)), Hint::Far);
    }
}
