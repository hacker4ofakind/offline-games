//! Monte Carlo evaluation: play the rest of the game hundreds of times with
//! the fast policy, in parallel, and see how often a player wins. Every
//! variant (no deal, the deal, a counter ...) is played on the same seeds,
//! so the comparison measures the deal rather than the dice.

use super::fast;
use super::markov::{self, JailStrategy};
use crate::config;
use crate::game::board;
use crate::game::trade::Trade;
use crate::game::{Action, Game, Phase};
use rayon::prelude::*;

#[derive(Clone, Debug)]
pub enum Variant {
    /// Things carry on as they are (a pending offer is turned down, an
    /// auction ends without a sale).
    Base,
    Trade(Trade),
    /// The auctioned property goes to `who` for `price`.
    Award { pos: u8, who: u8, price: i64 },
}

/// Mean outcome (win = 1, net-worth based share at the horizon) for `me`
/// under each variant.
pub fn evaluate(g: &Game, me: u8, variants: &[Variant], rollouts: usize, seed: u64) -> Vec<f64> {
    let sums = (0..rollouts as u64)
        .into_par_iter()
        .map(|i| {
            let s = seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            variants
                .iter()
                .map(|v| run_one(g, me, v, s))
                .collect::<Vec<f64>>()
        })
        .reduce(
            || vec![0.0; variants.len()],
            |mut a, b| {
                for (x, y) in a.iter_mut().zip(b) {
                    *x += y;
                }
                a
            },
        );
    sums.into_iter().map(|s| s / rollouts.max(1) as f64).collect()
}

fn run_one(g: &Game, me: u8, v: &Variant, seed: u64) -> f64 {
    let mut sim = g.for_simulation(seed);
    sim.pending_trade = None;
    match v {
        Variant::Base => {
            if let Phase::Auction(a) = &sim.phase {
                let pos = a.pos;
                sim.sim_award(pos, None, 0);
            }
        }
        Variant::Trade(t) => {
            if !sim.sim_trade(t) {
                return run_one(g, me, &Variant::Base, seed);
            }
        }
        Variant::Award { pos, who, price } => {
            // Mortgage loose property to cover the bid, as the bots do.
            while sim.players[*who as usize].cash < *price {
                let Some(Action::Mortgage(q)) = super::common::mortgage_loose_for(&sim, *who, *price) else {
                    break;
                };
                if !sim.sim_mortgage(*who, q) {
                    break;
                }
            }
            if !sim.sim_award(*pos, Some(*who), *price) {
                return run_one(g, me, &Variant::Base, seed);
            }
        }
    }
    let end = sim.turn_no + config::ROLLOUT_TURNS;
    let mut guard = 0u32;
    while !sim.is_over() && sim.turn_no < end && guard < config::ROLLOUT_TURNS * 60 {
        guard += 1;
        let Some(who) = sim.actor() else { break };
        let a = fast::decide(&sim, who);
        if sim.apply(who, a).is_err() {
            let fb = super::fallback(&sim, who);
            if sim.apply(who, fb).is_err() {
                break;
            }
        }
    }
    score(&sim, me)
}

/// 1 for a win, 0 when out; otherwise a share of the table based on net
/// worth plus what the properties should earn in the next few rounds.
pub fn score(g: &Game, me: u8) -> f64 {
    if g.players[me as usize].bankrupt {
        return 0.0;
    }
    if g.is_over() {
        return if g.winner == Some(me) { 1.0 } else { 0.0 };
    }
    let land = markov::tables().land(JailStrategy::Long);
    let opponents = g.alive().count().saturating_sub(1) as f64;
    let strength = |p: u8| -> f64 {
        let income: f64 = board::ownables()
            .filter(|&s| g.props[s as usize].owner == Some(p))
            .map(|s| land[s as usize] * g.rent(s, 7, crate::game::LandMode::Normal) as f64)
            .sum();
        (g.net_worth(p) as f64 + income * opponents * 12.0).max(1.0)
    };
    let mine = strength(me);
    let total: f64 = g.alive().map(|p| strength(p).powi(2)).sum();
    mine.powi(2) / total
}
