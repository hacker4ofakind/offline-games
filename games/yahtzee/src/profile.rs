//! Level, XP, tokens, shop items and lifetime statistics.

use crate::badges::Badge;
use crate::config::{DOUBLE_XP_COST, EXTRA_TIME_COST};
use crate::daily::{DailyResult, DailyState};
use crate::game::Difficulty;
use arcade::badges::{Collector, EarnedBadge};
use arcade::{LevelUp, Progress, Progression, Tally};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DifficultyStats {
    pub played: u32,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    pub best_score: u32,
    pub total_score: u64,
    pub best_margin: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub by_difficulty: [DifficultyStats; 3],
    pub abandoned: u32,
    pub yahtzees: u32,
    pub upper_bonuses: u32,
    pub daily_completed: u32,
    pub daily_won: u32,
    #[serde(flatten)]
    pub tally: Tally,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    #[serde(flatten)]
    pub progress: Progress,
    pub stats: Stats,
    pub badges: Vec<EarnedBadge<Badge>>,
    pub daily: DailyState,
}

arcade::progression!(Profile, Stats);

impl Collector for Profile {
    type Badge = Badge;
    fn earned(&self) -> &Vec<EarnedBadge<Badge>> {
        &self.badges
    }
    fn earned_mut(&mut self) -> &mut Vec<EarnedBadge<Badge>> {
        &mut self.badges
    }
    fn career_stats(&self) -> &Stats {
        &self.stats
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopItem {
    DoubleXp,
    ExtraTime,
}

impl ShopItem {
    pub const ALL: [ShopItem; 2] = [ShopItem::DoubleXp, ShopItem::ExtraTime];

    pub fn cost(self) -> u64 {
        match self {
            ShopItem::DoubleXp => DOUBLE_XP_COST,
            ShopItem::ExtraTime => EXTRA_TIME_COST,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ShopItem::DoubleXp => "Double XP (20 min)",
            ShopItem::ExtraTime => "+10 minutes of play",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ShopItem::DoubleXp => {
                "Doubles the XP from every win for the next 20 minutes of real time (it keeps counting while the game is closed). Buying again while active adds another 20 minutes."
            }
            ShopItem::ExtraTime => {
                "Kept until your play session runs out. At that point you're asked whether to use it: yes adds 10 more minutes before the break."
            }
        }
    }
}

impl Profile {
    pub fn buy(&mut self, item: ShopItem, now: u64) -> bool {
        if !self.spend_tokens(item.cost()) {
            return false;
        }
        match item {
            ShopItem::DoubleXp => self.add_double_xp(now),
            ShopItem::ExtraTime => self.add_extra_time(),
        }
        true
    }

    /// Pays today's daily for its latest finished attempt and closes it.
    /// The tokens paid, if there was anything to pay.
    pub fn complete_daily(&mut self) -> Option<u64> {
        let (total, won) = self.daily.complete()?;
        self.earn_tokens(total);
        self.stats.daily_completed += 1;
        self.stats.daily_won += won as u32;
        Some(total)
    }
}

/// A finished daily attempt, for the results screen.
#[derive(Clone, Debug)]
pub struct DailySummary {
    pub result: DailyResult,
    pub twist: &'static str,
    pub attempt: u8,
    /// What completing today would add for the streak.
    pub streak_bonus: u64,
    /// Whether it counts (false for an attempt that ran past midnight into a
    /// day already settled).
    pub counts: bool,
}

/// What happened to the player's progress when a match ended.
#[derive(Clone, Debug)]
pub struct MatchReward {
    pub difficulty: Difficulty,
    pub player: u32,
    pub bot: u32,
    pub base_xp: u64,
    pub doubled: bool,
    pub xp: u64,
    pub start_level: u32,
    pub start_xp: u64,
    pub level_ups: Vec<LevelUp>,
    /// A few lines on how the match went.
    pub recap: Vec<(String, String)>,
    /// Badges earned during and at the end of the match.
    pub badges: Vec<Badge>,
    pub daily: Option<DailySummary>,
}

impl MatchReward {
    pub fn won(&self) -> bool {
        self.player > self.bot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop() {
        let mut p = Profile::default();
        p.earn_tokens(131);
        assert!(p.buy(ShopItem::ExtraTime, 1_000));
        assert_eq!(p.extra_time_items, 1);
        assert!(p.buy(ShopItem::DoubleXp, 1_000));
        assert!(p.double_xp_active(1_000 + 60_000));
        assert!(!p.buy(ShopItem::DoubleXp, 1_000), "1 token left");
        assert_eq!((p.tokens, p.stats.tokens_spent), (1, 130));
    }
}
