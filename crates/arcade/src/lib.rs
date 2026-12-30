//! Everything the offline games share. A game implements [`Game`] and gets
//! the frame loop, screens, dialogs, toasts, saves, sound, XP and tokens, and
//! the pomodoro from here; the launcher runs it from its [`Card`].

pub mod anim;
pub mod app;
pub mod badges;
pub mod card;
pub mod daily;
pub mod pomodoro;
pub mod progress;
pub mod rng;
pub mod sound;
pub mod storage;
pub mod terminal;
pub mod testing;
pub mod tuning;
pub mod ui;

pub use app::{App, Ask, Game, Info, Nav, Question, Save, Screen, Services};
pub use card::{Card, CardStatus};
pub use progress::{LevelUp, Progress, Progression, Tally};
pub use sound::{Audio, Sfx, Sound, sfx};
pub use terminal::{Play, run, run_game};
