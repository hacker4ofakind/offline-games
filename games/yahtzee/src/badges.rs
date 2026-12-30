//! Badges: one-off token rewards for wins, feats in a match and career
//! totals. What each is worth and needs lives in `config`.

use crate::config;
use crate::game::{Difficulty, Match, ROUNDS, Side};
use crate::profile::Stats;
use crate::scoring::Category;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Badge {
    Rookie,
    Contender,
    Elite,
    PhotoFinish,
    Landslide,
    WireToWire,
    Comeback,
    Purist,
    Lopsided,
    Natural,
    DoubleTake,
    Club,
    CleanSheet,
    Overflow,
    BuzzerBeater,
    Veteran1,
    Veteran2,
    Veteran3,
    HotHand1,
    HotHand2,
    HotHand3,
    Bookkeeper1,
    Bookkeeper2,
    Bookkeeper3,
    Regular1,
    Regular2,
    Regular3,
    Champion1,
    Champion2,
    Champion3,
}

use Badge::*;

/// Reads a running total.
type Total = fn(&Stats) -> u32;

impl Badge {
    /// What a career badge counts, and how much each tier needs.
    fn career(self) -> Option<(Total, [u32; 3])> {
        Some(match self {
            Veteran1 | Veteran2 | Veteran3 => {
                (|st| st.by_difficulty.iter().map(|d| d.wins).sum(), config::BADGE_VETERAN)
            }
            HotHand1 | HotHand2 | HotHand3 => (|st| st.yahtzees, config::BADGE_HOT_HAND),
            Bookkeeper1 | Bookkeeper2 | Bookkeeper3 => (|st| st.upper_bonuses, config::BADGE_BOOKKEEPER),
            Regular1 | Regular2 | Regular3 => (|st| st.daily_completed, config::BADGE_REGULAR),
            Champion1 | Champion2 | Champion3 => (|st| st.daily_won, config::BADGE_CHAMPION),
            _ => return None,
        })
    }
}

