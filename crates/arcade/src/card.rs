//! What the launcher knows about a game: enough to draw its card and open
//! it. Built from any [`Game`] with [`Card::of`].

use crate::app::{App, Game, Info, Save};
use crate::progress::{Progress, Progression};
use crate::storage;
use crate::terminal::Play;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

#[derive(Clone, Copy)]
pub struct Card {
    pub info: Info,
    pub art: fn(&mut Buffer, Rect, f32),
    /// Reads the game's save, so call it when something changed, not every
    /// frame.
    pub status: fn() -> CardStatus,
    pub open: fn(&'static str) -> Box<dyn Play>,
}

pub struct CardStatus {
    pub progress: Progress,
    pub lines: Vec<String>,
}

impl Card {
    pub const fn of<G: Game>() -> Card {
        Card { info: G::INFO, art: G::card_art, status: status::<G>, open: open::<G> }
    }
}

fn status<G: Game>() -> CardStatus {
    let mut save: G::Save = storage::peek(&G::INFO.save_path()).unwrap_or_default();
    save.loaded();
    CardStatus { progress: save.profile().progress().clone(), lines: G::card_lines(&save) }
}

fn open<G: Game>(quit_label: &'static str) -> Box<dyn Play> {
    Box::new(App::<G>::open(quit_label))
}
