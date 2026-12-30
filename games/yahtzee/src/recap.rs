//! The short story of a match for the results screen: your best turn, the box
//! choice that cost you most, when the lead changed for good and what your
//! 4th rolls were worth. Values come from Hard's solved strategy.

use crate::bot::Appraisal;
use crate::game::Side;
use crate::scoring::Category;
use serde::{Deserialize, Serialize};

/// A choice that cost less than this isn't worth telling.
const WORTH_TELLING: f32 = 1.5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recap {
    pub turns: Vec<TurnNote>,
    /// (round, your points minus the bot's after it).
    pub gaps: Vec<(u8, i32)>,
    /// You rolled a Yahtzee on the first roll of a turn.
    pub natural: bool,
    /// Rounds in which you rolled a Yahtzee.
    pub yahtzee_rounds: Vec<u8>,
    pub extra_rolls: u32,
    /// What the 4th rolls changed, in expected final points.
    pub extra_gain: f32,
}

/// One of your turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurnNote {
    pub round: u8,
    pub cat: Category,
    pub points: u32,
    /// Expected final points gained over an average turn from there.
    pub gain: f32,
    /// Expected final points lost to the best box, and which that was.
    pub cost: f32,
    pub better: Option<Category>,
}

impl TurnNote {
    pub fn new(round: u8, cat: Category, points: u32, appraisal: &Appraisal) -> TurnNote {
        let (best, best_value) = appraisal.options[0];
        let value = appraisal.options.iter().find(|o| o.0 == cat).map_or(best_value, |o| o.1);
        let cost = best_value - value;
        TurnNote {
            round,
            cat,
            points,
            gain: value - appraisal.start,
            cost,
            better: (best != cat && cost > 0.0).then_some(best),
        }
    }
}

fn plural(n: i32) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl Recap {
    /// (label, text), most interesting first.
    pub fn lines(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if let Some(t) = self.turns.iter().max_by(|a, b| a.gain.total_cmp(&b.gain)) {
            let gain = t.gain.round() as i32;
            let mut text = format!("Round {}, {} in {}", t.round, t.points, t.cat.name());
            if gain > 0 {
                text.push_str(&format!(". {gain} point{} better than an average turn", plural(gain)));
            }
            out.push(("Best turn".into(), text + "."));
        }
        if !self.turns.is_empty() {
            let worst = self.turns.iter().max_by(|a, b| a.cost.total_cmp(&b.cost));
            let text = match worst.and_then(|t| t.better.map(|b| (t, b))) {
                Some((t, better)) if t.cost >= WORTH_TELLING => format!(
                    "Round {}, {} in {}. {} was worth {:.0} more points.",
                    t.round,
                    t.points,
                    t.cat.name(),
                    better.name(),
                    t.cost
                ),
                _ => "You always picked the best box, or one just as good.".into(),
            };
            out.push(("Costliest choice".into(), text));
        }
        if let Some(text) = self.turning_point() {
            out.push(("Turning point".into(), text));
        }
        if self.extra_rolls > 0 {
            let n = self.extra_rolls as i32;
            let gain = self.extra_gain.round() as i32;
            let worth = match gain {
                0 => "changed nothing in the end".to_string(),
                g if g > 0 => format!("gained you about {g} point{}", plural(g)),
                g => format!("cost you about {} point{}", -g, plural(-g)),
            };
            out.push(("4th rolls".into(), format!("{n} used. {} {worth}.", if n == 1 { "It" } else { "They" })));
        }
        out
    }

    fn turning_point(&self) -> Option<String> {
        let &(_, last) = self.gaps.last()?;
        let side = if last > 0 { Side::Player } else { Side::Bot };
        if last == 0 {
            let &(round, gap) = self.gaps.iter().max_by_key(|g| g.1.abs())?;
            return Some(match gap {
                0 => "It was level after every round.".into(),
                g if g > 0 => format!("You were {g} ahead after round {round}, but it ended level."),
                g => format!("You were {} behind after round {round}, but it ended level.", -g),
            });
        }
        // The last round after which the winner wasn't ahead.
        let before = self.gaps.iter().rposition(|&(_, g)| g.signum() != last.signum());
        let Some(i) = before else {
            let who = if side == Side::Player { "You were" } else { "The bot was" };
            return Some(format!("{who} ahead after every round."));
        };
        let round = self.gaps[i + 1].0;
        Some(match side {
            Side::Bot => format!("Round {round}, when the bot took the lead for good."),
            Side::Player => match self.turns.iter().find(|t| t.round == round) {
                Some(t) => {
                    format!("Round {round}, when {} in {} put you ahead for good.", t.points, t.cat.name())
                }
                None => format!("Round {round}, when you took the lead for good."),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(round: u8, cat: Category, points: u32, gain: f32, cost: f32, better: Option<Category>) -> TurnNote {
        TurnNote { round, cat, points, gain, cost, better }
    }

    #[test]
    fn tells_the_best_the_worst_and_the_turning_point() {
        let r = Recap {
            turns: vec![
                turn(1, Category::Any, 9, -12.0, 7.2, Some(Category::Ones)),
                turn(2, Category::BigStraight, 40, 21.4, 0.0, None),
            ],
            gaps: vec![(1, -14), (2, 11)],
            extra_rolls: 2,
            extra_gain: -3.2,
            ..Default::default()
        };
        let lines = r.lines();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].1, "Round 2, 40 in Big straight. 21 points better than an average turn.");
        assert_eq!(lines[1].1, "Round 1, 9 in Any. Ones was worth 7 more points.");
        assert_eq!(lines[2].1, "Round 2, when 40 in Big straight put you ahead for good.");
        assert_eq!(lines[3].1, "2 used. They cost you about 3 points.");
    }

    #[test]
    fn every_way_the_lead_can_go() {
        let point = |gaps: &[(u8, i32)]| Recap { gaps: gaps.to_vec(), ..Default::default() }.turning_point().unwrap();
        assert_eq!(point(&[(1, 5), (2, 9)]), "You were ahead after every round.");
        assert_eq!(point(&[(1, -5), (2, -9)]), "The bot was ahead after every round.");
        assert_eq!(point(&[(1, 5), (2, 0), (3, -4)]), "Round 3, when the bot took the lead for good.");
        assert_eq!(point(&[(1, -8), (2, 0)]), "You were 8 behind after round 1, but it ended level.");
        assert_eq!(point(&[(1, 0)]), "It was level after every round.");
        assert!(Recap::default().lines().is_empty(), "a match from before recaps has nothing to tell");
    }

    #[test]
    fn a_choice_costs_what_the_best_box_was_worth_more() {
        let a = Appraisal { start: 100.0, options: vec![(Category::Sixes, 112.0), (Category::Any, 104.0)] };
        let t = TurnNote::new(3, Category::Any, 24, &a);
        assert_eq!((t.gain, t.cost, t.better), (4.0, 8.0, Some(Category::Sixes)));
        let t = TurnNote::new(3, Category::Sixes, 24, &a);
        assert_eq!((t.gain, t.cost, t.better), (12.0, 0.0, None));
    }
}
