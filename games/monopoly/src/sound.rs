//! Monopoly's own sounds, next to the shared ones.

include!(concat!(env!("OUT_DIR"), "/embedded_sounds.rs"));

pub mod sfx {
    use arcade::Sfx;
    pub use arcade::sfx::*;
    /// A short tick for each space a piece hops.
    pub const MOVE: Sfx = Sfx("move");
    /// A Chance / Community Chest card flipping over.
    pub const CARD: Sfx = Sfx("card");
    /// A house or hotel going up.
    pub const BUILD: Sfx = Sfx("build");
    /// Receiving money or passing GO.
    pub const CASH_IN: Sfx = Sfx("cash_in");
    pub const JAIL: Sfx = Sfx("jail");
    pub const BANKRUPT: Sfx = Sfx("bankrupt");
    /// A trade accepted or an auction won.
    pub const DEAL: Sfx = Sfx("deal");
}

#[test]
fn sounds_are_known_and_decode() {
    use sfx::*;
    let known = [SHARED, &[MOVE, CARD, BUILD, CASH_IN, JAIL, BANKRUPT, DEAL]].concat();
    arcade::sound::check_bank(EMBEDDED_SOUNDS, &known);
}
