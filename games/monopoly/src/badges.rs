//! Badges: one-off token rewards for wins, feats in a match and career
//! totals. What each is worth and needs lives in `config`.

use crate::config;
use crate::game::board::{Group, RAILROADS};
use crate::game::{HUMAN, View};
use crate::match_state::{Difficulty, Match};
use crate::profile::Stats;
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Badge {
    Rookie,
    Contender,
    Elite,
    Unreal,
    Speedrun,
    Blitz,
    Landslide,
    WireToWire,
    Comeback,
    LoneWolf,
    Unassisted,
    SoloWipe,
    Tycoon,
    Hotelier,
    Logistician,
    Jackpot,
    Antisocial,
    Veteran1,
    Veteran2,
    Veteran3,
    Landlord1,
    Landlord2,
    Landlord3,
    Developer1,
    Developer2,
    Developer3,
    Regular1,
    Regular2,
    Regular3,
    Champion1,
    Champion2,
    Champion3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Ladder,
    Feats,
    Moments,
    Career,
}

impl Section {
    pub const ALL: [Section; 4] = [Section::Ladder, Section::Feats, Section::Moments, Section::Career];

    pub fn title(self) -> &'static str {
        match self {
            Section::Ladder => "WINS",
            Section::Feats => "HOW YOU WIN  (Hard or Extra Hard)",
            Section::Moments => "MOMENTS IN A MATCH",
            Section::Career => "CAREER",
        }
    }
}

/// A career badge's running total, and what each tier needs.
pub enum Career {
    Wins,
    Rent,
    Buildings,
    Dailies,
    DailyWins,
}

impl Badge {
    pub const ALL: [Badge; 32] = {
        use Badge::*;
        [
            Rookie,
            Contender,
            Elite,
            Unreal,
            Speedrun,
            Blitz,
            Landslide,
            WireToWire,
            Comeback,
            LoneWolf,
            Unassisted,
            SoloWipe,
            Tycoon,
            Hotelier,
            Logistician,
            Jackpot,
            Antisocial,
            Veteran1,
            Veteran2,
            Veteran3,
            Landlord1,
            Landlord2,
            Landlord3,
            Developer1,
            Developer2,
            Developer3,
            Regular1,
            Regular2,
            Regular3,
            Champion1,
            Champion2,
            Champion3,
        ]
    };

    pub fn section(self) -> Section {
        use Badge::*;
        match self {
            Rookie | Contender | Elite | Unreal => Section::Ladder,
            Speedrun | Blitz | Landslide | WireToWire | Comeback | LoneWolf | Unassisted | SoloWipe => Section::Feats,
            Tycoon | Hotelier | Logistician | Jackpot | Antisocial => Section::Moments,
            _ => Section::Career,
        }
    }

