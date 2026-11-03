//! A match: the engine state plus everything about the human's side of it
//! (difficulty, the event log, the token wait, XP already earned).

use crate::config;
use crate::game::{BotKind, Event, Game, HUMAN, Rules, Style};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
    ExtraHard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Easy,
        Difficulty::Medium,
        Difficulty::Hard,
        Difficulty::ExtraHard,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
            Difficulty::ExtraHard => "Extra Hard",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The three bots you play against.
    pub fn lineup(self) -> [BotKind; 3] {
        use BotKind::*;
        match self {
            Difficulty::Easy => [Easy, Easy, Medium],
            Difficulty::Medium => [Easy, Medium, Hard],
            Difficulty::Hard => [Medium, Medium, Hard],
            Difficulty::ExtraHard => [Hard, Hard, Hard],
        }
    }
}

/// Bots by seat (1..=3).
pub const BOT_NAMES: [&str; 3] = ["Amber", "Jade", "Rose"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub event: Event,
    /// The match round (your turn count) when it happened.
    pub round: u32,
    /// What a bot said about it, in character.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<Remark>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Remark {
    pub player: u8,
    pub text: String,
}

pub const LOG_KEEP: usize = 400;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Match {
    pub difficulty: Difficulty,
    pub game: Game,
    pub log: Vec<LogEntry>,
    /// Wall-clock ms at which the 5-minute token wait started, while it runs.
    pub wait_started_at: Option<u64>,
    /// XP granted during the match for bankrupting bots: (seat, XP).
    pub bankrupt_xp: Vec<(u8, u64)>,
    pub head_start: bool,
    /// Whether the turn-order roll-off has been shown.
    pub rolloff_shown: bool,
    pub started_at: u64,
    /// Paid advice used this match.
    #[serde(default)]
    pub advice: AdviceLedger,
    /// The turn the landing odds were last paid for.
    #[serde(default)]
    pub odds_turn: Option<u32>,
    #[serde(default)]
    pub recap: crate::recap::Recap,
    /// Badges earned so far in this match.
    #[serde(default)]
    pub badges: Vec<crate::badges::Badge>,
    /// Set for a daily challenge attempt.
    #[serde(default)]
    pub daily: Option<crate::daily::DailyTag>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdviceLedger {
    pub used: u64,
    /// XP owed if you win.
    pub xp: u64,
}

impl Match {
    pub fn new(difficulty: Difficulty, rules: Rules, head_start: bool, seed: u64) -> Match {
        let lineup = difficulty.lineup();
        let mut seats = vec![None];
        seats.extend(lineup.iter().map(|&k| Some(k)));
        let mut cash = vec![config::STARTING_CASH; 4];
        if head_start {
            cash[HUMAN as usize] += config::HEAD_START_CASH;
        }
        let mut game = Game::new(seed, seats, rules, cash);
        game.record = true;
        let mut m = Match {
            difficulty,
            game,
            log: Vec::new(),
            wait_started_at: None,
            bankrupt_xp: Vec::new(),
            head_start,
            rolloff_shown: false,
            started_at: config::now_ms(),
            advice: AdviceLedger::default(),
            odds_turn: None,
            recap: Default::default(),
            badges: Vec::new(),
            daily: None,
        };
        m.give_personalities();
        m
    }

    /// Each bot gets its seat's personality. Matches saved before there were
    /// personalities have every bot `Balanced` and get them on load.
    pub fn give_personalities(&mut self) {
        let players = &mut self.game.players;
        if players.iter().any(|p| p.bot.is_some() && p.style != Style::Balanced) {
            return;
        }
        for (seat, p) in players.iter_mut().enumerate().skip(1) {
            if p.bot.is_some() {
                p.style = config::BOT_STYLES[(seat - 1) % 3];
            }
        }
    }

    pub fn name(&self, p: u8) -> String {
        if p == HUMAN {
            "You".into()
        } else {
            BOT_NAMES[(p as usize - 1) % 3].into()
        }
    }

    pub fn push_log(&mut self, event: Event) {
        let round = self.game.human_turns;
        self.log.push(LogEntry { event, round, remark: None });
        if self.log.len() > LOG_KEEP {
            let cut = self.log.len() - LOG_KEEP;
            self.log.drain(..cut);
        }
    }

    pub fn bot_peaks(&self) -> Vec<i64> {
        (1..self.game.players.len())
            .map(|p| self.game.peak_nw[p].max(0))
            .collect()
    }
}
