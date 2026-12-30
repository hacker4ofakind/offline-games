//! Headless walkthrough of every screen, rendered to text so layouts and
//! flows can be checked without a real terminal. Never touches the real save.
//! `SNAPSHOT_OUT=out.txt cargo test snapshots -- --ignored`

use super::*;
use crate::game::{Difficulty, Match, Side};
use arcade::LevelUp;
use arcade::pomodoro::Pomodoro;
use arcade::testing::{self, press as key, run_for, run_until};
use crossterm::event::{KeyCode, KeyModifiers};

const SIZE: (u16, u16) = <Yahtzee as arcade::Game>::INFO.min_size;

fn dump(app: &mut App, name: &str, out: &mut String) {
    testing::dump(app, name, out, SIZE);
}

fn m(app: &App) -> &Match {
    app.s.save.current_match.as_ref().unwrap()
}

/// The longest line of each kind.
fn recap() -> Vec<(String, String)> {
    use crate::recap::{Recap, TurnNote};
    use crate::scoring::Category::*;
    let turn = |round, cat, points, gain, cost, better| TurnNote { round, cat, points, gain, cost, better };
    Recap {
        turns: vec![
            turn(10, SmallStraight, 30, -2.0, 16.4, Some(BigStraight)),
            turn(12, SmallStraight, 30, 14.0, 0.0, None),
        ],
        gaps: vec![(10, -4), (11, -20), (12, 10), (13, 39)],
        extra_rolls: 3,
        extra_gain: 17.2,
        ..Default::default()
    }
    .lines()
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
    save.profile.double_xp_start = Some(wall - 5 * 60_000);
    save.profile.double_xp_until = Some(wall + 15 * 60_000);
    let pomodoro = Pomodoro { play_elapsed_ms: 23 * 60_000 + 12_000, last_seen: wall, ..Default::default() };
    save.settings.set_bot_speed(crate::save::BotSpeed::Fast);
    save.settings.audio.muted = true;
    let mut app = App::with_save(save, pomodoro);
    run_for(&mut app, 400);
    dump(&mut app, "menu", &mut out);

    // Ctrl+C does nothing.
    app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(!app.quit);

    start_match(&mut app, Difficulty::Hard);
    run_for(&mut app, 400);
    dump(&mut app, "game start", &mut out);

    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 150);
    dump(&mut app, "rolling", &mut out);
    run_for(&mut app, 2200);
    dump(&mut app, "rolled", &mut out);
    key(&mut app, KeyCode::Char('1'));
    key(&mut app, KeyCode::Char('3'));
    run_for(&mut app, 120);
    dump(&mut app, "hold animation midway", &mut out);
    run_for(&mut app, 500);
    key(&mut app, KeyCode::Right);
    key(&mut app, KeyCode::Down);
    dump(&mut app, "held + cursor moved", &mut out);

    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 2200);
    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 2200);
    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 100);
    dump(&mut app, "no rolls left (space pressed)", &mut out);
    key(&mut app, KeyCode::Char('t'));
    run_for(&mut app, 100);
    dump(&mut app, "token used", &mut out);
    assert_eq!(app.s.save.profile.tokens, 41);
    assert_eq!(m(&app).max_rolls, 4);
    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 2200);
    dump(&mut app, "4th roll", &mut out);

    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 300);
    dump(&mut app, "scored", &mut out);
    assert_eq!(m(&app).turn, Side::Bot);
    run_for(&mut app, 1800);
    dump(&mut app, "bot turn", &mut out);
    run_until(&mut app, 20_000, |a| m(a).turn == Side::Player);
    run_for(&mut app, 600);
    dump(&mut app, "after bot turn", &mut out);

    key(&mut app, KeyCode::Esc);
    run_for(&mut app, 50);
    dump(&mut app, "pause", &mut out);
    key(&mut app, KeyCode::Esc);

    // The 5-minute wait block, 1 minute in.
    {
        let mm = app.s.save.current_match.as_mut().unwrap();
        mm.wait_used = true;
        mm.wait_started_at = Some(config::now_ms() - 61_000);
    }
    run_for(&mut app, 50);
    key(&mut app, KeyCode::Esc);
    run_for(&mut app, 50);
    dump(&mut app, "waiting for token (Esc ignored)", &mut out);
    app.s.save.current_match.as_mut().unwrap().wait_started_at = Some(config::now_ms() - config::wait_token_ms());
    run_for(&mut app, 100);
    assert!(m(&app).wait_started_at.is_none());
    assert_eq!(m(&app).max_rolls, 4);
    dump(&mut app, "wait finished", &mut out);

    // Play time runs out between turns: extension offered, declined -> break.
    app.s.pomodoro.play_elapsed_ms = app.s.pomodoro.play_limit_ms;
    run_for(&mut app, 300);
    dump(&mut app, "extend session modal", &mut out);
    key(&mut app, KeyCode::Char('n'));
    run_for(&mut app, 250);
    dump(&mut app, "closing for break", &mut out);
    run_for(&mut app, 900);
    dump(&mut app, "break menu", &mut out);
    assert!(app.s.on_break());
    assert!(app.s.save.current_match.is_some(), "game kept for later");
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 100);
    assert!(matches!(app.screen, Screen::Menu(_)), "only quit works on break");
    app.s.pomodoro.break_started_at -= config::break_ms();
    run_for(&mut app, 400);
    dump(&mut app, "break over", &mut out);
    assert!(!app.s.on_break());

    app.go(Screen::Difficulty(DifficultyScreen::new(&app.s)));
    run_for(&mut app, 400);
    dump(&mut app, "difficulty", &mut out);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 300);
    dump(&mut app, "abandon modal", &mut out);
    key(&mut app, KeyCode::Esc);

    app.go(Screen::Shop(ShopScreen::new(&app.s)));
    run_for(&mut app, 400);
    dump(&mut app, "shop", &mut out);
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 150);
    dump(&mut app, "shop: can't afford (shake)", &mut out);
    key(&mut app, KeyCode::Up);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 300);
    dump(&mut app, "buy modal", &mut out);
    key(&mut app, KeyCode::Char('y'));
    run_for(&mut app, 300);
    assert_eq!(app.s.save.profile.tokens, 11);

    app.go(Screen::Stats(StatsScreen::new(&app.s)));
    run_for(&mut app, 800);
    dump(&mut app, "stats", &mut out);
    app.go(Screen::Help(HelpScreen::new(&app.s)));
    run_for(&mut app, 400);
    dump(&mut app, "help", &mut out);

    // Finish a match for real: only one box left for each side.
    let mut mm = Match::new(Difficulty::Easy);
    for side in 0..2 {
        for c in 0..12 {
            mm.cards[side].scores[c] = Some([3, 6, 9, 12, 15, 18, 20, 0, 25, 30, 0, 0, 0][c]);
        }
    }
    mm.round = 13;
    app.s.save.current_match = Some(mm);
    app.go(Screen::Game(GameScreen::new(&app.s)));
    run_for(&mut app, 300);
    key(&mut app, KeyCode::Char(' '));
    run_for(&mut app, 2200);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    run_for(&mut app, 400);
    run_until(&mut app, 20_000, |a| matches!(a.screen, Screen::Results(_)));
    dump(&mut app, "results start", &mut out);
    assert!(app.s.save.current_match.is_none());
    run_for(&mut app, 6_000);
    dump(&mut app, "results end", &mut out);

    // A win with a level-up, for the XP animation.
    let reward = MatchReward {
        difficulty: Difficulty::Hard,
        player: 251,
        bot: 212,
        base_xp: 139,
        doubled: true,
        xp: 278,
        start_level: 1,
        start_xp: 60,
        level_ups: vec![LevelUp { level: 2, tokens: 9 }],
        recap: recap(),
        badges: vec![Badge::Elite, Badge::Natural, Badge::Landslide, Badge::HotHand2],
        daily: None,
    };
    app.go(Screen::Results(ResultsScreen::new(reward, &app.s)));
    run_for(&mut app, 4_300);
    dump(&mut app, "win results mid", &mut out);
    run_for(&mut app, 2_000);
    dump(&mut app, "win results end", &mut out);

    badges_and_settings(&mut app, &mut out);
    daily_challenge(&mut app, &mut out);
    testing::write_snapshots(&out);
}

