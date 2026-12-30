//! Yahtzee's own sounds, next to the shared ones.

include!(concat!(env!("OUT_DIR"), "/embedded_sounds.rs"));

pub mod sfx {
    use arcade::Sfx;
    pub use arcade::sfx::*;
    /// Points written into a box.
    pub const SCORE: Sfx = Sfx("score");
    /// Five of a kind.
    pub const YAHTZEE: Sfx = Sfx("yahtzee");
    /// The +35 for the left section.
    pub const BONUS: Sfx = Sfx("bonus");
}

#[test]
fn sounds_are_known_and_decode() {
    let known = [sfx::SHARED, &[sfx::SCORE, sfx::YAHTZEE, sfx::BONUS]].concat();
    arcade::sound::check_bank(EMBEDDED_SOUNDS, &known);
}
