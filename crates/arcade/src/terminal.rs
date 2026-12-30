//! The frame loop: anything that is a [`Play`] can own the terminal.

use crate::app::{App, Game};
use crossterm::event::{self, Event, KeyEvent, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::SetTitle;
use ratatui::Frame;
use std::io;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);

/// A running game, or the launcher.
pub trait Play {
    /// The window title.
    fn title(&self) -> &str;
    fn update(&mut self);
    fn key(&mut self, k: KeyEvent);
    fn render(&mut self, frame: &mut Frame);
    fn done(&self) -> bool;
    /// Writes everything to disk.
    fn persist(&mut self);
}

/// A game on its own, without the launcher: the whole `main` of its exe.
pub fn run_game<G: Game>() -> io::Result<()> {
    run(&mut App::<G>::open("Quit"))
}

pub fn run(play: &mut dyn Play) -> io::Result<()> {
    // Ctrl+C / Ctrl+Break must never close a game. In raw mode Ctrl+C arrives
    // as a normal key press (which the app ignores); this handler swallows
    // the console signals too.
    let _ = ctrlc::set_handler(|| {});
    let mut terminal = ratatui::init();
    let result = frames(&mut terminal, play);
    ratatui::restore();
    play.persist();
    result
}

fn frames(terminal: &mut ratatui::DefaultTerminal, play: &mut dyn Play) -> io::Result<()> {
    let mut title = String::new();
    while !play.done() {
        if play.title() != title {
            title = play.title().to_string();
            let _ = execute!(io::stdout(), SetTitle(&title));
        }
        terminal.draw(|frame| play.render(frame))?;
        if event::poll(FRAME)? {
            loop {
                if let Event::Key(key) = event::read()?
                    && key.kind == KeyEventKind::Press
                {
                    play.key(key);
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        play.update();
    }
    Ok(())
}
