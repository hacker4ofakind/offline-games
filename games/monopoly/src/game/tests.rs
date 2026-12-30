//! Rules tests: rent, building, housing shortage, mortgages, bankruptcy,
//! jail, GO, Free Parking, tokens, trades and auctions.

use super::*;

fn game() -> Game {
    Game::new(
        1,
        vec![None, Some(BotKind::Easy), Some(BotKind::Medium), Some(BotKind::Hard)],
        Rules::default(),
        vec![config::STARTING_CASH; 4],
    )
}

fn give(g: &mut Game, p: u8, positions: &[u8]) {
    for &pos in positions {
        g.props[pos as usize].owner = Some(p);
    }
}

/// Makes `p` the current player at the start of their turn.
fn set_turn(g: &mut Game, p: u8) {
    g.turn_idx = g.order.iter().position(|&q| q == p).unwrap();
    g.phase = Phase::PreRoll;
    g.doubles = 0;
    g.queue.clear();
}

#[test]
fn street_rent() {
    let mut g = game();
    give(&mut g, 1, &[37]);
    assert_eq!(g.rent(37, 7, LandMode::Normal), 35);
    give(&mut g, 1, &[39]);
    assert_eq!(g.rent(37, 7, LandMode::Normal), 70, "a full set doubles bare rent");
    assert_eq!(g.rent(39, 7, LandMode::Normal), 100);
    g.props[39].houses = 3;
    assert_eq!(g.rent(39, 7, LandMode::Normal), 1400);
    g.props[39].houses = 5;
    assert_eq!(g.rent(39, 7, LandMode::Normal), 2000);
    g.props[37].mortgaged = true;
    assert_eq!(g.rent(37, 7, LandMode::Normal), 0, "mortgaged: no rent");
    assert_eq!(g.rent(1, 7, LandMode::Normal), 0, "unowned: no rent");
}

#[test]
fn railroad_rent() {
    let mut g = game();
    for (n, expected) in [(1, 25), (2, 50), (3, 100), (4, 200)] {
        give(&mut g, 2, &RAILROADS[..n]);
        assert_eq!(g.rent(5, 4, LandMode::Normal), expected);
    }
    assert_eq!(g.rent(5, 4, LandMode::CardRailroad), 400, "the card doubles it");
    g.props[15].mortgaged = true;
    assert_eq!(g.rent(5, 4, LandMode::Normal), 200, "mortgaged ones still count");
    assert_eq!(g.rent(15, 4, LandMode::Normal), 0);
}

#[test]
fn utility_rent() {
    let mut g = game();
    give(&mut g, 3, &[12]);
    assert_eq!(g.rent(12, 9, LandMode::Normal), 36);
    assert_eq!(g.rent(12, 9, LandMode::CardUtility), 90);
    give(&mut g, 3, &[28]);
    assert_eq!(g.rent(28, 9, LandMode::Normal), 90);
}

#[test]
fn landing_pays_rent_to_the_owner() {
    let mut g = game();
    give(&mut g, 2, &[6, 8, 9]);
    g.props[8].houses = 2;
    set_turn(&mut g, 1);
    g.players[1].pos = 3;
    g.dice = (2, 3);
    g.resolve_roll(1, 2, 3);
    assert_eq!(g.players[1].pos, 8);
    assert_eq!(g.players[1].cash, 1500 - 90);
    assert_eq!(g.players[2].cash, 1500 + 90);
    assert_eq!(g.phase, Phase::PostRoll);
}

#[test]
fn building_must_be_even() {
    let mut g = game();
    give(&mut g, 0, &[6, 8]);
    assert!(g.can_build(0, 6).is_err(), "needs the whole set");
    give(&mut g, 0, &[9]);
    set_turn(&mut g, 0);
    g.apply(0, Action::Build(6)).unwrap();
    assert_eq!(
        g.apply(0, Action::Build(6)),
        Err("build evenly: the other streets in the set come first")
    );
    g.apply(0, Action::Build(8)).unwrap();
    g.apply(0, Action::Build(9)).unwrap();
    g.apply(0, Action::Build(6)).unwrap();
    assert_eq!(g.props[6].houses, 2);
    assert_eq!(g.houses, 32 - 4);
    assert_eq!(g.players[0].cash, 1500 - 4 * 50);
    // Selling is even too: 6 has the most, so it goes first.
    assert!(g.can_sell(0, 8).is_err());
    g.apply(0, Action::Sell(6)).unwrap();
    assert_eq!(g.players[0].cash, 1500 - 4 * 50 + 25, "half price back");
    assert!(g.can_mortgage(0, 6).is_err(), "no mortgages while the set has buildings");
}

#[test]
fn hotels_need_four_houses_everywhere() {
    let mut g = game();
    give(&mut g, 0, &[1, 3]);
    g.props[1].houses = 4;
    g.props[3].houses = 3;
    g.houses -= 7;
    assert!(g.can_build(0, 1).is_err());
    set_turn(&mut g, 0);
    g.apply(0, Action::Build(3)).unwrap();
    g.apply(0, Action::Build(1)).unwrap();
    assert_eq!(g.props[1].houses, 5);
    assert_eq!(g.hotels, 11);
    assert_eq!(g.houses, 32 - 8 + 4, "the hotel's four houses go back");
    assert_eq!(g.rent(1, 0, LandMode::Normal), 250);
}

