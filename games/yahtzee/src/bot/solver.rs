//! The Hard bot's brain: an exact dynamic-programming solution of solitaire
//! Yahtzee (with this game's rules).
//!
//! For every possible "start of turn" situation (which of the 13 boxes are
//! filled, and the upper-section total capped at 63) we compute the expected
//! number of points still to come when playing perfectly. That's
//! 8192 x 64 situations, each solved by looking at all 252 dice outcomes and
//! all 462 ways to hold dice across the three rolls. With that table the bot
//! can weigh any hold or box choice by its true long-term value, e.g. when
//! it's worth giving up points now to chase the upper bonus or a straight later.

use super::tables::{NUM_KEEPERS, NUM_ROLLS, TABLES, Tables};
use crate::config::{UPPER_BONUS, UPPER_BONUS_THRESHOLD};
use rayon::prelude::*;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

const STATES: usize = 8192 * 64;
const MAGIC: &[u8; 8] = b"YHZSTR01";
const CAP: u32 = UPPER_BONUS_THRESHOLD;

pub struct Strategy {
    ev: Vec<f32>,
}

impl Strategy {
    /// Expected future points from the start of a turn.
    pub fn ev(&self, mask: u16, upper: u32) -> f32 {
        self.ev[mask as usize * 64 + upper.min(CAP) as usize]
    }

    /// Expected final score of a perfect player from an empty score card.
    pub fn expected_game_score(&self) -> f32 {
        self.ev(0, 0)
    }

    /// Solves the whole game. `progress` receives per-mille completion.
    pub fn solve(progress: &AtomicU32) -> Strategy {
        let t = &*TABLES;
        let reach = upper_reachability();
        let mut ev = vec![0f32; STATES];

        let reachable = |m: u16| reach[(m & 63) as usize].count_ones() as u64;
        let total: u64 = (0u16..8191).map(reachable).sum();
        let done = std::sync::atomic::AtomicU64::new(0);

        for filled in (0..13u32).rev() {
            let masks: Vec<u16> = (0u16..8192).filter(|m| m.count_ones() == filled).collect();
            let rows: Vec<(u16, [f32; 64])> = masks
                .par_iter()
                .map(|&mask| {
                    let mut row = [0f32; 64];
                    let bits = reach[(mask & 63) as usize];
                    for (u, slot) in row.iter_mut().enumerate() {
                        if bits >> u & 1 == 1 {
                            *slot = state_value(t, &ev, mask, u as u32);
                        }
                    }
                    let d = done.fetch_add(reachable(mask), Ordering::Relaxed);
                    progress.store(((d * 1000) / total.max(1)) as u32, Ordering::Relaxed);
                    (mask, row)
                })
                .collect();
            for (mask, row) in rows {
                ev[mask as usize * 64..mask as usize * 64 + 64].copy_from_slice(&row);
            }
        }
        progress.store(1000, Ordering::Relaxed);
        Strategy { ev }
    }

    pub fn load(path: &Path) -> Option<Strategy> {
        let mut file = std::fs::File::open(path).ok()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        if bytes.len() != MAGIC.len() + STATES * 4 || &bytes[..MAGIC.len()] != MAGIC {
            return None;
        }
        let ev: Vec<f32> = bytes[MAGIC.len()..]
            .as_chunks()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        let s = Strategy { ev };
        // Sanity check: a perfect player averages ~245.9 with these rules.
        let e = s.expected_game_score();
        (240.0..252.0).contains(&e).then_some(s)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(MAGIC.len() + STATES * 4);
        bytes.extend_from_slice(MAGIC);
        for v in &self.ev {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        let tmp = path.with_extension("tmp");
        std::fs::File::create(&tmp)?.write_all(&bytes)?;
        std::fs::rename(tmp, path)
    }
}

/// Value of the start of a turn in state (mask, upper), given the table for
/// all states with more boxes filled.
fn state_value(t: &Tables, ev: &[f32], mask: u16, upper: u32) -> f32 {
    let mut v = [0f32; NUM_ROLLS];
    for (r, slot) in v.iter_mut().enumerate() {
        let sc = &t.scores[r];
        let mut best = f32::NEG_INFINITY;
        for c in 0..13 {
            if mask & (1 << c) != 0 {
                continue;
            }
            let s = sc[c] as u32;
            let next = (mask | (1 << c)) as usize * 64;
            let val = if c < 6 {
                let nu = (upper + s).min(CAP);
                let bonus = if upper < CAP && nu >= CAP {
                    UPPER_BONUS
                } else {
                    0
                };
                (s + bonus) as f32 + ev[next + nu as usize]
            } else {
                s as f32 + ev[next + upper as usize]
            };
            best = best.max(val);
        }
        *slot = best;
    }
    let mut k = [0f32; NUM_KEEPERS];
    t.keeper_values(&v, &mut k); // before the 3rd roll
    t.best_keep(&k, &mut v);
    t.keeper_values(&v, &mut k); // before the 2nd roll
    t.best_keep(&k, &mut v);
    t.keeper_values(&v, &mut k); // before the 1st roll
    k[t.empty_keeper as usize]
}

/// For each set of filled upper boxes, which capped upper totals are possible.
fn upper_reachability() -> [u64; 64] {
    let mut reach = [0u64; 64];
    reach[0] = 1;
    for umask in 1..64usize {
        let i = umask.trailing_zeros() as usize;
        let prev = reach[umask & !(1 << i)];
        let face = i as u32 + 1;
        let mut bits = 0u64;
        for u in 0..64u32 {
            if prev >> u & 1 == 1 {
                for n in 0..=5 {
                    bits |= 1 << (u + face * n).min(CAP);
                }
            }
        }
        reach[umask] = bits;
    }
    reach
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reachability() {
        let r = upper_reachability();
        assert_eq!(r[0], 1);
        // Only "ones" filled: 0..=5.
        assert_eq!(r[1], 0b111111);
        assert!(r[63] >> 63 & 1 == 1);
    }

    /// Takes a few seconds; run with `cargo test --release -- --ignored`.
    #[test]
    #[ignore]
    fn perfect_play_average() {
        let p = AtomicU32::new(0);
        let s = Strategy::solve(&p);
        let e = s.expected_game_score();
        println!("expected optimal score: {e}");
        // Known result for Yahtzee without Yahtzee bonus / joker rules.
        assert!((e - 245.87).abs() < 0.1, "got {e}");
    }
}