fn badges_and_settings(app: &mut App, out: &mut String) {
    let p = &mut app.s.save.profile;
    for e in &mut p.badges {
        e.seen = true;
    }
    for b in [Badge::Contender, Badge::Elite, Badge::Club, Badge::Overflow, Badge::Purist, Badge::Veteran1] {
        p.award(b, 0);
    }
    p.stats.by_difficulty[2].wins = 31;
    p.stats.yahtzees = 3;
    app.go(Screen::Menu(MenuScreen::new(&app.s)));
    run_for(app, 300);
    dump(app, "menu with new badges", out);
    app.go(Screen::Badges(BadgesScreen::new(&app.s)));
    run_for(app, 500);
    dump(app, "badges: new ones shining", out);
    key(app, KeyCode::Down);
    run_for(app, 1_000);
    dump(app, "badges: a locked feat", out);
    key(app, KeyCode::Down);
    key(app, KeyCode::Down);
    dump(app, "badges: a career tier", out);
    key(app, KeyCode::Esc);
    assert!(app.s.save.profile.badges.iter().all(|e| e.seen));

    app.go(Screen::Settings(SettingsScreen::new(&app.s)));
    run_for(app, 300);
    key(app, KeyCode::Right);
    assert_eq!(app.s.save.settings.bot_speed(), crate::save::BotSpeed::Slow);
    dump(app, "settings", out);
    key(app, KeyCode::Left);
    key(app, KeyCode::Esc);
    assert!(matches!(app.screen, Screen::Menu(_)));
}