#[test]
fn housing_shortage() {
    let mut g = game();
    give(&mut g, 0, &[1, 3]);
    g.houses = 0;
    assert_eq!(
        g.can_build(0, 1),
        Err("housing shortage: the bank has no houses left")
    );
    // Hotels are separate: four houses on both still allows a hotel.
    g.props[1].houses = 4;
    g.props[3].houses = 4;
    assert!(g.can_build(0, 1).is_ok());
    g.hotels = 0;
    assert_eq!(g.can_build(0, 1), Err("the bank has no hotels left"));

    // Breaking a hotel in a shortage only goes as low as the bank allows.
    g.props[1].houses = 5;
    g.hotels = 0;
    g.houses = 2;
    set_turn(&mut g, 0);
    let cash = g.players[0].cash;
    g.apply(0, Action::Sell(1)).unwrap();
    assert_eq!(g.props[1].houses, 2);
    assert_eq!(g.houses, 0);
    assert_eq!(g.hotels, 1);
    assert_eq!(g.players[0].cash, cash + 3 * 25);
}

#[test]
fn mortgages() {
    let mut g = game();
    give(&mut g, 0, &[39]);
    set_turn(&mut g, 0);
    g.apply(0, Action::Mortgage(39)).unwrap();
    assert_eq!(g.players[0].cash, 1700);
    assert_eq!(g.net_worth(0), 1700 + 200, "mortgaged counts at half");
    g.apply(0, Action::Unmortgage(39)).unwrap();
    assert_eq!(g.players[0].cash, 1700 - 220, "plus 10% to lift");
}

#[test]
fn net_worth_counts_buildings_at_cost() {
    let mut g = game();
    give(&mut g, 1, &[37, 39]);
    g.props[39].houses = 5;
    assert_eq!(g.net_worth(1), 1500 + 350 + 400 + 5 * 200);
}

#[test]
fn bankruptcy_to_a_player_hands_everything_over() {
    let mut g = game();
    give(&mut g, 1, &[1, 3, 5, 12]);
    g.props[1].houses = 2;
    g.props[3].houses = 2;
    g.houses -= 4;
    g.props[5].mortgaged = true;
    g.players[1].cash = 10;
    g.players[1].cards.push(DeckKind::Chance);
    give(&mut g, 2, &[37, 39]);
    g.props[39].houses = 5;
    g.hotels -= 1;
    set_turn(&mut g, 1);
    g.players[1].pos = 35;
    g.resolve_roll(1, 1, 3);
    assert!(matches!(g.phase, Phase::Debt(_)));
    assert_eq!(g.apply(1, Action::Bankrupt), Ok(()));
    assert!(g.players[1].bankrupt);
    // Creditor: 1500 + 10 cash + 4 houses sold at half (100) - 10% interest
    // on the mortgaged railroad (10).
    assert_eq!(g.players[2].cash, 1500 + 10 + 100 - 10);
    for pos in [1, 3, 5, 12] {
        assert_eq!(g.props[pos].owner, Some(2));
        assert_eq!(g.props[pos].houses, 0);
    }
    assert!(g.props[5].mortgaged, "mortgages stay with the property");
    assert_eq!(g.players[2].cards, vec![DeckKind::Chance]);
    assert_eq!(g.houses, 32, "buildings went back to the bank");
    assert_eq!(g.current(), g.order[(g.order.iter().position(|&q| q == 1).unwrap() + 1) % 4]);
}

#[test]
fn bankruptcy_to_the_bank_returns_everything() {
    let mut g = game();
    give(&mut g, 3, &[6, 8, 9]);
    g.props[6].mortgaged = true;
    g.players[3].cash = 100;
    g.players[3].cards.push(DeckKind::Chest);
    g.chest.cards.retain(|&c| c != 4);
    let chest_cards = g.chest.cards.len();
    set_turn(&mut g, 3);
    g.players[3].pos = 1;
    g.resolve_roll(3, 1, 2); // Income Tax, 200
    assert!(matches!(g.phase, Phase::Debt(_)));
    assert!(g.apply(3, Action::Bankrupt).is_err(), "it can still mortgage");
    while let Some(a) = g.liquidation_step(3) {
        g.apply(3, a).unwrap();
    }
    g.players[3].cash = 50;
    g.apply(3, Action::Bankrupt).unwrap();
    for pos in [6, 8, 9] {
        assert_eq!(g.props[pos], Prop::default());
    }
    assert_eq!(g.chest.cards.len(), chest_cards + 1);
    assert!(g.players[3].bankrupt);
}

#[test]
fn the_match_ends_when_the_human_goes_bankrupt() {
    let mut g = game();
    g.rules.double_free = false;
    give(&mut g, 1, &[39]);
    g.props[39].houses = 5;
    g.players[0].cash = 100;
    set_turn(&mut g, 0);
    g.players[0].pos = 37;
    g.resolve_roll(0, 1, 1);
    assert!(matches!(g.phase, Phase::Debt(_)));
    g.apply(0, Action::Bankrupt).unwrap();
    assert!(g.is_over());
    assert_eq!(g.winner, None);
}

