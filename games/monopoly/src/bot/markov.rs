//! Long-run landing probabilities from a Markov chain over single dice
//! throws. A state is "on square s, having thrown d doubles so far this
//! turn" or "in jail after k failed attempts". Chance and Community Chest
//! moves, Go To Jail, the three-doubles rule and both jail strategies are
//! modelled exactly; the stationary distribution then gives how often each
//! square is landed on per turn.

use crate::game::LandMode;
use crate::game::board::{self, Kind, JAIL, RAILROADS, UTILITIES};
use crate::game::cards::{self, DeckKind, Effect};
use std::sync::OnceLock;

const NORMAL_STATES: usize = 40 * 3;
const STATES: usize = NORMAL_STATES + 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JailStrategy {
    /// Pay (or use a card) straight away.
    Short,
    /// Stay and roll for doubles as long as allowed.
    Long,
}

pub struct Tables {
    /// Expected landings per turn on each square, `[Short, Long]`.
    pub land: [[f64; 40]; 2],
    /// Fraction of turns that end with the player in jail, `[Short, Long]`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub jailed: [f64; 2],
}

impl Tables {
    pub fn land(&self, strategy: JailStrategy) -> &[f64; 40] {
        &self.land[strategy as usize]
    }
}

pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let (s, js) = solve(JailStrategy::Short);
        let (l, jl) = solve(JailStrategy::Long);
        Tables {
            land: [s, l],
            jailed: [js, jl],
        }
    })
}

/// Where a move that stops on `pos` really ends: (square, probability,
/// sent to jail, how rent is charged there).
pub fn resolve(pos: u8, p: f64, out: &mut Vec<(u8, f64, bool, LandMode)>) {
    let deck = match board::space(pos).kind {
        Kind::GoToJail => {
            out.push((JAIL, p, true, LandMode::Normal));
            return;
        }
        Kind::Chance => DeckKind::Chance,
        Kind::Chest => DeckKind::Chest,
        _ => {
            out.push((pos, p, false, LandMode::Normal));
            return;
        }
    };
    let q = p / cards::DECK_SIZE as f64;
    for card in 0..cards::DECK_SIZE {
        match cards::effect(deck, card) {
            Effect::AdvanceTo(t) => out.push((t, q, false, LandMode::Normal)),
            Effect::NearestRailroad => out.push((
                board::nearest(pos, &RAILROADS),
                q,
                false,
                LandMode::CardRailroad,
            )),
            Effect::NearestUtility => out.push((
                board::nearest(pos, &UTILITIES),
                q,
                false,
                LandMode::CardUtility,
            )),
            Effect::Back3 => resolve((pos + 37) % 40, q, out),
            Effect::GoToJail => out.push((JAIL, q, true, LandMode::Normal)),
            _ => out.push((pos, q, false, LandMode::Normal)),
        }
    }
}

fn normal(pos: u8, d: u8) -> usize {
    pos as usize * 3 + d as usize
}

/// (next state, probability, landing square, turn ends) for one throw.
fn transitions(state: usize, strategy: JailStrategy) -> Vec<(usize, f64, u8, bool)> {
    let mut v = Vec::new();
    let mut moves = Vec::new();
    let (pos, d, jail_k) = if state >= NORMAL_STATES {
        (JAIL, 0u8, Some((state - NORMAL_STATES) as u8))
    } else {
        ((state / 3) as u8, (state % 3) as u8, None)
    };
    let jail_k = if strategy == JailStrategy::Short { None } else { jail_k };
    for a in 1..=6u8 {
        for b in 1..=6u8 {
            let p = 1.0 / 36.0;
            let doubles = a == b;
            if let Some(k) = jail_k {
                if !doubles && k < 2 {
                    v.push((NORMAL_STATES + k as usize + 1, p, JAIL, true));
                    continue;
                }
                // Out on doubles (no extra throw), or paying after the third miss.
                moves.clear();
                resolve((JAIL + a + b) % 40, p, &mut moves);
                for &(sq, q, jailed, _) in &moves {
                    let next = if jailed { NORMAL_STATES } else { normal(sq, 0) };
                    v.push((next, q, sq, true));
                }
                continue;
            }
            if doubles && d == 2 {
                v.push((NORMAL_STATES, p, JAIL, true));
                continue;
            }
            moves.clear();
            resolve((pos + a + b) % 40, p, &mut moves);
            for &(sq, q, jailed, _) in &moves {
                if jailed {
                    v.push((NORMAL_STATES, q, sq, true));
                } else if doubles {
                    v.push((normal(sq, d + 1), q, sq, false));
                } else {
                    v.push((normal(sq, 0), q, sq, true));
                }
            }
        }
    }
    v
}

fn solve(strategy: JailStrategy) -> ([f64; 40], f64) {
    let trans: Vec<Vec<(usize, f64, u8, bool)>> =
        (0..STATES).map(|s| transitions(s, strategy)).collect();
    let mut pi = vec![1.0 / STATES as f64; STATES];
    for _ in 0..4000 {
        let mut next = vec![0.0; STATES];
        for (s, ts) in trans.iter().enumerate() {
            for &(t, p, _, _) in ts {
                next[t] += pi[s] * p;
            }
        }
        // Mixing in a little of the old vector removes any periodicity.
        for i in 0..STATES {
            pi[i] = 0.5 * pi[i] + 0.5 * next[i];
        }
    }
    let mut land = [0.0; 40];
    let mut turn_ends = 0.0;
    let mut jailed_ends = 0.0;
    for (s, ts) in trans.iter().enumerate() {
        for &(t, p, sq, ends) in ts {
            land[sq as usize] += pi[s] * p;
            if ends {
                turn_ends += pi[s] * p;
                if t >= NORMAL_STATES {
                    jailed_ends += pi[s] * p;
                }
            }
        }
    }
    for l in &mut land {
        *l /= turn_ends;
    }
    (land, jailed_ends / turn_ends)
}