    pub fn name(self) -> &'static str {
        use Badge::*;
        match self {
            Rookie => "Rookie",
            Contender => "Contender",
            Elite => "Elite",
            Unreal => "Unreal",
            Speedrun => "Speedrun",
            Blitz => "Blitz",
            Landslide => "Landslide",
            WireToWire => "Wire to Wire",
            Comeback => "Comeback",
            LoneWolf => "Lone Wolf",
            Unassisted => "Unassisted",
            SoloWipe => "Solo Wipe",
            Tycoon => "Tycoon",
            Hotelier => "Hotelier",
            Logistician => "Logistician",
            Jackpot => "Jackpot",
            Antisocial => "Antisocial",
            Veteran1 => "Veteran I",
            Veteran2 => "Veteran II",
            Veteran3 => "Veteran III",
            Landlord1 => "Landlord I",
            Landlord2 => "Landlord II",
            Landlord3 => "Landlord III",
            Developer1 => "Developer I",
            Developer2 => "Developer II",
            Developer3 => "Developer III",
            Regular1 => "Regular I",
            Regular2 => "Regular II",
            Regular3 => "Regular III",
            Champion1 => "Champion I",
            Champion2 => "Champion II",
            Champion3 => "Champion III",
        }
    }

    pub fn about(self) -> String {
        use Badge::*;
        let career = |what: &str| format!("{} {what} in all your matches.", self.target().map_or(0, |t| t.1));
        match self {
            Rookie => "Win a match on Easy.".into(),
            Contender => "Win a match on Medium.".into(),
            Elite => "Win a match on Hard.".into(),
            Unreal => "Win a match on Extra Hard.".into(),
            Speedrun => format!("Win in under {} rounds.", config::BADGE_SPEEDRUN_ROUNDS),
            Blitz => format!("Win in under {} rounds.", config::BADGE_BLITZ_ROUNDS),
            Landslide => format!("Win by a margin of {} or more.", config::BADGE_LANDSLIDE_MARGIN),
            WireToWire => "Be worth the most at the start of every one of your turns, and win.".into(),
            Comeback => format!("Win after trailing for {} of your turns in a row.", config::BADGE_COMEBACK_ROUNDS),
            LoneWolf => "Win without making a single trade.".into(),
            Unassisted => "Win without any paid advice.".into(),
            SoloWipe => "Bankrupt all three bots yourself.".into(),
            Tycoon => format!("Own {} complete colour sets at once.", config::BADGE_TYCOON_SETS),
            Hotelier => format!("Have hotels on every property of {} colour sets.", config::BADGE_HOTELIER_SETS),
            Logistician => "Own all four railroads.".into(),
            Jackpot => format!("Win a Free Parking pot of {} or more.", config::BADGE_JACKPOT),
            Antisocial => format!("Turn down {} trade offers in one match.", config::BADGE_ANTISOCIAL_REJECTS),
            Veteran1 | Veteran2 | Veteran3 => career("wins"),
            Landlord1 | Landlord2 | Landlord3 => career("rent collected"),
            Developer1 | Developer2 | Developer3 => career("houses and hotels built"),
            Regular1 | Regular2 | Regular3 => {
                format!("Complete {} daily challenges.", self.target().map_or(0, |t| t.1))
            }
            Champion1 | Champion2 | Champion3 => {
                format!("Finish {} daily challenges worth the most of everyone.", self.target().map_or(0, |t| t.1))
            }
        }
    }

    /// Single-width, and only from blocks, box drawing, arrows and simple
    /// shapes: symbols a terminal font lacks get borrowed from another font
    /// and sit off-centre in the emblem.
    pub fn icon(self) -> &'static str {
        use Badge::*;
        match self {
            Rookie => "▂",
            Contender => "▄",
            Elite => "▆",
            Unreal => "█",
            Speedrun => "»",
            Blitz => "▶",
            Landslide => "⇑",
            WireToWire => "═",
            Comeback => "↗",
            LoneWolf => "○",
            Unassisted => "□",
            SoloWipe => "■",
            Tycoon => "◆",
            Hotelier => "▓",
            Logistician => "╪",
            Jackpot => "¤",
            Antisocial => "×",
            Veteran1 | Veteran2 | Veteran3 => "●",
            Landlord1 | Landlord2 | Landlord3 => "⌂",
            Developer1 | Developer2 | Developer3 => "▲",
            Regular1 | Regular2 | Regular3 => "╬",
            Champion1 | Champion2 | Champion3 => "Ω",
        }
    }

    /// For a career badge: its tiers, lowest first, and which one it is.
    pub fn tiers(self) -> Option<([Badge; 3], usize)> {
        use Badge::*;
        let family = match self {
            Veteran1 | Veteran2 | Veteran3 => [Veteran1, Veteran2, Veteran3],
            Landlord1 | Landlord2 | Landlord3 => [Landlord1, Landlord2, Landlord3],
            Developer1 | Developer2 | Developer3 => [Developer1, Developer2, Developer3],
            Regular1 | Regular2 | Regular3 => [Regular1, Regular2, Regular3],
            Champion1 | Champion2 | Champion3 => [Champion1, Champion2, Champion3],
            _ => return None,
        };
        Some((family, family.iter().position(|&b| b == self).unwrap()))
    }

    pub fn tokens(self) -> u64 {
        config::badge_tokens(self)
    }

    /// The frame: bronze, silver, gold, or the rarest's pale violet. Career
    /// tiers go bronze, silver, gold.
    pub fn frame(self) -> Color {
        if let Some((_, tier)) = self.tiers() {
            return [Color::Rgb(205, 133, 72), Color::Rgb(196, 202, 214), Color::Rgb(255, 198, 66)][tier];
        }
        match self.tokens() {
            0..=5 => Color::Rgb(205, 133, 72),
            6..=10 => Color::Rgb(196, 202, 214),
            11..=20 => Color::Rgb(255, 198, 66),
            _ => Color::Rgb(214, 190, 255),
        }
    }

    /// For career badges: which total, and how much this tier needs.
    pub fn target(self) -> Option<(Career, i64)> {
        use Badge::*;
        let tier = |b: Badge| b.tiers().map_or(0, |t| t.1);
        Some(match self {
            Veteran1 | Veteran2 | Veteran3 => (Career::Wins, config::BADGE_VETERAN[tier(self)]),
            Landlord1 | Landlord2 | Landlord3 => (Career::Rent, config::BADGE_LANDLORD[tier(self)]),
            Developer1 | Developer2 | Developer3 => (Career::Buildings, config::BADGE_DEVELOPER[tier(self)]),
            Regular1 | Regular2 | Regular3 => (Career::Dailies, config::BADGE_REGULAR[tier(self)]),
            Champion1 | Champion2 | Champion3 => (Career::DailyWins, config::BADGE_CHAMPION[tier(self)]),
            _ => return None,
        })
    }
}

