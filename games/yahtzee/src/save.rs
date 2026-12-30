//! Everything persistent, stored as one JSON file.

use crate::daily::{DailyResult, DailyState};
use crate::game::Match;
use crate::profile::Profile;
use arcade::daily::{DailySave, DailyTag, Slots};
use arcade::{Audio, Game, storage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotSpeed {
    Slow,
    Normal,
    Fast,
}

impl BotSpeed {
    pub const ALL: [BotSpeed; 3] = [BotSpeed::Slow, BotSpeed::Normal, BotSpeed::Fast];

    pub fn name(self) -> &'static str {
        match self {
            BotSpeed::Slow => "slow",
            BotSpeed::Normal => "normal",
            BotSpeed::Fast => "fast",
        }
    }

    /// Percent of the normal pauses.
    pub fn percent(self) -> u64 {
        match self {
            BotSpeed::Slow => 180,
            BotSpeed::Normal => 100,
            BotSpeed::Fast => 35,
        }
    }

    /// The next one round, or the one before.
    pub fn step(self, dir: i32) -> BotSpeed {
        BotSpeed::ALL[(self as i32 + dir).rem_euclid(3) as usize]
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub audio: Audio,
    /// How older saves kept the bot's speed.
    fast_bot: bool,
    bot_speed: Option<BotSpeed>,
}

impl Settings {
    pub fn bot_speed(&self) -> BotSpeed {
        self.bot_speed.unwrap_or(if self.fast_bot { BotSpeed::Fast } else { BotSpeed::Normal })
    }

    pub fn set_bot_speed(&mut self, speed: BotSpeed) {
        self.bot_speed = Some(speed);
        self.fast_bot = speed == BotSpeed::Fast;
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    pub profile: Profile,
    pub current_match: Option<Match>,
    pub settings: Settings,
    /// The daily challenge's own slot. While it's being played it swaps
    /// places with `current_match` (and `playing_daily` is set).
    pub daily_match: Option<Match>,
    pub playing_daily: bool,
}

impl DailySave for SaveData {
    type Match = Match;
    type Result = DailyResult;
    fn slots(&mut self) -> Slots<'_, Match> {
        Slots { regular: &mut self.current_match, daily: &mut self.daily_match, playing_daily: &mut self.playing_daily }
    }
    fn state(&mut self) -> &mut DailyState {
        &mut self.profile.daily
    }
    fn tag(m: &Match) -> Option<DailyTag> {
        m.daily
    }
    fn complete_daily(&mut self) -> Option<u64> {
        self.profile.complete_daily()
    }
}

impl arcade::Save for SaveData {
    type Profile = Profile;
    fn profile(&self) -> &Profile {
        &self.profile
    }
    fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profile
    }
    fn audio(&self) -> Audio {
        self.settings.audio
    }
    fn audio_mut(&mut self) -> &mut Audio {
        &mut self.settings.audio
    }

    fn loaded(&mut self) {
        // Closed in the middle of a daily: the regular match goes back.
        self.leave_daily();
    }
}

/// The Hard bot's solved strategy, cached next to the save.
pub fn strategy_path() -> PathBuf {
    storage::data_dir(crate::Yahtzee::INFO.data_dir).join("hard_bot_strategy.bin")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Difficulty, Rules};

    /// The layout saves had before the shared crate existed.
    #[test]
    fn saves_keep_their_layout() {
        let old = r#"{"profile":{"level":4,"xp":7,"tokens":12,"double_xp_start":null,"double_xp_until":null,
            "extra_time_items":2,"stats":{"by_difficulty":[],"abandoned":1,"yahtzees":3,"upper_bonuses":0,
            "tokens_earned":40,"tokens_spent":28,"xp_earned":900,"double_xp_bought":1,"extra_time_bought":2,
            "extra_time_used":0,"waits_taken":5}},"current_match":null,
            "settings":{"muted":true,"volume":0.5,"fast_bot":true}}"#
            .replace("\"by_difficulty\":[],", "");
        let save: SaveData = serde_json::from_str(&old).unwrap();
        let p = &save.profile;
        assert_eq!((p.level, p.xp, p.tokens, p.extra_time_items), (4, 7, 12, 2));
        assert_eq!((p.stats.yahtzees, p.stats.tokens_earned, p.stats.waits_taken), (3, 40, 5));
        assert!(save.settings.audio.muted && save.settings.bot_speed() == BotSpeed::Fast);
        assert!(p.badges.is_empty() && p.daily == DailyState::default() && save.daily_match.is_none());
        let new = serde_json::to_value(&save).unwrap();
        assert_eq!(new["profile"]["tokens"], 12);
        assert_eq!(new["profile"]["stats"]["xp_earned"], 900);
        assert_eq!(new["settings"]["volume"], 0.5);
    }

    /// A match saved before twists, recaps and badges carries on.
    #[test]
    fn older_matches_carry_on() {
        let mut data = SaveData { current_match: Some(Match::new(Difficulty::Medium)), ..Default::default() };
        data.current_match.as_mut().unwrap().cards[0].scores[12] = Some(23);
        let mut json = serde_json::to_value(&data).unwrap();
        let m = json["current_match"].as_object_mut().unwrap();
        for new in ["rules", "daily", "rng", "recap", "badges"] {
            assert!(m.remove(new).is_some(), "{new}");
        }
        let back: SaveData = serde_json::from_value(json).unwrap();
        let m = back.current_match.unwrap();
        assert_eq!((m.totals(), m.rules), ([23, 0], Rules::default()));
        assert!(m.recap.lines().is_empty());
    }

    /// Saved mid-daily: rules, dice and both matches survive, and the regular
    /// match is back in its place.
    #[test]
    fn a_daily_round_trips() {
        let mut data = SaveData { current_match: Some(Match::new(Difficulty::Easy)), ..Default::default() };
        let mut daily = crate::daily::new_match(740_000, 2);
        daily.roll();
        data.daily_match = Some(daily.clone());
        data.enter_daily();
        assert!(data.current_match.as_ref().unwrap().daily.is_some());
        let mut back: SaveData = serde_json::from_str(&serde_json::to_string(&data).unwrap()).unwrap();
        arcade::Save::loaded(&mut back);
        assert_eq!(back.current_match.unwrap().difficulty, Difficulty::Easy);
        let mut m = back.daily_match.unwrap();
        assert_eq!((&m.rules, m.daily, m.dice), (&daily.rules, daily.daily, daily.dice));
        m.roll();
        daily.roll();
        assert_eq!(m.dice, daily.dice, "the same dice after reloading");
    }

    #[test]
    fn bot_speeds_go_round() {
        let mut st = Settings::default();
        assert_eq!(st.bot_speed(), BotSpeed::Normal);
        st.set_bot_speed(st.bot_speed().step(1));
        assert_eq!(st.bot_speed(), BotSpeed::Fast);
        st.set_bot_speed(st.bot_speed().step(1));
        assert_eq!(st.bot_speed(), BotSpeed::Slow);
        assert_eq!(st.bot_speed().step(-1), BotSpeed::Fast);
    }
}
