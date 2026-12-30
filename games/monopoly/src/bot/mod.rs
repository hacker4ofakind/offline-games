//! The three bot types. Every decision is a pure function of the game state
//! plus the bot's `Brain` (its own dice for random choices and a few caches),
//! so the app can run them on a worker thread.

pub mod advice;
mod common;
mod easy;
pub mod fast;
pub mod hard;
pub mod markov;
mod medium;
pub mod rollout;

use crate::config;
use crate::game::rng::Rng;
use crate::game::{Action, BotKind, Game, Phase};

pub struct Brain {
    pub kind: BotKind,
    pub rng: Rng,
    /// Monte Carlo rollouts per evaluation (Hard only).
    pub rollouts: usize,
    /// (turn, position, highest bid worth making) for the running auction.
    auction_limit: Option<(u32, u8, i64)>,
    /// Turn in which this bot last looked for trades with each player.
    trade_looked: Vec<u32>,
    /// Hard's break-even for deals it is haggling over: (deal without the
    /// cash, turn, net cash it needs). Keeps its answers consistent within
    /// a negotiation instead of re-rolling the Monte Carlo each time.
    haggle_memo: Vec<(u64, u32, i64)>,
}

impl Brain {
    pub fn new(kind: BotKind, seed: u64) -> Brain {
        Brain {
            kind,
            rng: Rng::new(seed),
            rollouts: config::HARD_ROLLOUTS,
            auction_limit: None,
            trade_looked: vec![0; 8],
            haggle_memo: Vec::new(),
        }
    }

    fn looked_recently(&self, g: &Game, who: u8, cooldown: u32) -> bool {
        let last = self.trade_looked[who as usize];
        last != 0 && g.turn_no.saturating_sub(last) < cooldown
    }
}

/// The bot's next decision. Always legal when the bot is the actor; if a bug
/// ever made it illegal, `play` falls back to `fallback`.
pub fn decide(brain: &mut Brain, g: &Game, me: u8) -> Action {
    // A bot with a grudge may not even listen.
    if let Some(offer) = &g.pending_trade
        && common::refuses(g, me, &offer.trade)
    {
        return Action::Reject;
    }
    match brain.kind {
        BotKind::Easy => easy::decide(brain, g, me),
        BotKind::Medium => medium::decide(brain, g, me),
        BotKind::Hard => hard::decide(brain, g, me),
    }
}

/// A safe, always-legal choice for whoever has to act.
pub fn fallback(g: &Game, me: u8) -> Action {
    if g.pending_trade.is_some() {
        return Action::Reject;
    }
    match &g.phase {
        Phase::PreRoll => Action::Roll,
        Phase::Buy { .. } => Action::Decline,
        Phase::Auction(_) => Action::Pass,
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => common::settle_debt(g, me, p),
        Phase::PostRoll | Phase::GameOver => Action::EndTurn,
    }
}

