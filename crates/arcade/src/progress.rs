//! Levels, XP, tokens and the shop items every game sells. A game's profile
//! holds a [`Progress`], its statistics a [`Tally`] (both `#[serde(flatten)]`),
//! and [`Progression`] does the rest.

use crate::tuning;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub level: u32,
    /// XP towards the next level.
    pub xp: u64,
    pub tokens: u64,
    /// When the current Double XP period started / ends (wall-clock ms).
    pub double_xp_start: Option<u64>,
    pub double_xp_until: Option<u64>,
    /// "+10 minutes of play" items owned.
    pub extra_time_items: u32,
}

impl Default for Progress {
    fn default() -> Self {
        Progress {
            level: 1,
            xp: 0,
            tokens: tuning::STARTING_TOKENS,
            double_xp_start: None,
            double_xp_until: None,
            extra_time_items: 0,
        }
    }
}

impl Progress {
    pub fn double_xp_active(&self, now: u64) -> bool {
        self.double_xp_until.is_some_and(|until| now < until)
    }

    /// (elapsed, total) in ms while Double XP is active.
    pub fn double_xp_progress(&self, now: u64) -> Option<(u64, u64)> {
        match (self.double_xp_start, self.double_xp_until) {
            (Some(start), Some(until)) if now < until => Some((now.saturating_sub(start), until - start)),
            _ => None,
        }
    }

    pub fn xp_needed(&self) -> u64 {
        tuning::xp_to_next(self.level)
    }
}

/// Lifetime totals every game keeps.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    pub xp_earned: u64,
    pub tokens_earned: u64,
    pub tokens_spent: u64,
    pub double_xp_bought: u32,
    pub extra_time_bought: u32,
    pub extra_time_used: u32,
    pub waits_taken: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelUp {
    pub level: u32,
    pub tokens: u64,
}

/// Implemented by each game's profile: it only says where its [`Progress`] and
/// [`Tally`] are. Nothing here ever takes XP or levels away.
pub trait Progression {
    fn progress(&self) -> &Progress;
    fn parts(&mut self) -> (&mut Progress, &mut Tally);

    /// Adds XP exactly as given, levelling up as often as needed.
    fn add_xp(&mut self, amount: u64) -> Vec<LevelUp> {
        let (p, tally) = self.parts();
        p.xp += amount;
        tally.xp_earned += amount;
        let mut ups = Vec::new();
        while p.xp >= p.xp_needed() {
            p.xp -= p.xp_needed();
            p.level += 1;
            let tokens = tuning::tokens_for_reaching(p.level);
            p.tokens += tokens;
            tally.tokens_earned += tokens;
            ups.push(LevelUp { level: p.level, tokens });
        }
        ups
    }

    /// Adds XP, doubled if Double XP is on. Returns the XP actually added and
    /// the level-ups.
    fn grant_xp(&mut self, base: u64, now: u64) -> (u64, Vec<LevelUp>) {
        let amount = if self.progress().double_xp_active(now) { base * 2 } else { base };
        (amount, self.add_xp(amount))
    }

    fn earn_tokens(&mut self, n: u64) {
        let (p, tally) = self.parts();
        p.tokens += n;
        tally.tokens_earned += n;
    }

    /// Takes `n` tokens, or nothing at all if there aren't enough.
    fn spend_tokens(&mut self, n: u64) -> bool {
        let (p, tally) = self.parts();
        if p.tokens < n {
            return false;
        }
        p.tokens -= n;
        tally.tokens_spent += n;
        true
    }

    /// Starts Double XP, or makes the running one longer. The caller has
    /// already taken the price.
    fn add_double_xp(&mut self, now: u64) {
        let (p, tally) = self.parts();
        if p.double_xp_active(now) {
            p.double_xp_until = p.double_xp_until.map(|u| u + tuning::double_xp_ms());
        } else {
            p.double_xp_start = Some(now);
            p.double_xp_until = Some(now + tuning::double_xp_ms());
        }
        tally.double_xp_bought += 1;
    }

    /// Adds a "+10 minutes of play" item. The caller has already taken the
    /// price.
    fn add_extra_time(&mut self) {
        let (p, tally) = self.parts();
        p.extra_time_items += 1;
        tally.extra_time_bought += 1;
    }