#[test]
fn three_doubles_go_to_jail() {
    let mut g = game();
    set_turn(&mut g, 1);
    g.players[1].pos = 10;
    g.resolve_roll(1, 1, 1);
    assert_eq!(g.players[1].pos, 12);
    g.queue.clear();
    g.phase = Phase::PostRoll;
    g.apply(1, Action::EndTurn).unwrap();
    assert_eq!(g.phase, Phase::PreRoll, "doubles roll again");
    assert_eq!(g.current(), 1);
    g.resolve_roll(1, 2, 2);
    g.queue.clear();
    g.phase = Phase::PostRoll;
    g.apply(1, Action::EndTurn).unwrap();
    let before = g.players[1].pos;
    g.resolve_roll(1, 3, 3);
    assert!(g.players[1].in_jail);
    assert_eq!(g.players[1].pos, JAIL);
    assert_ne!(before, JAIL);
    assert_eq!(g.phase, Phase::PostRoll);
    g.apply(1, Action::EndTurn).unwrap();
    assert_ne!(g.current(), 1, "going to jail ends the turn");
}

#[test]
fn jail_options() {
    let mut g = game();
    set_turn(&mut g, 2);
    g.players[2].pos = 25;
    g.resolve_roll(2, 2, 3);
    assert!(g.players[2].in_jail, "the Go To Jail space");
    assert_eq!(g.players[2].cash, 1500, "no salary on the way");

    // Paying 50 lets you roll normally.
    set_turn(&mut g, 2);
    g.apply(2, Action::PayJail).unwrap();
    assert!(!g.players[2].in_jail);
    assert_eq!(g.players[2].cash, 1450);

    // A card works too and goes back under its deck.
    g.players[2].in_jail = true;
    g.players[2].cards.push(DeckKind::Chance);
    g.chance.cards.retain(|&c| c != 8);
    g.apply(2, Action::UseJailCard).unwrap();
    assert!(!g.players[2].in_jail);
    assert_eq!(*g.chance.cards.last().unwrap(), 8);

    // Doubles get you out and move you, but no extra roll.
    g.players[2].in_jail = true;
    g.players[2].pos = JAIL;
    g.resolve_roll(2, 4, 4);
    assert!(!g.players[2].in_jail);
    assert_eq!(g.players[2].pos, 18);
    assert_eq!(g.doubles, 0);

    // Two misses keep you in; the third costs 50 and you move anyway.
    g.players[2].in_jail = true;
    g.players[2].pos = JAIL;
    let cash = g.players[2].cash;
    for attempt in 1..=2 {
        set_turn(&mut g, 2);
        g.resolve_roll(2, 1, 2);
        assert!(g.players[2].in_jail);
        assert_eq!(g.players[2].jail_attempts, attempt);
        assert_eq!(g.players[2].pos, JAIL);
    }
    set_turn(&mut g, 2);
    g.resolve_roll(2, 1, 5);
    assert!(!g.players[2].in_jail);
    assert_eq!(g.players[2].pos, 16);
    assert_eq!(g.players[2].cash, cash - 50);
}

#[test]
fn go_salary_and_bonus() {
    let mut g = game();
    set_turn(&mut g, 1);
    g.players[1].pos = 36;
    g.resolve_roll(1, 1, 4); // passes GO onto 1
    assert_eq!(g.players[1].cash, 1700);
    assert!(matches!(g.phase, Phase::Buy { pos: 1 }));

    let mut g = game();
    g.rules.go_bonus = true;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 5); // lands exactly on GO
    assert_eq!(g.players[1].cash, 1900);
}

#[test]
fn free_parking_pot() {
    let mut g = game();
    set_turn(&mut g, 1);
    g.players[1].pos = 2;
    g.resolve_roll(1, 1, 1); // Income tax 200
    assert_eq!(g.pot, 200);
    set_turn(&mut g, 2);
    g.players[2].pos = 15;
    g.resolve_roll(2, 2, 3);
    assert_eq!(g.players[2].cash, 1700);
    assert_eq!(g.pot, 0);

    let mut g = game();
    g.rules.free_parking = false;
    set_turn(&mut g, 1);
    g.players[1].pos = 2;
    g.resolve_roll(1, 1, 1);
    assert_eq!(g.pot, 0);
}