impl arcade::badges::Badge for Badge {
    type Stats = Stats;
    const SECTIONS: &'static [&'static str] =
        &["WINS", "HOW YOU WIN  (Hard only)", "MOMENTS IN A MATCH  (win or lose)", "CAREER"];
    const GRADES: [u64; 3] = [3, 5, 7];
    const ALL: &'static [Badge] = &[
        Rookie,
        Contender,
        Elite,
        PhotoFinish,
        Landslide,
        WireToWire,
        Comeback,
        Purist,
        Lopsided,
        Natural,
        DoubleTake,
        Club,
        CleanSheet,
        Overflow,
        BuzzerBeater,
        Veteran1,
        Veteran2,
        Veteran3,
        HotHand1,
        HotHand2,
        HotHand3,
        Bookkeeper1,
        Bookkeeper2,
        Bookkeeper3,
        Regular1,
        Regular2,
        Regular3,
        Champion1,
        Champion2,
        Champion3,
    ];

    fn section(self) -> usize {
        match self {
            Rookie | Contender | Elite => 0,
            PhotoFinish | Landslide | WireToWire | Comeback | Purist | Lopsided => 1,
            Natural | DoubleTake | Club | CleanSheet | Overflow | BuzzerBeater => 2,
            _ => 3,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Rookie => "Rookie",
            Contender => "Contender",
            Elite => "Elite",
            PhotoFinish => "Photo Finish",
            Landslide => "Landslide",
            WireToWire => "Wire to Wire",
            Comeback => "Comeback",
            Purist => "Purist",
            Lopsided => "Lopsided",
            Natural => "Natural",
            DoubleTake => "Double Take",
            Club => "320 Club",
            CleanSheet => "Clean Sheet",
            Overflow => "Overflow",
            BuzzerBeater => "Buzzer Beater",
            Veteran1 => "Veteran I",
            Veteran2 => "Veteran II",
            Veteran3 => "Veteran III",
            HotHand1 => "Hot Hand I",
            HotHand2 => "Hot Hand II",
            HotHand3 => "Hot Hand III",
            Bookkeeper1 => "Bookkeeper I",
            Bookkeeper2 => "Bookkeeper II",
            Bookkeeper3 => "Bookkeeper III",
            Regular1 => "Regular I",
            Regular2 => "Regular II",
            Regular3 => "Regular III",
            Champion1 => "Champion I",
            Champion2 => "Champion II",
            Champion3 => "Champion III",
        }
    }

    fn about(self) -> String {
        let need = self.career().zip(self.tiers()).map_or(0, |((_, needs), (_, tier))| needs[tier]);
        let s = if need == 1 { "" } else { "s" };
        match self {
            Rookie => "Beat the Easy bot.".into(),
            Contender => "Beat the Medium bot.".into(),
            Elite => "Beat the Hard bot.".into(),
            PhotoFinish => format!("Win by {} points or fewer.", config::BADGE_PHOTO_FINISH_MARGIN),
            Landslide => format!("Win by {} points or more.", config::BADGE_LANDSLIDE_MARGIN),
            WireToWire => "Be ahead after every single round.".into(),
            Comeback => format!("Win after being {} points or more behind.", config::BADGE_COMEBACK_GAP),
            Purist => "Win without a 4th roll.".into(),
            Lopsided => "Win without the left section bonus.".into(),
            Natural => "Roll a Yahtzee with the first roll of a turn.".into(),
            DoubleTake => "Roll a Yahtzee in two different turns of one match.".into(),
            Club => format!("Score {} points or more.", config::BADGE_CLUB_SCORE),
            CleanSheet => "Finish without a 0 in any box and without a 4th roll.".into(),
            Overflow => format!("Get {} points in the left section, bonus not counted.", config::BADGE_OVERFLOW),
            BuzzerBeater => format!("Score a Yahtzee in round {ROUNDS}."),
            Veteran1 | Veteran2 | Veteran3 => format!("Win {need} matches."),
            HotHand1 | HotHand2 | HotHand3 => format!("Roll {need} Yahtzees in all your matches."),
            Bookkeeper1 | Bookkeeper2 | Bookkeeper3 => format!("Get the left section bonus {need} times."),
            Regular1 | Regular2 | Regular3 => format!("Complete {need} daily challenges."),
            Champion1 | Champion2 | Champion3 => format!("Beat the bot in {need} daily challenge{s} you complete."),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Rookie => "▂",
            Contender => "▄",
            Elite => "█",
            PhotoFinish => "▌",
            Landslide => "⇑",
            WireToWire => "═",
            Comeback => "↗",
            Purist => "□",
            Lopsided => "▙",
            Natural => "◆",
            DoubleTake => "▚",
            Club => "▲",
            CleanSheet => "○",
            Overflow => "▓",
            BuzzerBeater => "»",
            Veteran1 | Veteran2 | Veteran3 => "●",
            HotHand1 | HotHand2 | HotHand3 => "■",
            Bookkeeper1 | Bookkeeper2 | Bookkeeper3 => "≡",
            Regular1 | Regular2 | Regular3 => "╬",
            Champion1 | Champion2 | Champion3 => "Ω",
        }
    }

    fn tokens(self) -> u64 {
        config::badge_tokens(self)
    }

    fn tiers(self) -> Option<([Badge; 3], usize)> {
        let families = [
            [Veteran1, Veteran2, Veteran3],
            [HotHand1, HotHand2, HotHand3],
            [Bookkeeper1, Bookkeeper2, Bookkeeper3],
            [Regular1, Regular2, Regular3],
            [Champion1, Champion2, Champion3],
        ];
        families.into_iter().find_map(|f| f.iter().position(|&b| b == self).map(|tier| (f, tier)))
    }

    fn target(self, st: &Stats) -> Option<(i64, i64)> {
        let ((total, needs), (_, tier)) = self.career().zip(self.tiers())?;
        Some((total(st) as i64, needs[tier] as i64))
    }

    /// A win at each difficulty is in the statistics too, so wins from before
    /// there were badges count.
    fn reached(self, st: &Stats) -> bool {
        let beat = |d: Difficulty| st.by_difficulty[d.index()].wins > 0;
        match self {
            Rookie => beat(Difficulty::Easy),
            Contender => beat(Difficulty::Medium),
            Elite => beat(Difficulty::Hard),
            _ => self.target(st).is_some_and(|(now, need)| now >= need),
        }
    }
}

