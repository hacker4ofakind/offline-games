//! Headless walkthrough of every screen, rendered to text so layouts and
//! flows can be checked without a real terminal. Never touches the real save.
//! `SNAPSHOT_OUT=out.txt cargo test snapshots -- --ignored`

use super::*;
use crate::game::board::BoardKind;
use crate::game::cards::DeckKind;
use crate::game::trade::{Trade, TradeOffer};
use crate::game::{Auction, Event, PayKind, Payee, Payment, Phase};
use crate::profile::LevelUp;
use crate::save::BotSpeed;
use crate::screens::game::GameScreen;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};
use std::fmt::Write as _;

fn dump_at(app: &mut App, name: &str, out: &mut String, w: u16, h: u16) {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| app.render(f)).unwrap();
    let buf = term.backend().buffer();
    writeln!(out, "===== {name} ({w}x{h}) {}", "=".repeat(60)).unwrap();
    for y in 0..h {
        let line: String = (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect();
        writeln!(out, "|{}", line.trim_end()).unwrap();
    }
}

fn dump(app: &mut App, name: &str, out: &mut String) {
    dump_at(app, name, out, config::MIN_WIDTH, config::MIN_HEIGHT);
}

fn run_for(app: &mut App, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        app.update();
        std::thread::sleep(Duration::from_millis(8));
    }
    app.update();
}