/// Decides and applies one action for `me`; returns what was done.
#[cfg(test)]
pub fn play(brain: &mut Brain, g: &mut Game, me: u8) -> Action {
    let a = decide(brain, g, me);
    if g.apply(me, a.clone()).is_ok() {
        return a;
    }
    let fb = fallback(g, me);
    g.apply(me, fb.clone()).unwrap_or_else(|e| panic!("fallback {fb:?} failed: {e} in {:?}", g.phase));
    fb
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Rules, Style};
    use rayon::prelude::*;

    /// Plays a bots-only game; returns the winner (or the richest player if
    /// it runs past `max_turns`) and the number of turns.
    fn simulate(seats: &[BotKind], rules: Rules, seed: u64, max_turns: u32, rollouts: usize) -> (u8, u32) {
        simulate_styled(seats, &[], rules, seed, max_turns, rollouts)
    }

    fn simulate_styled(
        seats: &[BotKind],
        styles: &[Style],
        rules: Rules,
        seed: u64,
        max_turns: u32,
        rollouts: usize,
    ) -> (u8, u32) {
        let mut g =
            Game::new(seed, seats.iter().map(|&k| Some(k)).collect(), rules, vec![config::STARTING_CASH; seats.len()]);
        for (p, &style) in g.players.iter_mut().zip(styles) {
            p.style = style;
        }
        let mut brains: Vec<Brain> = seats
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                let mut b = Brain::new(k, seed.wrapping_mul(31).wrapping_add(i as u64));
                b.rollouts = rollouts;
                b
            })
            .collect();
        let mut steps = 0;
        while !g.is_over() && g.turn_no < max_turns {
            let who = g.actor().unwrap();
            play(&mut brains[who as usize], &mut g, who);
            steps += 1;
            assert!(steps < max_turns as u64 * 200, "stuck in {:?}", g.phase);
            // Money is never created or lost by accident.
            assert!(g.players.iter().all(|p| p.cash >= 0), "{:?}", g.phase);
        }
        let winner = g.winner.unwrap_or_else(|| g.alive().max_by_key(|&p| g.net_worth(p)).unwrap());
        (winner, g.turn_no)
    }

    #[test]
    fn bots_play_legal_games_to_the_end() {
        let lineups = [
            vec![BotKind::Easy, BotKind::Easy, BotKind::Medium, BotKind::Medium],
            vec![BotKind::Easy, BotKind::Medium, BotKind::Hard, BotKind::Easy],
        ];
        for (i, seats) in lineups.iter().enumerate() {
            for seed in 0..3u64 {
                let rules = Rules {
                    free_parking: seed % 2 == 0,
                    auctions: seed % 3 != 0,
                    go_bonus: seed == 1,
                    double_free: seed != 2,
                    auction_to_lander: seed == 2,
                    ..Rules::default()
                };
                simulate(seats, rules, seed + 10 * i as u64, 600, 16);
            }
        }
    }

    #[test]
    fn every_personality_plays_legal_games() {
        use BotKind::*;
        use Style::*;
        for (seed, seats) in [[Easy, Easy, Easy], [Medium, Medium, Medium], [Hard, Medium, Easy]].iter().enumerate() {
            simulate_styled(seats, &[Builder, Trader, Hoarder], Rules::default(), seed as u64 + 40, 600, 16);
        }
    }

    #[test]
    fn personalities_change_how_bots_play() {
        // Medium on a complete set with some houses each.
        let on_a_set = |style: Style, houses: u8, cash: i64| {
            let mut g = table();
            g.players[2].style = style;
            g.players[2].cash = cash;
            g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
            for &p in crate::game::board::Group::Orange.members() {
                g.props[p as usize].owner = Some(2);
                g.props[p as usize].houses = houses;
            }
            let mut b = brain(&g, 2);
            decide(&mut b, &g, 2)
        };
        assert!(matches!(on_a_set(Style::Balanced, 2, 350), Action::Build(_)));
        assert!(!matches!(on_a_set(Style::Hoarder, 2, 350), Action::Build(_)), "keeps the cash");
        assert!(!matches!(on_a_set(Style::Balanced, 3, 500), Action::Build(_)));
        assert!(matches!(on_a_set(Style::Builder, 4, 500), Action::Build(_)), "goes on to a hotel");

        // Same deal, same bot type: the trader asks less, the hoarder more.
        let ask = |style: Style| {
            let mut g = table();
            g.players[2].style = style;
            g.props[39].owner = Some(2);
            let mut t = Trade::new(HUMAN, 2);
            t.get = vec![39];
            t.give_cash = 200;
            let Action::Counter(c) = answer(&mut g, t, 0) else { panic!("should counter") };
            c.get_cash
        };
        assert!(ask(Style::Trader) < ask(Style::Balanced));
        assert!(ask(Style::Balanced) < ask(Style::Hoarder));

        // And the same offer still always gets the same answer.
        let mut g = table();
        g.players[3].style = Style::Trader;
        g.props[24].owner = Some(3);
        let mut b = brain(&g, 3);
        let mut t = Trade::new(HUMAN, 3);
        t.get = vec![24];
        t.give_cash = 250;
        let first = answer_with(&mut b, &mut g, t.clone(), 0);
        for _ in 0..3 {
            assert_eq!(answer_with(&mut b, &mut g, t.clone(), 0), first);
        }
    }

    use crate::game::trade::{Trade, TradeOffer};
    use crate::game::{BotKind as K, HUMAN};

    /// You (seat 0) against an Easy (1), a Medium (2) and a Hard (3) bot.
    fn table() -> Game {
        let mut g =
            Game::new(5, vec![None, Some(K::Easy), Some(K::Medium), Some(K::Hard)], Rules::default(), vec![1500; 4]);
        g.turn_idx = g.order.iter().position(|&p| p == HUMAN).unwrap();
        g.phase = Phase::PreRoll;
        g
    }

    fn brain(g: &Game, bot: u8) -> Brain {
        let mut b = Brain::new(g.players[bot as usize].bot.unwrap(), 9);
        b.rollouts = 48;
        b
    }

    fn answer_with(b: &mut Brain, g: &mut Game, t: Trade, depth: u8) -> Action {
        let bot = t.to;
        g.pending_trade = Some(TradeOffer { trade: t, depth });
        decide(b, g, bot)
    }

    fn answer(g: &mut Game, t: Trade, depth: u8) -> Action {
        let mut b = brain(g, t.to);
        answer_with(&mut b, g, t, depth)
    }

    #[test]
    fn bots_take_a_deal_that_favours_them() {
        for bot in [1u8, 2] {
            let mut g = table();
            g.players[0].cards.push(crate::game::cards::DeckKind::Chance);
            let mut t = Trade::new(HUMAN, bot);
            t.give_cards = 1;
            t.get_cash = 47;
            assert_eq!(answer(&mut g, t, 0), Action::Accept, "bot {bot}: a 50 card for 47");
        }
    }

    #[test]
    fn haggling_meets_in_the_middle() {
        for bot in [1u8, 2, 3] {
            let mut g = table();
            g.props[39].owner = Some(bot);
            let mut offer = Trade::new(HUMAN, bot);
            offer.get = vec![39];
            offer.give_cash = 200;
            let mut depth = 0;
            let mut done = false;
            let mut b = brain(&g, bot);
            // You keep splitting the difference with each counter.
            while depth <= crate::config::MAX_TRADE_DEPTH {
                match answer_with(&mut b, &mut g, offer.clone(), depth) {
                    Action::Accept => {
                        done = true;
                        break;
                    }
                    Action::Counter(c) => {
                        assert!(c.get_cash > offer.give_cash, "bot {bot} asks for more, not less");
                        let mid = (offer.give_cash + c.get_cash) / 2 / 10 * 10;
                        offer.give_cash = mid.max(offer.give_cash + 10);
                        depth += 2;
                    }
                    a => panic!("bot {bot} gave up haggling: {a:?} at depth {depth}"),
                }
            }
            assert!(done, "bot {bot} never settled");
            assert!(offer.give_cash >= 360, "bot {bot} sold Boardwalk for {}", offer.give_cash);
        }
    }

    #[test]
    fn same_offer_same_answer() {
        for bot in [1u8, 2, 3] {
            let mut g = table();
            g.props[24].owner = Some(bot);
            let mut b = brain(&g, bot);
            let mut t = Trade::new(HUMAN, bot);
            t.get = vec![24];
            t.give_cash = 250;
            let first = answer_with(&mut b, &mut g, t.clone(), 0);
            for _ in 0..5 {
                assert_eq!(answer_with(&mut b, &mut g, t.clone(), 0), first, "bot {bot}");
            }
        }
    }

    #[test]
    fn bots_pay_for_their_own_sets_as_they_charge_for_yours() {
        let mut g = table();
        // Medium has two oranges, you have the third.
        g.props[16].owner = Some(2);
        g.props[18].owner = Some(2);
        g.props[19].owner = Some(HUMAN);
        g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
        let mut brain = Brain::new(K::Medium, 3);
        let Action::Propose(t, false) = decide(&mut brain, &g, 2) else { panic!("no offer") };
        assert_eq!(t.get, vec![19]);
        let paid = t.give_cash - t.get_cash + t.give.iter().map(|&p| crate::game::board::price(p)).sum::<i64>();
        // And what it would charge you for the same favour, the other way round.
        let mut g2 = table();
        g2.props[16].owner = Some(HUMAN);
        g2.props[18].owner = Some(HUMAN);
        g2.props[19].owner = Some(2);
        let mut ask = Trade::new(HUMAN, 2);
        ask.get = vec![19];
        ask.give_cash = 200;
        let Action::Counter(c) = answer(&mut g2, ask, 0) else { panic!() };
        let charged = c.get_cash;
        assert!(paid > 300, "offers a premium, not the bare price: {paid}");
        assert!((paid - charged).abs() <= charged / 3, "pays {paid} but charges {charged}");
    }

    fn in_debt(g: &mut Game, who: u8, cash: i64, amount: i64) {
        g.players[who as usize].cash = cash;
        g.turn_idx = g.order.iter().position(|&p| p == who).unwrap();
        let p = crate::game::Payment {
            from: who,
            to: crate::game::Payee::Bank,
            amount,
            kind: crate::game::PayKind::Tax,
            pos: 4,
        };
        g.queue.push_back(p.clone());
        g.phase = Phase::Debt(p);
    }

    #[test]
    fn medium_squeezes_you_when_you_owe_money() {
        let offer = || {
            let mut t = Trade::new(HUMAN, 2);
            t.give = vec![39];
            t.get_cash = 380;
            t
        };
        let mut g = table();
        g.props[39].owner = Some(HUMAN);
        assert_eq!(answer(&mut g, offer(), 0), Action::Accept, "a fair price normally");
        // Owing more than the bank would give you: Medium knows you're desperate.
        in_debt(&mut g, HUMAN, 100, 500);
        let Action::Counter(c) = answer(&mut g, offer(), 0) else { panic!("should haggle") };
        assert!(c.give_cash < 380, "pays you less: {}", c.give_cash);
        // Easy doesn't play that game.
        let mut t = offer();
        t.to = 1;
        assert_eq!(answer(&mut g, t, 0), Action::Accept);
    }

    #[test]
    fn bots_in_debt_give_way_and_offer_to_sell() {
        let ask = || {
            let mut t = Trade::new(HUMAN, 2);
            t.get = vec![39];
            t.give_cash = 350;
            t
        };
        let mut g = table();
        g.props[39].owner = Some(2);
        assert!(matches!(answer(&mut g, ask(), 0), Action::Counter(_)), "wants more normally");
        // Medium owes 200 and could only mortgage: cash is worth more now.
        in_debt(&mut g, 2, 100, 200);
        assert_eq!(answer(&mut g, ask(), 0), Action::Accept);
        // Facing bankruptcy, it offers its property for cash itself.
        let mut g = table();
        g.props[39].owner = Some(2);
        g.props[39].mortgaged = true;
        in_debt(&mut g, 2, 0, 300);
        let mut b = brain(&g, 2);
        let Action::Propose(t, false) = decide(&mut b, &g, 2) else { panic!("no offer") };
        assert_eq!((t.give.clone(), t.get_cash >= 300), (vec![39], true), "{t:?}");
    }

    #[test]
    fn bots_mortgage_to_bid() {
        let mut g = table();
        g.props[1].owner = Some(2);
        g.props[39].owner = Some(2);
        g.players[2].cash = 100;
        g.phase =
            Phase::Auction(crate::game::Auction { pos: 37, high: 80, leader: Some(1), bidders: vec![2, 1], turn: 0 });
        let mut b = brain(&g, 2);
        assert_eq!(decide(&mut b, &g, 2), Action::Mortgage(1), "the cheapest loose property");
        g.apply(2, Action::Mortgage(1)).unwrap();
        assert!(matches!(decide(&mut b, &g, 2), Action::Mortgage(39) | Action::Bid(_)));
    }

    #[test]
    fn an_easy_builder_pours_everything_into_houses() {
        let browns = |style: Style| {
            let mut g = table();
            g.turn_idx = g.order.iter().position(|&p| p == 1).unwrap();
            g.players[1].style = style;
            g.players[1].cash = 441;
            g.props[1].owner = Some(1);
            g.props[3].owner = Some(1);
            let mut b = brain(&g, 1);
            while let Action::Build(p) = decide(&mut b, &g, 1) {
                g.apply(1, Action::Build(p)).unwrap();
            }
            (g.props[1].houses, g.props[3].houses, g.players[1].cash)
        };
        assert_eq!(browns(Style::Builder), (4, 4, 41));
        assert_eq!(browns(Style::Hoarder), (0, 0, 441));
    }

    #[test]
    fn a_medium_builder_mortgages_idle_land_for_houses() {
        let mut g = table();
        g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
        g.players[2].style = Style::Builder;
        g.players[2].cash = 120;
        g.props[1].owner = Some(2);
        g.props[3].owner = Some(2);
        g.props[39].owner = Some(2);
        let mut b = brain(&g, 2);
        assert_eq!(decide(&mut b, &g, 2), Action::Mortgage(39));
        g.apply(2, Action::Mortgage(39)).unwrap();
        assert!(matches!(decide(&mut b, &g, 2), Action::Build(_)));
    }

    /// The lowest cash the Medium bot takes for a lone St. Charles Place.
    fn lowest_price(style: Style, depth: u8) -> i64 {
        (0..200)
            .map(|i| i * 10)
            .find(|&cash| {
                let mut g = table();
                g.players[0].cash = 5000;
                g.players[2].style = style;
                g.props[11].owner = Some(2);
                let mut t = Trade::new(HUMAN, 2);
                t.get = vec![11];
                t.give_cash = cash;
                answer(&mut g, t, depth) == Action::Accept
            })
            .unwrap()
    }

    #[test]
    fn personalities_price_deals_differently() {
        // A $140 property, as a first offer and after some haggling.
        for depth in [0, 2] {
            assert!(lowest_price(Style::Trader, depth) < lowest_price(Style::Balanced, depth));
            assert!(lowest_price(Style::Balanced, depth) < lowest_price(Style::Hoarder, depth));
        }
        assert!(lowest_price(Style::Trader, 0) <= 150, "a fair deal goes through at once");
        assert!(lowest_price(Style::Hoarder, 2) >= 180, "haggling doesn't wear the hoarder down");
        assert!(lowest_price(Style::Hoarder, 0) < 280, "but it isn't double the price either");
    }

    #[test]
    fn a_trader_asks_for_more_than_the_last_piece_of_a_set() {
        let offer = |style: Style| {
            let mut g = table();
            g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
            g.players[2].style = style;
            g.props[11].owner = Some(2);
            g.props[13].owner = Some(HUMAN);
            let mut b = brain(&g, 2);
            decide(&mut b, &g, 2)
        };
        assert!(matches!(offer(Style::Trader), Action::Propose(t, false) if t.get == vec![13]));
        assert_eq!(offer(Style::Balanced), Action::Roll);
    }

    /// No personality should run away with it among bots of one type.
    /// `cargo test --release -- --ignored --nocapture style_balance`
    #[test]
    #[ignore]
    fn style_balance() {
        for kind in [BotKind::Easy, BotKind::Medium, BotKind::Hard] {
            let games = 300u64;
            let wins = (0..games)
                .into_par_iter()
                .map(|seed| {
                    let r = (seed % 3) as usize;
                    let styles: Vec<Style> = (0..3).map(|i| config::BOT_STYLES[(i + r) % 3]).collect();
                    let (w, _) = simulate_styled(&[kind; 3], &styles, Rules::default(), 9000 + seed, 900, 64);
                    let mut v = [0u32; 3];
                    v[(0..3).find(|&i| config::BOT_STYLES[i] == styles[w as usize]).unwrap()] += 1;
                    v
                })
                .reduce(|| [0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
            println!(
                "{} x3 over {games} games: builder {}  trader {}  hoarder {}",
                kind.name(),
                wins[0],
                wins[1],
                wins[2]
            );
            assert!(wins.iter().all(|&w| (w as u64) < games * 6 / 10), "{wins:?}");
        }
    }

    /// Hard beats Medium beats Easy.
    /// `cargo test --release -- --ignored --nocapture bot_strength`
    #[test]
    #[ignore]
    fn bot_strength() {
        let kinds = [BotKind::Easy, BotKind::Medium, BotKind::Hard];
        let games = 240u64;
        let wins = (0..games)
            .into_par_iter()
            .map(|seed| {
                // Rotate the seats so nobody profits from sitting first.
                let r = (seed % 3) as usize;
                let seats: Vec<BotKind> = (0..3).map(|i| kinds[(i + r) % 3]).collect();
                let rules = Rules { auctions: seed % 2 == 0, ..Rules::default() };
                // And the personalities, so no type always gets the same one.
                let t = (seed / 3 % 3) as usize;
                let styles: Vec<Style> = (0..3).map(|i| config::BOT_STYLES[(i + t) % 3]).collect();
                let (w, _) = simulate_styled(&seats, &styles, rules, 1000 + seed, 900, 64);
                let mut v = [0u32; 3];
                v[seats[w as usize].index()] += 1;
                v
            })
            .reduce(|| [0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
        let turns: Vec<u32> =
            (0..60u64).into_par_iter().map(|seed| simulate(&kinds, Rules::default(), 5000 + seed, 900, 64).1).collect();
        let capped = turns.iter().filter(|&&t| t >= 900).count();
        println!(
            "mean turns {:.0}, {capped} of {} hit the cap",
            turns.iter().sum::<u32>() as f64 / turns.len() as f64,
            turns.len()
        );
        println!("wins over {games} games: easy {}  medium {}  hard {}", wins[0], wins[1], wins[2]);
        assert!(wins[2] > wins[1] && wins[1] > wins[0], "{wins:?}");
    }

    // ---- grudges --------------------------------------------------------------------

    /// `bot` with a personality and `points` held against you.
    fn sore(g: &mut Game, bot: u8, style: Style, points: u32) {
        g.players[bot as usize].style = style;
        g.grudges.enabled = true;
        g.grudges.against = vec![0; 4];
        g.grudges.against[bot as usize] = points;
    }

    #[test]
    fn a_wary_builder_wont_sell_you_a_street_at_any_price() {
        let ask = |points: u32, pos: u8| {
            let mut g = table();
            sore(&mut g, 2, Style::Builder, points);
            g.props[pos as usize].owner = Some(2);
            let mut t = Trade::new(HUMAN, 2);
            t.get = vec![pos];
            t.give_cash = 1000;
            answer(&mut g, t, 0)
        };
        assert_eq!(ask(0, 39), Action::Accept);
        assert_eq!(ask(10, 39), Action::Reject, "no streets once Wary");
        assert_eq!(ask(10, 5), Action::Accept, "a railroad is fine");
        assert_eq!(ask(45, 5), Action::Reject, "nothing at all as a Nemesis");
    }

    #[test]
    fn a_hoarder_goes_cold() {
        // A deal it takes at once while friendly ...
        let card_deal = |points: u32| {
            let mut g = table();
            sore(&mut g, 2, Style::Hoarder, points);
            g.players[0].cards.push(crate::game::cards::DeckKind::Chance);
            let mut t = Trade::new(HUMAN, 2);
            t.give_cards = 1;
            t.get_cash = 40;
            answer(&mut g, t, 0)
        };
        assert_eq!(card_deal(0), Action::Accept);
        assert_eq!(card_deal(25), Action::Reject, "Hostile: not even a good deal");
        // ... and once Wary, no haggling: a flat no instead of a counter.
        let lowball = |points: u32| {
            let mut g = table();
            sore(&mut g, 2, Style::Hoarder, points);
            g.props[39].owner = Some(2);
            let mut t = Trade::new(HUMAN, 2);
            t.get = vec![39];
            t.give_cash = 200;
            answer(&mut g, t, 0)
        };
        assert!(matches!(lowball(0), Action::Counter(_)));
        assert_eq!(lowball(10), Action::Reject);
    }

    #[test]
    fn a_wary_trader_charges_you_more_and_a_hostile_one_stops_offering() {
        let ask = |points: u32| {
            let mut g = table();
            sore(&mut g, 2, Style::Trader, points);
            g.props[39].owner = Some(2);
            let mut t = Trade::new(HUMAN, 2);
            t.get = vec![39];
            t.give_cash = 200;
            let Action::Counter(c) = answer(&mut g, t, 0) else { panic!("should counter") };
            c.get_cash
        };
        assert!(ask(10) >= ask(0) + 100, "{} vs {}", ask(10), ask(0));

        // The trader would offer you a deal for your orange ...
        let offer = |points: u32| {
            let mut g = table();
            sore(&mut g, 2, Style::Trader, points);
            g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
            g.props[16].owner = Some(2);
            g.props[18].owner = Some(2);
            g.props[19].owner = Some(HUMAN);
            let mut b = brain(&g, 2);
            decide(&mut b, &g, 2)
        };
        assert!(matches!(offer(0), Action::Propose(t, false) if t.to == HUMAN));
        assert_eq!(offer(25), Action::Roll, "... but not once Hostile");
    }

    #[test]
    fn a_hostile_trader_sets_the_other_bots_up_against_you() {
        let mut g = table();
        sore(&mut g, 2, Style::Trader, 25);
        g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
        g.players[0].cash = 3000;
        g.props[16].owner = Some(1);
        g.props[18].owner = Some(1);
        g.props[19].owner = Some(2);
        let mut b = brain(&g, 2);
        let Action::Propose(t, false) = decide(&mut b, &g, 2) else { panic!("no offer") };
        assert_eq!((t.to, t.give.clone()), (1, vec![19]));
        // Not while that bot is ahead of you.
        g.players[0].cash = 100;
        assert_eq!(decide(&mut b, &g, 2), Action::Roll);
    }

    #[test]
    fn spiteful_bots_outbid_you_and_snap_up_your_sets() {
        let bid = |style: Style, points: u32, you_bidding: bool| {
            let mut g = table();
            sore(&mut g, 2, style, points);
            let bidders = if you_bidding { vec![2, HUMAN] } else { vec![2, 1] };
            g.phase =
                Phase::Auction(crate::game::Auction { pos: 39, high: 400, leader: Some(bidders[1]), bidders, turn: 0 });
            let mut b = brain(&g, 2);
            decide(&mut b, &g, 2)
        };
        assert_eq!(bid(Style::Builder, 0, true), Action::Pass);
        assert!(matches!(bid(Style::Builder, 25, true), Action::Bid(_)), "Hostile: keeps it from you");
        assert_eq!(bid(Style::Builder, 25, false), Action::Pass, "only while you're bidding");
        assert_eq!(bid(Style::Hoarder, 25, true), Action::Pass);
        assert!(matches!(bid(Style::Hoarder, 45, true), Action::Bid(_)));

        let buy = |points: u32| {
            let mut g = table();
            sore(&mut g, 2, Style::Hoarder, points);
            g.turn_idx = g.order.iter().position(|&p| p == 2).unwrap();
            g.players[2].cash = 250;
            g.props[16].owner = Some(HUMAN);
            g.phase = Phase::Buy { pos: 18 };
            let mut b = brain(&g, 2);
            decide(&mut b, &g, 2)
        };
        assert_eq!(buy(0), Action::Decline);
        assert_eq!(buy(45), Action::Buy);
    }
}