fn daily_challenge(app: &mut App, out: &mut String) {
    let regular = Match::new(Difficulty::Medium);
    app.s.save.current_match = Some(regular);
    app.go(Screen::Daily(DailyScreen::new(&app.s)));
    run_for(app, 300);
    dump(app, "daily (new)", out);
    key(app, KeyCode::Enter);
    run_for(app, 300);
    assert!(m(app).daily.is_some() && app.s.save.playing_daily);
    key(app, KeyCode::Char('t'));
    dump(app, "daily: no tokens", out);

    // Each twist on the table. 2 November 2026 was a Monday.
    let monday = 739_922;
    for day in monday..monday + 7 {
        let twist = Twist::of(day);
        app.s.save.current_match = Some(crate::daily::new_match(day, 1));
        app.go(Screen::Game(GameScreen::new(&app.s)));
        key(app, KeyCode::Char(' '));
        run_for(app, 1_300);
        key(app, KeyCode::Right);
        dump(app, &format!("daily twist: {}", twist.name()), out);
    }
    assert_eq!(Twist::of(monday), Twist::BonusRush);

    // The end of an attempt, and back to the daily to retry or complete.
    let today = app.s.save.profile.daily.day;
    let mut last = crate::daily::new_match(today, 1);
    last.rules = Default::default();
    for side in 0..2 {
        for c in 0..13 {
            last.cards[side].scores[c] = Some([3, 6, 9, 12, 15, 18, 20, 0, 25, 30, 0, 0, 20 + 5 * side as u32][c]);
        }
    }
    last.round = 13;
    last.cards[0].scores[12] = None;
    last.cards[1].scores[12] = None;
    app.s.save.current_match = Some(last);
    app.go(Screen::Game(GameScreen::new(&app.s)));
    key(app, KeyCode::Char(' '));
    run_for(app, 1_300);
    while !m(app).is_open(Side::Player, crate::scoring::Category::Any) {
        run_for(app, 10);
    }
    key(app, KeyCode::Enter);
    assert!(run_until(app, 30_000, |a| matches!(a.screen, Screen::Results(_))));
    run_for(app, 4_500);
    dump(app, "results (daily)", out);
    assert_eq!(m(app).difficulty, Difficulty::Medium, "the regular match is back");
    key(app, KeyCode::Enter);
    run_for(app, 300);
    key(app, KeyCode::Char('r'));
    run_for(app, 100);
    dump(app, "daily (a result, try again?)", out);
    let tokens = app.s.save.profile.tokens;
    let pays = app.s.save.profile.daily.result.unwrap();
    key(app, KeyCode::Char('c'));
    run_for(app, 200);
    assert_eq!(app.s.save.profile.tokens, tokens + arcade::daily::Outcome::tokens(&pays) + 1 + won_badge(app));
    dump(app, "daily (completed)", out);
}

/// Winning the first daily also earns Champion I.
fn won_badge(app: &App) -> u64 {
    if app.s.save.profile.has(Badge::Champion1) { config::badge_tokens(Badge::Champion1) } else { 0 }
}
