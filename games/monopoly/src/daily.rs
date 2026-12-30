//! The daily challenge: a 20-round match against the Hard lineup with a
//! twist that depends on the weekday, up to three attempts a day, paid in
//! tokens when you complete it. Its match lives in its own save slot.

use crate::config;
use crate::game::board::{self, Group};
use crate::game::rng::Rng;
use crate::game::{HUMAN, Rules};
use crate::match_state::{Difficulty, Match};
#[cfg(test)]
pub use arcade::daily::DailyRecord;
pub use arcade::daily::{DailyTag, date, today};
use chrono::{Datelike, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Twist {
    DeepPockets,
    HeadStartForAll,
    HousingCrisis,
    Shoestring,
    JackpotFriday,
    LastInLine,
    ReadyMadeEmpire,
}

impl Twist {
    pub fn of(day: i64) -> Twist {
        match date(day).weekday() {
            Weekday::Mon => Twist::DeepPockets,
            Weekday::Tue => Twist::HeadStartForAll,
            Weekday::Wed => Twist::HousingCrisis,
            Weekday::Thu => Twist::Shoestring,
            Weekday::Fri => Twist::JackpotFriday,
            Weekday::Sat => Twist::LastInLine,
            Weekday::Sun => Twist::ReadyMadeEmpire,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Twist::DeepPockets => "Deep pockets",
            Twist::HeadStartForAll => "Head start for all",
            Twist::HousingCrisis => "Housing crisis",
            Twist::Shoestring => "Shoestring",
            Twist::JackpotFriday => "Jackpot Friday",
            Twist::LastInLine => "Last in line",
            Twist::ReadyMadeEmpire => "Ready-made empire",
        }
    }

    pub fn about(self) -> String {
        let d = config::DAILY;
        match self {
            Twist::DeepPockets => format!("Everyone starts with {}.", d.deep_pockets_cash),
            Twist::HeadStartForAll => format!("Everyone starts with {} random properties.", d.head_start_props),
            Twist::HousingCrisis => format!("The bank has only {} houses and {} hotels.", d.crisis_houses, d.crisis_hotels),
            Twist::Shoestring => format!("You start with {}, the bots with {}.", d.shoestring_cash, config::STARTING_CASH),
            Twist::JackpotFriday => format!("The Free Parking pot starts at {}.", d.jackpot_pot),
            Twist::LastInLine => {
                "You can't buy (or bid) until the last player in the turn order passes GO. What you can't buy stays with the bank.".into()
            }
            Twist::ReadyMadeEmpire => format!(
                "You start with a random complete set, a house on each, and only {} cash. The bots get one property each.",
                d.empire_cash
            ),
        }
    }
}

/// How a finished attempt went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyResult {
    /// 1-based, by net worth at the end.
    pub place: u8,
    pub won: bool,
    pub net_worth: i64,
    pub peak: i64,
    pub bots_peak: i64,
    /// What it pays before the streak bonus.
    pub tokens: u64,
}

pub type DailyState = arcade::daily::DailyState<DailyResult>;

impl arcade::daily::Outcome for DailyResult {
    const ATTEMPTS: u8 = config::DAILY.attempts;
    const MAX_STREAK_BONUS: u64 = config::DAILY.max_streak_bonus;
    fn place(&self) -> u8 {
        self.place
    }
    fn won(&self) -> bool {
        self.won
    }
    fn tokens(&self) -> u64 {
        self.tokens
    }
}

/// Score tokens: 2, one more or less per 500 your peak beats (or trails)
/// the bots' average peak, from 0 to 10.
pub fn score_tokens(peak: i64, bots_peak: i64) -> u64 {
    let d = config::DAILY;
    (d.base_tokens as i64 + (peak - bots_peak) / d.tokens_step).clamp(0, d.max_score_tokens as i64) as u64
}

