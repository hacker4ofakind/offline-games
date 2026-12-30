//! Every tunable number that is only Yahtzee's. The ones all games share
//! (timers, levels, shop prices) are in `arcade::tuning`.

use crate::game::Difficulty;
pub use arcade::tuning::*;

// ---- Scoring ----------------------------------------------------------------
pub const UPPER_BONUS_THRESHOLD: u32 = 63;
pub const UPPER_BONUS: u32 = 35;

// ---- Daily challenge ------------------------------------------------------------
pub struct DailyConfig {
    pub attempts: u8,
    /// Tokens for a tie, and how many points make one more or less.
    pub base_tokens: i64,
    pub points_per_token: i64,
    pub max_score_tokens: i64,
    /// +1 per day in a row, up to this.
    pub max_streak_bonus: u64,
    pub rush_bonus: u32,
    pub headwind: u32,
}

pub const DAILY: DailyConfig = DailyConfig {
    attempts: 3,
    base_tokens: 1,
    points_per_token: 20,
    max_score_tokens: 4,
    max_streak_bonus: 3,
    rush_bonus: 100,
    headwind: 30,
};

// ---- Badges ---------------------------------------------------------------------
/// About 175 in all. A Hard win is worth roughly 2 tokens in levels.
pub fn badge_tokens(b: crate::badges::Badge) -> u64 {
    use crate::badges::Badge::*;
    match b {
        Rookie => 2,
        Contender => 4,
        Elite => 8,
        PhotoFinish | WireToWire => 5,
        Landslide | Comeback | BuzzerBeater => 6,
        Purist => 3,
        Lopsided | CleanSheet => 4,
        Natural | Club => 8,
        DoubleTake | Overflow => 5,
        Veteran1 => 3,
        Veteran2 => 8,
        Veteran3 => 15,
        HotHand1 | Bookkeeper1 | Regular1 | Champion1 => 2,
        HotHand2 | Bookkeeper2 | Regular2 => 5,
        HotHand3 | Bookkeeper3 | Regular3 => 10,
        Champion2 => 6,
        Champion3 => 12,
    }
}

pub const BADGE_PHOTO_FINISH_MARGIN: u32 = 5;
pub const BADGE_LANDSLIDE_MARGIN: u32 = 75;
pub const BADGE_COMEBACK_GAP: i32 = 40;
pub const BADGE_CLUB_SCORE: u32 = 320;
/// Perfect play gets there in 1 match out of 40; four of each number (84)
/// only in 1 out of 1000.
pub const BADGE_OVERFLOW: u32 = 75;
/// Career tiers: wins, Yahtzees rolled, left section bonuses.
pub const BADGE_VETERAN: [u32; 3] = [10, 50, 150];
pub const BADGE_HOT_HAND: [u32; 3] = [5, 25, 100];
pub const BADGE_BOOKKEEPER: [u32; 3] = [10, 50, 150];
/// Daily challenges completed, and won.
pub const BADGE_REGULAR: [u32; 3] = [5, 25, 100];
pub const BADGE_CHAMPION: [u32; 3] = [1, 10, 50];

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
