//! Everything persistent, stored as one JSON file.

use crate::game::board::BoardKind;
use crate::match_state::Match;
use crate::profile::Profile;
use arcade::Audio;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotSpeed {
    #[default]
    Normal,
    Fast,
    Instant,
}

impl BotSpeed {
    pub const ALL: [BotSpeed; 3] = [BotSpeed::Normal, BotSpeed::Fast, BotSpeed::Instant];

    pub fn name(self) -> &'static str {
        match self {
            BotSpeed::Normal => "Normal",
            BotSpeed::Fast => "Fast",
            BotSpeed::Instant => "Instant",
        }
    }

    /// Multiplier for bot animations and pauses.
    pub fn factor(self) -> f32 {
        match self {
            BotSpeed::Normal => 1.0,
            BotSpeed::Fast => crate::config::FAST_FACTOR,
            BotSpeed::Instant => 0.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub audio: Audio,
    pub board: BoardKind,
    pub bot_speed: BotSpeed,
    /// Foul play (dodging the bots with tokens and the like) makes them
    /// turn on you.
    pub grudges: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            audio: Audio::default(),
            board: BoardKind::Us,
            bot_speed: BotSpeed::Normal,
            grudges: true,
        }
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
    #[serde(default)]
    pub daily_match: Option<Match>,
    #[serde(default)]
    pub playing_daily: bool,
}

impl SaveData {
    /// Puts the daily's match where the game screen plays from.
    pub fn enter_daily(&mut self) {
        if !self.playing_daily {
            std::mem::swap(&mut self.current_match, &mut self.daily_match);
            self.playing_daily = true;
        }
    }

    /// Puts the regular match back.
    pub fn leave_daily(&mut self) {
        if self.playing_daily {
            std::mem::swap(&mut self.current_match, &mut self.daily_match);
            self.playing_daily = false;
        }
    }

    /// A new day: an unclaimed finished attempt pays out by itself, an
    /// unfinished one is dropped. Returns what was paid.
    pub fn daily_rollover(&mut self, today: i64) -> Option<u64> {
        if self.playing_daily || self.profile.daily.day == today {
            return None;
        }
        let paid = self.profile.complete_daily();
        let d = &mut self.profile.daily;
        d.day = today;
        d.attempts = 0;
        d.result = None;
        d.completed = false;
        if self.daily_match.as_ref().is_some_and(|m| m.daily.is_none_or(|t| t.day != today)) {
            self.daily_match = None;
        }
        paid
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
        for m in self.current_match.iter_mut().chain(self.daily_match.iter_mut()) {
            m.game.record = true;
            m.give_personalities();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Rules, Style};
    use crate::match_state::{Difficulty, Match};

    #[test]
    fn older_matches_get_their_personalities() {
        let m = Match::new(Difficulty::Hard, Rules::default(), false, 1);
        let mut text = serde_json::to_string(&m).unwrap();
        for style in ["Builder", "Trader", "Hoarder"] {
            text = text.replace(&format!(",\"style\":\"{style}\""), "");
        }
        let mut m: Match = serde_json::from_str(&text).unwrap();
        assert_eq!(m.game.players[1].style, Style::Balanced, "the field is missing");
        m.give_personalities();
        let styles: Vec<Style> = m.game.players.iter().map(|p| p.style).collect();
        assert_eq!(styles, [Style::Balanced, Style::Builder, Style::Trader, Style::Hoarder]);
    }

    /// The whole match survives a save: board, cash, decks, pot, turn, peaks
    /// and the token wait.
    #[test]
    fn match_round_trips() {
        let mut data = SaveData::default();
        let mut m = Match::new(Difficulty::Hard, Rules::default(), true, 42);
        m.game.pot = 350;
        m.game.props[39].owner = Some(2);
        m.game.props[39].houses = 3;
        m.game.peak_nw[1] = 2500;
        m.wait_started_at = Some(123_456);
        data.current_match = Some(m);
        data.settings.board = BoardKind::Mzansi;
        data.profile.skins_owned = vec![1, 3];
        let text = serde_json::to_string(&data).unwrap();
        let back: SaveData = serde_json::from_str(&text).unwrap();
        let (a, b) = (data.current_match.unwrap(), back.current_match.unwrap());
        assert_eq!(a.game.props, b.game.props);
        assert_eq!(a.game.players, b.game.players);
        assert_eq!(a.game.chance.cards, b.game.chance.cards);
        assert_eq!(a.game.chest.cards, b.game.chest.cards);
        assert_eq!(a.game.order, b.game.order);
        assert_eq!(b.game.pot, 350);
        assert_eq!(b.game.peak_nw[1], 2500);
        assert_eq!(b.wait_started_at, Some(123_456));
        assert_eq!(b.game.players[0].cash, 1800, "head start");
        assert_eq!(back.settings.board, BoardKind::Mzansi);
        assert_eq!(back.profile.skins_owned, vec![1, 3]);
        // Same dice after reloading.
        let (mut ga, mut gb) = (a.game, b.game);
        assert_eq!(ga.rng.next_u64(), gb.rng.next_u64());
    }

    /// The layout saves had before the shared crate existed.
    #[test]
    fn saves_keep_their_layout() {
        let old = r#"{"profile":{"level":4,"xp":7,"tokens":12,"extra_time_items":2,"head_start_items":1,
            "skins_owned":[0],"stats":{"rerolls":3,"tokens_earned":40,"tokens_spent":28,"xp_earned":900,
            "waits_taken":5}},"settings":{"muted":true,"volume":0.5,"bot_speed":"Fast"}}"#;
        let save: SaveData = serde_json::from_str(old).unwrap();
        let p = &save.profile;
        assert_eq!((p.level, p.xp, p.tokens, p.extra_time_items, p.head_start_items), (4, 7, 12, 2, 1));
        assert_eq!((p.stats.rerolls, p.stats.tokens_earned, p.stats.waits_taken), (3, 40, 5));
        assert!(save.settings.audio.muted && save.settings.bot_speed == BotSpeed::Fast);
        let new = serde_json::to_value(&save).unwrap();
        assert_eq!(new["profile"]["tokens"], 12);
        assert_eq!(new["profile"]["stats"]["xp_earned"], 900);
        assert_eq!(new["settings"]["volume"], 0.5);
    }
}
