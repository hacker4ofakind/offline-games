//! The games on offer, in the order their cards appear. Adding one means
//! adding its crate to `Cargo.toml` and one line here.

use arcade::Card;

pub const GAMES: &[Card] = &[Card::of::<monopoly::Monopoly>(), Card::of::<yahtzee::Yahtzee>()];
