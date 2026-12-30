//! Pure match rules: dice, rolls, turns, tokens. No UI, no timing.

use crate::badges::Badge;
use crate::bot::solver::Solve;
use crate::config::UPPER_BONUS;
use crate::recap::Recap;
use crate::scoring::{Category, Scorecard, is_yahtzee, score};
use arcade::daily::DailyTag;
use arcade::rng::Rng;
use rand::RngExt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Player,
    Bot,
}

impl Side {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn other(self) -> Side {
        match self {
            Side::Player => Side::Bot,
            Side::Bot => Side::Player,
        }
    }
}

pub const BASE_ROLLS: u8 = 3;
pub const ROUNDS: u8 = 13;

/// What a daily's twist changes. The default is ordinary Yahtzee.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Points for a full enough left section.
    pub bonus: u32,
    /// Rolls a turn, for you and the bot.
    pub rolls: [u8; 2],
    /// Points before the first round, for you and the bot.
    pub head_start: [u32; 2],
    /// A box that counts double.
    pub double: Option<Category>,
    /// The right section stays shut until the left one is full.
    pub left_first: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { bonus: UPPER_BONUS, rolls: [BASE_ROLLS; 2], head_start: [0; 2], double: None, left_first: false }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Match {
    pub difficulty: Difficulty,
    /// 1..=13. Player goes first each round, the round ends after the bot.
    pub round: u8,
    pub turn: Side,
    /// 0 = not rolled yet this turn.
    pub dice: [u8; 5],
    pub held: [bool; 5],
    pub rolls_used: u8,
    pub max_rolls: u8,
    pub token_used_this_turn: bool,
    pub cards: [Scorecard; 2],
    /// Round in which the player spent their last token (makes the
    /// 5-minute wait available in the following round).
    pub ran_out_round: Option<u8>,
    pub wait_used: bool,
    /// Wall-clock ms at which the 5-minute wait started, while it's running.
    pub wait_started_at: Option<u64>,
    pub yahtzees_rolled: [u32; 2],
    pub tokens_spent: u32,
    #[serde(default)]
    pub rules: Rules,
    #[serde(default)]
    pub daily: Option<DailyTag>,
    /// A daily's own dice. Other matches roll at random.
    #[serde(default)]
    pub rng: Option<Rng>,
    #[serde(default)]
    pub recap: Recap,
    /// Earned while playing, for the results screen.
    #[serde(default)]
    pub badges: Vec<Badge>,
}

impl Match {
    pub fn new(difficulty: Difficulty) -> Self {
        Match::with_rules(difficulty, Rules::default())
    }

    pub fn with_rules(difficulty: Difficulty, rules: Rules) -> Self {
        Match {
            difficulty,
            round: 1,
            turn: Side::Player,
            dice: [0; 5],
            held: [false; 5],
            rolls_used: 0,
            max_rolls: rules.rolls[Side::Player.index()],
            token_used_this_turn: false,
            cards: [Scorecard::default(), Scorecard::default()],
            ran_out_round: None,
            wait_used: false,
            wait_started_at: None,
            yahtzees_rolled: [0, 0],
            tokens_spent: 0,
            rules,
            daily: None,
            rng: None,
            recap: Recap::default(),
            badges: Vec::new(),
        }
    }

    pub fn card(&self, side: Side) -> &Scorecard {
        &self.cards[side.index()]
    }

    pub fn has_rolled(&self) -> bool {
        self.rolls_used > 0
    }

    pub fn rolls_left(&self) -> u8 {
        self.max_rolls.saturating_sub(self.rolls_used)
    }

    pub fn can_roll(&self) -> bool {
        self.rolls_left() > 0 && !(self.has_rolled() && self.held.iter().all(|&h| h))
    }