impl Career {
    pub fn value(&self, st: &Stats) -> i64 {
        match self {
            Career::Wins => st.by_difficulty.iter().map(|d| d.wins as i64).sum(),
            Career::Rent => st.rent_collected,
            Career::Buildings => (st.houses_built + st.hotels_built) as i64,
            Career::Dailies => st.daily_completed as i64,
            Career::DailyWins => st.daily_won as i64,
        }
    }
}

/// Career tiers the stats have reached.
pub fn career(st: &Stats) -> Vec<Badge> {
    Badge::ALL.into_iter().filter(|b| b.target().is_some_and(|(c, need)| c.value(st) >= need)).collect()
}

/// Feats on the board right now, in a match (the view is the board right
/// after an event).
pub fn moments(m: &Match, v: &View) -> Vec<Badge> {
    let mine = |p: u8| v.props[p as usize].owner == Some(HUMAN);
    let sets: Vec<Group> = Group::STREETS.into_iter().filter(|g| g.members().iter().all(|&p| mine(p))).collect();
    let hotel_sets = sets.iter().filter(|g| g.members().iter().all(|&p| v.props[p as usize].houses == 5)).count();
    let mut out = Vec::new();
    if sets.len() >= config::BADGE_TYCOON_SETS {
        out.push(Badge::Tycoon);
    }
    if hotel_sets >= config::BADGE_HOTELIER_SETS {
        out.push(Badge::Hotelier);
    }
    if RAILROADS.iter().all(|&p| mine(p)) {
        out.push(Badge::Logistician);
    }
    if m.recap.biggest_pot >= config::BADGE_JACKPOT {
        out.push(Badge::Jackpot);
    }
    if m.recap.offers_rejected >= config::BADGE_ANTISOCIAL_REJECTS {
        out.push(Badge::Antisocial);
    }
    out
}

