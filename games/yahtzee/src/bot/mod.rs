//! The three opponents.
//!
//! * **Easy**: plays like a casual beginner. It chases the most common face,
//!   grabs whatever scores most right now, and sometimes stops early or
//!   misjudges.
//! * **Medium**: plans each turn properly (every hold over all remaining
//!   rolls), but judges boxes with rough rules of thumb instead of true
//!   long-term value, and sometimes makes mistakes.
//! * **Hard**: plays perfectly by expected value using the solved strategy
//!   table (see `solver.rs`). On its final turn, when your score is already
//!   final, it stops maximising points and maximises its chance of beating you.

pub mod solver;
pub mod tables;

use crate::config::{UPPER_BONUS, UPPER_BONUS_THRESHOLD};
#[cfg(test)]
use crate::game::Side;
use crate::game::{Difficulty, Match};
use crate::scoring::{Category, counts_of, score};
use rand::RngExt;
use solver::Strategy;
use tables::{NUM_KEEPERS, NUM_ROLLS, TABLES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotAction {
    /// Hold these dice and roll the rest.
    Reroll([bool; 5]),
    Score(Category),
}

/// Decide the bot's next move after a roll. Returns `None` only when the Hard
/// bot's strategy table isn't ready yet.
pub fn decide(m: &Match, strategy: Option<&Strategy>) -> Option<BotAction> {
    debug_assert!(m.has_rolled());
    let action = match m.difficulty {
        Difficulty::Easy => easy(m),
        Difficulty::Medium => medium(m),
        Difficulty::Hard => hard(m, strategy?),
    };
    // Holding everything (or having no rolls left) means "stop and score".
    Some(match action {
        BotAction::Reroll(h) if h.iter().all(|&x| x) || m.rolls_left() == 0 => {
            let dice = m.dice;
            let best = m
                .card(m.turn)
                .open()
                .max_by_key(|&c| score(c, &dice))
                .expect("a turn always has an open box");
            BotAction::Score(best)
        }
        other => other,
    })
}

struct Plan {
    /// (category, value) best first.
    cats: Vec<(Category, f32)>,
    /// (keeper, value) best first. Empty when no rolls are left.
    keeps: Vec<(usize, f32)>,
    /// Keeper index that means "keep everything" (i.e. stop rolling).
    stop_keeper: usize,
}

/// Looks ahead over all remaining rolls this turn, valuing each final
/// placement with `cat_value(roll_index, category_index)`.
fn plan(m: &Match, cat_value: impl Fn(usize, usize) -> f32) -> Plan {
    let t = &*TABLES;
    let card = m.card(m.turn);
    let open: Vec<usize> = card.open().map(Category::index).collect();
    let cur = t.roll_index(&m.dice);

    let mut cats: Vec<(Category, f32)> = open
        .iter()
        .map(|&c| (Category::from_index(c), cat_value(cur, c)))
        .collect();
    cats.sort_by(|a, b| b.1.total_cmp(&a.1));

    let stop_keeper = t.roll_keeper[cur] as usize;
    let rolls_left = m.rolls_left();
    if rolls_left == 0 {
        return Plan {
            cats,
            keeps: Vec::new(),
            stop_keeper,
        };
    }

    let mut v = [0f32; NUM_ROLLS];
    for (r, slot) in v.iter_mut().enumerate() {
        *slot = open
            .iter()
            .map(|&c| cat_value(r, c))
            .fold(f32::NEG_INFINITY, f32::max);
    }
    let mut k = [0f32; NUM_KEEPERS];
    t.keeper_values(&v, &mut k);
    for _ in 1..rolls_left {
        t.best_keep(&k, &mut v);
        t.keeper_values(&v, &mut k);
    }
    let mut keeps: Vec<(usize, f32)> = t.sub_keepers[cur]
        .iter()
        .map(|&s| (s as usize, k[s as usize]))
        .collect();
    // Best first; on (near) ties prefer stopping, then holding more dice.
    keeps.sort_by(|a, b| {
        let va = a.1 + if a.0 == stop_keeper { 1e-4 } else { 0.0 };
        let vb = b.1 + if b.0 == stop_keeper { 1e-4 } else { 0.0 };
        vb.total_cmp(&va)
            .then(t.keeper_size[b.0].cmp(&t.keeper_size[a.0]))
    });
    Plan {
        cats,
        keeps,
        stop_keeper,
    }
}

fn act(m: &Match, plan: &Plan, keep_choice: usize, cat_choice: usize) -> BotAction {
    match plan.keeps.get(keep_choice) {
        Some(&(k, _)) if k != plan.stop_keeper => BotAction::Reroll(TABLES.held_mask(&m.dice, k)),
        _ => BotAction::Score(plan.cats[cat_choice.min(plan.cats.len() - 1)].0),
    }
}

/// Points + upper bonus earned by writing `s` into category `c`.
fn with_bonus(upper: u32, c: usize, s: u32) -> u32 {
    if c < 6 && upper < UPPER_BONUS_THRESHOLD && upper + s >= UPPER_BONUS_THRESHOLD {
        s + UPPER_BONUS
    } else {
        s
    }
}

fn hard(m: &Match, strategy: &Strategy) -> BotAction {
    let card = m.card(m.turn);
    let mask = card.mask();
    let upper = card.upper_sum();
    let t = &*TABLES;
    let opponent = m.card(m.turn.other());

    let plan = if card.filled() == 12 && opponent.is_full() {
        // Last box, opponent finished: maximise the chance of winning.
        let target = opponent.total();
        let now = card.total();
        plan(m, |r, c| {
            let total = now + with_bonus(upper, c, t.scores[r][c] as u32);
            let win = match total.cmp(&target) {
                std::cmp::Ordering::Greater => 1.0,
                std::cmp::Ordering::Equal => 0.5,
                std::cmp::Ordering::Less => 0.0,
            };
            win + total as f32 * 1e-4
        })
    } else {
        plan(m, |r, c| {
            let s = t.scores[r][c] as u32;
            let next_mask = mask | (1 << c);
            let next_upper = if c < 6 { upper + s } else { upper };
            with_bonus(upper, c, s) as f32 + strategy.ev(next_mask, next_upper)
        })
    };
    act(m, &plan, 0, 0)
}

/// Roughly what a decent player averages in each box. Medium compares scores
/// against these instead of knowing the true long-term value.
const PAR: [f32; 13] = [
    2.1, 5.3, 8.6, 12.2, 15.7, 19.2, 21.7, 13.1, 22.6, 29.5, 32.7, 16.9, 22.0,
];

fn medium(m: &Match) -> BotAction {
    let card = m.card(m.turn);
    let upper = card.upper_sum();
    let t = &*TABLES;
    let plan = plan(m, |r, c| {
        let s = t.scores[r][c] as f32;
        let mut v = s - PAR[c];
        if c < 6 && upper < UPPER_BONUS_THRESHOLD {
            // Rule of thumb: three of a face keeps you on track for the bonus.
            v += (s - 3.0 * (c + 1) as f32) * 0.8;
        }
        v
    });
    let mut rng = rand::rng();
    let keep = if plan.keeps.len() > 2 && rng.random_bool(0.2) {
        rng.random_range(1..=2)
    } else {
        0
    };
    let cat =
        if plan.cats.len() > 1 && plan.cats[0].1 - plan.cats[1].1 < 6.0 && rng.random_bool(0.12) {
            1
        } else {
            0
        };
    act(m, &plan, keep, cat)
}

fn easy(m: &Match) -> BotAction {
    let mut rng = rand::rng();
    let card = m.card(m.turn);
    let open: Vec<Category> = card.open().collect();
    let dice = m.dice;
    let raw = |c: Category| score(c, &dice);

    // Grab the obvious big ones immediately.
    for c in [
        Category::Yahtzee,
        Category::BigStraight,
        Category::House,
        Category::SmallStraight,
    ] {
        if open.contains(&c) && raw(c) > 0 {
            return BotAction::Score(c);
        }
    }

    let greedy = |rng: &mut rand::rngs::ThreadRng| {
        let mut ranked: Vec<(Category, f32)> = open
            .iter()
            .map(|&c| (c, raw(c) as f32 + rng.random_range(0.0..3.0)))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        let pick = if ranked.len() > 2 && rng.random_bool(0.3) {
            rng.random_range(0..3)
        } else {
            0
        };
        ranked[pick].0
    };

    let best_now = open.iter().map(|&c| raw(c)).max().unwrap_or(0);
    if m.rolls_left() == 0 || (best_now >= 15 && rng.random_bool(0.45)) {
        return BotAction::Score(greedy(&mut rng));
    }

    let counts = counts_of(&dice);
    let (face, n) = (1..=6u8)
        .map(|f| (f, counts[f as usize]))
        .max_by_key(|&(f, n)| (n, f))
        .unwrap();

    let mut held = [false; 5];
    let straights_open =
        open.contains(&Category::SmallStraight) || open.contains(&Category::BigStraight);
    if n <= 2 && straights_open && rng.random_bool(0.5) {
        // Try for a straight: keep one of each face in the longest run.
        let mut best: Vec<u8> = Vec::new();
        let mut run: Vec<u8> = Vec::new();
        for f in 1..=6u8 {
            if counts[f as usize] > 0 {
                run.push(f);
                if run.len() > best.len() {
                    best = run.clone();
                }
            } else {
                run.clear();
            }
        }
        if best.len() >= 3 {
            for f in best {
                if let Some(i) = (0..5).find(|&i| dice[i] == f && !held[i]) {
                    held[i] = true;
                }
            }
            return BotAction::Reroll(held);
        }
    }
    for i in 0..5 {
        held[i] = dice[i] == face && n >= 2;
    }
    BotAction::Reroll(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    fn play_solo(difficulty: Difficulty, strategy: Option<&Strategy>) -> u32 {
        let mut m = Match::new(difficulty);
        m.turn = Side::Bot;
        // Let the bot play all 13 of its turns; skip the player's turns.
        while !m.card(Side::Bot).is_full() {
            m.turn = Side::Bot;
            m.roll();
            loop {
                match decide(&m, strategy).unwrap() {
                    BotAction::Reroll(h) => {
                        assert!(m.rolls_left() > 0);
                        m.held = h;
                        m.roll();
                    }
                    BotAction::Score(c) => {
                        m.place(c).unwrap();
                        break;
                    }
                }
            }
        }
        m.card(Side::Bot).total()
    }

    fn average(difficulty: Difficulty, strategy: Option<&Strategy>, games: u32) -> f64 {
        (0..games)
            .map(|_| play_solo(difficulty, strategy) as f64)
            .sum::<f64>()
            / games as f64
    }

    #[test]
    fn five_of_a_kind_with_yahtzee_box_used_scores_instead_of_looping() {
        let mut m = Match::new(Difficulty::Easy);
        m.turn = Side::Bot;
        m.cards[1].scores[Category::Yahtzee.index()] = Some(50);
        m.dice = [4; 5];
        m.rolls_used = 1;
        for _ in 0..50 {
            assert!(matches!(decide(&m, None), Some(BotAction::Score(_))));
        }
    }

    #[test]
    fn easy_and_medium_play_legal_games() {
        for _ in 0..20 {
            play_solo(Difficulty::Easy, None);
            play_solo(Difficulty::Medium, None);
        }
    }

    /// Prints each bot's average score. `cargo test --release -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bot_strength() {
        let s = Strategy::solve(&AtomicU32::new(0));
        let easy = average(Difficulty::Easy, None, 2000);
        let medium = average(Difficulty::Medium, None, 2000);
        let hard = average(Difficulty::Hard, Some(&s), 2000);
        println!("easy {easy:.1}  medium {medium:.1}  hard {hard:.1}");
        assert!(easy < medium && medium < hard);
        assert!(hard > 238.0);
    }
}
