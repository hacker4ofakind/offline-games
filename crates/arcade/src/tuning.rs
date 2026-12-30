//! The numbers every game shares. Each game's own live in its `config.rs`.

use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Debug builds only: `OFFLINE_GAMES_FAST_TIMERS=1` makes every timer run 60x
/// faster (minutes become seconds). Release builds ignore it, so it can't be
/// used to skip breaks.
static FAST_TIMERS: LazyLock<bool> = LazyLock::new(|| {
    cfg!(debug_assertions) && std::env::var("OFFLINE_GAMES_FAST_TIMERS").is_ok_and(|v| v == "1")
});

/// `n` real minutes in ms (seconds with fast timers).
pub fn minutes(n: u64) -> u64 {
    let ms = n * 60 * 1000;
    if *FAST_TIMERS { ms / 60 } else { ms }
}

// ---- Pomodoro -------------------------------------------------------------
pub fn play_session_ms() -> u64 {
    minutes(40)
}
pub fn break_ms() -> u64 {
    minutes(20)
}
/// Being away at least this long counts as having taken the break already.
pub fn absence_reset_ms() -> u64 {
    minutes(15)
}

// ---- Tokens & shop --------------------------------------------------------
pub fn wait_token_ms() -> u64 {
    minutes(5)
}
pub fn double_xp_ms() -> u64 {
    minutes(20)
}
pub fn extra_time_ms() -> u64 {
    minutes(10)
}
pub const STARTING_TOKENS: u64 = 0;
pub const DOUBLE_XP_COST: u64 = 30;
pub const EXTRA_TIME_COST: u64 = 100;

// ---- Levels ---------------------------------------------------------------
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
        assert_eq!(tokens_for_reaching(2), 9);
        assert_eq!(tokens_for_reaching(10), 25);
    }
}
