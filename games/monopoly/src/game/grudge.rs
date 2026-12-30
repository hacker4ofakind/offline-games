//! Grudges: how the bots feel about you. Foul play (mostly using tokens to
//! dodge them) earns grudge points, either with one bot or with all three
//! ("infamy"). A bot's mood is its own points plus the infamy, and each
//! personality turns on you in its own way (see `bot::common`). Points last
//! for the match and never come down.

use super::board::Group;
use super::{Event, Game, HUMAN, Style};
use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Mood {
    #[default]
    Friendly,
    Wary,
    Hostile,
    Nemesis,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grudges {
    /// Mirrored from the settings by the app every frame. Off: no points are
    /// added and every bot acts Friendly, but the points so far are kept.
    pub enabled: bool,
    /// Points each seat holds against you (seat 0 unused).
    pub against: Vec<u32>,
    /// Points every bot holds against you.
    pub infamy: u32,
    /// Offers from each seat you've turned down in a row.
    pub rejected_in_row: Vec<u8>,
    /// The turn you spent a token to throw again, until that throw lands.
    pub reroll_turn: Option<u32>,
}

/// Why points were added; only tests and the app's bookkeeping care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foul {
    SkippedRent(i64),
    SkippedCard,
    RerollDarkBlue,
    RerollBlock,
    DeclinedGoodDeal,
    RejectStreak,
    Advisor,
    Odds,
    Hint,
    HeadStart,
    ForcedTrade,
}

impl Foul {
    pub fn points(self) -> u32 {
        use config::*;
        match self {
            Foul::SkippedRent(amount) => {
                GRUDGE_RENT_BASE + ((amount - GRUDGE_RENT_FROM).max(0) / GRUDGE_RENT_STEP) as u32
            }
            Foul::SkippedCard => GRUDGE_CARD_SKIP,
            Foul::RerollDarkBlue => GRUDGE_REROLL_DARK_BLUE,
            Foul::RerollBlock => GRUDGE_REROLL_BLOCK,
            Foul::DeclinedGoodDeal => GRUDGE_DECLINE_GOOD,
            Foul::RejectStreak => GRUDGE_REJECT_STREAK_POINTS,
            Foul::Advisor => GRUDGE_ADVISOR,
            Foul::Odds => GRUDGE_ODDS,
            Foul::Hint => GRUDGE_HINT,
            Foul::HeadStart => GRUDGE_HEAD_START,
            Foul::ForcedTrade => GRUDGE_FORCED_TRADE,
        }
    }
}

impl Grudges {
    fn points(&self, bot: u8) -> u32 {
        self.against.get(bot as usize).copied().unwrap_or(0) + self.infamy
    }

    pub fn hated(&self) -> bool {
        self.enabled && self.infamy >= config::GRUDGE_HATED
    }

    /// How `bot` feels about you.
    pub fn mood(&self, bot: u8) -> Mood {
        if !self.enabled || bot == HUMAN {
            return Mood::Friendly;
        }
        let p = self.points(bot);
        let m = if p >= config::GRUDGE_NEMESIS {
            Mood::Nemesis
        } else if p >= config::GRUDGE_HOSTILE {
            Mood::Hostile
        } else if p >= config::GRUDGE_WARY {
            Mood::Wary
        } else {
            Mood::Friendly
        };
        if self.hated() { m.max(Mood::Hostile) } else { m }
    }
}

impl Game {
    fn bots(&self) -> Vec<u8> {
        (0..self.players.len() as u8)
            .filter(|&p| !self.is_human(p) && !self.players[p as usize].bankrupt)
            .collect()
    }

    /// Adds points for `foul`: with `bot` alone, or with every bot (`None`).
    /// Every bot whose mood gets worse says so (an `Event::Mood`).
    pub fn add_grudge(&mut self, bot: Option<u8>, foul: Foul) {
        self.add_grudges(&[(bot, foul.points())]);
    }

    /// Adds several lots of points at once, so each bot speaks up only once.
    fn add_grudges(&mut self, adds: &[(Option<u8>, u32)]) {
        if !self.grudges.enabled {
            return;
        }
        let bots = self.bots();
        let before: Vec<Mood> = bots.iter().map(|&b| self.grudges.mood(b)).collect();
        for &(bot, points) in adds {
            match bot {
                Some(b) if !self.is_human(b) => {
                    let g = &mut self.grudges;
                    if g.against.len() < self.players.len() {
                        g.against.resize(self.players.len(), 0);
                    }
                    // A Trader who already dislikes you tells the others.
                    if self.players[b as usize].style == Style::Trader && g.mood(b) >= Mood::Wary {
                        g.infamy += (points as f64 * config::GRUDGE_GOSSIP).round() as u32;
                    }
                    g.against[b as usize] += points;
                }
                Some(_) => {}
                None => self.grudges.infamy += points,
            }
        }
        for (i, &b) in bots.iter().enumerate() {
            let mood = self.grudges.mood(b);
            if mood > before[i] {
                self.emit(Event::Mood { player: b, mood });
            }
        }
    }

    /// Call when you spend a token to throw again.
    pub(super) fn grudge_rerolled(&mut self) {
        self.grudges.reroll_turn = Some(self.turn_no);
    }

    /// Call on every landing: the first landing after a token re-roll on an
    /// unowned dark blue, or on what would complete a bot's set, counts.
    pub(super) fn grudge_landed(&mut self, p: u8, pos: u8) {
        if !self.is_human(p) || self.grudges.reroll_turn.take() != Some(self.turn_no) {
            return;
        }
        let Some(group) = super::board::space(pos).group else { return };
        if self.props[pos as usize].owner.is_some() || !group.is_street() || group == Group::Brown {
            return;
        }
        let n = group.members().len();
        let blocked = self.bots().into_iter().find(|&b| self.owned_in_group(b, group) + 1 == n);
        match blocked {
            Some(b) => {
                // The infamy reaches the blocked bot too: it adds up to the full amount.
                let others = config::GRUDGE_REROLL_BLOCK_OTHERS;
                self.add_grudges(&[(None, others), (Some(b), Foul::RerollBlock.points() - others)]);
            }
            None if group == Group::DarkBlue => self.add_grudge(None, Foul::RerollDarkBlue),
            None => {}
        }
    }

    /// Call when you turn down `from`'s offer, or take it (`accepted`).
    pub(super) fn grudge_answered(&mut self, from: u8, accepted: bool) {
        if self.is_human(from) || !self.grudges.enabled {
            return;
        }
        let g = &mut self.grudges;
        if g.rejected_in_row.len() < self.players.len() {
            g.rejected_in_row.resize(self.players.len(), 0);
        }
        let streak = &mut g.rejected_in_row[from as usize];
        if accepted {
            *streak = 0;
            return;
        }
        *streak += 1;
        if *streak >= config::GRUDGE_REJECT_STREAK {
            *streak = 0;
            self.add_grudge(Some(from), Foul::RejectStreak);
        }
    }
}
