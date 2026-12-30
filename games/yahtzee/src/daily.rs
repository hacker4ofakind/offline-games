//! The daily challenge: a match against Hard with a twist that depends on the
//! weekday. The bookkeeping is `arcade::daily`'s.

use crate::config;
use crate::game::{Difficulty, Match, Rules, Side};
use crate::scoring::Category;
use arcade::daily::{DailyTag, Outcome, date, seed};
use arcade::rng::Rng;
use chrono::{Datelike, Weekday};
use serde::{Deserialize, Serialize};

pub type DailyState = arcade::daily::DailyState<DailyResult>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Twist {
    BonusRush,
    Headwind,
    HalfFinished,
    ShortHands,
    DoubleFriday,
    LeftFirst,
    FreeRolls,
}

impl Twist {
    pub fn of(day: i64) -> Twist {
        match date(day).weekday() {
            Weekday::Mon => Twist::BonusRush,
            Weekday::Tue => Twist::Headwind,
            Weekday::Wed => Twist::HalfFinished,
            Weekday::Thu => Twist::ShortHands,
            Weekday::Fri => Twist::DoubleFriday,
            Weekday::Sat => Twist::LeftFirst,
            Weekday::Sun => Twist::FreeRolls,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Twist::BonusRush => "Bonus rush",
            Twist::Headwind => "Headwind",
            Twist::HalfFinished => "Half-finished",
            Twist::ShortHands => "Short hands",
            Twist::DoubleFriday => "Double Friday",
            Twist::LeftFirst => "Left first",
            Twist::FreeRolls => "Free rolls",
        }
    }
}

/// The day's twist in a sentence, with that day's own boxes.
pub fn about(day: i64) -> String {
    let d = config::DAILY;
    match Twist::of(day) {
        Twist::BonusRush => {
            format!("The left section bonus is {} points instead of {}.", d.rush_bonus, config::UPPER_BONUS)
        }
        Twist::Headwind => format!("The bot starts {} points ahead.", d.headwind),
        Twist::HalfFinished => {
            let filled: Vec<String> =
                prefilled(day).iter().map(|(c, points)| format!("{points} in {}", c.name())).collect();
            format!("You both start in round {} with the same boxes filled: {}.", filled.len() + 1, filled.join(", "))
        }
        Twist::ShortHands => "Everyone gets two rolls a turn instead of three.".into(),
        Twist::DoubleFriday => format!("{} counts double today, for both of you.", double_box(day).name()),
        Twist::LeftFirst => "You both have to fill the whole left section before you can use the right one.".into(),
        Twist::FreeRolls => "You get four rolls every turn. The bot gets three.".into(),
    }
}

/// What depends on the day but not on the attempt.
fn day_rng(day: i64) -> Rng {
    Rng::new(seed(day, 0))
}

fn double_box(day: i64) -> Category {
    Category::from_index(6 + day_rng(day).below(7) as usize)
}

/// Two boxes from each section, with the points a decent player gets there.
fn prefilled(day: i64) -> Vec<(Category, u32)> {
    let mut left: Vec<(Category, u32)> = (0..6).map(|i| (Category::from_index(i), 3 * (i as u32 + 1))).collect();
    let mut right = vec![
        (Category::ThreeKind, 22),
        (Category::FourKind, 18),
        (Category::House, 25),
        (Category::SmallStraight, 30),
        (Category::Any, 23),
    ];
    let mut rng = day_rng(day);
    rng.shuffle(&mut left);
    rng.shuffle(&mut right);
    let mut out: Vec<_> = left.into_iter().take(2).chain(right.into_iter().take(2)).collect();
    out.sort_by_key(|(c, _)| c.index());
    out
}

/// How a finished attempt went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyResult {
    pub player: u32,
    pub bot: u32,
}

impl Outcome for DailyResult {
    const ATTEMPTS: u8 = config::DAILY.attempts;
    const MAX_STREAK_BONUS: u64 = config::DAILY.max_streak_bonus;
    fn place(&self) -> u8 {
        if self.player >= self.bot { 1 } else { 2 }
    }
    fn won(&self) -> bool {
        self.player > self.bot
    }
    fn tokens(&self) -> u64 {
        let d = config::DAILY;
        let steps = (self.player as i64 - self.bot as i64) / d.points_per_token;
        (d.base_tokens + steps).clamp(0, d.max_score_tokens) as u64
    }
}