#[test]
fn tokens_reroll_and_skip() {
    let mut g = game();
    g.tokens.tokens = 2;
    set_turn(&mut g, 0);
    g.players[0].pos = 10;
    g.resolve_roll(0, 2, 3); // Pennsylvania Railroad
    assert_eq!(g.phase, Phase::Buy { pos: 15 }, "an ordinary throw, nothing in between");
    assert!(g.apply(0, Action::Reroll).is_err(), "not before the landing is settled");
    g.apply(0, Action::Decline).unwrap();
    let Phase::Auction(_) = g.phase else { panic!() };
    for _ in 0..4 {
        let who = g.actor().unwrap();
        g.apply(who, Action::Pass).unwrap();
    }
    assert!(g.reroll_possible(0));
    g.apply(0, Action::Reroll).unwrap();
    assert_eq!(g.tokens.tokens, 1);
    assert!(g.apply(0, Action::Reroll).is_err(), "one token per turn");

    // One token per turn: the tax can't be skipped in the same turn.
    let mut g = game();
    g.tokens.tokens = 2;
    g.tokens.used_turn = Some(g.turn_no);
    set_turn(&mut g, 0);
    g.players[0].pos = 1;
    g.resolve_roll(0, 1, 2);
    assert_eq!(g.players[0].cash, 1300);

    // A skipped tax is cancelled and doesn't feed the pot.
    let mut g = game();
    g.tokens.tokens = 1;
    set_turn(&mut g, 0);
    g.players[0].pos = 1;
    g.resolve_roll(0, 1, 2);
    assert!(matches!(g.phase, Phase::Pay(_)));
    g.apply(0, Action::SkipPayment).unwrap();
    assert_eq!(g.players[0].cash, 1500);
    assert_eq!(g.pot, 0);
    assert_eq!(g.tokens.ran_out_at, Some(g.human_turns));
}

#[test]
fn wait_offered_only_the_turn_after_running_out() {
    let mut g = game();
    g.tokens.tokens = 1;
    g.human_turns = 4;
    g.turn_no = 9;
    g.spend_token();
    assert_eq!(g.tokens.ran_out_at, Some(4));
    assert!(!g.wait_eligible(), "not in the turn you ran out");
    g.turn_no = 10;
    g.human_turns = 5;
    assert!(g.wait_eligible());
    g.tokens.wait_used = true;
    assert!(!g.wait_eligible(), "once per match");
    g.tokens.wait_used = false;
    g.human_turns = 6;
    assert!(!g.wait_eligible(), "only that next turn");
}

#[test]
fn trades_validate_and_charge_interest() {
    let mut g = game();
    give(&mut g, 0, &[6]);
    give(&mut g, 1, &[8, 9]);
    g.props[9].mortgaged = true;
    set_turn(&mut g, 0);
    let mut t = Trade::new(0, 1);
    t.give = vec![6];
    t.get = vec![9];
    t.give_cash = 20;
    g.apply(0, Action::Propose(t.clone(), false)).unwrap();
    assert_eq!(g.actor(), Some(1));
    g.apply(1, Action::Accept).unwrap();
    assert_eq!(g.props[9].owner, Some(0));
    assert_eq!(g.props[6].owner, Some(1));
    assert_eq!(g.players[0].cash, 1500 - 20 - 6, "10% interest on the mortgage");
    assert_eq!(g.players[1].cash, 1520);

    // Sets with buildings can't be traded.
    give(&mut g, 2, &[1, 3]);
    g.props[1].houses = 1;
    let mut t = Trade::new(0, 2);
    t.get = vec![3];
    t.give_cash = 100;
    assert!(t.validate(&g).is_err());
}

#[test]
fn forced_trade_ratio() {
    let mut g = game();
    give(&mut g, 1, &[39]);
    set_turn(&mut g, 0);
    let mut t = Trade::new(0, 1);
    t.get = vec![39];
    t.give_cash = 266;
    assert!(!t.forced_allowed(), "400 > 1.5 x 266");
    assert!(g.apply(0, Action::Propose(t.clone(), true)).is_err());
    t.give_cash = 267;
    g.apply(0, Action::Propose(t, true)).unwrap();
    assert_eq!(g.props[39].owner, Some(0));
    assert!(g.forced_used);
    assert!(g.pending_trade.is_none(), "no answer needed");
}

#[test]
fn counter_offers_have_a_limit() {
    let mut g = game();
    give(&mut g, 0, &[6]);
    give(&mut g, 1, &[8]);
    set_turn(&mut g, 0);
    let mut t = Trade::new(0, 1);
    t.give = vec![6];
    t.get = vec![8];
    g.apply(0, Action::Propose(t.clone(), false)).unwrap();
    let mut c = t.reversed();
    c.get_cash = 50;
    g.apply(1, Action::Counter(c.clone())).unwrap();
    assert_eq!(g.actor(), Some(0));
    let mut c2 = c.reversed();
    c2.give_cash = 20;
    g.apply(0, Action::Counter(c2.clone())).unwrap();
    // Back and forth until the limit, then only yes or no.
    let mut last = c2.clone();
    for depth in 3..=config::MAX_TRADE_DEPTH {
        let who = g.actor().unwrap();
        let mut next = last.reversed();
        next.give_cash = 10 * depth as i64;
        next.get_cash = 0;
        g.apply(who, Action::Counter(next.clone())).unwrap();
        last = next;
    }
    let who = g.actor().unwrap();
    assert!(g.apply(who, Action::Counter(last.reversed())).is_err(), "no counters past the limit");
    g.apply(who, Action::Reject).unwrap();
    assert!(g.pending_trade.is_none());
    assert!(g.recently_rejected(&last, 5));
}

