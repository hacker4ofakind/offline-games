//! Chance and Community Chest: the modern US decks. Cards that name a space
//! use that space's name on the selected board.

use super::board::{BoardKind, JAIL};
use super::rng::Rng;
use crate::config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeckKind {
    Chance,
    Chest,
}

impl DeckKind {
    pub fn title(self) -> &'static str {
        match self {
            DeckKind::Chance => "CHANCE",
            DeckKind::Chest => "COMMUNITY CHEST",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    AdvanceTo(u8),
    NearestRailroad,
    NearestUtility,
    Collect(i64),
    Pay(i64),
    JailFree,
    Back3,
    GoToJail,
    Repairs { house: i64, hotel: i64 },
    PayEach(i64),
    CollectEach(i64),
}

pub const DECK_SIZE: u8 = 16;

pub fn effect(deck: DeckKind, card: u8) -> Effect {
    use Effect::*;
    match deck {
        DeckKind::Chance => match card {
            0 => AdvanceTo(39),
            1 => AdvanceTo(0),
            2 => AdvanceTo(24),
            3 => AdvanceTo(11),
            4 | 5 => NearestRailroad,
            6 => NearestUtility,
            7 => Collect(50),
            8 => JailFree,
            9 => Back3,
            10 => GoToJail,
            11 => Repairs {
                house: 25,
                hotel: 100,
            },
            12 => Pay(15),
            13 => AdvanceTo(5),
            14 => PayEach(50),
            _ => Collect(150),
        },
        DeckKind::Chest => match card {
            0 => AdvanceTo(0),
            1 => Collect(200),
            2 => Pay(50),
            3 => Collect(50),
            4 => JailFree,
            5 => GoToJail,
            6 => Collect(100),
            7 => Collect(20),
            8 => CollectEach(10),
            9 => Collect(100),
            10 => Pay(100),
            11 => Pay(50),
            12 => Collect(25),
            13 => Repairs {
                house: 40,
                hotel: 115,
            },
            14 => Collect(10),
            _ => Collect(100),
        },
    }
}

/// The card's text on the given board.
pub fn text(deck: DeckKind, card: u8, b: BoardKind) -> String {
    let m = |n: i64| b.money(n);
    let go = m(config::GO_SALARY);
    let pass = format!("If you pass GO, collect {go}.");
    match (deck, card) {
        (DeckKind::Chance, 0) => format!("Advance to {}.", b.name(39)),
        (DeckKind::Chance, 1) => format!("Advance to GO. Collect {go}."),
        (DeckKind::Chance, 2) => format!("Advance to {}. {pass}", b.name(24)),
        (DeckKind::Chance, 3) => format!("Advance to {}. {pass}", b.name(11)),
        (DeckKind::Chance, 4 | 5) => format!(
            "Advance to the nearest {}. If it is owned, pay the owner twice the rent they are otherwise entitled to.",
            b.railroad_word()
        ),
        (DeckKind::Chance, 6) => "Advance to the nearest utility. If it is owned, throw the dice and pay the owner ten times the amount thrown.".into(),
        (DeckKind::Chance, 7) => format!("Bank pays you a dividend of {}.", m(50)),
        (DeckKind::Chance, 8) | (DeckKind::Chest, 4) => {
            "Get Out of Jail Free. This card may be kept until needed or traded.".into()
        }
        (DeckKind::Chance, 9) => "Go back 3 spaces.".into(),
        (DeckKind::Chance, 10) | (DeckKind::Chest, 5) => format!(
            "Go to {}. Go directly to jail, do not pass GO, do not collect {go}.",
            b.name(JAIL)
        ),
        (DeckKind::Chance, 11) => format!(
            "Make general repairs on all your property: pay {} for each house and {} for each hotel.",
            m(25),
            m(100)
        ),
        (DeckKind::Chance, 12) => format!("Speeding fine: pay {}.", m(15)),
        (DeckKind::Chance, 13) => format!("Take a trip to {}. {pass}", b.name(5)),
        (DeckKind::Chance, 14) => format!(
            "You have been elected Chairman of the Board. Pay each player {}.",
            m(50)
        ),
        (DeckKind::Chance, _) => format!("Your building loan matures. Collect {}.", m(150)),
        (DeckKind::Chest, 0) => format!("Advance to GO. Collect {go}."),
        (DeckKind::Chest, 1) => format!("Bank error in your favour. Collect {}.", m(200)),
        (DeckKind::Chest, 2) => format!("Doctor's fee. Pay {}.", m(50)),
        (DeckKind::Chest, 3) => format!("From the sale of stock you get {}.", m(50)),
        (DeckKind::Chest, 6) => format!("Holiday fund matures. Receive {}.", m(100)),
        (DeckKind::Chest, 7) => format!("Income tax refund. Collect {}.", m(20)),
        (DeckKind::Chest, 8) => format!("It is your birthday. Collect {} from every player.", m(10)),
        (DeckKind::Chest, 9) => format!("Life insurance matures. Collect {}.", m(100)),
        (DeckKind::Chest, 10) => format!("Pay hospital fees of {}.", m(100)),
        (DeckKind::Chest, 11) => format!("Pay school fees of {}.", m(50)),
        (DeckKind::Chest, 12) => format!("Receive a {} consultancy fee.", m(25)),
        (DeckKind::Chest, 13) => format!(
            "You are assessed for street repairs: {} per house and {} per hotel.",
            m(40),
            m(115)
        ),
        (DeckKind::Chest, 14) => format!(
            "You have won second prize in a beauty contest. Collect {}.",
            m(10)
        ),
        (DeckKind::Chest, _) => format!("You inherit {}.", m(100)),
    }
}

/// A deck in draw order. Get Out of Jail Free cards leave the deck while
/// someone holds them and go back underneath when used.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Deck {
    pub kind: DeckKind,
    pub cards: Vec<u8>,
}

