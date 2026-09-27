//! The 13 boxes of the score card and how dice score in them.

use crate::config::{UPPER_BONUS, UPPER_BONUS_THRESHOLD};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    Ones,
    Twos,
    Threes,
    Fours,
    Fives,
    Sixes,
    ThreeKind,
    FourKind,
    House,
    SmallStraight,
    BigStraight,
    Yahtzee,
    Any,
}

impl Category {
    pub const ALL: [Category; 13] = [
        Category::Ones,
        Category::Twos,
        Category::Threes,
        Category::Fours,
        Category::Fives,
        Category::Sixes,
        Category::ThreeKind,
        Category::FourKind,
        Category::House,
        Category::SmallStraight,
        Category::BigStraight,
        Category::Yahtzee,
        Category::Any,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Category {
        Self::ALL[i]
    }

    pub fn name(self) -> &'static str {
        match self {
            Category::Ones => "Ones",
            Category::Twos => "Twos",
            Category::Threes => "Threes",
            Category::Fours => "Fours",
            Category::Fives => "Fives",
            Category::Sixes => "Sixes",
            Category::ThreeKind => "3 of a kind",
            Category::FourKind => "4 of a kind",
            Category::House => "House",
            Category::SmallStraight => "Small straight",
            Category::BigStraight => "Big straight",
            Category::Yahtzee => "Yahtzee",
            Category::Any => "Any",
        }
    }

    pub fn rule(self) -> &'static str {
        match self {
            Category::Ones => "1 x number of ones",
            Category::Twos => "2 x number of twos",
            Category::Threes => "3 x number of threes",
            Category::Fours => "4 x number of fours",
            Category::Fives => "5 x number of fives",
            Category::Sixes => "6 x number of sixes",
            Category::ThreeKind => "3 of the same: sum of all dice",
            Category::FourKind => "4 of the same: sum of all dice",
            Category::House => "3 of a kind + a pair: 25",
            Category::SmallStraight => "1-4, 2-5 or 3-6: 30",
            Category::BigStraight => "1-5 or 2-6: 40",
            Category::Yahtzee => "5 of the same: 50",
            Category::Any => "Sum of all dice",
        }
    }
}

/// `counts[f]` = how many dice show face `f` (index 0 unused).
pub fn counts_of(dice: &[u8; 5]) -> [u8; 7] {
    let mut c = [0u8; 7];
    for &d in dice {
        if (1..=6).contains(&d) {
            c[d as usize] += 1;
        }
    }
    c
}

/// Score for dice given as face counts (`counts[1..=6]`).
pub fn score_counts(cat: Category, counts: &[u8; 7]) -> u32 {
    let sum: u32 = (1..=6).map(|f| f as u32 * counts[f] as u32).sum();
    let max_same = *counts[1..=6].iter().max().unwrap();
    let has_run = |from: usize, len: usize| (from..from + len).all(|f| counts[f] > 0);
    match cat {
        Category::Ones
        | Category::Twos
        | Category::Threes
        | Category::Fours
        | Category::Fives
        | Category::Sixes => {
            let face = cat.index() + 1;
            face as u32 * counts[face] as u32
        }
        Category::ThreeKind => {
            if max_same >= 3 {
                sum
            } else {
                0
            }
        }
        Category::FourKind => {
            if max_same >= 4 {
                sum
            } else {
                0
            }
        }
        Category::House => {
            let has3 = counts[1..=6].contains(&3);
            let has2 = counts[1..=6].contains(&2);
            if has3 && has2 { 25 } else { 0 }
        }
        Category::SmallStraight => {
            if has_run(1, 4) || has_run(2, 4) || has_run(3, 4) {
                30
            } else {
                0
            }
        }
        Category::BigStraight => {
            if has_run(1, 5) || has_run(2, 5) {
                40
            } else {
                0
            }
        }
        Category::Yahtzee => {
            if max_same == 5 {
                50
            } else {
                0
            }
        }
        Category::Any => sum,
    }
}

pub fn score(cat: Category, dice: &[u8; 5]) -> u32 {
    if dice.contains(&0) {
        return 0;
    }
    score_counts(cat, &counts_of(dice))
}