/// A fresh attempt at `day`'s challenge. Each attempt has its own dice.
pub fn new_match(day: i64, attempt: u8) -> Match {
    let d = config::DAILY;
    let mut rules = Rules::default();
    match Twist::of(day) {
        Twist::BonusRush => rules.bonus = d.rush_bonus,
        Twist::Headwind => rules.head_start[Side::Bot.index()] = d.headwind,
        Twist::ShortHands => rules.rolls = [2, 2],
        Twist::DoubleFriday => rules.double = Some(double_box(day)),
        Twist::LeftFirst => rules.left_first = true,
        Twist::FreeRolls => rules.rolls[Side::Player.index()] = 4,
        Twist::HalfFinished => {}
    }
    let mut m = Match::with_rules(Difficulty::Hard, rules);
    m.daily = Some(DailyTag { day, attempt });
    m.rng = Some(Rng::new(seed(day, attempt)));
    if Twist::of(day) == Twist::HalfFinished {
        for (cat, points) in prefilled(day) {
            for card in &mut m.cards {
                card.scores[cat.index()] = Some(points);
            }
            m.round += 1;
        }
    }
    m
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::bot::{self, BotAction, solver::Strategy};
    use chrono::NaiveDate;
    use std::sync::atomic::AtomicU32;

    /// Monday 2 November 2026 plus `n` days.
    fn day(n: i64) -> i64 {
        NaiveDate::from_ymd_opt(2026, 11, 2).unwrap().num_days_from_ce() as i64 + n
    }

    #[test]
    fn each_weekday_sets_up_its_twist() {
        let m = |n| new_match(day(n), 1);
        assert_eq!(m(0).rules.bonus, 100);
        assert_eq!(m(1).totals(), [0, 30]);
        let wed = m(2);
        assert_eq!((wed.round, wed.card(Side::Player).filled()), (5, 4));
        assert_eq!(wed.cards[0], wed.cards[1]);
        assert_eq!(wed.card(Side::Player).scores[..6].iter().flatten().count(), 2);
        assert_eq!((m(3).max_rolls, m(3).rules.rolls), (2, [2, 2]));
        assert!(m(4).rules.double.is_some_and(|c| c.index() >= 6));
        assert!(m(5).rules.left_first);
        assert_eq!((m(6).max_rolls, m(6).rules.rolls), (4, [4, 3]));
        for n in 0..7 {
            assert_eq!(m(n).difficulty, Difficulty::Hard);
            assert!(!about(day(n)).is_empty() && !Twist::of(day(n)).name().is_empty());
            // The day's boxes are the same for every attempt.
            assert_eq!(new_match(day(n), 2).rules, m(n).rules);
            assert_eq!(new_match(day(n), 2).cards, m(n).cards);
        }
    }

    #[test]
    fn each_attempt_gets_its_own_dice() {
        let dice = |attempt| {
            let mut m = new_match(day(0), attempt);
            (0..4)
                .map(|_| {
                    m.roll();
                    m.held = [false; 5];
                    m.dice
                })
                .collect::<Vec<_>>()
        };
        assert_ne!(dice(1), dice(2));
        assert_eq!(dice(1), dice(1), "but the same attempt is the same");
    }

    #[test]
    fn tokens_follow_the_margin() {
        let t = |player, bot| DailyResult { player, bot }.tokens();
        assert_eq!((t(200, 200), t(219, 200), t(220, 200)), (1, 1, 2));
        assert_eq!((t(181, 200), t(180, 200), t(100, 200)), (1, 0, 0));
        assert_eq!(t(350, 150), 4, "capped");
        let place = |player, bot| DailyResult { player, bot }.place();
        assert_eq!((place(2, 1), place(1, 1), place(1, 2)), (1, 1, 2));
        assert!(!DailyResult { player: 1, bot: 1 }.won());
    }

    /// Plays whole dailies with both sides choosing for themselves.
    pub fn play(mut m: Match, brains: [&Strategy; 2], player: Difficulty) -> Match {
        while !m.is_over() {
            m.difficulty = if m.turn == Side::Player { player } else { Difficulty::Hard };
            m.roll();
            loop {
                match bot::decide(&m, Some(brains[m.turn.index()])).unwrap() {
                    BotAction::Reroll(h) => {
                        m.held = h;
                        m.roll();
                    }
                    BotAction::Score(c) => {
                        if m.turn == Side::Player {
                            let appraisal = bot::appraise(&m, brains[0]);
                            let note = crate::recap::TurnNote::new(m.round, c, m.preview(c), &appraisal);
                            m.recap.turns.push(note);
                        }
                        m.place(c).expect("a legal box");
                        break;
                    }
                }
            }
        }
        m
    }

    #[test]
    fn every_twist_can_be_played_to_the_end() {
        for n in 0..7 {
            let m = new_match(day(n), 1);
            // An empty table: legal moves, no solving.
            let blank = Strategy::blank(m.solve_for(Side::Bot));
            let mine = Strategy::blank(m.solve_for(Side::Player));
            let end = play(m, [&mine, &blank], Difficulty::Hard);
            assert!(end.is_over() && end.round == 14, "{:?}", Twist::of(day(n)));
        }
    }

    /// How often a perfect and a Medium player win each twist, and what it
    /// pays. `cargo test --release -p yahtzee twist_balance -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn twist_balance() {
        const GAMES: u32 = 300;
        for n in 0..7 {
            let m = new_match(day(n), 1);
            let brains = [Side::Player, Side::Bot].map(|s| Strategy::solve(m.solve_for(s), &AtomicU32::new(0)));
            for who in [Difficulty::Hard, Difficulty::Medium] {
                let (mut wins, mut tokens, mut points) = (0, 0, [0, 0]);
                for g in 0..GAMES {
                    let mut m = m.clone();
                    m.rng = Some(Rng::new(g as u64));
                    let [player, bot] = play(m, [&brains[0], &brains[1]], who).totals();
                    let r = DailyResult { player, bot };
                    wins += r.won() as u32;
                    tokens += r.tokens();
                    points = [points[0] + player, points[1] + bot];
                }
                println!(
                    "{:<14} {:<7} wins {:>3}%  {:.1} tokens  {} : {}",
                    Twist::of(day(n)).name(),
                    who.name(),
                    wins * 100 / GAMES,
                    tokens as f32 / GAMES as f32,
                    points[0] / GAMES,
                    points[1] / GAMES
                );
            }
        }
    }
}
