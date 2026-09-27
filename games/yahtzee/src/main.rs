//! Terminal Yahtzee: an offline dice game against three bots, with levels,
//! tokens, a shop and a built-in pomodoro timer.

// Dice code reads best with plain index loops; screens are few and short-lived.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant)]

mod anim;
mod app;
mod bot;
mod config;
mod game;
mod pomodoro;
mod profile;
mod save;
mod scoring;
mod screens;
mod sound;
mod ui;

use crossterm::event::{self, Event, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::SetTitle;
use std::io;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);

fn main() -> io::Result<()> {
    // Ctrl+C / Ctrl+Break must never close the game. In raw mode Ctrl+C
    // arrives as a normal key press (which the app ignores); this handler
    // swallows the console signals too.
    let _ = ctrlc::set_handler(|| {});

    let mut app = app::App::new();
    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), SetTitle("Yahtzee"));
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    app.s.persist();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut app::App) -> io::Result<()> {
    while !app.quit {
        terminal.draw(|frame| app.render(frame))?;
        if event::poll(FRAME)? {
            loop {
                if let Event::Key(key) = event::read()?
                    && key.kind == KeyEventKind::Press
                {
                    app.key(key);
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        app.update();
    }
    Ok(())
}