    /// Rolls every die that isn't held. Returns which dice were rolled.
    pub fn roll(&mut self) -> [bool; 5] {
        let mut rolled = [false; 5];
        if !self.has_rolled() {
            self.held = [false; 5];
        }
        for i in 0..5 {
            if !self.held[i] {
                self.dice[i] = match &mut self.rng {
                    Some(rng) => rng.die(),
                    None => rand::rng().random_range(1..=6),
                };
                rolled[i] = true;
            }
        }
        self.rolls_used += 1;
        if is_yahtzee(&self.dice) {
            self.yahtzees_rolled[self.turn.index()] += 1;
            self.note_yahtzee(self.rolls_used);
        }
        rolled
    }

    /// Notes your Yahtzee, rolled with this turn's roll number `roll`.
    pub fn note_yahtzee(&mut self, roll: u8) {
        if self.turn == Side::Player {
            self.recap.natural |= roll == 1;
            if self.recap.yahtzee_rounds.last() != Some(&self.round) {
                self.recap.yahtzee_rounds.push(self.round);
            }
        }
    }

    /// Whether this box may be filled now.
    pub fn is_open(&self, side: Side, cat: Category) -> bool {
        let card = self.card(side);
        let shut = self.rules.left_first && cat.index() >= 6 && card.scores[..6].iter().any(Option::is_none);
        card.is_open(cat) && !shut
    }

