//! Precomputed combinatorics shared by the Medium and Hard bots.
//!
//! Dice are treated as multisets (order doesn't matter), described by face
//! counts. A "roll" is a multiset of exactly 5 dice (252 of them); a "keeper"
//! is any multiset of 0..=5 dice you could hold (462 of them).

use crate::scoring::{Category, score_counts};
use std::sync::LazyLock;

pub const NUM_ROLLS: usize = 252;
pub const NUM_KEEPERS: usize = 462;
const NONE: u16 = u16::MAX;

pub struct Tables {
    /// Keepers ordered by size, largest first, so values can be filled in a
    /// single pass (a keeper only depends on keepers one die bigger).
    pub keepers: Vec<[u8; 7]>,
    pub keeper_size: Vec<u8>,
    /// keeper + one die showing face `f` (index f-1), for keepers smaller than 5.
    pub keeper_add: Vec<[u16; 6]>,
    /// For 5-dice keepers: the matching roll index.
    pub keeper_roll: Vec<u16>,
    pub roll_keeper: Vec<u16>,
    /// Every distinct keeper you can form from a roll (including all/none).
    pub sub_keepers: Vec<Vec<u16>>,
    /// scores[roll][category]
    pub scores: Vec<[u8; 13]>,
    pub empty_keeper: u16,
    roll_lookup: Vec<u16>,
}

fn key(c: &[u8; 7]) -> usize {
    (1..=6).fold(0, |k, f| k * 6 + c[f] as usize)
}

pub static TABLES: LazyLock<Tables> = LazyLock::new(Tables::build);

impl Tables {
    fn build() -> Tables {
        let mut all: Vec<[u8; 7]> = Vec::new();
        let mut c = [0u8; 7];
        fn enumerate(face: usize, left: u8, c: &mut [u8; 7], out: &mut Vec<[u8; 7]>) {
            if face == 7 {
                out.push(*c);
                return;
            }
            for n in 0..=left {
                c[face] = n;
                enumerate(face + 1, left - n, c, out);
            }
            c[face] = 0;
        }
        enumerate(1, 5, &mut c, &mut all);
        let size = |c: &[u8; 7]| c[1..].iter().sum::<u8>();
        all.sort_by_key(|c| std::cmp::Reverse(size(c)));
        assert_eq!(all.len(), NUM_KEEPERS);

        let mut keeper_lookup = vec![NONE; 6usize.pow(6)];
        for (i, k) in all.iter().enumerate() {
            keeper_lookup[key(k)] = i as u16;
        }

        let rolls: Vec<[u8; 7]> = all.iter().copied().filter(|k| size(k) == 5).collect();
        assert_eq!(rolls.len(), NUM_ROLLS);
        let mut roll_lookup = vec![NONE; 6usize.pow(6)];
        for (i, r) in rolls.iter().enumerate() {
            roll_lookup[key(r)] = i as u16;
        }

        let keeper_size: Vec<u8> = all.iter().map(size).collect();
        let keeper_add = all
            .iter()
            .map(|k| {
                let mut out = [NONE; 6];
                if size(k) < 5 {
                    for f in 1..=6 {
                        let mut n = *k;
                        n[f] += 1;
                        out[f - 1] = keeper_lookup[key(&n)];
                    }
                }
                out
            })
            .collect();
        let keeper_roll = all
            .iter()
            .map(|k| {
                if size(k) == 5 {
                    roll_lookup[key(k)]
                } else {
                    NONE
                }
            })
            .collect();
        let roll_keeper = rolls.iter().map(|r| keeper_lookup[key(r)]).collect();

        let sub_keepers = rolls
            .iter()
            .map(|r| {
                let mut subs = Vec::new();
                let mut s = [0u8; 7];
                fn sub(
                    face: usize,
                    r: &[u8; 7],
                    s: &mut [u8; 7],
                    lookup: &[u16],
                    out: &mut Vec<u16>,
                ) {
                    if face == 7 {
                        out.push(lookup[key(s)]);
                        return;
                    }
                    for n in 0..=r[face] {
                        s[face] = n;
                        sub(face + 1, r, s, lookup, out);
                    }
                    s[face] = 0;
                }
                sub(1, r, &mut s, &keeper_lookup, &mut subs);
                subs
            })
            .collect();

        let scores = rolls
            .iter()
            .map(|r| std::array::from_fn(|c| score_counts(Category::from_index(c), r) as u8))
            .collect();

        Tables {
            empty_keeper: keeper_lookup[0],
            keepers: all,
            keeper_size,
            keeper_add,
            keeper_roll,
            roll_keeper,
            sub_keepers,
            scores,
            roll_lookup,
        }
    }

    pub fn roll_index(&self, dice: &[u8; 5]) -> usize {
        let mut c = [0u8; 7];
        for &d in dice {
            c[d as usize] += 1;
        }
        self.roll_lookup[key(&c)] as usize
    }

    /// Expected value of each keeper when the remaining dice are rolled once
    /// and the result is worth `v[roll]`.
    pub fn keeper_values(&self, v: &[f32; NUM_ROLLS], out: &mut [f32; NUM_KEEPERS]) {
        for k in 0..NUM_KEEPERS {
            out[k] = if self.keeper_size[k] == 5 {
                v[self.keeper_roll[k] as usize]
            } else {
                let a = &self.keeper_add[k];
                (out[a[0] as usize]
                    + out[a[1] as usize]
                    + out[a[2] as usize]
                    + out[a[3] as usize]
                    + out[a[4] as usize]
                    + out[a[5] as usize])
                    / 6.0
            };
        }
    }

    /// Value of holding a roll with a choice still to make: pick the best keeper.
    pub fn best_keep(&self, k: &[f32; NUM_KEEPERS], out: &mut [f32; NUM_ROLLS]) {
        for r in 0..NUM_ROLLS {
            out[r] = self.sub_keepers[r]
                .iter()
                .map(|&s| k[s as usize])
                .fold(f32::NEG_INFINITY, f32::max);
        }
    }

    /// Turns a keeper back into "which of these five dice to hold".
    pub fn held_mask(&self, dice: &[u8; 5], keeper: usize) -> [bool; 5] {
        let mut need = self.keepers[keeper];
        let mut held = [false; 5];
        for i in 0..5 {
            let f = dice[i] as usize;
            if need[f] > 0 {
                need[f] -= 1;
                held[i] = true;
            }
        }
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let t = &*TABLES;
        assert_eq!(t.keepers.len(), 462);
        assert_eq!(t.roll_keeper.len(), 252);
        assert_eq!(t.keeper_size[t.empty_keeper as usize], 0);
        // A roll of five different faces has 2^5 sub-keepers.
        let r = t.roll_index(&[1, 2, 3, 4, 5]);
        assert_eq!(t.sub_keepers[r].len(), 32);
        let r = t.roll_index(&[6, 6, 6, 6, 6]);
        assert_eq!(t.sub_keepers[r].len(), 6);
    }

    #[test]
    fn probabilities_sum_to_one() {
        let t = &*TABLES;
        let v = [1.0f32; NUM_ROLLS];
        let mut k = [0f32; NUM_KEEPERS];
        t.keeper_values(&v, &mut k);
        assert!((k[t.empty_keeper as usize] - 1.0).abs() < 1e-5);
    }
}
