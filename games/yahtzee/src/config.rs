//! Every tunable number that is only Yahtzee's. The ones all games share
//! (timers, levels, shop prices) are in `arcade::tuning`.

use crate::game::Difficulty;
pub use arcade::tuning::*;

// ---- Scoring ----------------------------------------------------------------
pub const UPPER_BONUS_THRESHOLD: u32 = 63;
pub const UPPER_BONUS: u32 = 35;

// ---- XP ("grindy" balance) ----------------------------------------------------
/// XP for winning a match. Losing or tying gives nothing.
pub fn win_xp(difficulty: Difficulty, margin: u32) -> u64 {
    let (base, mult) = match difficulty {
        Difficulty::Easy => (25.0, 0.25),
        Difficulty::Medium => (50.0, 0.5),
        Difficulty::Hard => (100.0, 1.0),
    };
    (base + margin as f64 * mult).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xp_rewards() {
        assert_eq!(win_xp(Difficulty::Easy, 40), 35);
        assert_eq!(win_xp(Difficulty::Medium, 40), 70);
        assert_eq!(win_xp(Difficulty::Hard, 40), 140);
    }
}
