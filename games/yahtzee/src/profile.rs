//! Level, XP, tokens, shop items and lifetime statistics.

use crate::config::{self, DOUBLE_XP_COST, EXTRA_TIME_COST, STARTING_TOKENS};
use crate::game::Difficulty;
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
    pub tokens_earned: u64,
    pub tokens_spent: u64,
    pub xp_earned: u64,
    pub double_xp_bought: u32,
    pub extra_time_bought: u32,
    pub extra_time_used: u32,
    pub waits_taken: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub level: u32,
    /// XP towards the next level.
    pub xp: u64,
    pub tokens: u64,
    /// When the current Double XP period started / ends (wall-clock ms).
    pub double_xp_start: Option<u64>,
    pub double_xp_until: Option<u64>,
    /// "+10 minutes of play" items owned.
    pub extra_time_items: u32,
    pub stats: Stats,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            level: 1,
            xp: 0,
            tokens: STARTING_TOKENS,
            double_xp_start: None,
            double_xp_until: None,
            extra_time_items: 0,
            stats: Stats::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelUp {
    pub level: u32,
    pub tokens: u64,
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
    pub fn double_xp_active(&self, now: u64) -> bool {
        self.double_xp_until.is_some_and(|until| now < until)
    }

    /// (elapsed, total) in ms while Double XP is active.
    pub fn double_xp_progress(&self, now: u64) -> Option<(u64, u64)> {
        match (self.double_xp_start, self.double_xp_until) {
            (Some(start), Some(until)) if now < until => {
                Some((now.saturating_sub(start), until - start))
            }
            _ => None,
        }
    }

    pub fn buy(&mut self, item: ShopItem, now: u64) -> bool {
        if self.tokens < item.cost() {
            return false;
        }
        self.tokens -= item.cost();
        self.stats.tokens_spent += item.cost();
        match item {
            ShopItem::DoubleXp => {
                if self.double_xp_active(now) {
                    self.double_xp_until = self.double_xp_until.map(|u| u + config::double_xp_ms());
                } else {
                    self.double_xp_start = Some(now);
                    self.double_xp_until = Some(now + config::double_xp_ms());
                }
                self.stats.double_xp_bought += 1;
            }
            ShopItem::ExtraTime => {
                self.extra_time_items += 1;
                self.stats.extra_time_bought += 1;
            }
        }
        true
    }

    pub fn xp_needed(&self) -> u64 {
        config::xp_to_next(self.level)
    }

    /// Adds XP, levelling up as many times as needed.
    pub fn add_xp(&mut self, amount: u64) -> Vec<LevelUp> {
        self.xp += amount;
        self.stats.xp_earned += amount;
        let mut ups = Vec::new();
        while self.xp >= self.xp_needed() {
            self.xp -= self.xp_needed();
            self.level += 1;
            let tokens = config::tokens_for_reaching(self.level);
            self.tokens += tokens;
            self.stats.tokens_earned += tokens;
            ups.push(LevelUp {
                level: self.level,
                tokens,
            });
        }
        ups
    }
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
    fn levelling() {
        let mut p = Profile::default();
        assert_eq!(p.tokens, 0);
        let ups = p.add_xp(99);
        assert!(ups.is_empty());
        let ups = p.add_xp(1 + 264 + 10);
        assert_eq!(ups.len(), 2);
        assert_eq!(p.level, 3);
        assert_eq!(p.xp, 10);
        assert_eq!(p.tokens, 9 + 11);
    }

    #[test]
    fn double_xp_is_wall_clock() {
        let mut p = Profile {
            tokens: 100,
            ..Default::default()
        };
        assert!(p.buy(ShopItem::DoubleXp, 1_000));
        assert!(p.double_xp_active(1_000 + 60_000));
        assert!(!p.double_xp_active(1_000 + config::double_xp_ms()));
        // Buying while active stacks.
        assert!(p.buy(ShopItem::DoubleXp, 2_000));
        assert_eq!(p.double_xp_until, Some(1_000 + 2 * config::double_xp_ms()));
        assert_eq!(p.tokens, 40);
        assert!(!p.buy(ShopItem::ExtraTime, 2_000));
    }
}