/// Every way the next turn can go from `pos`, as (total rent paid, chance).
/// `rent(square, dice total, mode)` is what landing there would cost; with
/// `double_free` a property reached by a doubles throw costs nothing.
pub fn next_turn_costs(
    pos: u8,
    in_jail: bool,
    double_free: bool,
    rent: &dyn Fn(u8, u8, LandMode) -> i64,
) -> Vec<(i64, f64)> {
    let mut out = Vec::new();
    if in_jail {
        // Staying in jail: only doubles move you.
        out.push((0, 5.0 / 6.0));
        for k in 1..=6u8 {
            let mut moves = Vec::new();
            resolve((JAIL + 2 * k) % 40, 1.0 / 36.0, &mut moves);
            for (sq, q, jailed, mode) in moves {
                let cost = if jailed { 0 } else { rent(sq, 2 * k, mode) };
                out.push((cost, q));
            }
        }
        return out;
    }
    fn go(
        pos: u8,
        d: u8,
        acc: i64,
        p: f64,
        free: bool,
        rent: &dyn Fn(u8, u8, LandMode) -> i64,
        out: &mut Vec<(i64, f64)>,
    ) {
        let mut moves = Vec::new();
        for a in 1..=6u8 {
            for b in 1..=6u8 {
                let q = p / 36.0;
                if a == b && d == 2 {
                    out.push((acc, q));
                    continue;
                }
                moves.clear();
                resolve((pos + a + b) % 40, q, &mut moves);
                for &(sq, r, jailed, mode) in &moves {
                    if jailed {
                        out.push((acc, r));
                        continue;
                    }
                    let here = if free && a == b && board::is_ownable(sq) { 0 } else { rent(sq, a + b, mode) };
                    let cost = acc + here;
                    if a == b {
                        go(sq, d + 1, cost, r, free, rent, out);
                    } else {
                        out.push((cost, r));
                    }
                }
            }
        }
    }
    go(pos, 0, 0, 1.0, double_free, rent, &mut out);
    out
}

/// The amount that covers all but a `risk` fraction of outcomes.
pub fn quantile(mut outcomes: Vec<(i64, f64)>, risk: f64) -> i64 {
    outcomes.sort_by_key(|o| o.0);
    let mut above: f64 = outcomes.iter().map(|o| o.1).sum();
    for (cost, p) in outcomes {
        above -= p;
        if above <= risk {
            return cost;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(land: &[f64; 40], s: usize) -> f64 {
        land[s] / land.iter().sum::<f64>()
    }

    /// `cargo test --release -- --ignored markov`
    #[test]
    #[ignore]
    fn markov_table_matches_known_results() {
        let t = tables();
        for strategy in [JailStrategy::Short, JailStrategy::Long] {
            let land = t.land(strategy);
            // Nobody ever comes to rest on Go To Jail.
            assert!(land[30] < 1e-12);
            // Expected landings per turn: one per throw, ~1.18 throws a turn.
            let total: f64 = land.iter().sum();
            assert!((1.1..1.25).contains(&total), "{total}");
            // Illinois is the most landed-on property, as is well known.
            let best = board::ownables()
                .max_by(|&a, &b| land[a as usize].total_cmp(&land[b as usize]))
                .unwrap();
            assert_eq!(best, 24, "{strategy:?}");
            // The orange set out-earns its neighbours per turn.
            let set = |g: &[u8]| g.iter().map(|&p| land[p as usize]).sum::<f64>();
            assert!(set(&[16, 18, 19]) > set(&[6, 8, 9]));
            assert!(set(&[16, 18, 19]) > set(&[31, 32, 34]));
            // Published values: Illinois ~3.0% of landings, Boardwalk ~2.5%,
            // Mediterranean ~2.1%, Park Place ~2.1%, GO ~3.1%.
            assert!((0.027..0.032).contains(&share(land, 24)));
            assert!((0.023..0.028).contains(&share(land, 39)));
            assert!((0.018..0.024).contains(&share(land, 1)));
            assert!((0.019..0.024).contains(&share(land, 37)));
            assert!((0.028..0.034).contains(&share(land, 0)));
        }
        // Staying in jail means more turns end in jail.
        assert!(t.jailed[1] > t.jailed[0] * 1.5, "{:?}", t.jailed);
        // Jail (visiting or not) is the most landed-on square.
        let land = t.land(JailStrategy::Long);
        assert!((0..40).all(|s| land[s] <= land[10]));
    }

    #[test]
    fn turn_costs_are_a_distribution() {
        let rent = |sq: u8, _d: u8, _m: LandMode| if sq == 24 { 100 } else { 0 };
        let out = next_turn_costs(14, false, false, &rent);
        let total: f64 = out.iter().map(|o| o.1).sum();
        assert!((total - 1.0).abs() < 1e-9);
        // Illinois is 10 away from 14: 3/36 of the first throw, plus a bit.
        let p_hit: f64 = out.iter().filter(|o| o.0 > 0).map(|o| o.1).sum();
        assert!((0.085..0.12).contains(&p_hit), "{p_hit}");
        assert_eq!(quantile(out.clone(), 0.5), 0);
        assert_eq!(quantile(out, 0.05), 100);
        let jail = next_turn_costs(10, true, false, &rent);
        let total: f64 = jail.iter().map(|o| o.1).sum();
        assert!((total - 1.0).abs() < 1e-9);
    }
}
