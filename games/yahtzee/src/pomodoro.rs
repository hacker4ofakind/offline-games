//! 40 minutes of play, 20 minutes of break, measured against the wall clock
//! and persisted so quitting and reopening can't skip anything.

use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Play,
    Break,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pomodoro {
    pub phase: Phase,
    pub play_elapsed_ms: u64,
    /// 40 minutes, plus 10 for each "+10 minutes" item used this session.
    pub play_limit_ms: u64,
    pub break_started_at: u64,
    /// Last moment the game was known to be running (wall-clock ms). Written
    /// to disk every few seconds so even a killed process leaves a trace.
    pub last_seen: u64,
}

impl Default for Pomodoro {
    fn default() -> Self {
        Pomodoro {
            phase: Phase::Play,
            play_elapsed_ms: 0,
            play_limit_ms: config::play_session_ms(),
            break_started_at: 0,
            last_seen: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PomodoroEvent {
    /// The break finished; a fresh play session started.
    BreakOver,
    /// Away long enough that it counts as a break: fresh session.
    FreshSession,
}

impl Pomodoro {
    fn reset_play(&mut self) {
        self.phase = Phase::Play;
        self.play_elapsed_ms = 0;
        self.play_limit_ms = config::play_session_ms();
    }

    fn break_end(&self) -> u64 {
        self.break_started_at + config::break_ms()
    }

    /// Called once when the game starts, before the first `tick`.
    pub fn on_startup(&mut self, now: u64) -> Option<PomodoroEvent> {
        let event = match self.phase {
            Phase::Break if now >= self.break_end() => {
                self.reset_play();
                Some(PomodoroEvent::BreakOver)
            }
            Phase::Break => None,
            Phase::Play => {
                let away = now.saturating_sub(self.last_seen);
                if self.last_seen != 0
                    && away >= config::absence_reset_ms()
                    && self.play_elapsed_ms > 0
                {
                    self.reset_play();
                    Some(PomodoroEvent::FreshSession)
                } else {
                    // A short absence neither counts as play nor as break.
                    None
                }
            }
        };
        self.last_seen = now;
        event
    }

    pub fn tick(&mut self, now: u64) -> Option<PomodoroEvent> {
        let dt = now.saturating_sub(self.last_seen);
        self.last_seen = now;
        match self.phase {
            Phase::Play => {
                if dt >= config::absence_reset_ms() {
                    // The computer slept or the game was frozen for a long time.
                    self.reset_play();
                    return Some(PomodoroEvent::FreshSession);
                }
                self.play_elapsed_ms += dt;
                None
            }
            Phase::Break => {
                if now >= self.break_end() {
                    self.reset_play();
                    Some(PomodoroEvent::BreakOver)
                } else {
                    None
                }
            }
        }
    }

    pub fn time_up(&self) -> bool {
        self.phase == Phase::Play && self.play_elapsed_ms >= self.play_limit_ms
    }

    pub fn start_break(&mut self, now: u64) {
        self.phase = Phase::Break;
        self.break_started_at = now;
    }

    pub fn extend(&mut self) {
        self.play_limit_ms = self.play_elapsed_ms.max(self.play_limit_ms) + config::extra_time_ms();
    }

    pub fn on_break(&self) -> bool {
        self.phase == Phase::Break
    }

    /// (elapsed, total) of the current phase in ms.
    pub fn progress(&self, now: u64) -> (u64, u64) {
        match self.phase {
            Phase::Play => (
                self.play_elapsed_ms.min(self.play_limit_ms),
                self.play_limit_ms,
            ),
            Phase::Break => {
                let total = config::break_ms();
                (now.saturating_sub(self.break_started_at).min(total), total)
            }
        }
    }

    pub fn remaining_ms(&self, now: u64) -> u64 {
        let (e, t) = self.progress(now);
        t - e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    #[test]
    fn short_absence_resumes() {
        let mut p = Pomodoro {
            play_elapsed_ms: 30 * MIN,
            last_seen: 5_000_000,
            ..Default::default()
        };
        assert_eq!(p.on_startup(5_000_000 + 10 * MIN), None);
        assert_eq!(p.play_elapsed_ms, 30 * MIN);
    }

    #[test]
    fn long_absence_resets() {
        let mut p = Pomodoro {
            play_elapsed_ms: 30 * MIN,
            last_seen: 5_000_000,
            ..Default::default()
        };
        assert_eq!(
            p.on_startup(5_000_000 + 15 * MIN),
            Some(PomodoroEvent::FreshSession)
        );
        assert_eq!(p.play_elapsed_ms, 0);
    }

    #[test]
    fn break_survives_restart() {
        let mut p = Pomodoro::default();
        p.start_break(1_000_000);
        assert_eq!(p.on_startup(1_000_000 + 5 * MIN), None);
        assert!(p.on_break());
        assert_eq!(p.remaining_ms(1_000_000 + 5 * MIN), 15 * MIN);
        assert_eq!(
            p.on_startup(1_000_000 + 21 * MIN),
            Some(PomodoroEvent::BreakOver)
        );
        assert!(!p.on_break());
    }

    #[test]
    fn play_counts_up_and_extends() {
        let mut p = Pomodoro::default();
        p.on_startup(0);
        let mut now = 0;
        while !p.time_up() {
            now += 1000;
            p.tick(now);
        }
        assert_eq!(now, 40 * MIN);
        p.extend();
        assert!(!p.time_up());
        assert_eq!(p.play_limit_ms, 50 * MIN);
    }
}