#[test]
fn auctions() {
    let mut g = game();
    g.rules.auctions = true;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 2); // Park Place
    g.apply(1, Action::Decline).unwrap();
    let Phase::Auction(a) = &g.phase else { panic!() };
    assert_eq!(a.bidders.len(), 4, "everyone bids, the decliner too");
    let first = a.bidders[0];
    g.apply(first, Action::Bid(100)).unwrap();
    for _ in 0..3 {
        let who = g.actor().unwrap();
        g.apply(who, Action::Pass).unwrap();
    }
    assert_eq!(g.props[37].owner, Some(first));
    assert_eq!(g.players[first as usize].cash, 1500 - 100);
    assert_eq!(g.phase, Phase::PostRoll);

    // Nobody bids: it stays with the bank.
    let mut g = game();
    g.rules.auctions = true;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 2);
    g.apply(1, Action::Decline).unwrap();
    for _ in 0..4 {
        let who = g.actor().unwrap();
        g.apply(who, Action::Pass).unwrap();
    }
    assert_eq!(g.props[37].owner, None);
}

#[test]
fn no_auctions_rule_keeps_it_with_the_bank() {
    let mut g = game();
    g.rules.auctions = false;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 2);
    g.apply(1, Action::Decline).unwrap();
    assert_eq!(g.props[37].owner, None);
    assert_eq!(g.phase, Phase::PostRoll);
}

#[test]
fn birthday_can_put_another_player_in_debt() {
    let mut g = game();
    g.players[2].cash = 4;
    give(&mut g, 2, &[1]);
    set_turn(&mut g, 1);
    g.chest.cards.retain(|&c| c != 8);
    g.chest.cards.insert(0, 8);
    g.players[1].pos = 0;
    g.resolve_roll(1, 1, 1); // Community Chest at 2
    assert_eq!(g.actor(), Some(2), "the broke player decides, mid-turn");
    assert!(matches!(g.phase, Phase::Debt(_)));
    g.apply(2, Action::Mortgage(1)).unwrap();
    g.apply(2, Action::Pay).unwrap();
    assert_eq!(g.players[1].cash, 1500 + 30);
    assert_eq!(g.actor(), Some(1));
}

#[test]
fn rolloff_orders_everyone() {
    for seed in 0..50 {
        let g = Game::new(
            seed,
            vec![None, Some(BotKind::Easy), Some(BotKind::Easy), Some(BotKind::Easy)],
            Rules::default(),
            vec![1500; 4],
        );
        let mut o = g.order.clone();
        o.sort();
        assert_eq!(o, vec![0, 1, 2, 3]);
        let first = &g.rolloff[0];
        let best = first.iter().map(|r| r.1 + r.2).max().unwrap();
        let winner = first.iter().find(|r| r.0 == g.order[0]).unwrap();
        assert!(
            winner.1 + winner.2 == best,
            "the first player rolled highest in the first round"
        );
    }
}

#[test]
fn no_rent_or_buying_on_a_doubles_landing() {
    let mut g = game();
    assert!(g.rules.double_free && g.rules.auctions, "the defaults");
    give(&mut g, 2, &[8]);
    set_turn(&mut g, 1);
    g.players[1].pos = 4;
    g.resolve_roll(1, 2, 2); // doubles onto Vermont, owned by 2
    assert_eq!(g.players[1].cash, 1500, "no rent on the doubles landing");
    assert_eq!(g.phase, Phase::PostRoll);
    g.apply(1, Action::EndTurn).unwrap();
    assert_eq!(g.phase, Phase::PreRoll, "still rolls again");
    g.resolve_roll(1, 1, 2); // onto Jail/visiting? 8 + 3 = 11: unowned
    assert!(matches!(g.phase, Phase::Buy { pos: 11 }), "a normal throw can buy");

    // Unowned on doubles: no buying, no auction.
    let mut g = game();
    set_turn(&mut g, 1);
    g.players[1].pos = 1;
    g.resolve_roll(1, 1, 1); // 3: Baltic, unowned
    assert_eq!(g.props[3].owner, None);
    assert_eq!(g.phase, Phase::PostRoll);

    // A second doubles is free too; the plain throw after it pays.
    let mut g = game();
    give(&mut g, 2, &[6, 8, 9]);
    set_turn(&mut g, 1);
    g.players[1].pos = 2;
    g.resolve_roll(1, 2, 2); // 6
    g.apply(1, Action::EndTurn).unwrap();
    g.resolve_roll(1, 1, 1); // 8
    assert_eq!(g.players[1].cash, 1500);
    g.apply(1, Action::EndTurn).unwrap();
    g.resolve_roll(1, 0, 1); // 9, not doubles
    assert_eq!(g.players[1].cash, 1500 - 16, "pays the doubled bare rent");

    // Taxes are still due, and with the rule off rent is too.
    let mut g = game();
    set_turn(&mut g, 1);
    g.players[1].pos = 2;
    g.resolve_roll(1, 1, 1); // Income Tax
    assert_eq!(g.players[1].cash, 1300);
    let mut g = game();
    g.rules.double_free = false;
    give(&mut g, 2, &[8]);
    set_turn(&mut g, 1);
    g.players[1].pos = 4;
    g.resolve_roll(1, 2, 2);
    assert_eq!(g.players[1].cash, 1500 - 6);
}

#[test]
fn leaving_jail_on_doubles_still_pays() {
    let mut g = game();
    give(&mut g, 2, &[14]);
    set_turn(&mut g, 1);
    g.players[1].in_jail = true;
    g.players[1].pos = JAIL;
    g.resolve_roll(1, 2, 2); // out of jail onto 14, no extra throw
    assert_eq!(g.players[1].cash, 1500 - 12);
}

