//! The short story of a match for the results screen: where your rent came
//! from, who you paid most, your best and worst trade, and when the lead
//! changed hands for good. Gathered from events as the match plays.

use crate::game::board::{self, BoardKind, Group};
use crate::game::{CollectWhy, Event, HUMAN, PayKind, Payee, View};
use crate::ui::board::seat_name;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recap {
    /// Rent you collected, by square.
    pub rent_by_square: Vec<i64>,
    /// Rent you paid, by seat.
    pub rent_paid_to: Vec<i64>,
    pub trades: Vec<TradeNote>,
    /// At the start of each of your turns: whether you were worth the most.
    pub leading: Vec<bool>,
    /// Trade offers you turned down.
    pub offers_rejected: u32,
    /// The biggest Free Parking pot you won.
    pub biggest_pot: i64,
    /// The last thing that happened was one of your trades.
    last_was_trade: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeNote {
    pub round: u32,
    pub partner: u8,
    /// Face value you got minus face value you gave, cash included.
    pub gain: i64,
    /// A set it completed for you.
    pub completed: Option<Group>,
}

/// Net worth as the board shows it at one moment.
fn worth(v: &View, p: u8) -> i64 {
    let pl = &v.players[p as usize];
    if pl.bankrupt {
        return 0;
    }
    let props: i64 = v
        .props
        .iter()
        .enumerate()
        .filter(|(_, pr)| pr.owner == Some(p))
        .map(|(pos, pr)| {
            let pos = pos as u8;
            let land = if pr.mortgaged { board::price(pos) / 2 } else { board::price(pos) };
            land + pr.houses as i64 * board::house_cost(pos)
        })
        .sum();
    pl.cash + props
}

impl Recap {
    /// Takes in one event with the board right after it.
    pub fn note(&mut self, e: &Event, v: &View) {
        // Your turns so far, counted from the events themselves.
        let round = self.leading.len().max(1) as u32;
        if self.rent_by_square.len() < 40 {
            self.rent_by_square.resize(40, 0);
        }
        if self.rent_paid_to.len() < v.players.len() {
            self.rent_paid_to.resize(v.players.len(), 0);
        }
        let was_trade = std::mem::take(&mut self.last_was_trade);
        match e {
            Event::Paid { from, to: Payee::Player(o), amount, kind: PayKind::Rent, pos } => {
                if *o == HUMAN {
                    self.rent_by_square[*pos as usize] += amount;
                }
                if *from == HUMAN {
                    self.rent_paid_to[*o as usize] += amount;
                }
            }
            Event::TradeDone { trade: t, .. } if t.from == HUMAN || t.to == HUMAN => {
                let (partner, gain) = if t.from == HUMAN {
                    (t.to, t.face_received() - t.face_given())
                } else {
                    (t.from, t.face_given() - t.face_received())
                };
                self.trades.push(TradeNote { round, partner, gain, completed: None });
                self.last_was_trade = true;
            }
            Event::SetCompleted { player: HUMAN, group } if was_trade => {
                if let Some(t) = self.trades.last_mut() {
                    t.completed = Some(*group);
                }
                self.last_was_trade = true;
            }
            Event::TradeRejected { trade } if trade.to == HUMAN => self.offers_rejected += 1,
            Event::Collected { player: HUMAN, amount, why: CollectWhy::Pot } => {
                self.biggest_pot = self.biggest_pot.max(*amount);
            }
            Event::TurnStart { player: HUMAN } => {
                let me = worth(v, HUMAN);
                let ahead = (1..v.players.len() as u8).all(|p| worth(v, p) < me);
                self.leading.push(ahead);
            }
            _ => {}
        }
    }

    /// A few (category, text) lines, in the chosen board's names and money.
    pub fn lines(&self, b: BoardKind, won: bool) -> Vec<(String, String)> {
        let mut v: Vec<(&str, String)> = Vec::new();
        let best_square = (0..self.rent_by_square.len()).max_by_key(|&p| self.rent_by_square[p]);
        v.push((
            "Rent earned",
            match best_square.filter(|&p| self.rent_by_square[p] > 0) {
                Some(p) => {
                    let total: i64 = self.rent_by_square.iter().sum();
                    format!("{} of {}, most from {}.", b.money(self.rent_by_square[p]), b.money(total), b.name(p as u8))
                }
                None => "none.".to_string(),
            },
        ));
        v.push((
            "Rent paid",
            match (0..self.rent_paid_to.len()).max_by_key(|&o| self.rent_paid_to[o]) {
                Some(o) if self.rent_paid_to[o] > 0 => {
                    let total: i64 = self.rent_paid_to.iter().sum();
                    format!("{} of {}, most to {}.", b.money(self.rent_paid_to[o]), b.money(total), seat_name(o as u8))
                }
                _ => "none.".to_string(),
            },
        ));
        let describe = |t: &TradeNote| {
            let sign = if t.gain >= 0 { "+" } else { "-" };
            let mut s =
                format!("round {}, {}, {sign}{} face value", t.round, seat_name(t.partner), b.money(t.gain.abs()));
            if let Some(g) = t.completed {
                s.push_str(&format!(", completed your {} set", g.name().to_lowercase()));
            }
            s + "."
        };
        // A trade that completed a set counts as the best, whatever its price.
        let best = self.trades.iter().max_by_key(|t| (t.completed.is_some(), t.gain));
        match (best, self.trades.len()) {
            (None, _) => v.push(("Trades", "none.".to_string())),
            (Some(t), 1) => v.push(("Only trade", describe(t))),
            (Some(t), _) => {
                v.push(("Best trade", describe(t)));
                if let Some(w) = self.trades.iter().filter(|w| *w != t).min_by_key(|w| (w.completed.is_some(), w.gain))
                {
                    v.push(("Worst trade", describe(w)));
                }
            }
        }
        v.push(("Turning point", self.turning_point(won)));
        v.into_iter().map(|(k, t)| (k.to_string(), t)).collect()
    }

    fn turning_point(&self, won: bool) -> String {
        let l = &self.leading;
        if l.is_empty() {
            return "over before it began.".to_string();
        }
        // The round (1-based) after which your standing never changed again.
        let last_change = (1..l.len()).rev().find(|&i| l[i] != l[i - 1]).map(|i| i + 1);
        match (won, l[l.len() - 1], last_change) {
            (true, true, None) => "none, you led from first to last.".to_string(),
            (true, true, Some(r)) => format!("round {r}, when you took the lead for good."),
            (true, false, _) => "the very end, after being behind all along.".to_string(),
            (false, _, None) if !l[0] => "none, you never took the lead.".to_string(),
            (false, _, None) => "the very end, after leading all along.".to_string(),
            (false, true, Some(_)) => "the very end, while you were still in the lead.".to_string(),
            (false, false, Some(r)) => format!("round {r}, when you lost the lead for good."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::trade::Trade;
    use crate::game::{BotKind, Game, Rules};

    fn view() -> View {
        Game::new(1, vec![None, Some(BotKind::Easy), Some(BotKind::Easy)], Rules::default(), vec![1500; 3]).view()
    }

    fn rent(from: u8, to: u8, amount: i64, pos: u8) -> Event {
        Event::Paid { from, to: Payee::Player(to), amount, kind: PayKind::Rent, pos }
    }

    fn turn(r: &mut Recap, v: &mut View, my_cash: i64) {
        v.players[0].cash = my_cash;
        r.note(&Event::TurnStart { player: HUMAN }, v);
    }

    #[test]
    fn rent_and_trades_tell_the_story() {
        let mut v = view();
        let mut r = Recap::default();
        r.note(&rent(1, HUMAN, 200, 39), &v);
        r.note(&rent(2, HUMAN, 50, 39), &v);
        r.note(&rent(2, HUMAN, 100, 37), &v);
        r.note(&rent(HUMAN, 2, 80, 11), &v);
        for _ in 0..6 {
            turn(&mut r, &mut v, 100);
        }
        let mut t = Trade::new(HUMAN, 1);
        t.get = vec![19];
        t.give_cash = 250;
        r.note(&Event::TradeDone { trade: t.clone(), forced: false }, &v);
        r.note(&Event::SetCompleted { player: HUMAN, group: Group::Orange }, &v);
        for _ in 0..3 {
            turn(&mut r, &mut v, 100);
        }
        t.give_cash = 100;
        t.get = vec![];
        r.note(&Event::TradeDone { trade: t, forced: false }, &v);
        turn(&mut r, &mut v, 5000);
        let lines = r.lines(BoardKind::Us, true);
        let text: Vec<String> = lines.iter().map(|(k, t)| format!("{k}: {t}")).collect();
        assert_eq!(text[0], "Rent earned: $250 of $350, most from Boardwalk.");
        assert_eq!(text[1], "Rent paid: $80 of $80, most to Jade.");
        assert_eq!(text[2], "Best trade: round 6, Amber, -$50 face value, completed your orange set.");
        assert_eq!(text[3], "Worst trade: round 9, Amber, -$100 face value.");
    }

    #[test]
    fn the_turning_point_is_the_last_change_of_lead() {
        let mut v = view();
        let mut r = Recap::default();
        for cash in [100, 9000, 100, 9000, 9000] {
            turn(&mut r, &mut v, cash);
        }
        assert_eq!(r.turning_point(true), "round 4, when you took the lead for good.");
        turn(&mut r, &mut v, 100);
        assert_eq!(r.turning_point(false), "round 6, when you lost the lead for good.");
        let mut r = Recap::default();
        for _ in 0..3 {
            turn(&mut r, &mut v, 9000);
        }
        assert_eq!(r.turning_point(true), "none, you led from first to last.");
        let mut r = Recap::default();
        turn(&mut r, &mut v, 100);
        assert_eq!(r.turning_point(false), "none, you never took the lead.");
    }

    #[test]
    fn a_quiet_match_says_so() {
        let lines = Recap::default().lines(BoardKind::Us, false);
        assert_eq!(lines[0], ("Rent earned".to_string(), "none.".to_string()));
        assert_eq!(lines[2], ("Trades".to_string(), "none.".to_string()));
    }
}