/// A fresh attempt at `day`'s challenge. Each attempt has its own dice.
pub fn new_match(day: i64, attempt: u8) -> Match {
    let d = config::DAILY;
    let twist = Twist::of(day);
    let seed = arcade::daily::seed(day, attempt);
    let rules = Rules { round_limit: Some(d.rounds), last_in_line: twist == Twist::LastInLine, ..Rules::default() };
    let mut m = Match::new(Difficulty::Hard, rules, false, seed);
    m.daily = Some(DailyTag { day, attempt });
    let mut rng = Rng::new(seed ^ 0xA5A5_A5A5);
    let g = &mut m.game;
    let n = g.players.len();
    let mut free: Vec<u8> = board::ownables().collect();
    let deal = |g: &mut crate::game::Game, rng: &mut Rng, who: u8, count: usize, free: &mut Vec<u8>| {
        for _ in 0..count {
            if free.is_empty() {
                break;
            }
            let p = free.swap_remove(rng.below(free.len() as u32) as usize);
            g.props[p as usize].owner = Some(who);
        }
    };
    match twist {
        Twist::DeepPockets => g.players.iter_mut().for_each(|p| p.cash = d.deep_pockets_cash),
        Twist::HeadStartForAll => (0..n as u8).for_each(|p| deal(g, &mut rng, p, d.head_start_props, &mut free)),
        Twist::HousingCrisis => {
            g.houses = d.crisis_houses;
            g.hotels = d.crisis_hotels;
        }
        Twist::Shoestring => g.players[HUMAN as usize].cash = d.shoestring_cash,
        Twist::JackpotFriday => g.pot = d.jackpot_pot,
        Twist::LastInLine => {}
        Twist::ReadyMadeEmpire => {
            let set = Group::STREETS[rng.below(Group::STREETS.len() as u32) as usize];
            for &p in set.members() {
                g.props[p as usize].owner = Some(HUMAN);
                g.props[p as usize].houses = 1;
                g.houses -= 1;
                free.retain(|&q| q != p);
            }
            g.players[HUMAN as usize].cash = d.empire_cash;
            (1..n as u8).for_each(|p| deal(g, &mut rng, p, 1, &mut free));
        }
    }
    for p in 0..n as u8 {
        g.peak_nw[p as usize] = g.net_worth(p);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn day_of(y: i32, m: u32, d: u32) -> i64 {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().num_days_from_ce() as i64
    }

    #[test]
    fn each_weekday_has_its_twist() {
        // 3 November 2026 is a Tuesday.
        assert_eq!(Twist::of(day_of(2026, 11, 3)), Twist::HeadStartForAll);
        assert_eq!(Twist::of(day_of(2026, 11, 7)), Twist::LastInLine);
        assert_eq!(Twist::of(day_of(2026, 11, 8)), Twist::ReadyMadeEmpire);
    }

    #[test]
    fn score_tokens_follow_the_margin() {
        assert_eq!(score_tokens(3000, 3000), 2);
        assert_eq!(score_tokens(2501, 3000), 2, "within 500 below");
        assert_eq!(score_tokens(2500, 3000), 1);
        assert_eq!(score_tokens(1000, 3000), 0, "never below 0");
        assert_eq!(score_tokens(3500, 3000), 3);
        assert_eq!(score_tokens(30_000, 3000), 10, "capped");
    }

    #[test]
    fn the_twists_set_up_the_board() {
        let tue = new_match(day_of(2026, 11, 3), 1);
        for p in 0..4u8 {
            assert_eq!(board::ownables().filter(|&q| tue.game.props[q as usize].owner == Some(p)).count(), 3);
        }
        let sun = new_match(day_of(2026, 11, 8), 1);
        let g = &sun.game;
        let set = Group::STREETS.into_iter().find(|&s| g.owns_group(HUMAN, s)).expect("a set");
        assert!(set.members().iter().all(|&p| g.props[p as usize].houses == 1));
        assert_eq!(g.players[0].cash, config::DAILY.empire_cash);
        assert_eq!(g.houses as usize, 32 - set.members().len());
        let sat = new_match(day_of(2026, 11, 7), 1);
        assert!(sat.game.rules.last_in_line && sat.game.rules.round_limit == Some(20));
        assert_eq!(sat.difficulty, Difficulty::Hard);
    }

    #[test]
    fn each_attempt_gets_its_own_dice() {
        let day = day_of(2026, 11, 3);
        let (a, b) = (new_match(day, 1), new_match(day, 2));
        let dice = |m: &Match| format!("{:?}", m.game.rng);
        assert_ne!(dice(&a), dice(&b));
        assert_eq!(dice(&a), dice(&new_match(day, 1)), "but the same attempt is the same");
    }
}