#[test]
fn going_bankrupt_and_watching() {
    let mut g = game();
    give(&mut g, 1, &[39]);
    g.props[39].houses = 5;
    g.players[0].cash = 100;
    set_turn(&mut g, 0);
    g.players[0].pos = 37;
    g.resolve_roll(0, 1, 1);
    g.queue.clear();
    g.free_landing = false;
    let p = Payment { from: 0, to: Payee::Player(1), amount: 2000, kind: PayKind::Rent, pos: 39 };
    g.queue.push_back(p.clone());
    g.phase = Phase::Debt(p);
    g.apply(0, Action::BankruptWatch).unwrap();
    assert!(!g.is_over(), "the bots play on");
    assert!(g.spectating());
    assert_ne!(g.current(), 0);
    g.stop_spectating();
    assert!(g.is_over());
    assert_eq!(g.winner, None);
}

/// An auction for Park Place started by seat 1, with you (seat 0) to bid.
fn auction_on_your_bid(g: &mut Game) {
    set_turn(g, 1);
    g.phase = Phase::Auction(Auction { pos: 37, high: 0, leader: None, bidders: vec![0, 2, 3, 1], turn: 0 });
}

#[test]
fn mortgaging_and_trading_on_your_bid() {
    let mut g = game();
    give(&mut g, 0, &[1, 3]);
    give(&mut g, 2, &[5]);
    g.players[0].cash = 100;
    auction_on_your_bid(&mut g);
    assert!(g.apply(0, Action::Bid(150)).is_err(), "not the cash for it yet");
    g.apply(0, Action::Mortgage(1)).unwrap();
    assert!(g.apply(0, Action::Unmortgage(1)).is_err(), "mid-auction you only raise cash");
    assert_eq!(g.players[0].cash, 130);
    let mut t = Trade::new(0, 2);
    t.give = vec![3];
    t.get_cash = 60;
    g.apply(0, Action::Propose(t, false)).unwrap();
    assert_eq!(g.actor(), Some(2));
    g.apply(2, Action::Accept).unwrap();
    assert_eq!(g.actor(), Some(0), "back to your bid");
    g.apply(0, Action::Bid(150)).unwrap();
    // The top bidder can't trade away the cash their bid needs.
    let mut t = Trade::new(2, 0);
    t.give = vec![5];
    t.get_cash = 100;
    assert!(g.apply(2, Action::Propose(t.clone(), false)).is_err());
    t.get_cash = 40;
    g.apply(2, Action::Propose(t, false)).unwrap();
    // Nobody else may trade out of turn.
    assert!(!g.can_propose(3));
}

#[test]
fn trading_your_way_out_of_debt() {
    let mut g = game();
    give(&mut g, 0, &[39]);
    set_turn(&mut g, 0);
    g.players[0].cash = 100;
    let p = Payment { from: 0, to: Payee::Player(1), amount: 500, kind: PayKind::Rent, pos: 37 };
    g.queue.push_back(p.clone());
    g.phase = Phase::Debt(p);
    assert!(g.can_propose(0));
    let mut t = Trade::new(0, 3);
    t.give = vec![39];
    t.get_cash = 450;
    g.apply(0, Action::Propose(t, false)).unwrap();
    g.apply(3, Action::Accept).unwrap();
    g.apply(0, Action::Pay).unwrap();
    assert_eq!(g.players[0].cash, 50);
    assert_eq!(g.phase, Phase::PostRoll);
}

#[test]
fn bots_trade_at_most_twice_per_debt() {
    let mut g = game();
    give(&mut g, 1, &[1, 3, 39]);
    set_turn(&mut g, 1);
    g.players[1].cash = 0;
    let p = Payment { from: 1, to: Payee::Bank, amount: 1000, kind: PayKind::Tax, pos: 4 };
    g.queue.push_back(p.clone());
    g.enter_debt(p);
    for pos in [1u8, 3, 39] {
        let mut t = Trade::new(1, 0);
        t.give = vec![pos];
        t.get_cash = 10;
        let r = g.apply(1, Action::Propose(t, false));
        if pos == 39 {
            assert!(r.is_err(), "a third offer in the same debt");
        } else {
            r.unwrap();
            g.apply(0, Action::Reject).unwrap();
        }
    }
}

#[test]
fn auction_money_to_the_lander() {
    let mut g = game();
    g.rules.auction_to_lander = true;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 2);
    g.apply(1, Action::Decline).unwrap();
    let Phase::Auction(a) = &g.phase else { panic!() };
    let first = a.bidders[0];
    g.apply(first, Action::Bid(120)).unwrap();
    for _ in 0..3 {
        let who = g.actor().unwrap();
        g.apply(who, Action::Pass).unwrap();
    }
    assert_eq!(g.props[37].owner, Some(first));
    assert_eq!(g.players[first as usize].cash, 1500 - 120);
    assert_eq!(g.players[1].cash, 1500 + 120, "the lander gets the bid");

    // When the lander wins it, the money goes to the bank as usual.
    let mut g = game();
    g.rules.auction_to_lander = true;
    set_turn(&mut g, 1);
    g.players[1].pos = 34;
    g.resolve_roll(1, 1, 2);
    g.apply(1, Action::Decline).unwrap();
    for _ in 0..3 {
        let who = g.actor().unwrap();
        g.apply(who, Action::Pass).unwrap();
    }
    g.apply(1, Action::Bid(10)).unwrap();
    assert_eq!(g.props[37].owner, Some(1));
    assert_eq!(g.players[1].cash, 1490);
}

