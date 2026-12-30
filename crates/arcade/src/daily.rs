//! The daily challenge's bookkeeping: up to a few attempts a day in a save
//! slot of their own, the latest result, paying it out, and the streak. The
//! match itself, its twists and its result are the game's.

use chrono::{Datelike, Local, NaiveDate};
use serde::{Deserialize, Serialize};

/// Today's local date as a day number (days since 1 January of year 1).
pub fn today() -> i64 {
    Local::now().date_naive().num_days_from_ce() as i64
}

pub fn date(day: i64) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(day as i32).unwrap_or_default()
}

/// The seed for one attempt's dice.
pub fn seed(day: i64, attempt: u8) -> u64 {
    (day as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (attempt as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)
}

/// How a finished attempt went, and the game's rules for the day.
pub trait Outcome: Copy {
    const ATTEMPTS: u8;
    /// A streak pays +1 token per day in a row, up to this.
    const MAX_STREAK_BONUS: u64;
    /// 1-based.
    fn place(&self) -> u8;
    fn won(&self) -> bool;
    /// What it pays before the streak bonus.
    fn tokens(&self) -> u64;
}

/// Which day's challenge a match is, and which try.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyTag {
    pub day: i64,
    pub attempt: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyRecord {
    pub day: i64,
    pub place: u8,
    pub won: bool,
    pub tokens: u64,
}

/// Today's challenge and the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DailyState<R> {
    pub day: i64,
    pub attempts: u8,
    /// The latest finished attempt, until you complete or try again.
    pub result: Option<R>,
    pub completed: bool,
    pub streak: u32,
    pub last_completed: Option<i64>,
    pub history: Vec<DailyRecord>,
}

impl<R> Default for DailyState<R> {
    fn default() -> Self {
        DailyState {
            day: 0,
            attempts: 0,
            result: None,
            completed: false,
            streak: 0,
            last_completed: None,
            history: Vec::new(),
        }
    }
}

impl<R: Outcome> DailyState<R> {
    /// The streak if today were completed now.
    pub fn streak_if_completed(&self) -> u32 {
        match self.last_completed {
            Some(d) if d == self.day => self.streak,
            Some(d) if d + 1 == self.day => self.streak + 1,
            _ => 1,
        }
    }

    pub fn streak_bonus(&self) -> u64 {
        (self.streak_if_completed() as u64).min(R::MAX_STREAK_BONUS)
    }

    pub fn can_retry(&self) -> bool {
        !self.completed && self.attempts < R::ATTEMPTS
    }

    /// Closes the day with the latest finished attempt. What it pays and
    /// whether it was won, if there was anything to pay.
    pub fn complete(&mut self) -> Option<(u64, bool)> {
        let r = self.result.filter(|_| !self.completed)?;
        let total = r.tokens() + self.streak_bonus();
        self.streak = self.streak_if_completed();
        self.last_completed = Some(self.day);
        self.completed = true;
        self.history.push(DailyRecord { day: self.day, place: r.place(), won: r.won(), tokens: total });
        if self.history.len() > 60 {
            self.history.remove(0);
        }
        Some((total, r.won()))
    }

    /// "done for today", for the main menu.
    pub fn status(&self) -> String {
        if self.completed {
            "done for today".into()
        } else if self.attempts == 0 {
            "new".into()
        } else {
            format!("{} of {} tries", self.attempts, R::ATTEMPTS)
        }
    }
}

/// The three save fields behind the daily's own slot. While it's being
/// played, its match swaps places with the regular one.
pub struct Slots<'a, M> {
    pub regular: &'a mut Option<M>,
    pub daily: &'a mut Option<M>,
    pub playing_daily: &'a mut bool,
}

/// A save with a daily challenge in it.
pub trait DailySave {
    type Match;
    type Result: Outcome;
    fn slots(&mut self) -> Slots<'_, Self::Match>;
    fn state(&mut self) -> &mut DailyState<Self::Result>;
    fn tag(m: &Self::Match) -> Option<DailyTag>;
    /// Pays the latest result out and counts it. The tokens paid.
    fn complete_daily(&mut self) -> Option<u64>;

    /// Puts the daily's match where the game screen plays from.
    fn enter_daily(&mut self) {
        let s = self.slots();
        if !*s.playing_daily {
            std::mem::swap(s.regular, s.daily);
            *s.playing_daily = true;
        }
    }

    /// Puts the regular match back.
    fn leave_daily(&mut self) {
        let s = self.slots();
        if *s.playing_daily {
            std::mem::swap(s.regular, s.daily);
            *s.playing_daily = false;
        }
    }

    /// Whether today's challenge has an unfinished attempt.
    fn daily_in_progress(&mut self) -> bool {
        let day = self.state().day;
        self.slots().daily.as_ref().and_then(Self::tag).is_some_and(|t| t.day == day)
    }

    /// A new day: an unclaimed finished attempt pays out by itself, an
    /// unfinished one is dropped. Returns what was paid.
    fn daily_rollover(&mut self, today: i64) -> Option<u64> {
        if *self.slots().playing_daily || self.state().day == today {
            return None;
        }
        let paid = self.complete_daily();
        let d = self.state();
        d.day = today;
        d.attempts = 0;
        d.result = None;
        d.completed = false;
        let s = self.slots();
        if s.daily.as_ref().is_some_and(|m| Self::tag(m).is_none_or(|t| t.day != today)) {
            *s.daily = None;
        }
        paid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    struct R;
    impl Outcome for R {
        const ATTEMPTS: u8 = 3;
        const MAX_STREAK_BONUS: u64 = 7;
        fn place(&self) -> u8 {
            1
        }
        fn won(&self) -> bool {
            true
        }
        fn tokens(&self) -> u64 {
            4
        }
    }

    #[test]
    fn streaks_count_days_in_a_row_up_to_the_most() {
        let mut st = DailyState::<R> { day: 100, ..Default::default() };
        assert_eq!(st.streak_bonus(), 1);
        st.last_completed = Some(99);
        st.streak = 3;
        assert_eq!(st.streak_bonus(), 4);
        st.streak = 20;
        assert_eq!(st.streak_bonus(), 7);
        st.last_completed = Some(97);
        assert_eq!(st.streak_bonus(), 1, "a missed day starts again");
    }

    #[test]
    fn a_day_pays_once() {
        let mut st =
            DailyState::<R> { day: 100, attempts: 2, last_completed: Some(99), streak: 1, ..Default::default() };
        assert_eq!(st.complete(), None, "nothing finished yet");
        st.result = Some(R);
        assert!(st.can_retry());
        assert_eq!(st.complete(), Some((4 + 2, true)));
        assert_eq!((st.streak, st.can_retry(), st.complete()), (2, false, None));
    }
}