/// Badges for how a won match went. A Head Start or a Forced Trade rules
/// them all out.
pub fn wins(m: &Match, margin: i64) -> Vec<Badge> {
    let g = &m.game;
    if g.winner != Some(HUMAN) || m.head_start || g.forced_used {
        return Vec::new();
    }
    let mut out = vec![match m.difficulty {
        Difficulty::Easy => Badge::Rookie,
        Difficulty::Medium => Badge::Contender,
        Difficulty::Hard => Badge::Elite,
        Difficulty::ExtraHard => Badge::Unreal,
    }];
    if !matches!(m.difficulty, Difficulty::Hard | Difficulty::ExtraHard) {
        return out;
    }
    let rounds = g.human_turns;
    let lead = &m.recap.leading;
    let longest_behind = lead.split(|&ahead| ahead).map(|run| run.len() as u32).max().unwrap_or(0);
    let feats = [
        (rounds < config::BADGE_SPEEDRUN_ROUNDS, Badge::Speedrun),
        (rounds < config::BADGE_BLITZ_ROUNDS, Badge::Blitz),
        (margin >= config::BADGE_LANDSLIDE_MARGIN, Badge::Landslide),
        (!lead.is_empty() && lead.iter().all(|&a| a), Badge::WireToWire),
        (longest_behind >= config::BADGE_COMEBACK_ROUNDS, Badge::Comeback),
        (m.recap.trades.is_empty(), Badge::LoneWolf),
        (m.advice.used == 0, Badge::Unassisted),
        (m.bankrupt_xp.len() >= 3, Badge::SoloWipe),
    ];
    out.extend(feats.into_iter().filter(|f| f.0).map(|f| f.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Rules;

    fn won(d: Difficulty) -> Match {
        let mut m = Match::new(d, Rules::default(), false, 1);
        m.game.winner = Some(HUMAN);
        m.game.human_turns = 60;
        m.recap.leading = vec![false, true, true];
        m.recap.trades.push(crate::recap::TradeNote { round: 2, partner: 1, gain: 0, completed: None });
        m.advice.used = 1;
        m
    }

    #[test]
    fn every_badge_has_a_name_a_reward_and_a_place() {
        for b in Badge::ALL {
            assert!(!b.name().is_empty() && b.tokens() > 0, "{b:?}");
            assert_eq!(b.icon().chars().count(), 1);
        }
        let total: u64 = Badge::ALL.iter().map(|b| b.tokens()).sum();
        assert!((400..=430).contains(&total), "{total}");
    }

    #[test]
    fn a_plain_win_gets_the_ladder_badge_only() {
        assert_eq!(wins(&won(Difficulty::Medium), 0), vec![Badge::Contender]);
        assert_eq!(wins(&won(Difficulty::Hard), 0), vec![Badge::Elite]);
    }

    #[test]
    fn feats_count_on_hard_and_up() {
        let mut m = won(Difficulty::ExtraHard);
        m.game.human_turns = 20;
        m.recap.leading = vec![true; 20];
        m.recap.trades.clear();
        m.advice.used = 0;
        m.bankrupt_xp = vec![(1, 0), (2, 0), (3, 0)];
        let got = wins(&m, 5000);
        for b in [
            Badge::Unreal,
            Badge::Speedrun,
            Badge::Blitz,
            Badge::Landslide,
            Badge::WireToWire,
            Badge::LoneWolf,
            Badge::Unassisted,
            Badge::SoloWipe,
        ] {
            assert!(got.contains(&b), "{b:?} in {got:?}");
        }
        // The same match on Medium: just the ladder.
        m.difficulty = Difficulty::Medium;
        assert_eq!(wins(&m, 5000), vec![Badge::Contender]);
    }

    #[test]
    fn comebacks_count_the_longest_run_behind() {
        let mut m = won(Difficulty::Hard);
        m.recap.leading = [vec![true; 3], vec![false; 20], vec![true; 2]].concat();
        assert!(wins(&m, 0).contains(&Badge::Comeback));
        m.recap.leading = [vec![false; 19], vec![true], vec![false; 19], vec![true]].concat();
        assert!(!wins(&m, 0).contains(&Badge::Comeback));
    }

    #[test]
    fn a_head_start_or_forced_trade_rules_out_win_badges() {
        let mut m = won(Difficulty::Hard);
        m.head_start = true;
        assert!(wins(&m, 0).is_empty());
        let mut m = won(Difficulty::Hard);
        m.game.forced_used = true;
        assert!(wins(&m, 0).is_empty());
    }

    #[test]
    fn moments_read_the_board() {
        let m = Match::new(Difficulty::Easy, Rules::default(), false, 1);
        let mut v = m.game.view();
        assert!(moments(&m, &v).is_empty());
        for &p in &RAILROADS {
            v.props[p as usize].owner = Some(HUMAN);
        }
        let sets = [Group::Brown, Group::LightBlue, Group::Pink, Group::Orange];
        for g in sets {
            for &p in g.members() {
                v.props[p as usize].owner = Some(HUMAN);
            }
        }
        for g in &sets[..2] {
            for &p in g.members() {
                v.props[p as usize].houses = 5;
            }
        }
        assert_eq!(moments(&m, &v), vec![Badge::Tycoon, Badge::Hotelier, Badge::Logistician]);
    }

    #[test]
    fn career_tiers_follow_the_stats() {
        let mut st = Stats::default();
        st.by_difficulty[0].wins = 7;
        st.by_difficulty[2].wins = 3;
        st.rent_collected = 60_000;
        st.houses_built = 40;
        st.hotels_built = 10;
        assert_eq!(career(&st), vec![Badge::Veteran1, Badge::Landlord1, Badge::Landlord2, Badge::Developer1]);
    }
}