fn pick<const N: usize>(all: [(bool, Badge); N]) -> Vec<Badge> {
    all.into_iter().filter(|b| b.0).map(|b| b.1).collect()
}

fn no_extra_rolls(m: &Match) -> bool {
    m.tokens_spent == 0 && !m.wait_used
}

/// Moments that have happened in a match so far, whoever wins.
pub fn moments(m: &Match) -> Vec<Badge> {
    let card = m.card(Side::Player);
    let r = &m.recap;
    let last_yahtzee = |t: &crate::recap::TurnNote| t.round == ROUNDS && t.cat == Category::Yahtzee && t.points > 0;
    pick([
        (r.natural, Natural),
        (r.yahtzee_rounds.len() >= 2, DoubleTake),
        (card.is_full() && m.total(Side::Player) >= config::BADGE_CLUB_SCORE, Club),
        (card.is_full() && card.scores.iter().flatten().all(|&s| s > 0) && no_extra_rolls(m), CleanSheet),
        (card.upper_sum() >= config::BADGE_OVERFLOW, Overflow),
        (r.turns.iter().any(last_yahtzee), BuzzerBeater),
    ])
}

/// Badges for how a finished match against Hard was won.
pub fn feats(m: &Match) -> Vec<Badge> {
    let [player, bot] = m.totals();
    if m.difficulty != Difficulty::Hard || player <= bot {
        return Vec::new();
    }
    let margin = player - bot;
    let gaps = &m.recap.gaps;
    pick([
        (margin <= config::BADGE_PHOTO_FINISH_MARGIN, PhotoFinish),
        (margin >= config::BADGE_LANDSLIDE_MARGIN, Landslide),
        // A match begun before rounds were noted down can't show it.
        (gaps.len() == ROUNDS as usize && gaps.iter().all(|g| g.1 > 0), WireToWire),
        (gaps.iter().any(|g| g.1 <= -config::BADGE_COMEBACK_GAP), Comeback),
        (no_extra_rolls(m), Purist),
        (m.bonus(Side::Player) == 0, Lopsided),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::solver::{Solve, Strategy};
    use crate::recap::TurnNote;
    use arcade::badges::Badge as _;
    use std::sync::atomic::AtomicU32;

    /// A finished Hard match: 208 (bonus included, two 0s) against 188, in the
    /// lead except after round 1, one token spent.
    fn won() -> Match {
        let mut m = Match::new(Difficulty::Hard);
        m.cards[0].scores = [3, 6, 9, 12, 15, 18, 20, 15, 25, 30, 0, 0, 20].map(Some);
        m.cards[1].scores = [3, 6, 9, 12, 15, 18, 20, 0, 25, 30, 0, 0, 15].map(Some);
        m.round = 14;
        m.tokens_spent = 1;
        m.recap.gaps = (1..=13).map(|r| (r, if r == 1 { -3 } else { 5 })).collect();
        m
    }

    fn margin(by: i32) -> Match {
        let mut m = won();
        m.cards[1].scores[12] = Some((35 - by) as u32);
        assert_eq!(m.totals()[0] as i32 - m.totals()[1] as i32, by);
        m
    }

    #[test]
    fn every_badge_has_a_name_a_reward_and_a_place() {
        for (i, &b) in Badge::ALL.iter().enumerate() {
            assert!(b.name().chars().count() <= 15 && !b.about().is_empty() && b.tokens() > 0, "{b:?}");
            assert_eq!(b.icon().chars().count(), 1);
            assert!(!Badge::ALL[..i].contains(&b));
        }
        for s in 0..Badge::SECTIONS.len() {
            let shown = Badge::ALL.iter().filter(|b| b.section() == s && b.tiers().is_none_or(|t| t.1 == 0)).count();
            assert!((1..=6).contains(&shown), "a 100-wide window has room for 6 in a row");
        }
        let total: u64 = Badge::ALL.iter().map(|b| b.tokens()).sum();
        assert!((165..=185).contains(&total), "{total}");
    }

    #[test]
    fn beating_each_bot() {
        for (d, badge) in Difficulty::ALL.into_iter().zip([Rookie, Contender, Elite]) {
            let mut st = Stats::default();
            assert!(!badge.reached(&st));
            st.by_difficulty[d.index()].wins = 1;
            let got: Vec<Badge> = Badge::ALL.iter().copied().filter(|b| b.reached(&st)).collect();
            assert_eq!(got, [badge]);
        }
    }

    #[test]
    fn a_plain_win_has_no_feats_and_neither_has_a_loss_or_an_easier_bot() {
        assert_eq!(feats(&won()), []);
        let mut lost = margin(-3);
        lost.tokens_spent = 0;
        assert_eq!(feats(&lost), []);
        assert_eq!(feats(&margin(0)), [], "a tie isn't a win");
        for d in [Difficulty::Easy, Difficulty::Medium] {
            let mut m = margin(4);
            m.difficulty = d;
            assert_eq!(feats(&m), []);
        }
    }

    #[test]
    fn photo_finish() {
        assert_eq!(feats(&margin(5)), [PhotoFinish]);
        assert_eq!(feats(&margin(6)), []);
    }

    #[test]
    fn landslide() {
        let mut m = won();
        m.cards[1].scores[9] = Some(0);
        m.cards[1].scores[12] = Some(10);
        assert_eq!(m.totals()[0] - m.totals()[1], 55);
        assert_eq!(feats(&m), []);
        m.cards[1].scores[6] = Some(0);
        assert_eq!(feats(&m), [Landslide], "exactly 75");
    }

    #[test]
    fn wire_to_wire() {
        let mut m = won();
        m.recap.gaps[0].1 = 0;
        assert_eq!(feats(&m), [], "level isn't ahead");
        m.recap.gaps[0].1 = 1;
        assert_eq!(feats(&m), [WireToWire]);
        m.recap.gaps.remove(0);
        assert_eq!(feats(&m), [], "a round is missing");
    }

    #[test]
    fn comeback() {
        let mut m = won();
        m.recap.gaps[4].1 = -39;
        assert_eq!(feats(&m), []);
        m.recap.gaps[4].1 = -40;
        assert_eq!(feats(&m), [Comeback]);
    }

    #[test]
    fn purist() {
        let mut m = won();
        m.tokens_spent = 0;
        assert_eq!(feats(&m), [Purist]);
        m.wait_used = true;
        assert_eq!(feats(&m), [], "a waited-for token is a 4th roll too");
    }

    #[test]
    fn lopsided() {
        let mut m = won();
        m.cards[0].scores[5] = Some(12);
        m.cards[1].scores[5] = Some(12);
        m.cards[1].scores[12] = Some(20);
        assert_eq!(m.bonus(Side::Player), 0);
        assert_eq!(feats(&m), [Lopsided]);
    }

    #[test]
    fn natural_and_double_take_come_from_the_rolls() {
        let mut m = Match::new(Difficulty::Easy);
        // Dice that are all held can't change, so set up the roll's result.
        m.note_yahtzee(2);
        assert_eq!(moments(&m), []);
        m.note_yahtzee(3);
        assert_eq!(moments(&m), [], "twice in the same turn is one");
        m.round = 2;
        m.note_yahtzee(1);
        assert_eq!(moments(&m), [Natural, DoubleTake]);
        let mut m = Match::new(Difficulty::Easy);
        m.turn = Side::Bot;
        m.note_yahtzee(1);
        assert_eq!(moments(&m), [], "the bot's don't count");
    }

    #[test]
    fn the_320_club() {
        let mut m = won();
        m.cards[0].scores = [3, 6, 9, 12, 15, 18, 26, 26, 25, 30, 40, 50, 0].map(Some);
        assert_eq!(m.total(Side::Player), 295);
        assert_eq!(moments(&m), []);
        m.cards[0].scores[12] = Some(24);
        m.cards[0].scores[10] = Some(0);
        assert_eq!(m.total(Side::Player), 279);
        m.cards[0].scores[10] = Some(40);
        assert_eq!(m.total(Side::Player), 319);
        assert!(!moments(&m).contains(&Club));
        m.cards[0].scores[12] = Some(25);
        assert!(moments(&m).contains(&Club));
    }

    #[test]
    fn clean_sheet() {
        let mut m = won();
        m.cards[0].scores[10] = Some(40);
        assert_eq!(moments(&m), []);
        m.cards[0].scores[11] = None;
        assert_eq!(moments(&m), [], "not until the last box");
        m.cards[0].scores[11] = Some(50);
        assert_eq!(moments(&m), [], "a token was spent");
        m.tokens_spent = 0;
        assert_eq!(moments(&m), [CleanSheet]);
    }

    #[test]
    fn overflow() {
        let mut m = Match::new(Difficulty::Easy);
        m.cards[0].scores[3] = Some(16);
        m.cards[0].scores[4] = Some(25);
        m.cards[0].scores[5] = Some(24);
        m.cards[0].scores[2] = Some(9);
        assert_eq!(moments(&m), [], "74, and the bonus doesn't count");
        m.cards[0].scores[0] = Some(1);
        assert_eq!(moments(&m), [Overflow], "exactly 75");
    }

    #[test]
    fn buzzer_beater() {
        let note = |round, cat, points| TurnNote { round, cat, points, gain: 0.0, cost: 0.0, better: None };
        for (t, want) in [
            (note(13, Category::Yahtzee, 50), true),
            (note(12, Category::Yahtzee, 50), false),
            (note(13, Category::Yahtzee, 0), false),
            (note(13, Category::Any, 30), false),
        ] {
            let mut m = Match::new(Difficulty::Easy);
            m.recap.turns.push(t.clone());
            assert_eq!(moments(&m).contains(&BuzzerBeater), want, "{t:?}");
        }
    }

    #[test]
    fn career_tiers_follow_the_stats() {
        let reach = |set: &dyn Fn(&mut Stats, u32), needs: [u32; 3], family: [Badge; 3]| {
            for (tier, need) in needs.into_iter().enumerate() {
                let mut st = Stats::default();
                set(&mut st, need - 1);
                assert!(!family[tier].reached(&st), "{:?}", family[tier]);
                set(&mut st, need);
                assert!(family[..=tier].iter().all(|b| b.reached(&st)));
            }
        };
        reach(&|st, n| st.by_difficulty[1].wins = n, [10, 50, 150], [Veteran1, Veteran2, Veteran3]);
        reach(&|st, n| st.yahtzees = n, [5, 25, 100], [HotHand1, HotHand2, HotHand3]);
        reach(&|st, n| st.upper_bonuses = n, [10, 50, 150], [Bookkeeper1, Bookkeeper2, Bookkeeper3]);
        reach(&|st, n| st.daily_completed = n, [5, 25, 100], [Regular1, Regular2, Regular3]);
        reach(&|st, n| st.daily_won = n, [1, 10, 50], [Champion1, Champion2, Champion3]);
    }

    /// How often a perfect player without 4th rolls earns each badge.
    /// `cargo test --release -p yahtzee badge_rates -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn badge_rates() {
        const GAMES: usize = 4000;
        let brain = Strategy::solve(Solve::default(), &AtomicU32::new(0));
        let mut counts = std::collections::HashMap::new();
        let mut wins = 0;
        let mut left = Vec::new();
        for _ in 0..GAMES {
            let m = crate::daily::tests::play(Match::new(Difficulty::Hard), [&brain, &brain], Difficulty::Hard);
            left.push(m.card(Side::Player).upper_sum());
            wins += (m.total(Side::Player) > m.total(Side::Bot)) as usize;
            for b in moments(&m).into_iter().chain(feats(&m)) {
                *counts.entry(b).or_insert(0) += 1;
            }
        }
        println!("won {:.1}%", wins as f32 * 100.0 / GAMES as f32);
        for least in [70, 72, 75, 78, 80, 84] {
            let n = left.iter().filter(|&&u| u >= least).count();
            println!("left section {least}+: {:.2}%", n as f32 * 100.0 / GAMES as f32);
        }
        for &b in &Badge::ALL[3..15] {
            let n = counts.get(&b).copied().unwrap_or(0);
            println!("{:<14} {:>5.1}%", b.name(), n as f32 * 100.0 / GAMES as f32);
        }
        for b in [Natural, DoubleTake, Club, CleanSheet, Overflow, BuzzerBeater] {
            let n = counts.get(&b).copied().unwrap_or(0);
            assert!(n * 100 < GAMES * 13, "{b:?} isn't rare: {n} of {GAMES}");
        }
    }
}