    pub fn open(&self, side: Side) -> impl Iterator<Item = Category> + '_ {
        Category::ALL.into_iter().filter(move |&c| self.is_open(side, c))
    }

    /// What the bot's solver needs to know to play `side`.
    pub fn solve_for(&self, side: Side) -> Solve {
        let r = &self.rules;
        Solve { bonus: r.bonus, rolls: r.rolls[side.index()], double: r.double, left_first: r.left_first }
    }

    pub fn toggle_hold(&mut self, i: usize) -> bool {
        if !self.has_rolled() || i >= 5 {
            return false;
        }
        self.held[i] = !self.held[i];
        true
    }

    pub fn preview(&self, cat: Category) -> u32 {
        score(cat, &self.dice) * if self.rules.double == Some(cat) { 2 } else { 1 }
    }

    /// Writes the score and advances to the next turn. Returns points scored.
    pub fn place(&mut self, cat: Category) -> Option<u32> {
        if !self.has_rolled() || !self.is_open(self.turn, cat) {
            return None;
        }
        let pts = self.preview(cat);
        self.cards[self.turn.index()].scores[cat.index()] = Some(pts);
        if self.turn == Side::Bot {
            let [player, bot] = self.totals();
            self.recap.gaps.push((self.round, player as i32 - bot as i32));
            self.round += 1;
        }
        self.turn = self.turn.other();
        self.dice = [0; 5];
        self.held = [false; 5];
        self.rolls_used = 0;
        self.max_rolls = self.rules.rolls[self.turn.index()];
        self.token_used_this_turn = false;
        Some(pts)
    }

    pub fn is_over(&self) -> bool {
        self.cards.iter().all(Scorecard::is_full)
    }

    /// A token can buy one extra roll per turn, once the normal rolls are gone.
    pub fn can_use_token(&self, tokens: u64) -> bool {
        self.turn == Side::Player
            && self.daily.is_none()
            && tokens > 0
            && self.has_rolled()
            && self.rolls_left() == 0
            && !self.token_used_this_turn
            && self.wait_started_at.is_none()
    }

    pub fn use_token(&mut self, tokens_after: u64) {
        self.max_rolls += 1;
        self.token_used_this_turn = true;
        self.tokens_spent += 1;
        if tokens_after == 0 {
            self.ran_out_round = Some(self.round);
        }
    }

    /// The once-per-match "wait 5 minutes for a token" option: only in the
    /// turn right after the one where the last token was spent.
    pub fn wait_token_eligible(&self, tokens: u64) -> bool {
        self.turn == Side::Player
            && self.daily.is_none()
            && tokens == 0
            && !self.wait_used
            && self.wait_started_at.is_none()
            && self.ran_out_round.is_some_and(|r| r + 1 == self.round)
            && self.has_rolled()
            && self.rolls_left() == 0
            && !self.token_used_this_turn
    }

    pub fn start_wait(&mut self, now: u64) {
        self.wait_used = true;
        self.wait_started_at = Some(now);
    }

    /// The waited-for token is spent immediately on this turn's extra roll.
    pub fn finish_wait(&mut self) {
        self.wait_started_at = None;
        self.max_rolls += 1;
        self.token_used_this_turn = true;
    }

    pub fn totals(&self) -> [u32; 2] {
        [self.total(Side::Player), self.total(Side::Bot)]
    }

    pub fn bonus(&self, side: Side) -> u32 {
        if self.card(side).has_bonus() { self.rules.bonus } else { 0 }
    }

    pub fn total(&self, side: Side) -> u32 {
        let card = self.card(side);
        self.rules.head_start[side.index()] + card.upper_sum() + self.bonus(side) + card.lower_sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_flow() {
        let mut m = Match::new(Difficulty::Easy);
        assert!(m.place(Category::Any).is_none(), "can't score before rolling");
        m.roll();
        m.roll();
        m.roll();
        assert!(!m.can_roll());
        m.place(Category::Any).unwrap();
        assert_eq!(m.turn, Side::Bot);
        assert_eq!(m.round, 1);
        m.roll();
        m.place(Category::Any).unwrap();
        assert_eq!(m.turn, Side::Player);
        assert_eq!(m.round, 2);
    }

    #[test]
    fn twisted_rules() {
        let rules = Rules { double: Some(Category::Any), left_first: true, rolls: [2, 3], ..Default::default() };
        let mut m = Match::with_rules(Difficulty::Hard, rules);
        m.roll();
        assert_eq!(m.rolls_left(), 1);
        m.dice = [1, 2, 3, 4, 6];
        assert!(m.place(Category::Any).is_none(), "the left section comes first");
        assert_eq!(m.open(Side::Player).count(), 6);
        m.place(Category::Ones).unwrap();
        assert_eq!(m.max_rolls, 3, "the bot has its own number of rolls");
        m.turn = Side::Player;
        m.cards[0].scores[..6].fill(Some(0));
        m.roll();
        m.dice = [1, 2, 3, 4, 6];
        assert_eq!(m.place(Category::Any), Some(32));
    }

    #[test]
    fn dailies_have_no_extra_rolls() {
        let mut m = Match::new(Difficulty::Hard);
        m.daily = Some(DailyTag { day: 1, attempt: 1 });
        m.ran_out_round = Some(0);
        for _ in 0..3 {
            m.roll();
        }
        assert!(!m.can_use_token(5) && !m.wait_token_eligible(0));
    }

    #[test]
    fn held_dice_stay() {
        let mut m = Match::new(Difficulty::Easy);
        m.roll();
        let before = m.dice;
        for i in 0..5 {
            m.toggle_hold(i);
        }
        assert!(!m.can_roll(), "rolling with everything held is pointless");
        m.toggle_hold(0);
        m.roll();
        assert_eq!(&m.dice[1..], &before[1..]);
    }

    #[test]
    fn wait_token_only_after_running_out() {
        let mut m = Match::new(Difficulty::Easy);
        m.roll();
        m.roll();
        m.roll();
        assert!(!m.wait_token_eligible(0), "never ran out of tokens");
        assert!(m.can_use_token(1));
        m.use_token(0);
        assert_eq!(m.ran_out_round, Some(1));
        m.roll();
        m.place(Category::Any);
        m.roll();
        m.place(Category::Any);
        // Round 2: eligible once rolls are exhausted.
        m.roll();
        assert!(!m.wait_token_eligible(0));
        m.roll();
        m.roll();
        assert!(m.wait_token_eligible(0));
        m.start_wait(1);
        assert!(!m.wait_token_eligible(0));
        m.finish_wait();
        assert_eq!(m.rolls_left(), 1);
        m.roll();
        m.place(Category::Ones);
        m.roll();
        m.place(Category::Ones);
        m.roll();
        m.roll();
        m.roll();
        assert!(!m.wait_token_eligible(0), "only once per match / only the next round");
    }
}