    /// Uses up a "+10 minutes of play" item, if there is one.
    fn use_extra_time(&mut self) -> bool {
        let (p, tally) = self.parts();
        if p.extra_time_items == 0 {
            return false;
        }
        p.extra_time_items -= 1;
        tally.extra_time_used += 1;
        true
    }
}

/// Implements [`Progression`] for a profile with `progress: Progress` and
/// `stats: $stats`, and statistics with `tally: Tally`. The shared fields read
/// as if they were the profile's and the statistics' own.
#[macro_export]
macro_rules! progression {
    ($profile:ty, $stats:ty) => {
        impl $crate::Progression for $profile {
            fn progress(&self) -> &$crate::Progress {
                &self.progress
            }
            fn parts(&mut self) -> (&mut $crate::Progress, &mut $crate::Tally) {
                (&mut self.progress, &mut self.stats.tally)
            }
        }
        $crate::reads_as!($profile, progress: $crate::Progress);
        $crate::reads_as!($stats, tally: $crate::Tally);
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! reads_as {
    ($outer:ty, $field:ident: $inner:ty) => {
        impl std::ops::Deref for $outer {
            type Target = $inner;
            fn deref(&self) -> &$inner {
                &self.$field
            }
        }
        impl std::ops::DerefMut for $outer {
            fn deref_mut(&mut self) -> &mut $inner {
                &mut self.$field
            }
        }
    };
}

/// Level and XP within it after adding `add` XP, for animating a level bar.
pub fn after_xp(level: u32, xp: u64, add: u64) -> (u32, u64) {
    let (mut l, mut x) = (level, xp + add);
    while x >= tuning::xp_to_next(l) {
        x -= tuning::xp_to_next(l);
        l += 1;
    }
    (l, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct P(Progress, Tally);

    impl Progression for P {
        fn progress(&self) -> &Progress {
            &self.0
        }
        fn parts(&mut self) -> (&mut Progress, &mut Tally) {
            (&mut self.0, &mut self.1)
        }
    }

    #[test]
    fn levelling() {
        let mut p = P::default();
        assert_eq!(p.0.tokens, 0);
        assert!(p.add_xp(99).is_empty());
        assert_eq!(p.add_xp(1 + 264 + 10).len(), 2);
        assert_eq!((p.0.level, p.0.xp, p.0.tokens), (3, 10, 9 + 11));
        assert_eq!((p.1.xp_earned, p.1.tokens_earned), (374, 20));
        // A big win can cross several levels at once.
        let ups = P::default().add_xp(100 + 264 + 466 + 5);
        assert_eq!(ups.iter().map(|u| u.level).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(after_xp(1, 0, 100 + 264 + 466 + 5), (4, 5));
    }

    #[test]
    fn double_xp_is_wall_clock_and_stacks() {
        let mut p = P::default();
        p.add_double_xp(1_000);
        assert_eq!(p.grant_xp(40, 2_000).0, 80);
        assert_eq!(p.grant_xp(40, 1_000 + tuning::double_xp_ms()).0, 40);
        // Buying while active adds to the end.
        p.add_double_xp(2_000);
        assert_eq!(p.0.double_xp_until, Some(1_000 + 2 * tuning::double_xp_ms()));
        assert_eq!(p.0.double_xp_progress(2_000), Some((1_000, 2 * tuning::double_xp_ms())));
        assert_eq!(p.1.double_xp_bought, 2);
    }

    #[test]
    fn spending_is_all_or_nothing() {
        let mut p = P::default();
        p.earn_tokens(5);
        assert!(!p.spend_tokens(6));
        assert_eq!((p.0.tokens, p.1.tokens_spent), (5, 0));
        assert!(p.spend_tokens(5));
        assert_eq!((p.0.tokens, p.1.tokens_spent), (0, 5));
        assert!(!p.use_extra_time());
        p.add_extra_time();
        assert!(p.use_extra_time() && !p.use_extra_time());
        assert_eq!((p.1.extra_time_bought, p.1.extra_time_used), (1, 1));
    }
}
