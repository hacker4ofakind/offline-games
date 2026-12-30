use super::*;
use arcade::testing::{dump, press, run_for, screen_text, write_snapshots};
use arcade::{Info, Progress};
use std::sync::atomic::{AtomicU32, Ordering};

/// Stands in for a game: any key quits it.
struct Dummy(bool);

impl Play for Dummy {
    fn title(&self) -> &str {
        "Dummy"
    }
    fn update(&mut self) {}
    fn key(&mut self, _k: KeyEvent) {
        self.0 = true;
    }
    fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();
        put_centered(frame.buffer_mut(), area, 0, "in the dummy", fg(theme::TEXT));
    }
    fn done(&self) -> bool {
        self.0
    }
    fn persist(&mut self) {}
}

static LEVEL: AtomicU32 = AtomicU32::new(1);

fn status() -> CardStatus {
    let level = LEVEL.fetch_add(1, Ordering::Relaxed);
    CardStatus { progress: Progress { level, ..Default::default() }, lines: vec!["No saved game".into()] }
}

const fn card(name: &'static str, min_size: (u16, u16)) -> Card {
    Card {
        info: Info { name, tagline: "for tests", data_dir: "Nowhere", min_size, fills: false, accent: theme::GREEN },
        art: |_, _, _| {},
        status,
        open: |_| Box::new(Dummy(false)),
    }
}

const CARDS: &[Card] = &[
    card("One", (80, 24)),
    card("Two", (200, 60)),
    card("Three", (80, 24)),
    card("Four", (80, 24)),
    card("Five", (80, 24)),
];

/// A launcher that reads and writes nothing.
fn launcher(cards: &'static [Card], pomodoro: Pomodoro, last_game: &str) -> Launcher {
    let settings = Settings { audio: Audio { muted: true, volume: 0.0 }, last_game: last_game.into() };
    let status = cards.iter().map(|_| status()).collect();
    let mut l = Launcher::build(cards, status, settings, None);
    l.pomodoro = pomodoro;
    l
}

fn playing(minutes: u64) -> Pomodoro {
    Pomodoro { play_elapsed_ms: minutes * 60_000, last_seen: tuning::now_ms(), ..Default::default() }
}

#[test]
fn opens_a_game_and_comes_back() {
    let mut l = launcher(CARDS, playing(5), "Three");
    assert_eq!(l.selected, 2, "the last game played is selected");
    press(&mut l, KeyCode::Enter);
    assert_eq!(l.title(), "Dummy");
    assert!(screen_text(&mut l, MIN_SIZE).contains("in the dummy"));
    let before = l.status[2].progress.level;
    press(&mut l, KeyCode::Char('x'));
    l.update();
    assert_eq!(l.title(), NAME);
    assert!(!l.done(), "quitting a game doesn't quit the launcher");
    assert!(l.status[2].progress.level > before, "its card is refreshed");
}

#[test]
fn a_break_blocks_every_game() {
    let mut p = playing(40);
    p.start_break(tuning::now_ms());
    let mut l = launcher(CARDS, p, "");
    run_for(&mut l, 300);
    press(&mut l, KeyCode::Enter);
    assert_eq!(l.title(), NAME);
    assert!(screen_text(&mut l, MIN_SIZE).contains("Every game waits"));
    // It ends by itself.
    l.pomodoro.break_started_at -= tuning::break_ms();
    l.last_sync = None;
    l.update();
    press(&mut l, KeyCode::Enter);
    assert_eq!(l.title(), "Dummy");
}

#[test]
fn looking_at_the_cards_is_not_play_time() {
    let mut l = launcher(CARDS, playing(10), "");
    let seen = l.pomodoro.last_seen;
    for _ in 0..3 {
        l.last_sync = None;
        l.update();
    }
    assert_eq!((l.pomodoro.play_elapsed_ms, l.pomodoro.last_seen), (10 * 60_000, seen));
    // Long enough away, and it counts as the break.
    l.pomodoro.last_seen -= tuning::absence_reset_ms();
    l.last_sync = None;
    l.update();
    assert_eq!(l.pomodoro.play_elapsed_ms, 0);
}

#[test]
fn a_game_that_does_not_fit_stays_closed() {
    let mut l = launcher(CARDS, playing(0), "Two");
    run_for(&mut l, 300);
    let text = screen_text(&mut l, MIN_SIZE);
    assert!(text.contains("needs 200 x 60"), "{text}");
    press(&mut l, KeyCode::Enter);
    assert_eq!(l.title(), NAME);
}

#[test]
fn any_number_of_cards_can_be_reached() {
    // Two per row at 100 x 30, one row visible at a time.
    let mut l = launcher(CARDS, playing(0), "");
    run_for(&mut l, 300);
    let text = screen_text(&mut l, MIN_SIZE);
    assert!(text.contains("ONE") && text.contains("TWO") && !text.contains("THREE"));
    assert!(text.contains("▼ more"));
    press(&mut l, KeyCode::Down);
    press(&mut l, KeyCode::Down);
    let text = screen_text(&mut l, MIN_SIZE);
    assert!(text.contains("FIVE") && text.contains("▲ more"));
    press(&mut l, KeyCode::Down);
    assert_eq!(l.selected, 4, "nothing below the last row");
    press(&mut l, KeyCode::Right);
    assert_eq!(l.selected, 0, "right wraps round");
    // A big window shows them all.
    let text = screen_text(&mut l, (200, 60));
    assert!(text.contains("ONE") && text.contains("FIVE") && !text.contains("more"));
}

#[test]
fn only_quitting_quits() {
    let mut l = launcher(CARDS, playing(0), "");
    l.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    run_for(&mut l, CLOSE_MS + 50);
    assert!(!l.done());
    press(&mut l, KeyCode::Esc);
    run_for(&mut l, CLOSE_MS + 50);
    assert!(l.done());
}

/// Every registered game draws a card, in every state.
/// `SNAPSHOT_OUT=out.txt cargo test -p offline-games snapshots -- --ignored`
#[test]
#[ignore]
fn snapshots() {
    let mut out = String::new();
    let mut l = launcher(crate::games::GAMES, playing(23), "");
    // Real art and a made-up save: nothing here may read the player's files.
    let lines = [
        ["Saved: Hard, round 12", "7 won  ·  9 of 32 badges"],
        ["Saved: vs Hard bot, round 8 of 13", "21 won  ·  6 Yahtzees rolled"],
    ];
    for (i, s) in l.status.iter_mut().enumerate() {
        s.progress = Progress { level: 6 - i as u32, xp: 700, tokens: 42, ..Default::default() };
        s.lines = lines[i % lines.len()].map(String::from).to_vec();
    }
    run_for(&mut l, 900);
    dump(&mut l, "launcher", &mut out, MIN_SIZE);
    press(&mut l, KeyCode::Right);
    run_for(&mut l, 700);
    dump(&mut l, "second card", &mut out, (120, 30));
    dump(&mut l, "big window", &mut out, (170, 48));
    dump(&mut l, "too small", &mut out, (80, 24));
    l.pomodoro.start_break(tuning::now_ms() - 5 * 60_000);
    run_for(&mut l, 300);
    dump(&mut l, "break", &mut out, MIN_SIZE);
    write_snapshots(&out);
}