#[test]
fn rolling_again_is_a_normal_throw() {
    fn skip_auction(g: &mut Game) {
        g.apply(0, Action::Decline).unwrap();
        while matches!(g.phase, Phase::Auction(_)) {
            let who = g.actor().unwrap();
            g.apply(who, Action::Pass).unwrap();
        }
    }
    // Two doubles, a plain throw, then a token throw that's doubles: jail.
    let mut g = game();
    g.tokens.tokens = 1;
    g.rules.double_free = false;
    set_turn(&mut g, 0);
    g.players[0].pos = 3;
    g.resolve_roll(0, 1, 1); // Reading Railroad
    skip_auction(&mut g);
    assert!(!g.reroll_possible(0), "doubles roll again for free");
    g.apply(0, Action::EndTurn).unwrap();
    assert_eq!(g.phase, Phase::PreRoll);
    g.resolve_roll(0, 2, 2); // Connecticut Avenue
    skip_auction(&mut g);
    g.apply(0, Action::EndTurn).unwrap();
    g.resolve_roll(0, 1, 2); // Electric Company
    skip_auction(&mut g);
    assert!(g.reroll_possible(0));
    // What Reroll does, with the dice under test.
    g.spend_token();
    g.resolve_roll(0, 3, 3);
    assert!(g.players[0].in_jail, "the third doubles of the turn");

    // A plain token throw lands normally and you may buy, even with the
    // no-rent-on-doubles rule on.
    let mut g = game();
    set_turn(&mut g, 0);
    g.players[0].pos = 10;
    g.phase = Phase::PostRoll;
    g.tokens.tokens = 1;
    assert!(g.rules.double_free);
    assert!(g.reroll_possible(0));
    g.spend_token();
    g.resolve_roll(0, 2, 3);
    assert_eq!(g.phase, Phase::Buy { pos: 15 });
}

#[test]
fn the_round_limit_ends_the_match_with_the_richest_winning() {
    let mut g = game();
    g.rules.round_limit = Some(2);
    g.players[2].cash = 9000;
    g.turn_idx = g.order.iter().position(|&p| p == HUMAN).unwrap();
    g.human_turns = 2;
    // Hand the turn round until it would be yours again.
    let n = g.order.len();
    for _ in 0..n {
        g.next_turn();
    }
    assert_eq!(g.phase, Phase::GameOver);
    assert_eq!(g.winner, Some(2));
}

#[test]
fn last_in_line_keeps_you_from_buying_until_the_last_player_passes_go() {
    let mut g = game();
    g.rules.last_in_line = true;
    let last = *g.order.last().unwrap();
    assert!(last != HUMAN, "seed choice: someone else is last");
    assert_eq!(g.waiting_for(HUMAN), Some(last));
    assert_eq!(g.waiting_for(last), None, "the bots can always buy");
    set_turn(&mut g, HUMAN);
    g.players[0].pos = 10;
    g.resolve_roll(0, 2, 3); // Pennsylvania Railroad
    assert_eq!(g.props[15].owner, None);
    assert_ne!(g.phase, Phase::Buy { pos: 15 }, "it stays with the bank");
    g.passed_go[last as usize] = true;
    assert_eq!(g.waiting_for(HUMAN), None);
}

#[test]
fn the_bot_property_cap_never_blocks_raising_money_for_a_debt() {
    let mut g = game();
    set_turn(&mut g, 1);
    g.props[39].owner = Some(1);
    g.props[37].owner = Some(1);
    g.manage_count = config::BOT_MANAGE_CAP;
    g.phase = Phase::PostRoll;
    assert!(g.apply(1, Action::Mortgage(39)).is_err(), "the cap still holds otherwise");
    g.players[1].cash = 0;
    let p = Payment { from: 1, to: Payee::Bank, amount: 200, kind: PayKind::Tax, pos: 4 };
    g.queue.push_back(p.clone());
    g.phase = Phase::Debt(p);
    g.apply(1, Action::Mortgage(39)).unwrap();
    assert_eq!(g.players[1].cash, 200);
}

// ---- grudges ----------------------------------------------------------------------

fn grudging() -> Game {
    let mut g = game();
    g.grudges.enabled = true;
    g.record = true;
    for (seat, style) in [(1, Style::Builder), (2, Style::Trader), (3, Style::Hoarder)] {
        g.players[seat].style = style;
    }
    g
}

fn moods(g: &mut Game) -> Vec<(u8, grudge::Mood)> {
    g.drain_events()
        .into_iter()
        .filter_map(|(e, _)| match e {
            Event::Mood { player, mood } => Some((player, mood)),
            _ => None,
        })
        .collect()
}

