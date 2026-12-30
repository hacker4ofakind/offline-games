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
    save.settings.fast_bot = true;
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
    app.s.save.current_match.as_mut().unwrap().wait_started_at =
        Some(config::now_ms() - config::wait_token_ms());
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
    assert!(
        matches!(app.screen, Screen::Menu(_)),
        "only quit works on break"
    );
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
        level_ups: vec![LevelUp {
            level: 2,
            tokens: 9,
        }],
    };
    app.go(Screen::Results(ResultsScreen::new(reward, &app.s)));
    run_for(&mut app, 4_300);
    dump(&mut app, "win results mid", &mut out);
    run_for(&mut app, 2_000);
    dump(&mut app, "win results end", &mut out);

    testing::write_snapshots(&out);
}
