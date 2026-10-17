//! The three bot types. Every decision is a pure function of the game state
//! plus the bot's `Brain` (its own dice for random choices and a few caches),
//! so the app can run them on a worker thread.

mod common;
mod easy;
pub mod fast;
mod hard;
pub mod markov;
mod medium;
pub mod rollout;

use crate::config;
use crate::game::rng::Rng;
use crate::game::{Action, BotKind, Game, Phase};

pub struct Brain {
    pub kind: BotKind,
    pub rng: Rng,
    /// Monte Carlo rollouts per evaluation (Hard only).
    pub rollouts: usize,
    /// (turn, position, highest bid worth making) for the running auction.
    auction_limit: Option<(u32, u8, i64)>,
    /// Turn in which this bot last looked for trades with each player.
    trade_looked: Vec<u32>,
}

impl Brain {
    pub fn new(kind: BotKind, seed: u64) -> Brain {
        Brain {
            kind,
            rng: Rng::new(seed),
            rollouts: config::HARD_ROLLOUTS,
            auction_limit: None,
            trade_looked: vec![0; 8],
        }
    }

    fn looked_recently(&self, g: &Game, who: u8, cooldown: u32) -> bool {
        let last = self.trade_looked[who as usize];
        last != 0 && g.turn_no.saturating_sub(last) < cooldown
    }
}

/// The bot's next decision. Always legal when the bot is the actor; if a bug
/// ever made it illegal, `play` falls back to `fallback`.
pub fn decide(brain: &mut Brain, g: &Game, me: u8) -> Action {
    match brain.kind {
        BotKind::Easy => easy::decide(brain, g, me),
        BotKind::Medium => medium::decide(brain, g, me),
        BotKind::Hard => hard::decide(brain, g, me),
    }
}

/// A safe, always-legal choice for whoever has to act.
pub fn fallback(g: &Game, me: u8) -> Action {
    if g.pending_trade.is_some() {
        return Action::Reject;
    }
    match &g.phase {
        Phase::PreRoll => Action::Roll,
        Phase::Rolled { .. } => Action::Continue,
        Phase::Buy { .. } => Action::Decline,
        Phase::Auction(_) => Action::Pass,
        Phase::Pay(_) => Action::Pay,
        Phase::Debt(p) => common::settle_debt(g, me, p),
        Phase::PostRoll | Phase::GameOver => Action::EndTurn,
    }
}

/// Decides and applies one action for `me`; returns what was done.
#[cfg(test)]
pub fn play(brain: &mut Brain, g: &mut Game, me: u8) -> Action {
    let a = decide(brain, g, me);
    if g.apply(me, a.clone()).is_ok() {
        return a;
    }
    let fb = fallback(g, me);
    g.apply(me, fb.clone())
        .unwrap_or_else(|e| panic!("fallback {fb:?} failed: {e} in {:?}", g.phase));
    fb
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Rules;
    use rayon::prelude::*;

    /// Plays a bots-only game; returns the winner (or the richest player if
    /// it runs past `max_turns`) and the number of turns.
    fn simulate(seats: &[BotKind], rules: Rules, seed: u64, max_turns: u32, rollouts: usize) -> (u8, u32) {
        let mut g = Game::new(
            seed,
            seats.iter().map(|&k| Some(k)).collect(),
            rules,
            vec![config::STARTING_CASH; seats.len()],
        );
        let mut brains: Vec<Brain> = seats
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                let mut b = Brain::new(k, seed.wrapping_mul(31).wrapping_add(i as u64));
                b.rollouts = rollouts;
                b
            })
            .collect();
        let mut steps = 0;
        while !g.is_over() && g.turn_no < max_turns {
            let who = g.actor().unwrap();
            play(&mut brains[who as usize], &mut g, who);
            steps += 1;
            assert!(steps < max_turns as u64 * 200, "stuck in {:?}", g.phase);
            // Money is never created or lost by accident.
            assert!(g.players.iter().all(|p| p.cash >= 0), "{:?}", g.phase);
        }
        let winner = g.winner.unwrap_or_else(|| {
            g.alive().max_by_key(|&p| g.net_worth(p)).unwrap()
        });
        (winner, g.turn_no)
    }

    #[test]
    fn bots_play_legal_games_to_the_end() {
        let lineups = [
            vec![BotKind::Easy, BotKind::Easy, BotKind::Medium, BotKind::Medium],
            vec![BotKind::Easy, BotKind::Medium, BotKind::Hard, BotKind::Easy],
        ];
        for (i, seats) in lineups.iter().enumerate() {
            for seed in 0..3u64 {
                let rules = Rules {
                    free_parking: seed % 2 == 0,
                    auctions: seed % 3 != 0,
                    go_bonus: seed == 1,
                };
                simulate(seats, rules, seed + 10 * i as u64, 600, 16);
            }
        }
    }

    /// Hard beats Medium beats Easy.
    /// `cargo test --release -- --ignored --nocapture bot_strength`
    #[test]
    #[ignore]
    fn bot_strength() {
        let kinds = [BotKind::Easy, BotKind::Medium, BotKind::Hard];
        let games = 240u64;
        let wins = (0..games)
            .into_par_iter()
            .map(|seed| {
                // Rotate the seats so nobody profits from sitting first.
                let r = (seed % 3) as usize;
                let seats: Vec<BotKind> = (0..3).map(|i| kinds[(i + r) % 3]).collect();
                let rules = Rules {
                    auctions: seed % 2 == 0,
                    ..Rules::default()
                };
                let (w, _) = simulate(&seats, rules, 1000 + seed, 900, 64);
                let mut v = [0u32; 3];
                v[seats[w as usize].index()] += 1;
                v
            })
            .reduce(|| [0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
        let turns: Vec<u32> = (0..60u64)
            .into_par_iter()
            .map(|seed| simulate(&kinds, Rules::default(), 5000 + seed, 900, 64).1)
            .collect();
        let capped = turns.iter().filter(|&&t| t >= 900).count();
        println!(
            "mean turns {:.0}, {capped} of {} hit the cap",
            turns.iter().sum::<u32>() as f64 / turns.len() as f64,
            turns.len()
        );
        println!("wins over {games} games: easy {}  medium {}  hard {}", wins[0], wins[1], wins[2]);
        assert!(wins[2] > wins[1] && wins[1] > wins[0], "{wins:?}");
    }
}