pub fn is_yahtzee(dice: &[u8; 5]) -> bool {
    dice[0] != 0 && dice.iter().all(|&d| d == dice[0])
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scorecard {
    pub scores: [Option<u32>; 13],
}

impl Scorecard {
    pub fn get(&self, cat: Category) -> Option<u32> {
        self.scores[cat.index()]
    }

    pub fn is_open(&self, cat: Category) -> bool {
        self.scores[cat.index()].is_none()
    }

    pub fn upper_sum(&self) -> u32 {
        self.scores[..6].iter().flatten().sum()
    }

    pub fn bonus(&self) -> u32 {
        if self.upper_sum() >= UPPER_BONUS_THRESHOLD {
            UPPER_BONUS
        } else {
            0
        }
    }

    pub fn lower_sum(&self) -> u32 {
        self.scores[6..].iter().flatten().sum()
    }

    pub fn total(&self) -> u32 {
        self.upper_sum() + self.bonus() + self.lower_sum()
    }

    pub fn filled(&self) -> usize {
        self.scores.iter().filter(|s| s.is_some()).count()
    }

    pub fn is_full(&self) -> bool {
        self.filled() == 13
    }

    /// Bit `i` set = category `i` already used.
    pub fn mask(&self) -> u16 {
        self.scores
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_some())
            .fold(0, |m, (i, _)| m | (1 << i))
    }

    pub fn open(&self) -> impl Iterator<Item = Category> + '_ {
        Category::ALL.into_iter().filter(|c| self.is_open(*c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Category::*;

    #[test]
    fn upper_section() {
        assert_eq!(score(Ones, &[1, 1, 2, 3, 1]), 3);
        assert_eq!(score(Sixes, &[6, 6, 6, 6, 1]), 24);
        assert_eq!(score(Fours, &[1, 2, 3, 5, 6]), 0);
    }

    #[test]
    fn of_a_kind() {
        assert_eq!(score(ThreeKind, &[3, 3, 3, 4, 5]), 18);
        assert_eq!(score(ThreeKind, &[3, 3, 2, 4, 5]), 0);
        assert_eq!(score(FourKind, &[2, 2, 2, 2, 6]), 14);
        assert_eq!(score(FourKind, &[2, 2, 2, 6, 6]), 0);
        assert_eq!(score(ThreeKind, &[5, 5, 5, 5, 5]), 25);
        assert_eq!(score(FourKind, &[5, 5, 5, 5, 5]), 25);
    }

    #[test]
    fn house_needs_three_and_two() {
        assert_eq!(score(House, &[2, 2, 3, 3, 3]), 25);
        assert_eq!(score(House, &[2, 2, 2, 2, 3]), 0);
        assert_eq!(score(House, &[4, 4, 4, 4, 4]), 0);
    }

    #[test]
    fn straights() {
        assert_eq!(score(SmallStraight, &[1, 2, 3, 4, 6]), 30);
        assert_eq!(score(SmallStraight, &[3, 4, 5, 6, 6]), 30);
        assert_eq!(score(SmallStraight, &[2, 3, 4, 5, 1]), 30);
        assert_eq!(score(SmallStraight, &[1, 2, 3, 5, 6]), 0);
        assert_eq!(score(BigStraight, &[5, 4, 3, 2, 1]), 40);
        assert_eq!(score(BigStraight, &[2, 3, 4, 5, 6]), 40);
        assert_eq!(score(BigStraight, &[1, 2, 3, 4, 6]), 0);
    }

    #[test]
    fn yahtzee_and_any() {
        assert_eq!(score(Yahtzee, &[6, 6, 6, 6, 6]), 50);
        assert_eq!(score(Yahtzee, &[6, 6, 6, 6, 5]), 0);
        assert_eq!(score(Any, &[1, 2, 3, 4, 6]), 16);
    }

    #[test]
    fn bonus() {
        let mut card = Scorecard::default();
        for (i, v) in [3, 6, 9, 12, 15, 18].into_iter().enumerate() {
            card.scores[i] = Some(v);
        }
        assert_eq!(card.upper_sum(), 63);
        assert_eq!(card.bonus(), 35);
        card.scores[0] = Some(2);
        assert_eq!(card.bonus(), 0);
    }
}
