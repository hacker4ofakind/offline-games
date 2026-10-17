//! 40 minutes of play, 20 minutes of break, measured against the wall clock
//! and persisted so quitting and reopening can't skip anything.
//!
//! The state lives in a file shared by all the offline games
//! (`%LOCALAPPDATA%\OfflineGames\pomodoro.json`), so a break started in one
//! game blocks the others too, and two games open at once never count the
//! same minute twice: every change is a read-modify-write under a lock file.

use crate::config;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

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

/// Handle to the pomodoro file shared between games.
#[derive(Clone, Debug)]
pub struct SharedPomodoro {
    path: PathBuf,
}

impl SharedPomodoro {
    pub fn default_path() -> PathBuf {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("OfflineGames").join("pomodoro.json")
    }

    pub fn new(path: impl Into<PathBuf>) -> SharedPomodoro {
        SharedPomodoro { path: path.into() }
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Locks the shared file (via `pomodoro.lock` next to it), loads it,
    /// applies `f` and writes the result back atomically. If the file doesn't
    /// exist yet it starts from `seed`, which migrates a game's old timer.
    pub fn update<R>(
        &self,
        seed: &Pomodoro,
        f: impl FnOnce(&mut Pomodoro) -> R,
    ) -> io::Result<(Pomodoro, R)> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        // Released when `lock` is dropped, also on every error path.
        lock.lock()?;
        let mut p = match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
                // Keep the broken file around; restart from this game's copy.
                let _ = fs::rename(&self.path, self.path.with_extension("corrupt.json"));
                seed.clone()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => seed.clone(),
            Err(e) => return Err(e),
        };
        let r = f(&mut p);
        let tmp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_string_pretty(&p)?)?;
        fs::rename(&tmp, &self.path)?;
        Ok((p, r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn temp_shared(name: &str) -> SharedPomodoro {
        let dir = std::env::temp_dir().join(format!(
            "monopoly-pomo-{}-{}-{}",
            name,
            std::process::id(),
            config::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        SharedPomodoro::new(dir.join("pomodoro.json"))
    }

    #[test]
    fn migration_seeds_missing_file_once() {
        let shared = temp_shared("migrate");
        assert!(!shared.path().exists());
        let legacy = Pomodoro {
            play_elapsed_ms: 25 * MIN,
            last_seen: 7_000_000,
            ..Default::default()
        };
        let (p, ()) = shared.update(&legacy, |_| ()).unwrap();
        assert_eq!(p.play_elapsed_ms, 25 * MIN);
        assert!(shared.path().exists());

        // Once the file exists, another game's old timer is ignored.
        let (p, ()) = shared.update(&Pomodoro::default(), |_| ()).unwrap();
        assert_eq!(p.play_elapsed_ms, 25 * MIN);
        assert_eq!(p.last_seen, 7_000_000);
    }

    #[test]
    fn two_games_ticking_dont_double_count() {
        let a = temp_shared("concurrent");
        let b = SharedPomodoro::new(a.path());
        let seed = Pomodoro::default();
        a.update(&seed, |p| p.on_startup(1_000_000)).unwrap();
        b.update(&seed, |p| p.on_startup(1_000_000)).unwrap();
        // Ten minutes with both games open, ticking at different moments.
        let mut now = 1_000_000;
        for i in 0..600 {
            now += 1000;
            a.update(&seed, |p| p.tick(now)).unwrap();
            b.update(&seed, |p| p.tick(now + (i % 7) * 100)).unwrap();
        }
        let (p, _) = a.update(&seed, |p| p.tick(now + 1000)).unwrap();
        assert_eq!(p.play_elapsed_ms, 601 * 1000);
    }

    #[test]
    fn two_threads_ticking_dont_double_count_or_lose_updates() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU64, Ordering};
        let shared = temp_shared("threads");
        let seed = Pomodoro::default();
        shared.update(&seed, |p| p.on_startup(1_000_000)).unwrap();
        // A fake clock read under the lock, so time only moves forward.
        let clock = Arc::new(AtomicU64::new(1_000_000));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let game = shared.clone();
                let clock = clock.clone();
                let seed = seed.clone();
                std::thread::spawn(move || {
                    for _ in 0..200 {
                        game.update(&seed, |p| {
                            p.tick(clock.fetch_add(1000, Ordering::SeqCst) + 1000)
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let (p, ()) = shared.update(&seed, |_| ()).unwrap();
        // 400 ticks of one second each, every one counted exactly once.
        assert_eq!(p.play_elapsed_ms, 400 * 1000);
    }

    #[test]
    fn break_started_in_one_game_blocks_the_other() {
        let yahtzee = temp_shared("break");
        let monopoly = SharedPomodoro::new(yahtzee.path());
        let seed = Pomodoro::default();
        yahtzee.update(&seed, |p| p.on_startup(1_000_000)).unwrap();
        yahtzee
            .update(&seed, |p| p.start_break(1_000_000 + 40 * MIN))
            .unwrap();

        // The other game opens mid-break; its own (stale) timer doesn't matter.
        let t = 1_000_000 + 45 * MIN;
        let (p, ev) = monopoly.update(&seed, |p| p.on_startup(t)).unwrap();
        assert_eq!(ev, None);
        assert!(p.on_break());
        assert_eq!(p.remaining_ms(t), 15 * MIN);
        let (p, _) = yahtzee.update(&seed, |p| p.tick(t + 16)).unwrap();
        assert!(p.on_break());

        // The break ends once, for both.
        let t = 1_000_000 + 61 * MIN;
        let (p, ev) = monopoly.update(&seed, |p| p.tick(t)).unwrap();
        assert_eq!(ev, Some(PomodoroEvent::BreakOver));
        assert!(!p.on_break());
        let (p, ev) = yahtzee.update(&seed, |p| p.tick(t + 16)).unwrap();
        assert_eq!(ev, None);
        assert!(!p.on_break());
    }

    #[test]
    fn extension_is_shared() {
        let a = temp_shared("extend");
        let b = SharedPomodoro::new(a.path());
        let seed = Pomodoro::default();
        a.update(&seed, |p| p.extend()).unwrap();
        let (p, ()) = b.update(&seed, |_| ()).unwrap();
        assert_eq!(p.play_limit_ms, 50 * MIN);
    }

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