impl Deck {
    pub fn new(kind: DeckKind, rng: &mut Rng) -> Deck {
        let mut cards: Vec<u8> = (0..DECK_SIZE).collect();
        rng.shuffle(&mut cards);
        Deck { kind, cards }
    }

    pub fn draw(&mut self) -> u8 {
        let card = self.cards.remove(0);
        if effect(self.kind, card) != Effect::JailFree {
            self.cards.push(card);
        }
        card
    }

    pub fn return_jail_card(&mut self) {
        let card = match self.kind {
            DeckKind::Chance => 8,
            DeckKind::Chest => 4,
        };
        if !self.cards.contains(&card) {
            self.cards.push(card);
        }
    }

    pub fn reshuffle(&mut self, rng: &mut Rng) {
        rng.shuffle(&mut self.cards);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decks_cycle_and_hold_jail_cards() {
        let mut rng = Rng::new(3);
        let mut d = Deck::new(DeckKind::Chance, &mut rng);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..16 {
            seen.insert(d.draw());
        }
        assert_eq!(seen.len(), 16);
        assert_eq!(d.cards.len(), 15, "the jail card is held out");
        d.return_jail_card();
        assert_eq!(d.cards.len(), 16);
    }

    #[test]
    fn cards_name_the_boards_spaces() {
        assert!(text(DeckKind::Chance, 0, BoardKind::Us).contains("Boardwalk"));
        assert!(text(DeckKind::Chance, 0, BoardKind::Uk).contains("Mayfair"));
        assert!(text(DeckKind::Chance, 0, BoardKind::Mzansi).contains("Table Mountain"));
        assert!(text(DeckKind::Chance, 2, BoardKind::Mzansi).contains("Vilakazi Street"));
        assert!(text(DeckKind::Chance, 3, BoardKind::Uk).contains("Pall Mall"));
        assert!(
            text(DeckKind::Chance, 13, BoardKind::Mzansi)
                .contains("King Shaka International Airport")
        );
        assert!(text(DeckKind::Chest, 1, BoardKind::Uk).contains("£200"));
        assert!(text(DeckKind::Chance, 4, BoardKind::Uk).contains("Station"));
        for deck in [DeckKind::Chance, DeckKind::Chest] {
            for c in 0..16 {
                assert!(!text(deck, c, BoardKind::Us).is_empty());
            }
        }
    }
}
