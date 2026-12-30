//! Level, XP, tokens, shop items, skins and lifetime statistics.

use crate::badges::Badge;
use crate::config::{self, SKINS};
use crate::match_state::Difficulty;
use arcade::{LevelUp, Progress, Progression, Tally};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DifficultyStats {
    pub played: u32,
    pub wins: u32,
    pub losses: u32,
    /// Abandoned matches (they count as losses too).
    pub abandoned: u32,
    pub best_margin: i64,
    pub fastest_win: Option<u32>,
    pub best_net_worth: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub by_difficulty: [DifficultyStats; 4],
    /// Bots that went bankrupt owing you, by type.
    pub bots_bankrupted: [u32; 3],
    pub rerolls: u32,
    pub payments_skipped: u32,
    pub trades_made: u32,
    pub properties_bought: u32,
    pub houses_built: u32,
    pub hotels_built: u32,
    pub sets_completed: u32,
    pub rent_collected: i64,
    pub rent_paid: i64,
    pub times_jailed: u32,
    pub head_starts_used: u32,
    pub forced_trades_used: u32,
    pub advice_used: u64,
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
    pub head_start_items: u32,
    pub forced_trade_items: u32,
    /// Indices into `config::SKINS`.
    pub skins_owned: Vec<usize>,
    pub skin: Option<usize>,
    pub stats: Stats,
    pub badges: Vec<EarnedBadge>,
    pub daily: crate::daily::DailyState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarnedBadge {
    pub badge: Badge,
    /// Wall-clock ms.
    pub at: u64,
    /// Shown on the Badges screen since it was earned.
    pub seen: bool,
}

arcade::progression!(Profile, Stats);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailySummary {
    pub result: crate::daily::DailyResult,
    pub twist: &'static str,
    pub attempt: u8,
    /// What completing today would add for the streak.
    pub streak_bonus: u64,
    /// Whether it counts (false for an attempt that ran past midnight into a
    /// day already settled).
    pub counts: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopItem {
    DoubleXp,
    ExtraTime,
    HeadStart,
    ForcedTrade,
    Skin(usize),
}

impl ShopItem {
    pub const ITEMS: [ShopItem; 4] = [
        ShopItem::DoubleXp,
        ShopItem::ExtraTime,
        ShopItem::HeadStart,
        ShopItem::ForcedTrade,
    ];

    pub fn cost(self) -> u64 {
        match self {
            ShopItem::DoubleXp => config::DOUBLE_XP_COST,
            ShopItem::ExtraTime => config::EXTRA_TIME_COST,
            ShopItem::HeadStart => config::HEAD_START_COST,
            ShopItem::ForcedTrade => config::FORCED_TRADE_COST,
            ShopItem::Skin(i) => SKINS[i].3,
        }
    }

    pub fn name(self) -> String {
        match self {
            ShopItem::DoubleXp => "Double XP (20 min)".into(),
            ShopItem::ExtraTime => "+10 minutes of play".into(),
            ShopItem::HeadStart => "Head Start".into(),
            ShopItem::ForcedTrade => "Forced Trade".into(),
            ShopItem::Skin(i) => format!("{} {}", SKINS[i].0, SKINS[i].1),
        }
    }

    pub fn description(self) -> String {
        match self {
            ShopItem::DoubleXp => "Doubles all XP for the next 20 minutes of real time (it keeps counting while the game is closed). Buying again while active adds another 20 minutes.".into(),
            ShopItem::ExtraTime => "Kept until your play session runs out. Then you're asked whether to use it: yes adds 10 more minutes before the break.".into(),
            ShopItem::HeadStart => format!(
                "Your next match starts with {} extra cash on top of the usual {}.",
                config::HEAD_START_CASH,
                config::STARTING_CASH
            ),
            ShopItem::ForcedTrade => "Once in a match, a bot must accept a trade you propose, as long as the face value you get is at most 1.5x the face value you give.".into(),
            ShopItem::Skin(_) => "A new look for your piece on the board, yours forever.".into(),
        }
    }
}

impl Profile {
    pub fn owns_skin(&self, i: usize) -> bool {
        self.skins_owned.contains(&i)
    }

    pub fn buy(&mut self, item: ShopItem, now: u64) -> bool {
        if let ShopItem::Skin(i) = item
            && (i >= SKINS.len() || self.owns_skin(i))
        {
            return false;
        }
        if !self.spend_tokens(item.cost()) {
            return false;
        }
        match item {
            ShopItem::DoubleXp => self.add_double_xp(now),
            ShopItem::ExtraTime => self.add_extra_time(),
            ShopItem::HeadStart => self.head_start_items += 1,
            ShopItem::ForcedTrade => self.forced_trade_items += 1,
            ShopItem::Skin(i) => {
                self.skins_owned.push(i);
                self.skin = Some(i);
            }
        }
        true
    }

    pub fn has(&self, b: Badge) -> bool {
        self.badges.iter().any(|e| e.badge == b)
    }

    /// Gives a badge and its tokens, once. Whether it was new.
    pub fn award(&mut self, b: Badge, now: u64) -> bool {
        if self.has(b) {
            return false;
        }
        self.badges.push(EarnedBadge { badge: b, at: now, seen: false });
        self.earn_tokens(b.tokens());
        true
    }

    /// Career tiers the stats have reached and that are new.
    pub fn award_career(&mut self, now: u64) -> Vec<Badge> {
        crate::badges::career(&self.stats).into_iter().filter(|&b| self.award(b, now)).collect()
    }

    /// Pays today's daily for its latest finished attempt and closes it.
    /// The tokens paid, if there was anything to pay.
    pub fn complete_daily(&mut self) -> Option<u64> {
        let d = &mut self.daily;
        let r = d.result.filter(|_| !d.completed)?;
        let streak = d.streak_if_completed();
        let total = r.tokens + d.streak_bonus();
        d.streak = streak;
        d.last_completed = Some(d.day);
        d.completed = true;
        d.history.push(crate::daily::DailyRecord { day: d.day, place: r.place, won: r.won, tokens: total });
        if d.history.len() > 60 {
            d.history.remove(0);
        }
        self.earn_tokens(total);
        self.stats.daily_completed += 1;
        if r.won {
            self.stats.daily_won += 1;
        }
        Some(total)
    }

    /// What a lost match costs for the advice used in it, stopping at 0
    /// tokens. Returns the tokens taken.
    pub fn pay_advice_loss(&mut self, used: u64) -> u64 {
        let taken = (used * config::ADVICE_LOSS_TOKENS).min(self.tokens);
        self.spend_tokens(taken);
        taken
    }
}

/// What happened to the player's progress when a match ended.
#[derive(Clone, Debug)]
pub struct MatchReward {
    pub difficulty: Difficulty,
    pub won: bool,
    pub rounds: u32,
    pub net_worth: i64,
    pub bot_peaks: Vec<i64>,
    pub margin: i64,
    pub base_xp: u64,
    pub margin_xp: u64,
    pub speed_xp: u64,
    pub doubled: bool,
    /// Win XP actually added at the end (after doubling).
    pub win_xp: u64,
    /// XP already earned during the match for bankrupting bots.
    pub bankrupt_xp: u64,
    /// Pieces of advice used, and what they cost at the end.
    pub advice_used: u64,
    pub advice_xp: u64,
    pub advice_tokens: u64,
    /// A few lines on how the match went.
    pub recap: Vec<(String, String)>,
    /// Badges earned during and at the end of the match.
    pub badges: Vec<Badge>,
    /// For a daily challenge: how the attempt went.
    pub daily: Option<DailySummary>,
    pub start_level: u32,
    pub start_xp: u64,
    pub level_ups: Vec<LevelUp>,
    /// (seat, name, net worth, bankrupt) best first.
    pub standings: Vec<(u8, String, i64, bool)>,
    pub currency: crate::game::board::BoardKind,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_items_and_skins() {
        let mut p = Profile::default();
        p.earn_tokens(500);
        assert!(p.buy(ShopItem::HeadStart, 0));
        assert!(p.buy(ShopItem::ForcedTrade, 0));
        assert_eq!((p.head_start_items, p.forced_trade_items), (1, 1));
        assert!(p.buy(ShopItem::Skin(2), 0));
        assert_eq!(p.skin, Some(2));
        assert!(!p.buy(ShopItem::Skin(2), 0), "skins are bought once");
        assert_eq!(p.tokens, 500 - 25 - 150 - SKINS[2].3);
        // Skins are priced cheap to fancy.
        assert!(SKINS.windows(2).all(|w| w[0].3 < w[1].3));
    }
}
