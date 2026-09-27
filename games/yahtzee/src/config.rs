//! Every tunable number in the game lives here.

use crate::game::Difficulty;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Debug builds only: set `YAHTZEE_FAST_TIMERS=1` to make every timer run 60x
/// faster (minutes become seconds). Release builds ignore it, so it can't be
/// used to skip breaks.
static FAST_TIMERS: LazyLock<bool> = LazyLock::new(|| {
    cfg!(debug_assertions) && std::env::var("YAHTZEE_FAST_TIMERS").is_ok_and(|v| v == "1")
});

const fn minutes(n: u64) -> u64 {
    n * 60 * 1000
}

fn scaled(ms: u64) -> u64 {
    if *FAST_TIMERS {
        (ms / 60).max(1000)
    } else {
        ms
    }
}

// ---- Pomodoro -------------------------------------------------------------
pub fn play_session_ms() -> u64 {
    scaled(minutes(40))
}
pub fn break_ms() -> u64 {
    scaled(minutes(20))
}
/// Being away at least this long counts as having taken the break already.
pub fn absence_reset_ms() -> u64 {
    scaled(minutes(15))
}

// ---- Tokens & shop --------------------------------------------------------
pub fn wait_token_ms() -> u64 {
    scaled(minutes(5))
}
pub fn double_xp_ms() -> u64 {
    scaled(minutes(20))
}
pub fn extra_time_ms() -> u64 {
    scaled(minutes(10))
}
pub const DOUBLE_XP_COST: u64 = 30;
pub const EXTRA_TIME_COST: u64 = 100;
pub const STARTING_TOKENS: u64 = 0;

// ---- Scoring ----------------------------------------------------------------
pub const UPPER_BONUS_THRESHOLD: u32 = 63;
pub const UPPER_BONUS: u32 = 35;

// ---- XP & levels ("grindy" balance) -------------------------------------------
/// XP for winning a match. Losing or tying gives nothing.
pub fn win_xp(difficulty: Difficulty, margin: u32) -> u64 {
    let (base, mult) = match difficulty {
        Difficulty::Easy => (25.0, 0.25),
        Difficulty::Medium => (50.0, 0.5),
        Difficulty::Hard => (100.0, 1.0),
    };
    (base + margin as f64 * mult).round() as u64
}

/// XP needed to go from `level` to `level + 1`.
pub fn xp_to_next(level: u32) -> u64 {
    (100.0 * (level.max(1) as f64).powf(1.4)).round() as u64
}

/// Tokens awarded for reaching `level`.
pub fn tokens_for_reaching(level: u32) -> u64 {
    5 + 2 * level as u64
}

/// Wall-clock time in milliseconds since the Unix epoch. Everything that must
/// survive a restart is stored in this unit.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_curve_matches_design() {
        assert_eq!(xp_to_next(1), 100);
        assert_eq!(xp_to_next(5), 952);
        assert_eq!(xp_to_next(10), 2512);
        assert!((1..100).all(|l| xp_to_next(l + 1) > xp_to_next(l)));
    }

    #[test]
    fn xp_rewards() {
        assert_eq!(win_xp(Difficulty::Easy, 40), 35);
        assert_eq!(win_xp(Difficulty::Medium, 40), 70);
        assert_eq!(win_xp(Difficulty::Hard, 40), 140);
        assert_eq!(tokens_for_reaching(2), 9);
        assert_eq!(tokens_for_reaching(10), 25);
    }
}
