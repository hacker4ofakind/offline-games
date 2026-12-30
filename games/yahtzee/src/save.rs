//! Everything persistent, stored as one JSON file.

use crate::game::Match;
use crate::profile::Profile;
use arcade::{Audio, Game, storage};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub audio: Audio,
    pub fast_bot: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SaveData {
    pub profile: Profile,
    pub current_match: Option<Match>,
    pub settings: Settings,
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
}

/// The Hard bot's solved strategy, cached next to the save.
pub fn strategy_path() -> PathBuf {
    storage::data_dir(crate::Yahtzee::INFO.data_dir).join("hard_bot_strategy.bin")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(save.settings.audio.muted && save.settings.fast_bot);
        let new = serde_json::to_value(&save).unwrap();
        assert_eq!(new["profile"]["tokens"], 12);
        assert_eq!(new["profile"]["stats"]["xp_earned"], 900);
        assert_eq!(new["settings"]["volume"], 0.5);
    }
}