fn against(g: &Game, bot: u8) -> u32 {
    g.grudges.against.get(bot as usize).copied().unwrap_or(0)
}

#[test]
fn skipping_big_rent_with_a_token_makes_the_owner_wary() {
    for (houses, points) in [(1, 0), (3, 11)] {
        let mut g = grudging();
        give(&mut g, 1, &[37, 39]);
        g.props[39].houses = houses; // $200 or $1,400 rent
        g.tokens.tokens = 1;
        set_turn(&mut g, 0);
        g.players[0].pos = 35;
        g.resolve_roll(0, 1, 3);
        assert!(matches!(g.phase, Phase::Pay(_)));
        g.apply(0, Action::SkipPayment).unwrap();
        assert_eq!(against(&g, 1), points, "4 at $500, +1 per $125 over");
        assert_eq!(g.grudges.infamy, 0, "only the owner minds");
        let expect = if points > 0 { vec![(1, grudge::Mood::Wary)] } else { vec![] };
        assert_eq!(moods(&mut g), expect);
    }
}

#[test]
fn grudges_off_add_nothing_and_change_nobody() {
    let mut g = grudging();
    g.grudges.enabled = false;
    give(&mut g, 1, &[37, 39]);
    g.props[39].houses = 5;
    g.tokens.tokens = 1;
    set_turn(&mut g, 0);
    g.players[0].pos = 35;
    g.resolve_roll(0, 1, 3);
    g.apply(0, Action::SkipPayment).unwrap();
    assert_eq!(against(&g, 1), 0);
    g.grudges.against = vec![0, 99, 0, 0];
    assert_eq!(g.grudges.mood(1), grudge::Mood::Friendly, "kept, but ignored while off");
}

#[test]
fn a_reroll_onto_a_set_blocker_or_dark_blue_counts() {
    // Jade has two oranges; your token re-roll lands on the third.
    let mut g = grudging();
    give(&mut g, 2, &[16, 18]);
    set_turn(&mut g, 0);
    g.players[0].pos = 12;
    g.grudge_rerolled();
    g.resolve_roll(0, 3, 4);
    assert_eq!(g.phase, Phase::Buy { pos: 19 });
    assert_eq!((against(&g, 2), g.grudges.infamy), (7, 1), "8 with Jade, 1 with everyone");

    // An unowned dark blue: everyone minds.
    let mut g = grudging();
    set_turn(&mut g, 0);
    g.players[0].pos = 33;
    g.grudge_rerolled();
    g.resolve_roll(0, 1, 3);
    assert_eq!(g.grudges.infamy, 4);

    // Browns don't count, and neither does a landing without a re-roll.
    let mut g = grudging();
    give(&mut g, 1, &[1]);
    set_turn(&mut g, 0);
    g.players[0].pos = 0;
    g.grudge_rerolled();
    g.resolve_roll(0, 1, 2);
    set_turn(&mut g, 0);
    g.players[0].pos = 33;
    g.resolve_roll(0, 1, 3);
    assert_eq!((against(&g, 1), g.grudges.infamy), (0, 0));
}

#[test]
fn three_rejections_in_a_row_offend() {
    let mut g = grudging();
    give(&mut g, 1, &[6]);
    let offer = || {
        let mut t = Trade::new(1, 0);
        t.give = vec![6];
        t.get_cash = 100;
        TradeOffer { trade: t, depth: 0 }
    };
    for _ in 0..2 {
        g.pending_trade = Some(offer());
        g.apply(0, Action::Reject).unwrap();
    }
    // Taking one resets the count.
    g.pending_trade = Some(offer());
    g.apply(0, Action::Accept).unwrap();
    give(&mut g, 1, &[6]);
    g.players[0].cash = 1500;
    for _ in 0..3 {
        g.pending_trade = Some(offer());
        g.apply(0, Action::Reject).unwrap();
    }
    assert_eq!(against(&g, 1), 6);
}

#[test]
fn a_forced_trade_makes_a_lasting_enemy_and_a_trader_gossips() {
    let mut g = grudging();
    give(&mut g, 2, &[39]);
    set_turn(&mut g, 0);
    let mut t = Trade::new(0, 2);
    t.get = vec![39];
    t.give_cash = 300;
    g.apply(0, Action::Propose(t, true)).unwrap();
    assert_eq!(against(&g, 2), 15);
    assert_eq!(g.grudges.mood(2), grudge::Mood::Wary);
    // Jade is Wary now, so the next lot gets around.
    g.add_grudge(Some(2), grudge::Foul::RejectStreak);
    assert_eq!(g.grudges.infamy, 3);
    assert_eq!(g.grudges.mood(1), grudge::Mood::Friendly);
}

#[test]
fn infamy_turns_everyone_hostile_at_once() {
    let mut g = grudging();
    g.drain_events();
    for _ in 0..10 {
        g.add_grudge(None, grudge::Foul::Advisor);
    }
    assert!(g.grudges.hated());
    for bot in 1..=3 {
        assert_eq!(g.grudges.mood(bot), grudge::Mood::Hostile);
    }
    let said = moods(&mut g);
    assert_eq!(said.iter().filter(|m| m.1 == grudge::Mood::Hostile).count(), 3, "{said:?}");
}