fn run_until(app: &mut App, max_ms: u64, done: impl Fn(&App) -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(max_ms);
    app.update();
    while Instant::now() < end {
        if done(app) {
            return true;
        }
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    done(app)
}

fn key(app: &mut App, c: KeyCode) {
    app.key(KeyEvent::new(c, KeyModifiers::NONE));
}

fn m(app: &App) -> &Match {
    app.s.save.current_match.as_ref().unwrap()
}

fn mm(app: &mut App) -> &mut Match {
    app.s.save.current_match.as_mut().unwrap()
}

fn gs(app: &App) -> &GameScreen {
    match &app.screen {
        Screen::Game(g) => g,
        _ => panic!("not in a match"),
    }
}

/// Your turn, nothing animating, nobody thinking.
fn your_turn(app: &App) -> bool {
    matches!(app.screen, Screen::Game(_))
        && app.s.save.current_match.as_ref().is_some_and(|m| {
            m.game.current() == HUMAN && m.game.actor() == Some(HUMAN) && m.game.phase == Phase::PreRoll
        })
        && !gs(app).test_busy()
        && m(app).game.events.is_empty()
}

/// Waits for your next turn, turning down anything the bots ask of you on
/// the way (trade offers, auction bids, birthday debts).
fn play_until_your_turn(app: &mut App, max_ms: u64) -> bool {
    let end = Instant::now() + Duration::from_millis(max_ms);
    while Instant::now() < end {
        if your_turn(app) {
            return true;
        }
        if idle(app) && m(app).game.actor() == Some(HUMAN) && m(app).game.current() != HUMAN {
            if m(app).game.pending_trade.is_some() {
                key(app, KeyCode::Char('n'));
            } else {
                match m(app).game.phase.clone() {
                    Phase::Auction(_) => key(app, KeyCode::Char('n')),
                    Phase::Debt(_) => {
                        key(app, KeyCode::Char('a'));
                        key(app, KeyCode::Char(' '));
                        key(app, KeyCode::Char('b'));
                        key(app, KeyCode::Char('b'));
                    }
                    _ => key(app, KeyCode::Char(' ')),
                }
            }
        }
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    your_turn(app)
}

fn idle(app: &App) -> bool {
    matches!(app.screen, Screen::Game(_))
        && !gs(app).test_busy()
        && !gs(app).test_bot_thinking()
        && m(app).game.events.is_empty()
}

/// Pushes a display-only event, as if the engine had just emitted it.
fn inject(app: &mut App, e: Event) {
    let g = &mut mm(app).game;
    let v = g.view();
    g.events.push((e, v));
}

#[test]
#[ignore]
fn snapshots() {
    let mut out = String::new();
    let wall = config::now_ms();
    let mut save = SaveData::default();
    save.profile.tokens = 42;
    save.profile.level = 3;
    save.profile.xp = 120;
    save.profile.extra_time_items = 1;
    save.profile.head_start_items = 1;
    save.profile.forced_trade_items = 1;
    save.profile.double_xp_start = Some(wall - 5 * 60_000);
    save.profile.double_xp_until = Some(wall + 15 * 60_000);
    save.pomodoro.play_elapsed_ms = 23 * 60_000 + 12_000;
    save.pomodoro.last_seen = wall;
    save.settings.bot_speed = BotSpeed::Instant;
    save.settings.muted = true;
    let mut app = App::with_save(save, false);
    run_for(&mut app, 400);
    dump(&mut app, "menu", &mut out);

    // Ctrl+C does nothing.
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(!app.quit);

    app.go(Screen::Settings(SettingsScreen::new(&app.s)));
    run_for(&mut app, 300);
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Right);
    dump(&mut app, "settings (Mzansi board)", &mut out);
    assert_eq!(app.s.save.settings.board, BoardKind::Mzansi);
    key(&mut app, KeyCode::Right);
    assert_eq!(app.s.save.settings.board, BoardKind::Us);

    app.go(Screen::Shop(ShopScreen::new(&app.s)));
    run_for(&mut app, 400);
    dump(&mut app, "shop", &mut out);
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 300);
    dump(&mut app, "buy a skin", &mut out);
    key(&mut app, KeyCode::Char('y'));
    run_for(&mut app, 200);
    assert_eq!(app.s.save.profile.tokens, 22);
    assert_eq!(app.s.save.profile.skin, Some(0));

    app.go(Screen::Stats(StatsScreen::new(&app.s)));
    run_for(&mut app, 800);
    dump(&mut app, "stats", &mut out);
    app.go(Screen::Help(HelpScreen::new(&app.s)));
    run_for(&mut app, 400);
    dump(&mut app, "help", &mut out);
    for b in [crate::badges::Badge::Rookie, crate::badges::Badge::Hotelier, crate::badges::Badge::Unreal] {
        app.s.save.profile.award(b, 0);
    }
    app.s.save.profile.stats.rent_collected = 6_500;
    app.go(Screen::Menu(MenuScreen::new(&app.s)));
    run_for(&mut app, 300);
    dump(&mut app, "menu with new badges", &mut out);
    app.go(Screen::Badges(crate::screens::badges::BadgesScreen::new(&app.s)));
    run_for(&mut app, 500);
    dump(&mut app, "badges: new ones shining", &mut out);
    for _ in 0..3 {
        key(&mut app, KeyCode::Down);
    }
    run_for(&mut app, 1_200);
    dump(&mut app, "badges: a career tier", &mut out);
    key(&mut app, KeyCode::Esc);
    assert!(app.s.save.profile.badges.iter().all(|e| e.seen));

    // The daily challenge: fresh, then with a finished attempt to complete.
    app.go(Screen::Daily(crate::screens::daily::DailyScreen::new(&app.s)));
    run_for(&mut app, 300);
    dump(&mut app, "daily challenge (new)", &mut out);
    {
        let d = &mut app.s.save.profile.daily;
        d.attempts = 1;
        d.result = Some(crate::daily::DailyResult { place: 2, won: false, net_worth: 3_900, peak: 4_300, bots_peak: 3_600, tokens: 3 });
        d.history.push(crate::daily::DailyRecord { day: d.day - 2, place: 1, won: true, tokens: 9 });
        d.history.push(crate::daily::DailyRecord { day: d.day - 1, place: 3, won: false, tokens: 3 });
        d.last_completed = Some(d.day - 1);
        d.streak = 2;
    }
    key(&mut app, KeyCode::Char('r'));
    run_for(&mut app, 200);
    dump(&mut app, "daily challenge (a result, try again?)", &mut out);
    let tokens = app.s.save.profile.tokens;
    key(&mut app, KeyCode::Char('c'));
    run_for(&mut app, 200);
    assert_eq!(app.s.save.profile.tokens, tokens + 3 + 3);
    dump(&mut app, "daily challenge (completed)", &mut out);
    app.s.save.profile.tokens = tokens;

    // The end of a daily's 20 rounds, on the board.
    let mut dm = crate::daily::new_match(app.s.save.profile.daily.day, 3);
    dm.rolloff_shown = true;
    dm.game.human_turns = 20;
    dm.game.winner = Some(2);
    dm.game.phase = Phase::GameOver;
    app.s.save.daily_match = Some(dm);
    app.s.save.enter_daily();
    app.go(Screen::Game(GameScreen::new(&app.s)));
    run_for(&mut app, 600);
    dump(&mut app, "daily: the rounds are up", &mut out);
    app.s.save.leave_daily();
    app.s.save.daily_match = None;

    // A daily attempt's results screen.
    let mut dm = crate::daily::new_match(app.s.save.profile.daily.day, 2);
    dm.game.winner = Some(2);
    dm.game.human_turns = 20;
    app.s.save.daily_match = Some(dm);
    app.s.save.enter_daily();
    let reward = crate::app::finish_match(&mut app.s).unwrap();
    app.go(Screen::Results(ResultsScreen::new(reward, &app.s)));
    run_for(&mut app, 4_500);
    dump(&mut app, "results (daily)", &mut out);
    app.go(Screen::Menu(MenuScreen::new(&app.s)));
    run_for(&mut app, 200);
    dump(&mut app, "menu with the daily", &mut out);
    app.s.save.profile.tokens -= 3 + 10 + 30;

    app.go(Screen::Setup(SetupScreen::new(&app.s)));
    run_for(&mut app, 400);
    key(&mut app, KeyCode::Left);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Left); // still picks the table
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Char(' ')); // 400 on GO on
    run_for(&mut app, 300);
    dump(&mut app, "match setup", &mut out);
    key(&mut app, KeyCode::Enter);
    assert!(matches!(app.screen, Screen::Game(_)));
    let rules = m(&app).game.rules;
    assert!(rules.auctions && rules.double_free && rules.go_bonus && rules.free_parking);
    assert!(!rules.auction_to_lander);
    assert_eq!(m(&app).game.players[0].cash, 1800, "head start used");
    assert_eq!(app.s.save.profile.head_start_items, 0);

    run_for(&mut app, 350);
    dump(&mut app, "turn order roll-off", &mut out);
    assert!(run_until(&mut app, 15_000, |a| m(a).rolloff_shown));
    run_for(&mut app, 100);
    dump(&mut app, "match start", &mut out);

    assert!(play_until_your_turn(&mut app, 60_000), "bots should reach your turn");
    run_for(&mut app, 300);
    dump(&mut app, "your turn", &mut out);

    // Roll: you move straight away.
    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 150);
    dump(&mut app, "dice tumbling", &mut out);
    assert!(run_until(&mut app, 15_000, |a| idle(a) && m(a).game.actor() == Some(HUMAN)));
    run_for(&mut app, 100);
    dump(&mut app, "landed", &mut out);
    // Deal with whatever we landed on until the turn can end.
    for _ in 0..20 {
        let ph = m(&app).game.phase.clone();
        match ph {
            Phase::Buy { .. } => key(&mut app, KeyCode::Char('n')),
            Phase::Auction(_) => key(&mut app, KeyCode::Char('n')),
            Phase::Pay(_) | Phase::Rolled { .. } => key(&mut app, KeyCode::Char(' ')),
            Phase::Debt(_) => key(&mut app, KeyCode::Char('a')),
            Phase::PostRoll | Phase::PreRoll => break,
            Phase::GameOver => break,
        }
        run_until(&mut app, 15_000, |a| idle(a) && m(a).game.actor() == Some(HUMAN));
    }

    // Spend a token to roll again once the turn would be over.
    if m(&app).game.reroll_possible(HUMAN) {
        run_for(&mut app, 100);
        dump(&mut app, "turn over: roll again with a token", &mut out);
        let tokens = app.s.save.profile.tokens;
        key(&mut app, KeyCode::Char('e'));
        assert_eq!(app.s.save.profile.tokens, tokens - 1);
        run_for(&mut app, 1_000);
        dump(&mut app, "rolling again (moving)", &mut out);
        assert!(run_until(&mut app, 15_000, |a| idle(a) && m(a).game.actor() == Some(HUMAN)));
        for _ in 0..20 {
            let ph = m(&app).game.phase.clone();
            match ph {
                Phase::Buy { .. } | Phase::Auction(_) => key(&mut app, KeyCode::Char('n')),
                Phase::Pay(_) | Phase::Rolled { .. } => key(&mut app, KeyCode::Char(' ')),
                Phase::Debt(_) => key(&mut app, KeyCode::Char('a')),
                Phase::PostRoll | Phase::PreRoll | Phase::GameOver => break,
            }
            run_until(&mut app, 15_000, |a| idle(a) && m(a).game.actor() == Some(HUMAN));
        }
    }

    // Staged scenes on your turn (if the landing ended it, wait for the next).
    if !(m(&app).game.current() == HUMAN && m(&app).game.actor() == Some(HUMAN)) {
        assert!(play_until_your_turn(&mut app, 60_000));
    }

    // Paid advice: each press shows the price, the second one pays.
    app.s.save.profile.tokens += 20;
    run_for(&mut app, 50);
    let tokens = app.s.save.profile.tokens;
    key(&mut app, KeyCode::Char('o'));
    run_for(&mut app, 50);
    dump(&mut app, "odds: asking the price", &mut out);
    assert_eq!(app.s.save.profile.tokens, tokens, "not paid yet");
    key(&mut app, KeyCode::Char('o'));
    run_for(&mut app, 50);
    assert_eq!(app.s.save.profile.tokens, tokens - 2);
    dump(&mut app, "odds overlay", &mut out);
    key(&mut app, KeyCode::Char('o'));
    run_for(&mut app, 50);
    key(&mut app, KeyCode::Char('h'));
    key(&mut app, KeyCode::Char('h'));
    run_for(&mut app, 8_000);
    // Three more tokens, or none if it found no good trade.
    let left = app.s.save.profile.tokens;
    assert!(left == tokens - 5 || left == tokens - 2, "{left} of {tokens}");
    dump(&mut app, "the advisor's answer", &mut out);
    key(&mut app, KeyCode::Char('t'));
    run_for(&mut app, 50);
    key(&mut app, KeyCode::Char('+'));
    key(&mut app, KeyCode::Char('h'));
    run_for(&mut app, 50);
    dump(&mut app, "trade hint: asking the price", &mut out);
    key(&mut app, KeyCode::Char('h'));
    run_for(&mut app, 8_000);
    assert_eq!(app.s.save.profile.tokens, left - 2);
    let Screen::Game(screen) = &app.screen else { panic!("not in the match") };
    assert!(!screen.test_hint_asking(), "the bot never answered the hint");
    dump(&mut app, "trade hint: the answer", &mut out);
    key(&mut app, KeyCode::Esc);
    run_for(&mut app, 50);
    {
        let g = &mut mm(&mut app).game;
        g.phase = Phase::PostRoll;
        g.pending_trade = None;
        g.doubles = 0;
        for &p in &[6u8, 8] {
            g.props[p as usize].owner = Some(HUMAN);
        }
        g.props[9].owner = Some(2);
        for &p in &[16u8, 18, 19] {
            g.props[p as usize].owner = Some(1);
            g.props[p as usize].houses = 3;
        }
        g.props[39].owner = Some(3);
        g.props[37].owner = Some(3);
        g.props[39].houses = 5;
        g.props[5].owner = Some(HUMAN);
        g.props[5].mortgaged = true;
        g.pot = 350;
        g.players[0].cards.push(DeckKind::Chest);
    }
    run_until(&mut app, 10_000, idle);
    run_for(&mut app, 100);
    key(&mut app, KeyCode::Char('p'));
    key(&mut app, KeyCode::Down);
    run_for(&mut app, 200);
    dump(&mut app, "properties", &mut out);
    assert_eq!(gs(&app).test_mode(), "properties");
    key(&mut app, KeyCode::Esc);

    key(&mut app, KeyCode::Char('t'));
    assert_eq!(gs(&app).test_mode(), "trade");
    for c in ['1', '5', '0'] {
        key(&mut app, KeyCode::Char(c));
    }
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Char(' '));
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::PageDown);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Char(' '));
    key(&mut app, KeyCode::Char('f'));
    run_for(&mut app, 200);
    dump(&mut app, "trade editor", &mut out);
    key(&mut app, KeyCode::Esc);

    // A bot offers you a trade.
    {
        let g = &mut mm(&mut app).game;
        let mut t = Trade::new(2, HUMAN);
        t.give = vec![9];
        t.get = vec![5];
        t.give_cash = 50;
        g.pending_trade = Some(TradeOffer { trade: t, depth: 0 });
    }
    run_for(&mut app, 200);
    dump(&mut app, "trade offer to you", &mut out);
    key(&mut app, KeyCode::Char('c'));
    run_for(&mut app, 100);
    dump(&mut app, "counter-offer editor", &mut out);
    key(&mut app, KeyCode::Esc);
    mm(&mut app).game.pending_trade = None;

    // Buying.
    {
        let g = &mut mm(&mut app).game;
        g.players[0].pos = 24;
        g.props[24].owner = None;
        g.phase = Phase::Buy { pos: 24 };
    }
    run_for(&mut app, 200);
    dump(&mut app, "buy prompt", &mut out);

    // Paying rent, with a token to skip it.
    {
        let g = &mut mm(&mut app).game;
        g.players[0].pos = 39;
        let p = Payment { from: HUMAN, to: Payee::Player(3), amount: 2000, kind: PayKind::Rent, pos: 39 };
        g.queue.clear();
        g.queue.push_back(p.clone());
        g.phase = Phase::Pay(p);
        g.tokens.used_turn = None;
    }
    run_for(&mut app, 200);
    dump(&mut app, "pay prompt (skip with a token)", &mut out);
    let tokens = app.s.save.profile.tokens;
    key(&mut app, KeyCode::Char('s'));
    assert_eq!(app.s.save.profile.tokens, tokens - 1);
    assert_eq!(app.s.save.profile.stats.payments_skipped, 1);
    run_until(&mut app, 5_000, idle);

    // In debt.
    {
        let g = &mut mm(&mut app).game;
        let p = Payment { from: HUMAN, to: Payee::Player(3), amount: 1900, kind: PayKind::Rent, pos: 39 };
        g.queue.clear();
        g.queue.push_back(p.clone());
        g.players[0].cash = 120;
        g.phase = Phase::Debt(p);
        g.tokens.used_turn = Some(g.turn_no);
    }
    run_until(&mut app, 5_000, idle);
    dump(&mut app, "debt", &mut out);
    key(&mut app, KeyCode::Char('b'));
    run_for(&mut app, 100);
    dump(&mut app, "bankruptcy choice", &mut out);
    key(&mut app, KeyCode::Esc);
    assert_eq!(gs(&app).test_mode(), "board", "Esc backs out, it doesn't pause");
    assert!(matches!(m(&app).game.phase, Phase::Debt(_)));

    // An auction, your bid.
    {
        let g = &mut mm(&mut app).game;
        g.queue.clear();
        g.players[0].cash = 900;
        g.props[24].owner = None;
        g.phase = Phase::Auction(Auction { pos: 24, high: 120, leader: Some(2), bidders: vec![0, 2, 3], turn: 0 });
    }
    run_until(&mut app, 5_000, idle);
    key(&mut app, KeyCode::Up);
    dump(&mut app, "auction", &mut out);

    // Card flip, a house popping in, a set sweep.
    {
        let g = &mut mm(&mut app).game;
        g.phase = Phase::PostRoll;
    }
    inject(&mut app, Event::Card { player: HUMAN, deck: DeckKind::Chance, card: 0 });
    run_for(&mut app, 260);
    assert!(matches!(gs(&app).test_current(), Some(Event::Card { .. })));
    dump(&mut app, "card flipping", &mut out);
    run_for(&mut app, 900);
    dump(&mut app, "card face up", &mut out);
    run_until(&mut app, 5_000, idle);
    inject(&mut app, Event::GoToJail { player: HUMAN, from: 30, three_doubles: false });
    run_for(&mut app, 700);
    dump(&mut app, "flying to jail", &mut out);
    run_until(&mut app, 5_000, idle);
    {
        let g = &mut mm(&mut app).game;
        g.props[9].owner = Some(HUMAN);
        g.props[6].houses = 1;
    }
    inject(&mut app, Event::SetCompleted { player: HUMAN, group: crate::game::board::Group::LightBlue });
    inject(&mut app, Event::Built { player: HUMAN, pos: 6, level: 1 });
    run_for(&mut app, 450);
    dump(&mut app, "set sweep + house pop", &mut out);
    run_until(&mut app, 5_000, idle);

    // Bigger windows get more room; smaller ones are refused.
    dump_at(&mut app, "match at 200x60", &mut out, 200, 60);
    dump_at(&mut app, "window too small", &mut out, 120, 30);
    app.s.save.settings.board = BoardKind::Mzansi;
    dump(&mut app, "Mzansi board", &mut out);
    app.s.save.settings.board = BoardKind::Uk;
    dump(&mut app, "UK board", &mut out);
    app.s.save.settings.board = BoardKind::Us;

    key(&mut app, KeyCode::Esc);
    run_for(&mut app, 50);
    dump(&mut app, "pause", &mut out);
    key(&mut app, KeyCode::Esc);

    // The 5-minute token wait, 1 minute in: nothing works, not even Esc.
    {
        let mut_m = mm(&mut app);
        mut_m.game.tokens.wait_used = true;
        mut_m.wait_started_at = Some(config::now_ms() - 61_000);
    }
    run_for(&mut app, 50);
    key(&mut app, KeyCode::Esc);
    run_for(&mut app, 50);
    dump(&mut app, "waiting for a token (Esc ignored)", &mut out);
    assert_eq!(gs(&app).test_mode(), "board");
    let tokens = app.s.save.profile.tokens;
    mm(&mut app).wait_started_at = Some(config::now_ms() - config::wait_token_ms());
    run_for(&mut app, 100);
    assert!(m(&app).wait_started_at.is_none());
    assert_eq!(app.s.save.profile.tokens, tokens + 1);

    // A bot's turn at Normal speed; any key fast-forwards it.
    app.s.save.settings.bot_speed = BotSpeed::Normal;
    {
        let g = &mut mm(&mut app).game;
        g.phase = Phase::PostRoll;
        g.doubles = 0;
        g.players[0].in_jail = false;
    }
    run_for(&mut app, 100);
    key(&mut app, KeyCode::Char(' '));
    assert_ne!(m(&app).game.current(), HUMAN);
    run_for(&mut app, 1_700);
    dump(&mut app, "bot turn (normal speed)", &mut out);
    key(&mut app, KeyCode::Char('x'));
    assert!(play_until_your_turn(&mut app, 60_000), "fast-forward to your turn");
    app.s.save.settings.bot_speed = BotSpeed::Instant;

    // Time runs out at the start of your turn: you finish it first.
    app.s.save.pomodoro.play_elapsed_ms = app.s.save.pomodoro.play_limit_ms;
    run_for(&mut app, 300);
    assert!(app.s.modal.is_none(), "you get to play this turn");
    for _ in 0..200 {
        if app.s.modal.is_some() {
            break;
        }
        if idle(&app) && m(&app).game.actor() == Some(HUMAN) {
            let ph = m(&app).game.phase.clone();
            let k = match ph {
                Phase::Buy { .. } | Phase::Auction(_) => KeyCode::Char('n'),
                Phase::Debt(_) => KeyCode::Char('a'),
                _ if m(&app).game.pending_trade.is_some() => KeyCode::Char('n'),
                _ => KeyCode::Char(' '),
            };
            key(&mut app, k);
            if matches!(m(&app).game.phase, Phase::Debt(_)) {
                key(&mut app, KeyCode::Char(' '));
                key(&mut app, KeyCode::Char('b'));
                key(&mut app, KeyCode::Char('b'));
            }
        }
        run_for(&mut app, 150);
    }
    run_until(&mut app, 30_000, |a| a.s.modal.is_some());
    dump(&mut app, "extend session modal (after your turn)", &mut out);
    assert!(app.s.modal.is_some());
    key(&mut app, KeyCode::Char('n'));
    run_for(&mut app, 250);
    dump(&mut app, "closing for the break", &mut out);
    run_for(&mut app, 900);
    dump(&mut app, "break menu", &mut out);
    assert!(app.s.on_break());
    assert!(app.s.save.current_match.is_some(), "match kept for later");
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 100);
    assert!(matches!(app.screen, Screen::Menu(_)), "only quit works on break");
    app.s.save.pomodoro.break_started_at -= config::break_ms();
    run_for(&mut app, 400);
    dump(&mut app, "break over", &mut out);
    assert!(!app.s.on_break());

    // Starting a new match over a saved one asks first.
    app.go(Screen::Setup(SetupScreen::new(&app.s)));
    run_for(&mut app, 300);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 300);
    dump(&mut app, "abandon modal", &mut out);
    key(&mut app, KeyCode::Esc);

    // Win the match for real: everyone else is out.
    app.go(Screen::Game(GameScreen::new(&app.s)));
    {
        let g = &mut mm(&mut app).game;
        for p in 1..4 {
            g.players[p].bankrupt = true;
        }
        g.peak_nw = vec![4000, 2100, 2600, 1900];
        g.phase = Phase::GameOver;
        g.winner = Some(HUMAN);
        g.human_turns = 41;
    }
    run_for(&mut app, 600);
    dump(&mut app, "game over banner", &mut out);
    assert!(run_until(&mut app, 6_000, |a| matches!(a.screen, Screen::Results(_))));
    assert!(app.s.save.current_match.is_none());
    run_for(&mut app, 4_200);
    dump(&mut app, "results (win) mid", &mut out);
    run_for(&mut app, 3_000);
    dump(&mut app, "results (win) end", &mut out);

    let reward = MatchReward {
        advice_used: 2,
        advice_xp: 26,
        advice_tokens: 0,
        badges: vec![crate::badges::Badge::Antisocial, crate::badges::Badge::Logistician, crate::badges::Badge::Landlord2],
        daily: None,
        recap: [
            ("Rent earned", "£640 of £910, most from Park Lane."),
            ("Rent paid", "£1,450 of £2,380, most to Jade."),
            ("Best trade", "round 14, Rose, +£40 face value, completed your orange set."),
            ("Worst trade", "round 31, Jade, -£120 face value."),
            ("Turning point", "round 38, when you lost the lead for good."),
        ]
        .map(|(k, t)| (k.to_string(), t.to_string()))
        .to_vec(),
        difficulty: Difficulty::Hard,
        won: false,
        rounds: 63,
        net_worth: 0,
        bot_peaks: vec![3100, 4200, 2900],
        margin: 0,
        base_xp: 0,
        margin_xp: 0,
        speed_xp: 0,
        doubled: false,
        win_xp: 0,
        bankrupt_xp: 80,
        start_level: 4,
        start_xp: 300,
        level_ups: vec![],
        standings: vec![
            (2, "Jade".into(), 5400, false),
            (3, "Rose".into(), 3100, false),
            (1, "Amber".into(), 0, true),
            (0, "You".into(), 0, true),
        ],
        currency: BoardKind::Uk,
    };
    app.go(Screen::Results(ResultsScreen::new(reward, &app.s)));
    run_for(&mut app, 5_000);
    dump(&mut app, "results (loss)", &mut out);

    // Go bankrupt and watch the bots finish, then stop watching.
    app.start_match(Difficulty::Easy, Rules::default());
    mm(&mut app).rolloff_shown = true;
    assert!(play_until_your_turn(&mut app, 60_000));
    {
        let g = &mut mm(&mut app).game;
        g.props[39].owner = Some(1);
        g.props[39].houses = 5;
        g.players[0].cash = 10;
        let p = Payment { from: HUMAN, to: Payee::Player(1), amount: 2000, kind: PayKind::Rent, pos: 39 };
        g.queue.clear();
        g.queue.push_back(p.clone());
        g.phase = Phase::Debt(p);
        g.tokens.used_turn = Some(g.turn_no);
    }
    run_until(&mut app, 5_000, idle);
    key(&mut app, KeyCode::Char('b'));
    key(&mut app, KeyCode::Char('s'));
    assert!(m(&app).game.spectating());
    run_for(&mut app, 1_500);
    dump(&mut app, "watching after bankruptcy", &mut out);
    key(&mut app, KeyCode::Char('e'));
    assert!(run_until(&mut app, 8_000, |a| matches!(a.screen, Screen::Results(_))));
    run_for(&mut app, 5_000);
    dump(&mut app, "results after watching", &mut out);
    let _ = LevelUp { level: 1, tokens: 0 };

    let path = std::env::var("SNAPSHOT_OUT").unwrap_or_else(|_| "snapshots.txt".into());
    std::fs::write(path, out).unwrap();
}
